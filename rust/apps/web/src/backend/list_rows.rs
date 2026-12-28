//! The log-derived fields of Session list rows: from Sessions in memory, from
//! stored logs, and kept in the list index when a Session closes.

use super::{BackendProjectionSession, DecodedListRow, is_blank, list_updated_at};
use crate::session_list_index::{SessionListIndex, holds_current_log};
use dsh_api_session_controller::units::u003::wire::{
    SessionProjectionHints, SessionProjectionHintsKind,
};
use dsh_core::events::EventEnvelope;
use dsh_core::session_header::{SessionHeader, find_inherited_event_count};
use dsh_core_session::units::u023a::LiveSession;
use dsh_session_session_persistence::{SessionPersistenceRuntime, off_worker};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::ProjectionSession;
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::runtime::{Handle, RuntimeFlavor};

/// Logs read at the same time for one list. Each is in memory as a whole
/// meanwhile, so of those with more than `LARGE` bytes on disk only one is.
const READERS: usize = 6;
const LARGE: u64 = 1 << 20;

/// Inputs besides fold state that summary views read, by projection key.
pub(super) type ViewInputs = Arc<Mutex<Map<String, Value>>>;

/// The summary keys and view inputs that a list-index key contains.
pub(super) fn key_inputs(
    projections: &SessionProjectionRuntime,
    view_inputs: &ViewInputs,
) -> (Vec<String>, Value) {
    let mut summary_keys = projections
        .registry()
        .summary_keys()
        .into_iter()
        .collect::<Vec<_>>();
    summary_keys.sort();
    let view_inputs = view_inputs
        .lock()
        .expect("summary view inputs poisoned")
        .clone();
    (summary_keys, Value::Object(view_inputs))
}

/// The summary values of a Session, or `None` when it has none.
pub(super) fn hints(
    projections: &SessionProjectionRuntime,
    session: &dyn ProjectionSession,
) -> Option<SessionProjectionHints> {
    let registry = projections.registry();
    let snapshot = registry.snapshot(session, Some(&registry.summary_keys()));
    (!snapshot.values.is_empty()).then(|| SessionProjectionHints {
        kind: SessionProjectionHintsKind::Sequenced,
        as_of_seq: snapshot.as_of_seq,
        values: snapshot.values.into_iter().collect(),
    })
}

/// The row of an open Session, whose projections already hold its values.
/// `None` for a Session without attached projections.
pub(super) fn live(
    projections: &SessionProjectionRuntime,
    session: &LiveSession,
) -> Option<DecodedListRow> {
    let header = session.header();
    let facade = projections.facade_of(&header.id)?;
    let created_at = header.created_at as i64;
    let (updated_at, blank) =
        session.read_events(|events| (list_updated_at(created_at, events), is_blank(events)));
    let projections = off_worker(|| hints(projections, facade.as_ref()));
    Some(DecodedListRow {
        updated_at,
        blank,
        projections,
    })
}

/// The row of a stored Session from its whole log. Keeps nothing in memory.
pub(super) fn stored(
    projections: &SessionProjectionRuntime,
    header: SessionHeader,
    events: Vec<EventEnvelope>,
) -> DecodedListRow {
    let session = BackendProjectionSession {
        token: projections.allocate_facade_token(),
        header_json: serde_json::to_value(&header).unwrap_or(Value::Null),
        inherited: find_inherited_event_count(&events).get(),
        events: Arc::new(events),
    };
    let row = DecodedListRow {
        updated_at: list_updated_at(header.created_at as i64, &session.events),
        blank: is_blank(&session.events),
        projections: off_worker(|| hints(projections, &session)),
    };
    projections.registry().drop_session(&session);
    row
}

/// Decode the row of every entry of `missing`, several at a time where the
/// runtime has other threads. `log` names an entry's Session and the size of
/// its log. `keep` gets each row as soon as it is decoded. `None` when
/// `source` refuses.
pub(super) async fn decode_all<T: Sync>(
    source: &dyn super::ListRowSource,
    missing: &[T],
    log: impl Fn(&T) -> (&str, u64) + Sync,
    keep: impl Fn(&T, &DecodedListRow) + Sync,
) -> Option<Vec<Option<DecodedListRow>>> {
    let decode = async |entry: &T| {
        if source
            .until()
            .is_some_and(|until| std::time::Instant::now() >= until)
        {
            return Some(None);
        }
        let row = source.decode(log(entry).0).await?;
        if let Some(row) = &row {
            keep(entry, row);
        }
        Some(row)
    };
    let mut rows = Vec::with_capacity(missing.len());
    let runtime = Handle::current();
    if missing.len() < 2 || runtime.runtime_flavor() != RuntimeFlavor::MultiThread {
        for entry in missing {
            rows.push(decode(entry).await?);
        }
        return Some(rows);
    }
    let next = AtomicUsize::new(0);
    let large = Mutex::new(());
    let read = || {
        let mut rows = Vec::new();
        loop {
            let place = next.fetch_add(1, Ordering::Relaxed);
            let Some(entry) = missing.get(place) else {
                return Some(rows);
            };
            let _alone = (log(entry).1 > LARGE).then(|| large.lock());
            rows.push((place, runtime.block_on(decode(entry))?));
        }
    };
    let parts = off_worker(|| {
        std::thread::scope(|scope| {
            let readers = (0..READERS.min(missing.len()))
                .map(|_| scope.spawn(read))
                .collect::<Vec<_>>();
            readers
                .into_iter()
                .map(|reader| {
                    reader
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect::<Option<Vec<_>>>()
        })
    })?;
    rows.resize_with(missing.len(), || None);
    for (place, row) in parts.into_iter().flatten() {
        rows[place] = row;
    }
    Some(rows)
}

/// Keep the row of every Session that `runtime` closes in the list index, so
/// that the next list does not read its log.
pub(super) fn keep_closed(
    runtime: &SessionPersistenceRuntime,
    projections: Arc<SessionProjectionRuntime>,
    view_inputs: ViewInputs,
    state_root: &std::path::Path,
) {
    let index = SessionListIndex::new(state_root);
    let sessions_root = state_root.join("sessions");
    runtime.on_closed(Box::new(move |session| {
        off_worker(|| keep(&index, &sessions_root, &projections, &view_inputs, session))
    }));
}

fn keep(
    index: &SessionListIndex,
    sessions_root: &PathBuf,
    projections: &SessionProjectionRuntime,
    view_inputs: &ViewInputs,
    session: &LiveSession,
) {
    let header = session.header();
    let dir = dsh_session_session_persistence_jsonl::session_dir(
        sessions_root,
        header.cwd.as_deref(),
        &header.id,
    );
    let Some(dir) = dir.ok().filter(|dir| holds_current_log(dir)) else {
        return;
    };
    let (summary_keys, view_inputs) = key_inputs(projections, view_inputs);
    if let Some(key) = index.key(&summary_keys, &view_inputs, &[dir])
        && let Some(row) = live(projections, session)
        && let Ok(row) = serde_json::to_value(row)
    {
        index.write(header.id.as_str(), &key, row);
    }
}
