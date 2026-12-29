//! Reads the compressed frames of a stored log on several threads, and the
//! newest events of a log without the rest of it.

use super::{
    JsonlSessionPersistence, StoredLog, ZstdFrameRange, assert_zstd_header_frame,
    decompress_zstd_frame, file_revision, identity_from_metadata, read_stable_jsonl_file,
    scan_zstd_frames,
};
use crate::JsonlCompression;
use crate::codec::{Row, decode_header_line};
use dsh_core::events::{EventEnvelope, SESSION_FORMAT_VERSION, validate_event_sequence};
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_session_session_persistence::{SessionPersistenceError, assert_stored_id, off_worker};

/// A log below this compressed size is read on one thread.
const WORTH_THREADS: usize = 256 << 10;
const MOST_THREADS: usize = 8;
/// How many frames [`JsonlSessionPersistence::read_log_end`] reads first. Each
/// further reading takes twice as many.
const FIRST_FRAMES: usize = 64;

/// The lines of some frames in log order, and what went wrong after them.
type Run = (Vec<(Row, usize)>, Option<SessionPersistenceError>);

pub(super) fn available_workers() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from).min(MOST_THREADS)
}

/// The lines of `frames` in log order, read on several threads. `None` for a
/// log that is not worth them, and for one with a line that spans two frames.
pub(super) fn read_frames(buffer: &[u8], frames: &[ZstdFrameRange], threads: usize) -> Option<Vec<Run>> {
    let bytes = frames.last()?.end - frames[0].start;
    if bytes < WORTH_THREADS || threads < 2 {
        return None;
    }
    // Equal parts of the compressed bytes: frames differ much in size.
    let mut parts = Vec::with_capacity(threads);
    let mut rest = frames;
    while !rest.is_empty() {
        let end = rest[0].start + bytes.div_ceil(threads);
        let (part, after) = rest.split_at(rest.partition_point(|frame| frame.start < end));
        parts.push(part);
        rest = after;
    }
    std::thread::scope(|scope| {
        let runs = parts
            .into_iter()
            .map(|part| scope.spawn(move || read_run(buffer, part)))
            .collect::<Vec<_>>();
        runs.into_iter()
            .map(|run| {
                run.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

fn read_run(buffer: &[u8], frames: &[ZstdFrameRange]) -> Option<Run> {
    let mut rows = Vec::new();
    for frame in frames {
        match decompress_zstd_frame(&buffer[frame.start..frame.end]) {
            Ok(text) if text.last().is_none_or(|byte| *byte == b'\n') => {
                rows.extend(Row::read_all(&text))
            }
            Ok(_) => return None,
            Err(error) => return Some((rows, Some(error))),
        }
    }
    Some((rows, None))
}

/// The newest events of a stored log, without a gap up to its last one.
#[derive(Debug, Clone)]
pub struct LogEnd {
    pub meta: SessionHeader,
    pub events: Vec<EventEnvelope>,
}

impl JsonlSessionPersistence {
    /// Scan the compressed frame boundaries and validate the header and events
    /// decoded from the end until `enough` accepts them, or all are read. Older
    /// frame contents outside that window are not validated. A complete read
    /// for follow, activation or older history can still report damage there.
    ///
    /// Returns `None` where only a complete read gives the right answer or the
    /// right error: an absent or empty log, a torn frame, damage in the part
    /// checked, another format or encoding, or a log already decoded in memory.
    pub fn read_log_end(
        &self,
        id: &SessionId,
        enough: &mut dyn FnMut(&[EventEnvelope]) -> bool,
    ) -> Result<Option<LogEnd>, SessionPersistenceError> {
        if self.inner.compression != JsonlCompression::Zstd {
            return Ok(None);
        }
        let Some(selected) = self.find_log(id)? else {
            return Ok(None);
        };
        if selected.source_version != u64::from(SESSION_FORMAT_VERSION) {
            return Ok(None);
        }
        off_worker(|| {
            let revision = file_revision(&identity_from_metadata(&std::fs::metadata(
                &selected.source_path,
            )?));
            let memo = self
                .inner
                .cold_log_memo
                .lock()
                .expect("jsonl memo mutex poisoned")
                .get(id.as_str())
                .cloned();
            if matches!(memo, Some(StoredLog::Current(log)) if log.revision == revision) {
                return Ok(None);
            }
            let (buffer, _) = read_stable_jsonl_file(&selected.source_path)?;
            Ok(read_end(&buffer, id, enough))
        })
    }
}

fn read_end(
    buffer: &[u8],
    id: &SessionId,
    enough: &mut dyn FnMut(&[EventEnvelope]) -> bool,
) -> Option<LogEnd> {
    let scan = scan_zstd_frames(buffer, None).ok()?;
    let (first, mut unread) = scan.frames.split_first()?;
    if scan.torn_start.is_some() || unread.is_empty() {
        return None;
    }
    let header = decompress_zstd_frame(&buffer[first.start..first.end]).ok()?;
    assert_zstd_header_frame(&header).ok()?;
    let meta = decode_header_line(&header).ok()?;
    assert_stored_id(id, &meta).ok()?;
    let mut events = Vec::new();
    let mut take = FIRST_FRAMES;
    let threads = available_workers();
    while !unread.is_empty() {
        let (before, part) = unread.split_at(unread.len().saturating_sub(take));
        let runs = match read_frames(buffer, part, threads) {
            Some(runs) => runs,
            None => vec![read_run(buffer, part)?],
        };
        let mut older = Vec::new();
        for (rows, failed) in runs {
            if failed.is_some() {
                return None;
            }
            for (row, _) in rows {
                let Row::Event { event, .. } = row else {
                    return None;
                };
                older.push((*event).ok()?);
            }
        }
        older.append(&mut events);
        events = older;
        unread = before;
        take *= 2;
        // Refuses a gap, and an event only a newer version understands.
        validate_event_sequence(&events, events.first()?.seq).ok()?;
        if unread.is_empty() && events[0].seq.get() != 0 {
            return None;
        }
        if enough(&events) {
            break;
        }
    }
    Some(LogEnd { meta, events })
}

#[cfg(test)]
#[path = "log_frames_tests.rs"]
mod tests;
