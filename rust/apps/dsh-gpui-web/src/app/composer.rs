//! Composer submission and transcript presentation over the Host Session API.

use dsh_client_ui_conversation::units::{u117c::workspace_title_of, u119c::InputBarVariant};
use dsh_client_ui_core::composer::InputPhase;
use dsh_client_ui_core::conversation::browser::{SessionFollowFrame, SessionWireEvent, TranscriptMemoryBudget, TranscriptProjection};
use dsh_ui_prelude::{ActiveTheme, Localize, metrics::composer as cm};
use gpui::{
    AnyElement, App, Context, IntoElement, ListAlignment, ListOffset, ListState, ParentElement, SharedString, Styled,
    Window, deferred, div, list, prelude::*, px,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use serde::Deserialize;
use serde_json::{Value, json};

#[cfg(test)]
mod waiting_tests;

#[cfg(test)]
mod derive_tests;

use super::activity::Activity;
use super::attachments::{self, Attachment, Upload};
use super::composer_files;
use super::image_limits::prompt_error_text;
use super::flight;
use super::places;
use super::stream::Change;
use super::switching::Shown;
use super::chat::{self, ChatLine, ComposerStat, ProjectionValues};
use super::{Hero, column_width};
use crate::transport::{self, Mux, UnaryFailure};

const FOLLOW: &str = "session/follow";
/// Oracle initial history: at least 50 append-origin user/assistant messages
/// across two Turn starts, hard-capped at 500 messages by the Host pager.
const HISTORY_MIN_MESSAGES: usize = 50;
const HISTORY_MIN_TURNS: usize = 2;
const HISTORY_MAX_MESSAGES: usize = 500;
/// How much of the last replies is read for the languages of its code blocks:
/// more than a tall window shows.
const WARMED_BYTES: usize = 16 * 1024;
/// Largest accepted `session/events` page: one long page of up to
/// `HISTORY_MAX_MESSAGES` messages with full tool output.
pub(super) const HISTORY_PAGE_LIMIT: u32 = 64 * 1024 * 1024;
/// Wait before an event stream that ended is opened again.
const FOLLOW_AGAIN: std::time::Duration = std::time::Duration::from_millis(500);
/// From here on, deriving the rows of a chat takes longer than a frame has.
const SLOW_DERIVE: std::time::Duration = std::time::Duration::from_millis(8);
/// Pixels laid out above and below the transcript viewport.
const TRANSCRIPT_OVERDRAW: f32 = 512.0;
/// Keep an open card a few rows beyond the measured viewport during wheel scrolling.
const CARD_OVERSCAN_ROWS: usize = 8;

/// Stored value of one conversation's composer state, as the original client
/// names it: `dsh.conversation.<sessionId>`.
/// Move a selection with its text from the rows `old` to `new`, and drop it once
/// the text it starts or ends in is gone.
fn keep_selection(selection: &gpui::TextSelection, old: &[ChatLine], new: &[ChatLine], start: usize) {
    let Some((first, last)) = selection.held_rows() else {
        return;
    };
    if last < start { return; }
    let rows: HashMap<&str, usize> =
        new.iter().enumerate().filter_map(|(ix, line)| Some((line.key()?, ix))).collect();
    let to = |ix: usize| {
        if ix < start { return Some(ix); }
        let ix = ix - start;
        let line = old.get(ix)?;
        let next = match line.key() {
            Some(key) => rows.get(key).copied().or_else(|| {
                new.get(ix).filter(|new| super::stream::replaces(line, new)).map(|_| ix)
            }),
            None => new.get(ix).filter(|new| *new == line).map(|_| ix),
        };
        next.map(|ix| start + ix)
    };
    let moved = (first.max(start)..=last).any(|ix| to(ix) != Some(ix));
    for ix in first.max(start)..=last.min((start + old.len()).saturating_sub(1)) {
        if let Some(ChatLine::Summary { members: before, .. }) = old.get(ix - start)
            && let Some(ChatLine::Summary { members: after, .. }) = to(ix).and_then(|ix| new.get(ix - start))
        {
            let same = before.iter().zip(after).take_while(|(a, b)| a.key == b.key).count();
            if same < before.len() {
                selection.invalidate_members(ix, same);
            }
        }
    }
    if moved {
        selection.move_rows(to);
    }
}

/// Consecutive changes share a list-tree edit; unchanged rows between runs keep
/// their cached layout and drawing.
fn changed_runs(indices: impl Iterator<Item = usize>) -> impl Iterator<Item = std::ops::Range<usize>> {
    let mut indices = indices.peekable();
    std::iter::from_fn(move || {
        let start = indices.next()?;
        let mut end = start + 1;
        while indices.next_if_eq(&end).is_some() {
            end += 1;
        }
        Some(start..end)
    })
}

/// If the reader is already below the header, put that header at the top
/// rather than keeping an offset into the content that is about to go away.
fn collapsed_header(top: ListOffset, ix: usize, inset: f32, height: f32) -> Option<ListOffset> {
    (ix < top.item_ix || ix == top.item_ix && top.offset_in_item >= px(inset + height))
        .then(|| ListOffset { item_ix: ix, offset_in_item: px(inset) })
}

#[test]
fn a_gutter_collapse_keeps_the_header_at_the_reader_top_only_if_it_was_out_of_view() {
    let top = |offset| ListOffset { item_ix: 3, offset_in_item: px(offset) };
    let anchored = collapsed_header(top(5_000.0), 3, 4.0, 24.0).unwrap();
    assert_eq!((anchored.item_ix, anchored.offset_in_item), (3, px(4.0)));
    assert!(collapsed_header(top(5.0), 3, 4.0, 24.0).is_none());
    assert!(collapsed_header(top(5_000.0), 4, 4.0, 24.0).is_none());
    assert_eq!(collapsed_header(top(20.0), 1, 0.0, 24.0).unwrap().item_ix, 1);
}

fn draft_storage_key(session: Option<&str>) -> String {
    match session.filter(|id| !id.is_empty()) {
        Some(id) => format!("dsh.conversation.{id}"),
        None => "dsh.conversation.new".to_owned(),
    }
}

/// The draft text one conversation saved, if any is usable.
fn stored_draft(session: Option<&str>) -> Option<String> {
    let storage = crate::platform::local_storage()?;
    let raw = storage.get_item(&draft_storage_key(session)).ok()??;
    let value: Value = serde_json::from_str(&raw).ok()?;
    let draft = value.get("draft")?;
    let text = draft.as_str().map(str::to_owned).or_else(|| {
        draft
            .get("text")
            .and_then(Value::as_str)
            .map(str::to_owned)
    })?;
    (!text.trim().is_empty()).then_some(text)
}

fn initial_history_request(address: Value) -> Value {
    json!({
        "address": address,
        "maxMessages": HISTORY_MAX_MESSAGES,
        "maxBytes": HISTORY_OPENING_BYTES,
        "compactDurableStreams": true,
        "turnWindow": {
            "minMessages": HISTORY_MIN_MESSAGES,
            "minTurns": HISTORY_MIN_TURNS,
        },
    })
}

/// Target for the serialized opening page, alongside its message floor.
const HISTORY_OPENING_BYTES: usize = 4 << 20;

fn inner_record(record: &Value) -> &Value {
    record.get("event").unwrap_or(record)
}

fn into_record(mut record: Value) -> Value {
    record.get_mut("event").map(Value::take).unwrap_or(record)
}

/// Read the newest page of the Session at `address`, and compile what the code
/// blocks of its last replies need to be coloured.
async fn read_history_preview(address: Value) -> Result<Value, String> {
    // A long Session's newest page can exceed the default 1 MiB RPC cap; the
    // oracle reads it without a response limit.
    let page = transport::unary_result_within::<Value>(
        "session/events",
        json!({ "request": initial_history_request(address) }),
        HISTORY_PAGE_LIMIT,
    )
    .await
    .map_err(|error| match error {
        UnaryFailure::Transport(message) => message,
        UnaryFailure::Remote(error) => error.to_string(),
    })?
    .ok_or("session/events returned no value")?;
    // The one thread of a browser's page would only do this work earlier.
    if cfg!(not(target_arch = "wasm32")) && let Some(records) = page["records"].as_array() {
        last_replies(records, WARMED_BYTES).for_each(super::highlight::warm);
    }
    Ok(page)
}

/// The texts of the replies in `events` from the last one back, until they
/// have `bytes`.
fn last_replies(events: &[Value], bytes: usize) -> impl Iterator<Item = &str> {
    events
        .iter()
        .rev()
        .map(inner_record)
        .filter(|event| event["type"] == "assistant/message")
        .filter_map(|event| event.pointer("/data/message/content")?.as_array())
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text")?.as_str())
        .scan(0, move |read, text| {
            let before = *read;
            *read += text.len();
            (before < bytes).then_some(text)
        })
}

fn initial_follow_request(address: Value, after: Option<i64>) -> Value {
    let mut request = initial_history_request(address);
    if let Some(object) = request.as_object_mut() {
        object.insert("activate".into(), json!(true));
        object.insert("assistantStream".into(), json!(true));
        if let Some(after) = after {
            object.insert("afterSeq".into(), after.into());
        }
    }
    request
}

/// The loaded prefix may join a fresh suffix only at a contiguous sequence cut.
fn history_prefix(loaded: &[super::history::Entry], first: i64, cursor: i64) -> Option<usize> {
    let last = loaded.last()?.seq?;
    if last.saturating_add(1) < first || last > cursor {
        return None;
    }
    let mut count = 0;
    let mut previous: Option<i64> = None;
    for saved in loaded {
        let seq = saved.seq?;
        if seq >= first {
            break;
        }
        if previous.is_some_and(|seq_before| seq_before.checked_add(1) != Some(seq)) {
            return None;
        }
        previous = Some(seq);
        count += 1;
    }
    (previous.is_some_and(|seq| seq.checked_add(1) == Some(first))).then_some(count)
}

fn continues_after(records: &[Value], after: i64, cursor: i64) -> bool {
    if after < -1 || cursor < after || cursor.checked_sub(after).and_then(|count| usize::try_from(count).ok()) != Some(records.len()) {
        return false;
    }
    records.iter().enumerate().all(|(offset, record)| inner_record(record)["seq"].as_i64() == Some(after + 1 + offset as i64))
}

#[cfg(test)]
mod history_window_tests {
    use super::{initial_follow_request, initial_history_request, last_replies};
    use serde_json::json;

    #[test]
    fn the_last_replies_are_read_past_steps_without_text() {
        let event = |kind: &str, content: serde_json::Value| json!({"type":kind,"data":{"message":{"content":content}}});
        let events = [
            event("assistant/message", json!([{"type": "text", "text": "too far back"}])),
            event("assistant/message", json!([{"type": "reasoning", "text": "no"}, {"type": "text", "text": "with code"}])),
            event("assistant/message", json!([{"type": "tool-call"}])),
            event("user/message", json!([{"type": "text", "text": "no"}])),
            event("assistant/message", json!([{"type": "text", "text": "Done."}])),
        ];
        assert_eq!(last_replies(&events, 6).collect::<Vec<_>>(), ["Done.", "with code"]);
    }

    #[test]
    fn initial_history_uses_the_oracle_turn_window_and_hard_cap() {
        let address = json!({"kind": "session", "sessionId": "session-1"});
        assert_eq!(
            initial_history_request(address.clone()),
            json!({
                "address": address,
                "maxMessages": 500,
                "maxBytes": 4194304,
                "compactDurableStreams": true,
                "turnWindow": {"minMessages": 50, "minTurns": 2},
            })
        );
    }

    #[test]
    fn initial_follow_pairs_the_oracle_window_with_live_stream_options() {
        let address = json!({"kind": "session", "sessionId": "session-1"});
        assert_eq!(
            initial_follow_request(address.clone(), Some(193)),
            json!({
                "address": address,
                "activate": true,
                "assistantStream": true,
                "compactDurableStreams": true,
                "afterSeq": 193,
                "maxMessages": 500,
                "maxBytes": 4194304,
                "turnWindow": {"minMessages": 50, "minTurns": 2},
            })
        );
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreatedSession {
    session_id: String,
}

#[derive(Deserialize)]
struct AcceptedPrompt {
    accepted: bool,
}

fn take_startup_submit(
    pending: &mut Option<(String, bool)>,
    destination_ready: bool,
) -> Option<(String, bool)> {
    if destination_ready { pending.take() } else { None }
}

fn session_create_destination<'a>(
    workspace: Option<&'a str>,
    preset: &'a str,
    no_presets: bool,
) -> Option<(&'a str, &'a str)> {
    workspace
        .filter(|id| !id.is_empty())
        .zip((no_presets || !preset.is_empty()).then_some(preset))
}

#[cfg(test)]
mod startup_tests {
    use super::{Turn, session_create_destination, take_startup_submit};

    /// A plugin can switch the preset registry off; the Host then makes
    /// Sessions without a preset.
    #[test]
    fn a_host_without_presets_needs_none() {
        assert_eq!(session_create_destination(Some("workspace"), "", true), Some(("workspace", "")));
        assert_eq!(session_create_destination(None, "", true), None);
    }

    #[test]
    fn submit_waits_for_the_live_destination_and_keeps_the_later_draft() {
        let mut turn = Turn::new();
        turn.draft = "first prompt".to_owned();
        let mut pending = Some((turn.draft.clone(), false));
        for (workspace, preset) in [(None, "standard"), (Some("workspace"), "")] {
            let destination = session_create_destination(workspace, preset, false);
            assert_eq!(destination, None);
            assert_eq!(take_startup_submit(&mut pending, destination.is_some()), None);
        }

        turn.draft.push_str(" with a later edit");
        let destination = session_create_destination(Some("workspace"), "standard", false);
        let (submitted, steer) =
            take_startup_submit(&mut pending, destination.is_some()).unwrap();
        assert_eq!(submitted, "first prompt");
        assert!(!steer);
        turn.submitted = Some((submitted, Vec::new()));
        turn.clear_submitted_draft();
        assert_eq!(turn.draft, "with a later edit");
        assert_eq!(take_startup_submit(&mut pending, true), None);
    }

    #[test]
    fn only_what_was_sent_leaves_the_composer() {
        use super::super::quotes::QuoteAnchor;
        let quote = |text: &str, offset| {
            let mut quotes: Vec<QuoteAnchor> = Vec::new();
            super::super::quotes::insert(&mut quotes, offset, text.to_owned());
            quotes.remove(0)
        };
        let after = |sent: &str, draft: &str| {
            let mut turn = Turn::new();
            turn.submitted = Some((sent.to_owned(), vec![quote("old", 0)]));
            turn.draft = draft.to_owned();
            turn.quotes = vec![quote("old", 0), quote("new", draft.len())];
            turn.clear_submitted_draft();
            assert_eq!(turn.quotes, vec![quote("new", turn.draft.len())]);
            turn.draft
        };
        assert_eq!(after("hello", "hello"), "");
        assert_eq!(after("hello", "hello\nnext é"), "next é");
        assert_eq!(after("hello", "help"), "help", "an edited message is kept");
        assert_eq!(after("", "typed during a retry"), "typed during a retry");
    }
}

#[derive(Default)]
pub(super) struct StoredDraft {
    pub(super) text: String,
    pub(super) quotes: Vec<super::quotes::QuoteAnchor>,
    attachments: Vec<Attachment>,
    pub(super) unchecked_files: Vec<Vec<crate::platform::File>>,
    reading: Rc<std::cell::Cell<usize>>,
}

impl StoredDraft {
    pub(super) fn has_parts(&self) -> bool {
        !self.quotes.is_empty() || !self.attachments.is_empty()
            || !self.unchecked_files.is_empty() || self.reading.get() > 0
    }
}

pub(super) struct Turn {
    pub(super) draft: String,
    /// Quotes of the current draft, in draft order.
    pub(super) quotes: Vec<super::quotes::QuoteAnchor>,
    pub(super) attachments: Vec<Attachment>,
    pub(super) submitting_files: bool,
    pub(super) draft_revision: u64,
    submission_generation: u64,
    /// The draft on its way to the Host, as it was when it was submitted.
    submitted: Option<(String, Vec<super::quotes::QuoteAnchor>)>,
    /// Attachments of the message on its way to the Host.
    sent_files: Vec<uuid::Uuid>,
    create_when_ready: bool,
    /// This new chat was already asked for because a plugin needs one.
    asked_for_plugins: bool,
    pub(super) session: Option<String>,
    pub(super) follow_generation: u64,
    carrier: Option<Mux>,
    pub(super) snapshot_ready: bool,
    /// Whether a `session/events` page was shown before the follow snapshot.
    history_preview: bool,
    preview_cursor: Option<i64>,
    requested_resume: Option<i64>,
    /// A conversation with messages was opened and its log is on the way.
    pub(super) opening: bool,
    /// Figures of the conversation before, shown until this one's are read.
    pub(super) stand_in: Option<Rc<RefCell<ProjectionValues>>>,
    pub(super) creating: bool,
    pub(super) pending_plus_menu: bool,
    /// Provider, model and effort picked before the session exists.
    pending_model: Option<(String, String, Option<String>)>,
    pub(super) codex_picker: super::codex::picker::Picker,
    /// Agent teamwork chosen before the Session exists.
    pub(super) pending_team: Option<bool>,
    /// Ultracode chosen before the Session exists.
    pub(super) pending_ultracode: Option<bool>,
    /// `session/selectModel` calls in flight; a queued prompt waits for them.
    pub(super) selecting_model: usize,
    queued: Option<String>,
    /// Request that opens the turn being started; it is never a queue row.
    pub(super) opening_request: Option<String>,
    /// Sent messages the Session log does not show yet.
    pub(super) echoes: Vec<chat::Echo>,
    /// Echo whose request the Host has not accepted.
    unaccepted: Option<String>,
    submission_phase: InputPhase,
    wait_for_end: bool,
    pub(super) transcript: TranscriptProjection,
    /// The display can stay on an older bounded drawing while the source window advances.
    parked_reader: bool,
    drawn_after_drop: usize,
    /// Budget to restore after an explicit request for dropped local rows.
    local_read_budget: Option<TranscriptMemoryBudget>,
    pub(super) lines: Rc<RefCell<Vec<ChatLine>>>,
    pub(super) list: ListState,
    pub(super) moving_rows: super::stream::Rows,
    /// Parts of a message arrived that the rows do not show yet.
    streamed: bool,
    /// Full derivation's last established turn, invalidated by wider changes.
    derive_tail: Option<chat::DeriveTail>,
    /// When the rows were last derived, and how long that took.
    derived: Option<(gpui::Instant, std::time::Duration)>,
    /// Whether a timer runs for the rows that [`Self::derive_pause`] holds back.
    derive_waits: bool,
    pub(super) selection: gpui::TextSelection,
    pub(super) follow: super::follow::Follow,
    /// Turn keys whose "Completed in" disclosure is open.
    pub(super) expanded: HashSet<String>,
    pub(super) composer_stat: Option<ComposerStat>,
    /// Local thumbs state keyed by the reply row that ended the turn.
    feedback: HashMap<String, bool>,
    pub(super) projections: Rc<RefCell<ProjectionValues>>,
    projections_pending: bool,
    /// Whether the session's projections were read, with or without success.
    projections_read: bool,
    /// File batches waiting for the Host's image limits, in admission order.
    pub(super) unchecked_files: Vec<Vec<crate::platform::File>>,
    /// How many groups of files are being read before they join the draft.
    pub(super) reading: Rc<std::cell::Cell<usize>>,
    /// Pending repeat read; true only if every queued request is from a step.
    projections_dirty: Option<bool>,
    pub(super) activity: Activity,
    ticking: Option<u64>,
    pub(super) prefs: chat::ChatPrefs,
    /// The queued submission steers the running turn instead of queueing.
    steer: bool,
    /// Native-action state of presented-file cards.
    pub(super) presented: super::presented::PresentedUi,
    /// Compact serialized raw events of the loaded window, oldest first; an
    /// older history page deserializes them to refold the activity.
    pub(super) events: Vec<super::history::Entry>,
    pub(super) history_bytes: usize,
    pub(super) opening_turn: Option<super::activity::OpeningTurn>,
    /// The Host holds history before the loaded window.
    pub(super) has_more: bool,
    /// Loaded Turns and the line each one starts at.
    loaded_turns: Vec<super::turn_rail::LoadedTurn>,
    loaded_messages: Vec<super::turn_rail::LoadedMessage>,
    pub(super) rail: super::turn_rail::TurnRail,
    /// Generation of the running turn jump; a newer jump or session drops it.
    pub(super) jump_generation: u64,
}

impl Turn {
    pub(super) fn clear_submitted_draft(&mut self) {
        (self.draft, self.quotes) = match self.submitted.take() {
            Some((sent, quotes)) => super::quotes::unsent((&sent, &quotes), &self.draft, &self.quotes),
            None => Default::default(),
        };
        self.draft_revision += 1;
    }

    pub(super) fn command_of(&self, call_id: &str) -> Option<SharedString> {
        self.activity.command_of(call_id)
    }

    pub(super) fn new() -> Self {
        let list = ListState::new(0, ListAlignment::Top, px(TRANSCRIPT_OVERDRAW));
        crate::diagnostics::set_transcript_scroll(list.clone());
        let moving_rows = super::stream::Rows::default();
        let lines: Rc<RefCell<Vec<ChatLine>>> = Rc::default();
        list.set_scroll_handler({
            let (lines, moving_rows) = (lines.clone(), moving_rows.clone());
            move |event, _, _| {
                let lines = lines.borrow();
                let start = event.visible_range.start.saturating_sub(CARD_OVERSCAN_ROWS).min(lines.len());
                let end = event.visible_range.end.saturating_add(CARD_OVERSCAN_ROWS).min(lines.len());
                moving_rows.retain_tool_bodies_near(&lines[start..end]);
            }
        });
        Self {
            follow: super::follow::Follow::default(),
            moving_rows,
            streamed: false,
            derive_tail: None,
            derived: None,
            derive_waits: false,
            selection: gpui::TextSelection::default(),
            draft: String::new(),
            quotes: Vec::new(),
            attachments: Vec::new(),
            submitting_files: false,
            draft_revision: 0,
            submission_generation: 0,
            submitted: None,
            sent_files: Vec::new(),
            create_when_ready: false,
            asked_for_plugins: false,
            session: None,
            follow_generation: 0,
            carrier: None,
            snapshot_ready: false,
            history_preview: false,
            preview_cursor: None,
            requested_resume: None,
            opening: false,
            stand_in: None,
            creating: false,
            pending_plus_menu: false,
            pending_model: None,
            codex_picker: Default::default(),
            pending_team: None,
            pending_ultracode: None,
            selecting_model: 0,
            queued: None,
            opening_request: None,
            echoes: Vec::new(),
            unaccepted: None,
            submission_phase: InputPhase::Plain,
            wait_for_end: false,
            transcript: TranscriptProjection::default(),
            parked_reader: false,
            drawn_after_drop: 0,
            local_read_budget: None,
            lines,
            list,
            expanded: HashSet::new(),
            composer_stat: None,
            feedback: HashMap::new(),
            projections: Rc::default(),
            projections_pending: false,
            projections_read: false,
            unchecked_files: Vec::new(),
            reading: Rc::default(),
            projections_dirty: None,
            activity: Activity::default(),
            ticking: None,
            prefs: chat::ChatPrefs::default(),
            steer: false,
            presented: super::presented::PresentedUi::default(),
            events: Vec::new(),
            history_bytes: 0,
            opening_turn: None,
            has_more: false,
            loaded_turns: Vec::new(),
            loaded_messages: Vec::new(),
            rail: super::turn_rail::TurnRail::default(),
            jump_generation: 0,
        }
    }

    fn locked(&self) -> bool {
        self.queued.is_some() || self.submission_phase != InputPhase::Plain || self.wait_for_end
    }

    /// Whether the conversation exists, or is on its way.
    pub(super) fn has_or_awaits_session(&self) -> bool {
        self.session.is_some() || self.creating || self.create_when_ready
    }

    /// The conversation is on its way for something the person did, not for a
    /// plugin that only needs one.
    pub(super) fn creating_for_person(&self) -> bool {
        self.creating && !self.asked_for_plugins
    }

    /// A prompt request is in flight; a running turn alone still accepts
    /// queued or steered input.
    /// A Turn is running, so user requests steer it.
    pub(super) fn running(&self) -> bool {
        self.wait_for_end
    }

    /// The Session has no Turn yet, as the original's `blank`.
    pub(super) fn has_no_turns(&self) -> bool {
        self.loaded_turns.is_empty() && !self.has_more
    }

    pub(super) fn busy(&self) -> bool {
        self.queued.is_some() || self.submission_phase != InputPhase::Plain || self.submitting_files
    }

    /// Whether the Host's image limits are known to be there or missing.
    pub(super) fn limits_settled(&self) -> bool {
        self.projections_read
    }

    pub(super) fn uploads_pending(&self) -> bool {
        self.reading.get() > 0
            || !self.unchecked_files.is_empty()
            || self
                .attachments
                .iter()
                .any(|row| !matches!(row.state, Upload::Ready(_) | Upload::Inline(_)))
    }

    pub(super) fn submitted_attachments(&self) -> Vec<Value> {
        self.attachments
            .iter()
            .filter_map(|row| match &row.state {
                Upload::Ready(receipt) => Some(json!({"type": "file", "receiptId": receipt})),
                Upload::Inline(data) => Some(json!({
                    "type": "image",
                    "mediaType": row.file.type_(),
                    "data": &**data,
                    "name": row.file.name(),
                })),
                _ => None,
            })
            .collect()
    }

    /// Stop following the session; what was read of it stays.
    pub(super) fn close(&mut self) {
        self.carrier = None;
    }

    /// Match whole-log navigation previews with rows from this window.
    pub(super) fn sync_rail(&mut self) {
        self.rail.sync_loaded(&self.loaded_turns, &self.loaded_messages);
    }

    pub(super) fn has_rows(&self) -> bool {
        !self.lines.borrow().is_empty()
    }

    pub(super) fn fold_record(&mut self, event: &Value) {
        if self.derive_tail.is_some_and(|cut| !self.activity.changes_only_turn(event, cut.turn)) {
            self.derive_tail = None;
        }
        let saved = super::history::Entry::new(event);
        saved.fold(event, &mut self.activity);
        self.history_bytes += saved.raw.len();
        self.events.push(saved);
    }

    fn fold_open_record(&mut self, event: Value) {
        self.fold_record(&event);
        if let Ok(event) = serde_json::from_value::<SessionWireEvent>(event) {
            self.transcript.append_event(&event);
        }
    }

    pub(super) fn can_page_history(&self) -> bool {
        self.snapshot_ready || self.history_preview && self.rail.reader_scrolled
    }

    /// [`Self::derive_rows`], with what streamed in meanwhile moving in.
    pub(super) fn sync_lines(&mut self) {
        let change = if self.streamed { Change::Arrived } else { Change::Placed };
        self.derive_rows(change);
    }

    pub(super) fn parked_reader(&self) -> bool {
        self.parked_reader
    }

    pub(super) fn remember_local_budget(&mut self) {
        self.local_read_budget.get_or_insert(self.transcript.budget);
    }

    pub(super) fn has_local_read_page(&self) -> bool {
        self.local_read_budget.is_some()
    }

    pub(super) fn resume_bounded_follow(&mut self) {
        let budget = self.local_read_budget.take();
        if let Some(budget) = budget {
            self.transcript.budget = budget;
            self.transcript.enforce_memory_budget();
            self.transcript.rows.shrink_to_fit();
        }
        if self.parked_reader || budget.is_some() {
            self.parked_reader = false;
            self.derive_rows(Change::Placed);
        }
    }

    /// The recommendation card `card` changed its height by itself.
    pub(super) fn remeasure_card(&self, card: &str) {
        let shows = |line: &ChatLine| matches!(line, ChatLine::ActionCard { card: shown, .. } if shown == card);
        if let Some(ix) = self.lines.borrow().iter().position(shows) {
            self.list.remeasure(ix..ix + 1);
        }
    }

    /// How long the rows wait before they are derived again. Those of a very
    /// long chat take many frames, and other work needs its share meanwhile.
    fn derive_pause(&self) -> Option<std::time::Duration> {
        let (at, took) = self.derived?;
        if took < SLOW_DERIVE {
            return None;
        }
        (took * 4).checked_sub(at.elapsed()).filter(|wait| !wait.is_zero())
    }

    /// Re-derives the oracle turn layout and invalidates only the list rows
    /// whose content changed, so the list re-measures those rows.
    fn derive_rows(&mut self, change: Change) {
        if self.parked_reader && self.transcript.dropped() && !self.follow.is_following()
            && change == Change::Arrived
            && matches!(self.lines.borrow().last(), Some(ChatLine::Live { .. })) == self.wait_for_end
        {
            self.streamed = false;
            return;
        }
        let started = gpui::Instant::now();
        self.derive_all_rows(change);
        self.derived = Some((gpui::Instant::now(), started.elapsed()));
    }

    fn derive_all_rows(&mut self, change: Change) {
        self.streamed = false;
        self.derive_tail = None;
        self.echoes
            .retain(|echo| !self.activity.observed(&echo.request));
        let dropped = self.transcript.dropped_rows();
        let reading = if self.parked_reader || dropped != self.drawn_after_drop {
            self.follow.position(&self.list, &self.lines.borrow())
        } else {
            None
        };
        let transcript: Vec<_> = self.echoes.iter().filter(|echo| !echo.queued).collect();
        let head = chat::ProjectionHead::read(&self.transcript, &self.activity);
        let (mut next, loaded_turns, tail) = chat::derive_lines(
            &self.transcript.rows,
            &self.expanded,
            &self.feedback,
            &self.activity,
            self.wait_for_end,
            &self.lines.borrow(),
            self.prefs,
            self.session.as_deref(),
            &self.presented,
            self.projections.borrow().action_cards.as_deref(),
            &transcript,
            head,
            None,
        );
        if let Some(reading) = &reading
            && dropped != 0 && reading.exact(&next).is_none()
        {
            // Keep the existing drawing, not another source projection. The
            // live cache continues to advance, and local records can bridge it.
            self.parked_reader = true;
            self.install_parked_clock(next.last());
            return;
        }
        let landed = reading.or_else(|| {
            // A completion inserts the duration row and can regroup work
            // above the reader without changing the reply they are reading.
            if self.follow.is_following() || matches!(next.last(), Some(ChatLine::Live { .. })) {
                return None;
            }
            let previous = self.lines.borrow();
            if !matches!(previous.last(), Some(ChatLine::Live { .. }))
                || !next.iter().rev().find_map(|line| match line {
                    ChatLine::Disclosure { expanded, .. } => Some(*expanded),
                    _ => None,
                }).unwrap_or(false)
            {
                return None;
            }
            self.follow.position(&self.list, &previous)
        }).and_then(|reading| reading.find(&next));
        self.parked_reader = false;
        self.drawn_after_drop = dropped;
        #[cfg(test)]
        derive_tests::note_phase(0);
        self.update_row_counts(&next);
        self.loaded_turns = loaded_turns;
        // Inserting retiring rows would shift the cut's displayed coordinate.
        if !self.moving_rows.has_retiring_programs() {
            self.derive_tail = tail;
        }
        self.moving_rows.seat_retiring_programs(&mut next);
        self.loaded_messages = super::turn_rail::loaded_messages(&self.transcript, &next, &self.activity);
        self.rail.set_clipped_head(head.turn, &self.transcript, &self.activity);
        self.sync_rail();
        self.install_rows(0, next, change);
        if let Some(landed) = landed {
            self.list.scroll_to(landed);
        }
    }

    fn install_parked_clock(&self, live: Option<&ChatLine>) {
        let live = live.filter(|line| matches!(line, ChatLine::Live { .. }));
        let mut lines = self.lines.borrow_mut();
        let before = lines.len();
        match (matches!(lines.last(), Some(ChatLine::Live { .. })), live) {
            (true, Some(line)) if lines.last() != Some(line) => {
                lines[before - 1] = line.clone();
                self.list.remeasure(before - 1..before);
            }
            (true, None) => {
                lines.pop();
                self.list.splice(before - 1..before, 0);
            }
            (false, Some(line)) => {
                lines.push(line.clone());
                self.list.splice(before..before, 1);
            }
            _ => {}
        }
    }

    fn update_row_counts(&self, rows: &[ChatLine]) {
        use super::activity::StepKind::Context;
        let (mut steering, mut compactions, mut goals, mut commands, mut open_commands) = (0, 0, 0, 0, 0);
        let (mut context, mut context_groups, mut open_context, mut retries, mut errors) = (0, 0, 0, 0, 0);
        let (mut stopped, mut stopped_replies, mut max_tokens, mut footers, mut plans) = (0, 0, 0, 0, 0);
        let mut live = false;
        for line in rows {
            match line {
                ChatLine::User { steering: Some(_), .. } => steering += 1,
                ChatLine::Compact { .. } => compactions += 1,
                ChatLine::GoalCommandInput(_) => goals += 1,
                ChatLine::Command { expanded, .. } => {
                    commands += 1;
                    open_commands += usize::from(*expanded);
                }
                ChatLine::Step { member, .. } => context += usize::from(member.step.kind == Context),
                ChatLine::Summary { kinds, expanded, members, .. } => {
                    if kinds == &[Context] {
                        context_groups += 1;
                        open_context += usize::from(*expanded);
                    }
                    context += members.iter().filter(|member| member.step.kind == Context).count();
                }
                ChatLine::Retry { .. } => retries += 1,
                ChatLine::TurnError { .. } => errors += 1,
                ChatLine::Disclosure { stopped: true, .. } => stopped += 1,
                ChatLine::Assistant { stopped: true, .. } => stopped_replies += 1,
                ChatLine::MaxTokens { .. } => max_tokens += 1,
                ChatLine::Actions { hover_only: true, .. } => footers += 1,
                ChatLine::Plans { plans: shown, .. } => plans += shown.len(),
                ChatLine::Live { .. } => live = true,
                _ => {}
            }
        }
        for (name, count) in [
            ("admittedSteeringRows", steering), ("compactionMarkers", compactions), ("goalCommandInputs", goals),
            ("commandRows", commands), ("expandedCommands", open_commands), ("contextInjectionRows", context),
            ("injectedContextGroups", context_groups), ("expandedInjectedContextGroups", open_context),
            ("retryRows", retries), ("turnErrorRows", errors), ("stoppedTurnRows", stopped),
            ("stoppedReplyBadges", stopped_replies), ("maxTokensRows", max_tokens), ("hoverFooters", footers),
            ("submittedPlans", plans),
        ] {
            crate::diagnostics::set_card_count(name, count);
        }
        if !live {
            crate::diagnostics::set_running_status_label("");
        }
    }

    fn install_rows(&mut self, start: usize, next: Vec<ChatLine>, change: Change) {
        let mut lines = self.lines.borrow_mut();
        let (_, before) = lines.split_at(start);
        let shared = before.iter().zip(&next).take_while(|(old, new)| old == new).count();
        let (stable, suffix) = lines.split_at(start + shared);
        self.moving_rows.update_tail(stable, suffix, &next[shared..], change);
        let previous_len = lines.len();
        let kept = before.len().min(next.len());
        let changed: Vec<usize> = (shared..kept).filter(|&ix| before[ix] != next[ix]).map(|ix| start + ix).collect();
        if !changed.is_empty() || before.len() != next.len() {
            keep_selection(&self.selection, before, &next, start);
        }
        if start == 0 {
            *lines = next;
        } else if !changed.is_empty() || before.len() != next.len() {
            lines.truncate(start);
            lines.extend(next);
        }
        let count = lines.len();
        drop(lines);
        #[cfg(test)]
        derive_tests::note_phase(1);
        for range in changed_runs(changed.into_iter()) {
            #[cfg(test)]
            derive_tests::note_remeasure(range.len());
            self.list.remeasure(range);
        }
        if count != previous_len {
            let kept = start + kept;
            self.list.splice(kept..previous_len, count - kept);
        }
        #[cfg(test)]
        derive_tests::note_phase(2);
    }

    /// Compatible arrivals share the last turn's original projected cut. If an
    /// event replaced or clipped it, no previously displayed row is reused.
    fn derive_streamed_rows(&mut self) -> bool {
        let Some(cut) = self.derive_tail else { return false };
        let rows = &self.transcript.rows;
        if !self.wait_for_end || !self.echoes.is_empty() || !self.activity.is_current(cut.turn)
            || !self.follow.is_following() && self.drawn_after_drop != self.transcript.dropped_rows()
            || self.moving_rows.has_retiring_programs()
            || super::plugin_bridge::may_draw_tool_calls()
            || !rows.get(cut.source).is_some_and(|row| row.seq == Some(cut.start_seq))
        {
            return false;
        }
        let started = gpui::Instant::now();
        let (next, mut turns, _) = chat::derive_lines(
            &rows[cut.source + 1..], &self.expanded, &self.feedback, &self.activity, true,
            &self.lines.borrow()[cut.line..], self.prefs, self.session.as_deref(), &self.presented,
            self.projections.borrow().action_cards.as_deref(), &[], chat::ProjectionHead::default(), Some(cut),
        );
        #[cfg(test)]
        derive_tests::note_phase(0);
        let Ok(number) = u32::try_from(cut.turn) else { return false; };
        if turns.len() != 1 || turns[0].turn != number || self.loaded_turns.last().is_none_or(|old| old.turn != number) {
            return false;
        }
        let mut turn = turns.pop().unwrap();
        turn.line += cut.line;
        let turns_changed = self.loaded_turns.last() != Some(&turn);
        if turns_changed { *self.loaded_turns.last_mut().unwrap() = turn; }
        let messages = super::turn_rail::loaded_messages_at(&rows[cut.source..], &next, &self.activity, None, cut.line);
        let first = self.loaded_messages.partition_point(|message| message.line() < cut.line);
        let messages_changed = self.loaded_messages[first..] != messages;
        if messages_changed {
            self.loaded_messages.truncate(first);
            self.loaded_messages.extend(messages);
        }
        if turns_changed || messages_changed { self.sync_rail(); }
        self.install_rows(cut.line, next, Change::Arrived);
        self.update_row_counts(&self.lines.borrow());
        self.streamed = false;
        self.derived = Some((gpui::Instant::now(), started.elapsed()));
        true
    }
}

impl Hero {
    pub(super) fn open_session(
        &mut self,
        id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.startup_submit.is_some()
            || self.turn.busy()
            || self.leaves_side_chat(id, window, cx)
        {
            return;
        }
        self.close_panel(window, cx);
        self.close_drawer(window, cx);
        if self.turn.session.as_deref() != id || id.is_none() {
            let previous_follow = self.turn.follow_generation;
            let previous_submission = self.turn.submission_generation;
            let next_draft = self.turn.draft_revision + 1;
            let prefs = self.turn.prefs;
            let previous_session = self.turn.session.clone();
            if let Some(previous) = previous_session.clone() {
                self.known_folds.keep(&previous, &self.turn.expanded);
                match self.turn.follow.position(&self.turn.list, &self.turn.lines.borrow()) {
                    Some(position) => self.reading_positions.insert(previous, position),
                    None => self.reading_positions.remove(&previous),
                };
            }
            self.voice_leave(window, cx);
            self.voice_hang_up(window, cx);
            if let Some(previous) = previous_session.as_deref() {
                super::read_aloud::leave(previous, cx);
            }
            self.store_draft();
            self.leave_team_confirmation();
            self.subagents.enter(id);
            if let Some(previous) = &previous_session
                && self.turn.limits_settled()
            {
                self.known_projections.keep(previous, &self.turn.projections.borrow());
            }
            let left = std::mem::replace(&mut self.turn, Turn::new());
            self.permission.enter_chat();
            self.turn.opening = id.is_some_and(|id| !self.sessions.blank(id));
            self.turn.follow = super::follow::Follow::restoring(
                id.and_then(|id| self.reading_positions.get(id).cloned()),
            );
            self.turn.prefs = prefs;
            self.turn.follow_generation = previous_follow + 1;
            self.turn.submission_generation = previous_submission + 1;
            self.turn.draft_revision = next_draft;
            self.restore_draft(id);
            self.sync_quote_chips(cx);
            if let Some(id) = id {
                self.known_folds.restore(id, &mut self.turn.expanded);
                super::message_images::files_changed(id);
                self.turn.session = Some(id.to_owned());
                if self.turn.opening {
                    self.preview_history(id, window, cx);
                } else {
                    self.follow_session(id.to_owned(), window, cx);
                }
                if self.turn.opening {
                    // With the history rather than after the follow opens, so
                    // that the goal, the to-dos and the Timeline show with it.
                    self.refresh_projections(window, cx);
                }
                self.fetch_prompt_suggestion(id.to_owned(), window, cx);
            } else {
                self.forget_prepared_session();
                self.sync_codex_choices(window, cx);
            }
            self.switch_from(left, window, cx);
            self.mentions_reopened(cx);
            if let Some(known) = id.and_then(|id| self.known_projections.of(id)) {
                *self.turn.projections.borrow_mut() = known;
                self.sync_action_cards(cx);
                self.turn.stand_in = None;
                self.sync_timeline(window, cx);
            }
            self.acknowledge_open_session(window, cx);
            if !self.embedded() {
                self.switch_panels(previous_session, window, cx);
            }
            self.session_panel_motion = None;
            self.session_panel_overlay_motion = None;
            if self.header_menu == Some(super::header_menus::HeaderMenu::Panel) {
                self.header_menu = None;
            }
            self.reset_dock();
            self.trigger.reset();
            super::effort_slider::clear_pending();
            self.close_trajectory();
            crate::diagnostics::reset_transcript();
            crate::diagnostics::set_running_status_label("");
            self.sync_composer(window, cx);
            self.publish_sessions(window, cx);
            self.focus_composer(window, cx);
            if self
                .turn
                .attachments
                .iter()
                .any(|file| matches!(file.state, Upload::Queued))
            {
                self.start_uploads(window, cx);
            }
        }
        cx.notify();
    }

    /// The oracle editor takes the focus whenever it mounts.
    pub(super) fn focus_composer(&self, window: &mut Window, cx: &App) {
        let editor = self.composer.read(cx).editor();
        window.focus(&gpui::Focusable::focus_handle(editor.read(cx), cx));
        super::plugin_bridge::leave_keyboard();
    }

    /// Keep the unsent message of the conversation being left. A conversation
    /// that has not started shares its message with the next new one.
    fn store_draft(&mut self) {
        let key = self.draft_session().unwrap_or_default().to_owned();
        self.persist_draft(self.draft_session(), &self.turn.draft);
        let mut draft = StoredDraft {
            text: std::mem::take(&mut self.turn.draft),
            quotes: std::mem::take(&mut self.turn.quotes),
            attachments: std::mem::take(&mut self.turn.attachments),
            unchecked_files: std::mem::take(&mut self.turn.unchecked_files),
            reading: std::mem::take(&mut self.turn.reading),
        };
        for file in &mut draft.attachments {
            // Receipts belong to one session, and progress reports only reach
            // the open one.
            if key.is_empty() || matches!(file.state, Upload::Uploading(_)) {
                file.state = Upload::Queued;
            }
        }
        if draft.text.is_empty() && !draft.has_parts() {
            self.drafts.remove(&key);
        } else {
            self.drafts.insert(key, draft);
        }
    }

    fn restore_draft(&mut self, id: Option<&str>) {
        if let Some(draft) = self.drafts.remove(id.unwrap_or_default()) {
            self.turn.draft = draft.text;
            self.turn.attachments = draft.attachments;
            self.turn.quotes = draft.quotes;
            self.turn.unchecked_files = draft.unchecked_files;
            self.turn.reading = draft.reading;
            return;
        }
        if self.turn.draft.is_empty() {
            if let Some(text) = stored_draft(id.filter(|id| !self.sessions.blank(id))) {
                self.turn.draft = text;
            }
        }
    }

    /// Save the open composer's draft for the next launch.
    ///
    /// The original client persists one stored value per Session under
    /// `dsh.conversation.<id>`, holding the draft beside the View selection this
    /// shell does not write, so the rest of that value is preserved.
    pub(super) fn persist_draft(&self, session: Option<&str>, text: &str) {
        let Some(storage) = crate::platform::local_storage() else {
            return;
        };
        let key = draft_storage_key(session);
        let mut state = storage
            .get_item(&key)
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({ "draft": "", "view": null, "viewRequest": null }));
        if state.get("draft").and_then(Value::as_str) == Some(text) {
            return;
        }
        state["draft"] = Value::String(text.to_owned());
        if let Err(error) = storage.set_item(&key, &state.to_string()) {
            log::warn!("composer draft was not saved: {error:?}");
        }
    }

    /// The Session a saved draft belongs to. A conversation that has not
    /// started shares its draft with the next new one, also once it has a
    /// Session: the first composer after a launch reads that shared draft.
    pub(super) fn draft_session(&self) -> Option<&str> {
        self.turn.session.as_deref().filter(|_| self.conversing())
    }

    /// Restore a conversation's saved draft into the composer of a conversation
    /// that has just opened with nothing to say yet.
    pub(super) fn restore_stored_draft(
        &mut self,
        id: Option<&str>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.turn.draft.is_empty() {
            return;
        }
        if let Some(text) = stored_draft(id) {
            self.turn.draft = text;
            self.turn.draft_revision += 1;
            self.sync_composer(window, cx);
        }
    }

    /// Whether the open session's turn is still running.
    pub(super) fn turn_running(&self) -> bool {
        self.turn.wait_for_end
    }

    pub(super) fn sync_composer(&self, window: &Window, cx: &mut Context<Self>) {
        let mut props = Self::composer_props(self.column_width(window), cx);
        props.facts.draft_rev = self.turn.draft_revision;
        props.facts.user_width = dsh_ui_prelude::metrics::conversation::user_content_width();
        props.facts.narrow_frame = self.narrow_frame();
        // Before the Host answers, the controls are those of the last launch;
        // one that was not known then stays away.
        let waiting = self.startup_composer_waiting();
        props.facts.session_present = self.turn.session.is_some();
        props.facts.hero_seats = self.turn.session.is_none();
        let needs_workspace =
            !waiting && self.turn.session.is_none() && self.selected_workspace.is_none();
        props.facts.inert = needs_workspace;
        props.facts.workspace_trigger_available = needs_workspace && !self.turn.busy();
        props.facts.workspace_picker_open = self.workspace_open;
        if needs_workspace {
            props.facts.owner_placeholder = Some(cx.t(
                dsh_ui_prelude::locale::ns::CONVERSATION,
                "placeholder.workspace",
            ));
        }
        let prediction = self.shown_prediction().cloned();
        props.facts.suggestion_hint = super::codex::t(cx, "composerPredictionAccept").into();
        props.facts.suggestion = prediction
            .or_else(|| self.shown_prompt_suggestion().map(|text| text.to_owned().into()));
        self.suggestion_facts(&mut props.facts);
        props.facts.submission_pending = self.turn.busy();
        props.facts.reduced_motion = super::motion::reduced();
        props.facts.attachment_count = self.beside_text();
        props.facts.uploads_pending = self.turn.uploads_pending();
        props.facts.uploads_held_text = self.uploads_held_text(cx);
        props.facts.queue_len = self.queued_rows().len();
        self.queue_resume_facts(&mut props.facts, cx);
        props.facts.plan_active = self
            .turn
            .projections
            .borrow()
            .plan
            .is_some_and(super::dock::PlanProjection::target);
        props.facts.running = if self.turn.submission_phase == InputPhase::Sending {
            self.turn.activity.is_running()
        } else {
            self.turn.wait_for_end
        };
        let continuable = self.turn.session.is_some() && self.turn.activity.continuable();
        props.facts.retryable_failure = continuable;
        props.facts.retry_available = continuable;
        props.facts.history_open = self.turn.session.is_some();
        props.facts.cancel_denied = !self.turn.wait_for_end;
        props.facts.busy_enter = match self.settings.general.busy_enter {
            dsh_client_ui_settings_general::units::u158b::general_controls::BusyEnterBehavior::Steer => {
                dsh_client_ui_core::composer::InputSubmitMode::Steer
            }
            _ => dsh_client_ui_core::composer::InputSubmitMode::Queue,
        };
        if self.conversing() {
            props.variant = InputBarVariant::Docked;
            if !needs_workspace {
                props.facts.owner_placeholder = None;
            }
        }
        if !self.conversing() {
            chat::forget_stats(&cx.weak_entity());
        }
        props.facts.command_menu_open = self.trigger.open();
        props.facts.command_menu_coming = self.turn.pending_plus_menu;
        props.facts.enter_claimed = self.trigger.open();
        props.facts.claim = self.trigger.claim.as_ref().map(|(claim, _)| {
            dsh_client_ui_core::composer::CommandClaim {
                name: claim.name.clone(),
                token: claim.token.clone(),
                hint: claim.hint.clone(),
                attachments: Some(claim.attachments),
            }
        });
        props.facts.phase = match self.turn.submission_phase {
            InputPhase::Plain if self.startup_submit.is_some() => InputPhase::Submitting,
            InputPhase::Plain if props.facts.claim.is_some() => InputPhase::Claimed,
            phase => phase,
        };
        let (menu, menu_copy) = self.trigger_view(cx);
        self.trigger.menu_scroll.reveal_active(&menu);
        let menu_scroll = self.trigger.menu_scroll.clone();
        crate::diagnostics::set_trigger_rows(
            menu.groups.iter().map(|group| group.rows.len()).sum(),
        );
        let menu_owner = cx.weak_entity();
        let menu_from_plus = self.trigger.from_plus();
        let projections = self.turn.projections.clone();
        let figures = self.shown_projections();
        // A subagent's model is chosen by its parent.
        let child = self
            .turn
            .session
            .as_deref()
            .is_some_and(|session| self.subagents.address_of(session).is_some());
        let catalog = self.model_catalog.clone();
        let model_menu = self.model_menu_view();
        let model_space = self.composer.read(cx).model_space();
        let hero = cx.weak_entity();
        let attachment_rows = self.turn.attachments.clone();
        // Card inner row: the card shrinks inside the column's side insets.
        let column = self.column_width(window);
        let (clearance, _) = self.seat_clearance();
        let card = self.card_width(window).min(column - 2.0 * clearance);
        let compact = card - 16.0 <= chat::PERMISSION_LABEL_MIN_ROW;
        let compact_usage = self.turn.prefs.compact_usage;
        let hero_defaults = self.turn.session.is_none();
        let default_permission = hero_defaults.then(|| self.shown_permission().cloned()).flatten();
        let permission = self.permission.clone();
        let permission_display = self.permission_display.clone();
        // The original's `PermissionSelect` renders nothing while the Host's
        // permission catalog is unavailable, which is the case during an outage.
        let offline = matches!(
            self.link,
            super::connection::Link::Connecting | super::connection::Link::Disconnected
        ) || waiting && self.shown_permission().is_none();
        let plan_seat = self.plan_seat_state();
        let plan_owner = cx.weak_entity();
        let voice = self.voice.view();
        let voice_expanded = self.voice.expanded();
        let call_tools = self.voice_tools(cx);
        props.facts.voice = self.voice_button(cx);
        let composer_stat = self.turn.composer_stat;
        let sizes = self.claude_sizes();
        let sketches = self.sketches();
        let viewport = window.viewport_size();
        let viewport = dsh_client_ui_conversation::units::u117c::PopoverViewport::new(
            viewport.width.into(),
            viewport.height.into(),
        );
        let plugin_activity = self.plugin_activity.clone();
        props.facts.activity_expanded = voice_expanded || (voice.is_none() && plugin_activity.get());
        props.facts.activity_cancel_label =
            dsh_experimental_client_ui_voice_input::units::u077a::locale::translate(
                super::voice::voice_locale(cx),
                "cancel",
                &[],
            )
            .into();
        if let Some(style) = &self.composer_restyle {
            props.facts.text_max_height = style.text_max_height(window.viewport_size().height.into());
            props.facts.text_scroll_min_height = style.scroll_min_height;
            props.facts.text_input_min_height = style.input_min_height;
        }
        if dsh_ui_prelude::touch::is() {
            // What the touch keyboard leaves also has to hold the title above
            // the text, the buttons below it and some room to the edge.
            let room = (f32::from(window.viewport_size().height) - 306.0).max(72.0);
            let limit = props.facts.text_max_height.unwrap_or(cm::TEXT_MAX_HEIGHT);
            let limit = limit.min(room);
            props.facts.text_max_height = Some(if self.conversing() {
                limit
            } else {
                self.touch_keyboard.start_text(window.viewport_size(), limit)
            });
        } else {
            props.facts.text_max_height = self.text_limit(props.facts.text_max_height, window);
        }
        let preset = self.composer_preset_seat(card - 16.0, window, cx);
        let attachment_strip = self.attachment_strip.clone();
        props.render_slot = Some(Box::new(move |slot, locked, _, cx| {
            use dsh_client_ui_conversation::units::u119c::InputBarSlot;
            let values = figures.borrow();
            match slot {
                InputBarSlot::Attachments => {
                    composer_files::rail(
                        &attachment_strip,
                        &attachment_rows,
                        projections.borrow().image_limits.as_ref(),
                        locked,
                        &hero,
                        cx,
                    )
                }
                InputBarSlot::Permission => {
                    let projections = projections.borrow();
                    let own = projections.permissions.as_ref().and_then(|view| view.current_value.as_deref());
                    let default = default_permission.as_deref();
                    let shown = (!offline).then(|| permission.display(!hero_defaults, own, default, &permission_display)).flatten();
                    if let Some(shown) = shown {
                        let selected = permission.menu_value(!hero_defaults, own, default);
                        Some(super::permission::chip(shown, selected, permission_display.clone(), compact, &permission, locked, hero.clone(), cx))
                    } else {
                        permission_display.borrow_mut().take();
                        None
                    }
                }
                InputBarSlot::Plan => {
                    let plan = super::dock::plan_chip(&projections.borrow(), locked, plan_seat, plan_owner.clone(), cx);
                    Some(super::motion::row_item(
                        "composer-plan-seat".into(), plan.is_some(), 0.0, false,
                        plan.unwrap_or_else(|| div().into_any_element()),
                    ))
                }
                InputBarSlot::Model if child => None,
                InputBarSlot::Model => super::model_menu::chip(
                    &projections.borrow(),
                    catalog.borrow().as_ref(),
                    &model_menu,
                    model_space.get(),
                    locked,
                    hero.clone(),
                    cx,
                ),
                InputBarSlot::Left => {
                    let plugin = composer_row_seat(COMPOSER_LEFT, "conversation.input.left", json!({}), None);
                    let seat = |key: &'static str, item: Option<AnyElement>| {
                        if let Some(item) = item {
                            Some(super::motion::row_item(key.into(), true, 0.0, false, item))
                        } else {
                            super::motion::forget(key);
                            super::motion::begin(key.into(), 0.0, 0.34);
                            None
                        }
                    };
                    let pen = seat("composer-pen-seat",
                        sketches.then(|| super::codex::sketch::pen(hero.clone(), locked, cx)));
                    let preset = seat("composer-agent-mode-seat",
                        preset.as_ref().map(|seat| seat.clone().into_any_element()));
                    if pen.is_none() && preset.is_none() {
                        return plugin;
                    }
                    Some(div().flex().items_center().flex_none()
                        .children(pen).children(preset).children(plugin).into_any_element())
                }
                InputBarSlot::Right => composer_row_seat(COMPOSER_RIGHT, "conversation.input.right", json!({}), None),
                InputBarSlot::Activity if call_tools.is_some() => call_tools.as_ref().map(|tools| tools.render(cx)),
                // The single activity seat: the native voice control when present, else a plugin's entry.
                InputBarSlot::Activity if voice.is_none() => {
                    let active = plugin_activity.clone();
                    composer_row_seat(
                        COMPOSER_ACTIVITY,
                        "conversation.input.activity",
                        json!({ "locked": locked, "onActiveChange": { "$callback": "activeChange" } }),
                        Some(Rc::new(move |name, args, cx| {
                            if name == "activeChange" {
                                active.set(args.first().and_then(Value::as_bool).unwrap_or(false));
                                cx.refresh_windows();
                            }
                        })),
                    )
                }
                InputBarSlot::Activity => voice.as_ref().map(|view| {
                    // Expanded, the recording row spans the seat so its stop
                    // button sits beside send.
                    let seat = if voice_expanded {
                        gpui::div().flex().flex_1().min_w_0()
                    } else {
                        gpui::div()
                    };
                    seat.relative()
                        .child(view.clone())
                        .child(
                            gpui::canvas(
                                |_, _, _| (),
                                |bounds, (), _, _| {
                                    crate::diagnostics::set_voice_control_bounds(bounds)
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .into_any_element()
                }),
                InputBarSlot::Dock => chat::stats_pills(
                    &values,
                    compact_usage,
                    composer_stat,
                    sizes,
                    viewport,
                    &hero,
                    cx,
                ),
                InputBarSlot::Overlay => super::trigger::overlay(
                    &menu,
                    &menu_copy,
                    menu_from_plus,
                    menu_owner.clone(),
                    menu_scroll.clone(),
                ),
                _ => None,
            }
        }));
        self.composer.update(cx, |input, cx| {
            input.update_with_draft(props, &self.turn.draft, cx)
        });
        crate::diagnostics::set_draft_bytes(self.turn.draft.len());
    }

    /// Re-sync the composer when a composer seat plugin changes the text
    /// layout or its activity state.
    pub(super) fn sync_composer_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let restyle = super::plugin_bridge::composer_restyle(&COMPOSER_SEATS);
        let activity = self.plugin_activity.get();
        if restyle != self.composer_restyle || activity != self.plugin_activity_shown {
            self.composer_restyle = restyle;
            self.plugin_activity_shown = activity;
            cx.defer_in(window, |hero, window, cx| hero.sync_composer(window, cx));
        }
    }

    pub(super) fn submit(
        &mut self,
        draft: &str,
        steer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Sending with a finger leaves the keyboard as it is.
        window.keep_soft_keyboard();
        if self.startup_composer_waiting() {
            if self.startup_submit.is_none() && !draft.trim().is_empty() {
                self.startup_submit = Some((draft.to_owned(), steer));
                if self.presets.current.is_empty() || self.preset_cached {
                    self.load_presets(window, cx);
                }
                self.sync_composer(window, cx);
            }
            return;
        }
        if self.startup_submit.is_some()
            || self.turn.busy()
            || self.turn.uploads_pending()
            || (draft.trim().is_empty() && self.beside_text() == 0)
        {
            return;
        }
        self.voice_leave(window, cx);
        self.submit_text(draft, steer, window, cx);
    }

    pub(super) fn startup_composer_waiting(&self) -> bool {
        self.startup_composer && !(self.workspace_baseline_ready && self.sessions.baseline_ready)
    }

    pub(super) fn reconcile_startup_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.startup_composer || self.startup_composer_waiting() {
            return;
        }
        self.startup_composer = false;
        if self.startup_submit.is_none() && !self.turn.draft.is_empty() {
            self.track_trigger(window, cx);
        }
        self.sync_composer(window, cx);
        self.flush_startup_submit(window, cx);
    }

    pub(super) fn flush_startup_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let destination_ready = !self.startup_composer_waiting()
            && (self.turn.session.is_some() || self.session_create_destination().is_some())
            && self._mux.is_some()
            && !self.turn.busy();
        if let Some((draft, steer)) =
            take_startup_submit(&mut self.startup_submit, destination_ready)
        {
            self.submit(&draft, steer, window, cx);
            self.sync_composer(window, cx);
        }
        if self.turn.create_when_ready && self.session_create_destination().is_some() {
            self.ensure_composer_session(window, cx);
        }
    }

    /// Whether New Session could make its Session now.
    pub(super) fn can_prepare_session(&self) -> bool {
        !self.startup_composer_waiting()
            && self.startup_submit.is_none()
            && !self.turn.creating
            && self._mux.is_some()
            && self.session_create_destination().is_some()
    }

    pub(super) fn session_create_destination(&self) -> Option<(&str, &str)> {
        if !self.workspace_baseline_ready || self.preset_cached {
            return None;
        }
        session_create_destination(self.selected_workspace.as_deref(), &self.presets.current, self.no_presets)
    }

    /// Continue the failed turn: an empty queued prompt, like the oracle's `retry`.
    pub(super) fn retry_continuation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.busy() || !self.turn.activity.continuable() {
            return;
        }
        self.turn.follow.start();
        self.turn.submission_generation += 1;
        self.turn.submitted = Some(Default::default());
        self.turn.queued = Some(String::new());
        self.send_prompt(window, cx);
    }

    fn submit_text(
        &mut self,
        draft: &str,
        steer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_prompt_suggestion();
        self.turn.submitted = Some((draft.to_owned(), self.turn.quotes.clone()));
        // Quotes leave the draft as Markdown blockquotes, separated from the
        // typed text by one blank line.
        let draft = super::quotes::serialize_draft_prompt(draft, &self.turn.quotes);
        let draft = draft.as_str();
        if let Some(session) = self.turn.session.clone()
            && let Some(command) = self.command_line(draft)
        {
            self.submit_command(session, command, window, cx);
            self.sync_composer(window, cx);
            return;
        }
        self.turn.steer = steer && self.turn.wait_for_end;
        self.turn.follow.start();
        self.turn.submission_generation += 1;
        let text = draft.trim().to_owned();
        let first_message = !self.conversing();
        self.echo_prompt(&text, cx);
        self.turn.queued = Some(text);
        // The draft is on its way to the Host; a restart must not resurrect it.
        self.persist_draft(self.turn.session.as_deref(), "");
        if first_message {
            // A new conversation's text may also sit in the new-conversation
            // slot (the Session can be created before the send, by a model
            // or access change), which the next new conversation reads.
            self.persist_draft(None, "");
            self.drafts.remove("");
        }
        self.sync_composer(window, cx);
        if let Some(id) = self.turn.session.clone() {
            if self.turn.snapshot_ready {
                self.send_prompt(window, cx);
            } else if self.turn.carrier.is_none() {
                self.follow_session(id, window, cx);
            }
            return;
        }
        self.ensure_composer_session(window, cx);
    }

    /// Prepare the row that shows a sent message in the transcript or in the
    /// queue strip once the Host accepts it. A command line has rows of its own.
    fn echo_prompt(&mut self, text: &str, cx: &mut Context<Self>) {
        self.drop_closing_lightbox(cx);
        let queued = self.turn.wait_for_end && !self.turn.steer;
        let child = self
            .turn
            .session
            .as_deref()
            .is_some_and(|id| self.subagents.address_of(id).is_some());
        let empty = text.is_empty() && self.turn.attachments.is_empty();
        if child || empty || text.starts_with('/') {
            return;
        }
        let request = uuid::Uuid::new_v4().to_string();
        self.turn.echoes.push(chat::Echo {
            request: request.clone(),
            text: text.to_owned().into(),
            attached: super::message_images::from_files(&request, &self.turn.attachments),
            time: crate::platform::date_now() as i64,
            queued,
            accepted: false,
        });
        if !queued {
            let (field, text_at) = self.composer.read(cx).text_place();
            let from = flight::Origin { field, text: text_at };
            let time = crate::platform::date_now() as i64;
            let rows = &self.turn.attachments;
            let files = rows
                .iter()
                .map(|row| places::at(&composer_files::place(row.id)).map(|place| place.bounds))
                .collect();
            let into = match (self.conversing(), self.turn.running()) {
                (false, _) => flight::Sent::New,
                (true, false) => flight::Sent::Resting,
                (true, true) => flight::Sent::Running,
            };
            flight::launch(&request, text.to_owned().into(), time, from, files, into);
        }
        self.turn.unaccepted = Some(request);
    }

    /// Drop the row of a message the Host never accepted.
    fn withdraw_echo(&mut self) {
        let Some(request) = self.turn.unaccepted.take() else {
            return;
        };
        self.turn.echoes.retain(|echo| echo.request != request);
        flight::cancel();
    }

    pub(super) fn choose_composer_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.accepts_files() {
            return;
        }
        let picker = match attachments::pick_files(cx) {
            Ok(picker) => picker,
            Err(error) => {
                log::warn!("file chooser: {error}");
                return;
            }
        };
        let generation = self.turn.follow_generation;
        cx.spawn_in(window, async move |owner, cx| {
            let files = picker.await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.turn.follow_generation == generation {
                    hero.add_files(files, window, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn change_attachment(
        &mut self,
        id: uuid::Uuid,
        retry: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.busy() {
            return;
        }
        if retry {
            if let Some(row) = self.turn.attachments.iter_mut().find(|row| row.id == id)
                && matches!(row.state, Upload::Failed(_))
            {
                row.state = Upload::Queued;
            }
            self.start_uploads(window, cx);
        } else {
            self.drop_attachment(id, window, cx);
        }
        self.sync_composer(window, cx);
    }

    pub(super) fn start_uploads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            self.ensure_composer_session(window, cx);
            return;
        };
        let child = self.subagents.address_of(&session).is_some();
        for row in &mut self.turn.attachments {
            if !matches!(row.state, Upload::Queued) {
                continue;
            }
            row.state = Upload::Uploading(None);
            let Attachment { id, file, .. } = row.clone();
            if child {
                cx.spawn_in(window, async move |owner, cx| {
                    let data = attachments::inline(&file).await;
                    let _ = owner.update_in(cx, |hero, window, cx| {
                        if let Some(row) =
                            hero.turn.attachments.iter_mut().find(|row| row.id == id)
                        {
                            row.state = data.map_or(Upload::Failed(None), Upload::Inline);
                        }
                        hero.sync_composer(window, cx);
                    });
                })
                .detach();
                continue;
            }
            let session = session.clone();
            cx.spawn_in(window, async move |owner, cx| {
                let progress_owner = owner.clone();
                let mut progress_cx = cx.clone();
                let result = attachments::upload(&session, &file, move |progress| {
                    let _ = progress_owner.update_in(&mut progress_cx, |hero, window, cx| {
                        if let Some(row) = hero.turn.attachments.iter_mut().find(|row| row.id == id)
                            && let Upload::Uploading(previous) = &mut row.state
                            && *previous != Some(progress)
                        {
                            *previous = Some(progress);
                            hero.sync_composer(window, cx);
                        }
                    });
                })
                .await;
                let _ = owner.update_in(cx, |hero, window, cx| {
                    let Some(row) = hero.turn.attachments.iter_mut().find(|row| row.id == id)
                    else {
                        return;
                    };
                    row.state = match result {
                        Ok(receipt) => Upload::Ready(receipt),
                        Err(error) => {
                            log::warn!("file upload: {}", error.message);
                            Upload::Failed(error.refusal)
                        }
                    };
                    hero.sync_composer(window, cx);
                });
            })
            .detach();
        }
    }

    /// What plugins put in the message box belongs to a Session, and the
    /// original's new chat has an empty one from the start. DSH makes it early
    /// only for such a plugin, once per new chat. The original's page opens
    /// its own.
    pub(super) fn open_chat_for_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.asked_for_plugins
            || self.turn.has_or_awaits_session()
            || crate::platform::plugin_bridge::full_client_coming()
            // Not `has_slot`, which counts the bundled plugins too.
            || !super::plugin_bridge::catalog().iter().any(|entry| COMPOSER_SLOTS.contains(&entry.slot.as_str()))
        {
            return;
        }
        self.turn.asked_for_plugins = true;
        self.ensure_composer_session(window, cx);
    }

    pub(super) fn ensure_composer_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.startup_submit.is_some() || self.turn.creating || self.turn.session.is_some() {
            return;
        }
        let destination = self.session_create_destination();
        let Some((workspace, preset)) = destination.filter(|_| !self.startup_composer_waiting()) else {
            self.turn.create_when_ready = true;
            self.load_presets(window, cx);
            return;
        };
        let mut request = json!({ "workspaceId": workspace });
        if !preset.is_empty() {
            request["agentPreset"] = json!(preset);
        }
        self.turn.create_when_ready = false;
        self.turn.creating = true;
        let generation = self.turn.follow_generation;
        let mut reused = false;
        if let Some(blank) = self.reusable_blank(&self.presets.current) {
            request["sessionId"] = json!(blank);
            reused = true;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result =
                transport::unary::<CreatedSession>("session/create", json!({ "request": request }))
                    .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.turn.follow_generation != generation {
                    return;
                }
                this.turn.creating = false;
                match result {
                    Ok(session) => {
                        this.turn.session = Some(session.session_id.clone());
                        // The Host pinned a reused blank's permission when it
                        // made it; the default may have changed since.
                        if reused {
                            this.pin_default_permission();
                        }
                        if let Some((provider, model, effort)) = this.turn.pending_model.take() {
                            this.select_model(provider, model, effort, window, cx);
                        }
                        let pending = this.turn.pending_team.take();
                        let default = this.team_default();
                        if let Some(enabled) = super::model_menu::team_on_create(pending, reused, default) {
                            this.save_team(session.session_id.clone(), enabled, pending.is_some(), window, cx);
                        }
                        let pending = this.turn.pending_ultracode.take();
                        if let Some(enabled) = super::model_menu::team_on_create(pending, reused, false) {
                            this.save_ultracode(session.session_id.clone(), enabled, window, cx);
                        }
                        this.start_uploads(window, cx);
                        this.watch_terminals(session.session_id.clone(), window, cx);
                        this.follow_session(session.session_id, window, cx);
                        this.voice_ready(window, cx);
                        this.refresh_sessions(window, cx);
                    }
                    Err(error) => {
                        this.turn.unchecked_files.clear();
                        for row in &mut this.turn.attachments {
                            if matches!(row.state, Upload::Queued) {
                                row.state = Upload::Failed(None);
                            }
                        }
                        // The original creates the Session inside its prompt call, so
                        // a lost connection reports as a failed prompt.
                        this.submission_failed(&error);
                        this.voice_homeless(window, cx);
                        this.show_warning_toast(prompt_transport_text(&error).into(), window, cx);
                        this.sync_composer(window, cx);
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn follow_session(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_codex_choices(window, cx);
        self.turn.follow_generation += 1;
        // Reads of the stream left behind are dropped when they return, so
        // none of them ends these waits.
        self.turn.projections_pending = false;
        self.turn.projections_dirty = None;
        self.turn.rail.forget_reads();
        let generation = self.turn.follow_generation;
        let owner = cx.weak_entity();
        let failed_owner = owner.clone();
        let target = window.to_async(cx);
        let failed_target = target.clone();
        let resume = self.turn.preview_cursor.take();
        self.turn.requested_resume = resume;
        let args = json!({
            "request": initial_follow_request(self.subagents.wire_address(&id), resume),
        });
        let result = Mux::open(
            &[(FOLLOW, args)],
            move |_, value| {
                let _ = target.clone().update(|window, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        if this.turn.follow_generation == generation {
                            this.receive_session(value, window, cx);
                        }
                    });
                });
            },
            move |error| {
                let _ = failed_target.clone().update(|window, cx| {
                    let _ = failed_owner.update(cx, |this, cx| {
                        if this.turn.follow_generation == generation {
                            this.follow_ended(error, window, cx);
                        }
                    });
                });
            },
        );
        match result {
            Ok(carrier) => self.turn.carrier = Some(carrier),
            Err(error) => self.turn_failed(error, window, cx),
        }
    }

    /// The event stream of the open session failed. One that had delivered its
    /// snapshot is opened again after a moment; another failure is shown, and
    /// the next message or a reconnect tries again.
    fn follow_ended(&mut self, error: String, window: &mut Window, cx: &mut Context<Self>) {
        self.turn.carrier = None;
        let delivered = std::mem::take(&mut self.turn.snapshot_ready);
        let Some(session) = self.turn.session.clone().filter(|_| delivered) else {
            self.permission.initial_follow_failed();
            return self.turn_failed(error, window, cx);
        };
        log::warn!("session/follow ended, opening it again: {error}");
        let generation = self.turn.follow_generation;
        cx.spawn_in(window, async move |hero, cx| {
            cx.background_executor().timer(FOLLOW_AGAIN).await;
            let _ = hero.update_in(cx, |hero, window, cx| {
                if hero.turn.follow_generation == generation {
                    hero.follow_session(session, window, cx);
                }
            });
        })
        .detach();
    }

    /// Replace the session's events and activity with the `records` and
    /// `hasMore` of a follow snapshot or `session/events` page.
    fn replace_records(&mut self, value: &mut Value, kept_prefix: usize) {
        self.turn.rail.checked_fill = false;
        let records = match value.get_mut("records").map(Value::take) {
            Some(Value::Array(records)) => records,
            _ => Vec::new(),
        };
        if kept_prefix == 0 {
            self.turn.has_more = value["hasMore"].as_bool().unwrap_or(false);
            self.turn.opening_turn = value.get("openingTurn")
                .and_then(|opening| super::activity::OpeningTurn::deserialize(opening).ok())
                .filter(|opening| records.first().is_some_and(|record| {
                    inner_record(record)["seq"].as_i64()
                        .is_some_and(|seq| opening.accepts_first_seq(seq))
                }));
        }
        self.turn.events.truncate(kept_prefix);
        self.turn.history_bytes = 0;
        self.turn.activity.set_inbox(&Value::Null);
        self.turn.activity.clear();
        self.turn.transcript.replace_events(std::iter::empty());
        let cwd = self
            .turn
            .session
            .as_deref()
            .and_then(|id| self.sessions.cwd_of(id));
        self.turn.activity.set_cwd(cwd);
        self.turn.activity.seed_history(self.turn.opening_turn.as_ref());
        // Refold the retained prefix one record at a time. Don't parse it all
        // into a Value tree alongside the new page.
        for saved in &self.turn.events {
            self.turn.history_bytes += saved.raw.len();
            if let Ok(event) = serde_json::from_str::<Value>(&saved.raw) {
                saved.fold(&event, &mut self.turn.activity);
                if let Ok(event) = serde_json::from_value::<SessionWireEvent>(event) {
                    self.turn.transcript.append_event(&event);
                }
            }
        }
        self.turn.events.reserve(records.len());
        for record in records {
            self.turn.fold_open_record(into_record(record));
        }
    }

    /// Show the newest `session/events` page of a top-level Session while its
    /// Host starts. Follow can then continue from this cut rather than sending
    /// the same records again. A failed preview still opens a full follow.
    fn preview_history(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let address = self.subagents.wire_address(id);
        if address.get("kind").and_then(Value::as_str) != Some("session") {
            self.follow_session(id.to_owned(), window, cx);
            return;
        }
        let id = id.to_owned();
        let generation = self.turn.follow_generation;
        cx.spawn_in(window, async move |this, cx| {
            let reading = read_history_preview(address);
            // A page of a browser has one thread for all of its work.
            #[cfg(not(target_arch = "wasm32"))]
            let reading = cx.background_executor().spawn(reading);
            // The followed stream brings the same page; don't hold it up for a slow one.
            let deadline = cx.background_executor().timer(std::time::Duration::from_secs(2));
            let read = match futures::future::select(Box::pin(reading), Box::pin(deadline)).await {
                futures::future::Either::Left((read, _)) => read,
                futures::future::Either::Right(_) => Err("the first page took too long".to_owned()),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if this.turn.follow_generation != generation || this.turn.snapshot_ready {
                    return;
                }
                match read {
                    Ok(read) => this.show_history_page(read, cx),
                    Err(error) => log::warn!("session/events: {error}"),
                }
                this.follow_session(id, window, cx);
            });
        })
        .detach();
    }

    fn show_history_page(&mut self, mut page: Value, cx: &mut Context<Self>) {
        self.turn.history_preview = true;
        self.turn.preview_cursor = page["cursor"].as_i64().filter(|&cursor| {
            page["records"].as_array().is_some_and(|records| {
                let after = if let Some(first) = records.first() {
                    inner_record(first)["seq"].as_i64().and_then(|seq| seq.checked_sub(1))
                } else { Some(-1) };
                after.is_some_and(|after| continues_after(records, after, cursor))
            })
        });
        self.replace_records(&mut page, 0);
        self.turn.sync_lines();
        if self.turn.activity.all_presented().next().is_some() {
            self.load_present_host(cx);
        }
        cx.notify();
    }

    pub(super) fn receive_session(
        &mut self,
        mut value: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut reading_position = None;
        let was_running = self.turn.wait_for_end;
        let opened = value["type"] == "snapshot";
        let mention_end = opened.then(|| super::mentions::snapshot_turn_end(
            &value["records"], self.turn.events.last().and_then(|entry| entry.seq),
        )).flatten();
        if opened {
            reading_position = self.turn.follow.position(&self.turn.list, &self.turn.lines.borrow());
            let requested = self.turn.requested_resume.take();
            let cursor = value["cursor"].as_i64();
            if let Some(after) = value["resumedAfterSeq"].as_i64() {
                let loaded = self.turn.events.last().and_then(|entry| entry.seq).unwrap_or(-1);
                if requested != Some(after) || loaded != after || !cursor.is_some_and(|cursor| {
                    value["records"].as_array().is_some_and(|records| continues_after(records, after, cursor))
                }) {
                    // The untrusted suffix did not extend our page. Ask for
                    // the authoritative window, without the resume hint.
                    if let Some(session) = self.turn.session.clone() {
                        self.follow_session(session, window, cx);
                    }
                    return;
                }
                if let Value::Array(records) = value["records"].take() {
                    for record in records {
                        self.turn.fold_open_record(into_record(record));
                    }
                }
            } else {
                let prefix = cursor.and_then(|cursor| {
                    let first = inner_record(value["records"].as_array()?.first()?)["seq"].as_i64()?;
                    history_prefix(&self.turn.events, first, cursor)
                }).unwrap_or(0);
                self.replace_records(&mut value, prefix);
            }
            self.turn.activity.set_inbox(&value["projections"]);
            self.turn.transcript.replace_assistant_baseline(value.get("assistantStream"));
        } else if value["type"] == "event" && let Some(event) = value.get("event") {
            if let Some(last) = self.turn.events.last().and_then(|entry| entry.seq)
                && let Some(seq) = event["seq"].as_i64()
            {
                if seq <= last {
                    return;
                }
                if self.turn.snapshot_ready && seq != last + 1 {
                    self.follow_ended("session follow skipped a committed record".into(), window, cx);
                    return;
                }
            }
            self.turn.fold_record(event);
        }
        let event_type = value.pointer("/event/type").and_then(Value::as_str);
        // A reply shows the files as its turn left them.
        let images_changed = matches!(event_type, Some("assistant/message" | "turn/end"))
            && self.turn.session.as_deref().is_some_and(super::message_images::files_changed);
        // These records only change transcript rows and live controls built by
        // the conversation. New event kinds get a full redraw by default.
        let transcript_only = value["type"] == "event"
            && !images_changed
            && matches!(event_type, Some("assistant/message" | "assistant/attempt" | "step/start"
                | "step/end" | "tool/call" | "tool/result" | "tool/ptc-dispatch-start" | "tool/ptc-dispatch"));
        let queue_changed = event_type == Some("agent/inbox/spliced");
        self.sync_queue();
        // Todo, plan and goal events change the composer dock mid-turn, and a
        // new turn clears the previous turn's list.
        let dock_event = value.get("type").and_then(Value::as_str) == Some("event")
            && value
                .pointer("/event/type")
                .and_then(Value::as_str)
                .is_some_and(|kind| {
                    kind == "turn/start"
                        || kind.starts_with("todo/")
                        || kind.starts_with("plan/")
                        || kind.starts_with("goal/")
                        || kind.starts_with("action-cards/")
                        || kind.starts_with("plugin:timeline/")
                        || kind == "subagent/catalog"
                });
        let frame: Option<SessionFollowFrame> = if opened {
            if let Some(baseline) = value.get_mut("projections") {
                let seq = baseline["asOfSeq"].as_i64();
                if let Some(values) = baseline.get_mut("values") {
                    self.turn.rail.read_outlines(seq, values);
                }
            }
            drop(value);
            None
        } else {
            match serde_json::from_value(value) {
                Ok(frame) => Some(frame),
                Err(error) => {
                    self.turn.snapshot_ready = false;
                    self.turn_failed(format!("{FOLLOW}: {error}"), window, cx);
                    return;
                }
            }
        };
        let ended = matches!(&frame, Some(SessionFollowFrame::Event { event })
            if event.event_type == "turn/end");
        self.mention_event(frame.as_ref(), mention_end, cx);
        let sidebar_turn = match &frame {
            Some(SessionFollowFrame::Event { event }) if event.event_type == "turn/start" || ended => {
                Some((event.time, !ended))
            }
            _ => None,
        };
        let sidebar_title = match &frame {
            Some(SessionFollowFrame::Event { event }) if event.event_type == "session/title" => event
                .data
                .get("title")
                .and_then(serde_json::Value::as_str)
                .map(|title| SharedString::from(title.to_owned())),
            _ => None,
        };
        let step_ended = matches!(&frame, Some(SessionFollowFrame::Event { event })
            if event.event_type == "step/end");
        let directory_changed = matches!(&frame, Some(SessionFollowFrame::Event { event })
            if event.event_type == "workspace-root/change");
        let had_rows = self.turn.has_rows();
        let streamed = matches!(frame, Some(SessionFollowFrame::AssistantStream { .. }));
        if opened {
            self.turn.opening = false;
        }
        if let Some(frame) = frame {
            self.turn.transcript.apply_frame(frame);
        }
        if streamed {
            // A fast model sends many parts a frame; the next frame shows them.
            // A covered chat takes them in when it is drawn again.
            self.turn.streamed = true;
            if !self.chat_covered() {
                // The list builds the rows that differ, and nothing else does.
                window.only_moves(|_| cx.notify());
            }
            return;
        }
        if let Some((time, running)) = sidebar_turn {
            self.note_sidebar_turn(time, running, window, cx);
        }
        if let Some(title) = sidebar_title {
            self.note_sidebar_title(title, window, cx);
        }
        // Before the rows are derived: a failed Turn has no finished reply to
        // tell them that it is over.
        if ended {
            self.turn.wait_for_end = false;
        }
        // A Turn can end while the stream is away: the snapshot that comes
        // back shows that, and no `turn/end` follows it.
        if opened && self.turn.queued.is_none() && self.turn.submission_phase != InputPhase::Sending {
            self.turn.wait_for_end = self.turn.activity.is_running();
        }
        if opened {
            self.reread_action_cards(cx);
        }
        // The next frame shows an event. Many can arrive in one, and to derive
        // the rows of a long chat takes far longer than to read an event.
        if opened || !had_rows || sidebar_turn.is_some() {
            self.turn.derive_rows(if opened { Change::Placed } else { Change::Arrived });
        } else {
            self.turn.streamed = true;
        }
        if self.turn.activity.all_presented().next().is_some() {
            self.load_present_host(cx);
        }
        // A turn already running when the session opens, or started elsewhere,
        // still locks the composer and ticks the live row.
        if self.turn.activity.is_running()
            && (!self.turn.wait_for_end || opened && self.turn.activity.is_running_clipped_turn())
        {
            self.start_ticker(window, cx);
            if !self.turn.wait_for_end {
                self.turn.wait_for_end = true;
                self.turn.sync_lines();
            }
        }
        // Beside a run, the strip and the run itself tell what waits.
        let waiting_changed = queue_changed && !self.turn.wait_for_end;
        if ended || opened || dock_event || step_ended || directory_changed || waiting_changed {
            self.read_projections(step_ended && transcript_only && was_running, window, cx);
        }
        if ended || opened || dock_event {
            self.load_changes(window, cx);
        }
        if ended {
            crate::diagnostics::mark_turn_completed();
            self.refresh_sessions(window, cx);
            if self.chosen_model().is_some_and(|(provider, _)| provider == super::claude_context::PROVIDER) {
                self.read_claude_usage(false, window, cx);
            }
        }
        if opened {
            // The follow snapshot from the activated agent, after any history
            // page shown while the Host booted.
            #[cfg(not(target_arch = "wasm32"))]
            crate::mark("content.followed");
            super::plugin_bridge::content_settled();
            // A newly opened session starts at its floor, on the latest Turn;
            // a reader who scrolled the history page shown before keeps place.
            let preview = std::mem::take(&mut self.turn.history_preview);
            if let Some(position) = reading_position {
                self.turn.follow = super::follow::Follow::restoring(Some(position));
            } else if !self.turn.snapshot_ready && !preview {
                self.turn.rail.reader_scrolled = false;
            }
            self.turn.snapshot_ready = true;
            self.dispatch_permission(window, cx);
            let plus = std::mem::take(&mut self.turn.pending_plus_menu);
            if self.turn.queued.is_some() {
                self.send_prompt(window, cx);
            } else if plus {
                self.toggle_plus_menu(window, cx);
            } else {
                self.track_trigger(window, cx);
            }
        }
        if opened || queue_changed || sidebar_turn.is_some() || self.turn.has_rows() != had_rows {
            self.sync_composer(window, cx);
        }
        // The sidebar was drawn from the Turn as it was before this snapshot.
        if opened {
            self.publish_sessions(window, cx);
        }
        if transcript_only && was_running && self.turn.wait_for_end && had_rows {
            // derive_all_rows removes kept parts for changed indices, including
            // a tool result that arrives for a row in an older turn.
            self.notify_activity(window, cx);
        } else {
            cx.notify();
        }
    }

    /// Send the prompt waiting on a permission or model switch, if any.
    pub(super) fn send_queued_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.queued.is_some() {
            self.send_prompt(window, cx);
        }
    }

    /// Called only for the open chat. A failed save must not send its waiting prompt.
    pub(super) fn resume_after_setting_save(
        &mut self,
        saved: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh_projections(window, cx);
        if saved {
            if self.turn.snapshot_ready {
                self.send_queued_prompt(window, cx);
            }
        } else if self.turn.queued.take().is_some() {
            // The submitted text, quotes and files remain in the composer until acceptance.
            self.turn.submitted = None;
            self.turn.steer = false;
            self.withdraw_echo();
            self.persist_draft(self.draft_session(), &self.turn.draft);
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    fn send_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        // Like a model switch, a permission or teamwork switch lands before
        // the prompt that follows it; the prompt stays queued until then.
        if self.turn.selecting_model > 0
            || self.turn.codex_picker.saving
            || self.permission.saving.is_some()
            || self.team_saving()
            || self.ultracode_saving()
        {
            return;
        }
        let Some(text) = self.turn.queued.take() else {
            return;
        };
        if self.needs_command_catalog(&session_id, &text) {
            let generation = self.turn.submission_generation;
            self.turn.submission_phase = InputPhase::Adjudicating;
            self.sync_composer(window, cx);
            cx.spawn_in(window, async move |owner, cx| {
                let command = Self::resolve_uncached_command(&session_id, &text).await;
                let _ = owner.update_in(cx, |hero, window, cx| {
                    if hero.turn.submission_generation != generation
                        || hero.turn.submission_phase != InputPhase::Adjudicating
                    {
                        return;
                    }
                    hero.turn.submission_phase = InputPhase::Plain;
                    match command {
                        Ok(Some(command)) => {
                            hero.submit_command(session_id, command, window, cx);
                            hero.sync_composer(window, cx);
                        }
                        Ok(None) => hero.send_prompt_text(session_id, text, window, cx),
                        Err(error) => hero.turn_failed(error, window, cx),
                    }
                });
            })
            .detach();
        } else if let Some(command) = self.command_line(&text) {
            self.submit_command(session_id, command, window, cx);
            self.sync_composer(window, cx);
        } else {
            self.send_prompt_text(session_id, text, window, cx);
        }
    }

    fn send_prompt_text(
        &mut self,
        session_id: String,
        text: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.turn.submission_generation;
        let request_id = self
            .turn
            .unaccepted
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        if !self.turn.wait_for_end {
            self.turn.opening_request = Some(request_id.clone());
        }
        self.turn.submission_phase = InputPhase::Sending;
        self.turn.wait_for_end = true;
        self.sync_composer(window, cx);
        self.start_ticker(window, cx);
        self.turn.sent_files = self.turn.attachments.iter().map(|file| file.id).collect();
        let mut content: Vec<Value> = self.turn.submitted_attachments().into_iter().collect();
        if !text.is_empty() {
            content.push(json!({"type": "text", "text": text}));
        }
        let mode = if std::mem::take(&mut self.turn.steer) {
            "steer"
        } else {
            "queue"
        };
        let child = self.subagents.address_of(&session_id).is_some();
        let (session_key, mode_key) = if child {
            ("childSessionId", "delivery")
        } else {
            ("sessionId", "mode")
        };
        let mut request = json!({
            "requestId": request_id,
            "content": content,
        });
        request[session_key] = json!(session_id);
        request[mode_key] = json!(mode);
        if let Some(zone) = resolved_client_time_zone() {
            request["clientTimeZone"] = json!(zone);
        }
        cx.spawn_in(window, async move |this, cx| {
            let args = json!({ "request": request });
            let result = if child {
                transport::unary_result::<Value>("subagents/prompt", args)
                    .await
                    .map(|_| Some(AcceptedPrompt { accepted: true }))
            } else {
                transport::unary_result::<AcceptedPrompt>("session/prompt", args).await
            };
            let _ = this.update_in(cx, |this, window, cx| {
                // A detached carrier can fail before the unary reply arrives.
                // Its reply must leave a newer submission's state alone.
                if this.turn.submission_generation != generation {
                    return;
                }
                this.turn.submission_phase = InputPhase::Plain;
                match result {
                    Ok(Some(AcceptedPrompt { accepted: true })) => {
                        this.turn.clear_submitted_draft();
                        this.persist_draft(this.turn.session.as_deref(), &this.turn.draft);
                        this.sync_quote_chips(cx);
                        if let Some(request) = this.turn.unaccepted.take()
                            && let Some(echo) = this
                                .turn
                                .echoes
                                .iter_mut()
                                .find(|echo| echo.request == request)
                        {
                            echo.accepted = true;
                            this.turn.sync_lines();
                            this.sync_queue();
                        }
                        let sent = std::mem::take(&mut this.turn.sent_files);
                        this.turn.attachments.retain(|file| !sent.contains(&file.id));
                        this.sync_composer(window, cx);
                    }
                    Ok(_) => this.turn_failed("Host did not accept the prompt".into(), window, cx),
                    Err(UnaryFailure::Transport(error)) => {
                        this.submission_failed(&error);
                        this.show_warning_toast(prompt_transport_text(&error).into(), window, cx);
                        this.sync_composer(window, cx);
                    }
                    Err(UnaryFailure::Remote(error)) => {
                        this.submission_failed(&error.to_string());
                        let limits = this.turn.projections.borrow().image_limits.clone();
                        let text = prompt_error_text(&error, limits.as_ref(), cx);
                        this.show_composer_toast(text, window, cx);
                        this.sync_composer(window, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn turn_failed(&mut self, error: String, window: &mut Window, cx: &mut Context<Self>) {
        self.submission_failed(&error);
        self.turn.opening = false;
        self.show_composer_toast(error.into(), window, cx);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Return to the draft that was being sent.
    fn submission_failed(&mut self, error: &str) {
        log::warn!("{error}");
        self.turn.submitted = None;
        self.turn.queued = None;
        self.turn.pending_plus_menu = false;
        self.turn.pending_model = None;
        self.turn.pending_team = None;
        self.turn.pending_ultracode = None;
        self.permission.reset();
        self.turn.submission_phase = InputPhase::Plain;
        // A refused message leaves the running turn as it is.
        self.turn.wait_for_end = self.turn.activity.is_running();
        self.withdraw_echo();
    }

    /// Fetch the file summaries announced by `workspace/changes` events.
    pub(super) fn load_changes(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        let missing = self.turn.activity.missing_changes();
        if missing.is_empty() {
            return;
        }
        let generation = self.turn.follow_generation;
        cx.spawn_in(window, async move |this, cx| {
            #[derive(Deserialize)]
            struct File {
                display: String,
                path: String,
                #[serde(default)]
                added: u64,
                #[serde(default)]
                deleted: u64,
                #[serde(default)]
                binary: bool,
                #[serde(default)]
                oversized: bool,
            }
            #[derive(Deserialize)]
            struct Summary {
                cwd: String,
                files: Vec<File>,
            }
            for (turn, seq) in missing {
                let result = transport::unary::<Option<Summary>>(
                    "workspaceChanges/summary",
                    json!({ "sessionId": session_id, "seq": seq }),
                )
                .await;
                let files = match result {
                    Ok(Some(summary)) => summary
                        .files
                        .into_iter()
                        .take(64)
                        .map(|file| super::activity::ChangedFile {
                            display: file.display.into(),
                            path: dsh_client_ui_deliverables::units::u167a::wire::resolve_workspace_path(
                                Some(&summary.cwd),
                                &file.path,
                            )
                            .into(),
                            added: file.added,
                            deleted: file.deleted,
                            uncounted: if file.binary {
                                Some("changes.binary")
                            } else if file.oversized {
                                Some("changes.oversized")
                            } else {
                                None
                            },
                        })
                        .collect(),
                    Ok(None) => Vec::new(),
                    Err(error) => {
                        log::warn!("{error}");
                        continue;
                    }
                };
                let keep = this
                    .update(cx, |this, cx| {
                        if this.turn.follow_generation != generation {
                            return false;
                        }
                        this.turn.activity.set_changes(turn, files);
                        this.turn.sync_lines();
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    /// Repaint once a second while a turn runs, as its live elapsed label changes.
    fn start_ticker(&mut self, window: &Window, cx: &mut Context<Self>) {
        let generation = self.turn.follow_generation;
        if self.turn.ticking == Some(generation) {
            return;
        }
        self.turn.ticking = Some(generation);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let Ok(wait) = this.read_with(cx, |this, _| this.turn.activity.to_next_second(crate::platform::date_now() as i64)) else {
                    break;
                };
                cx.background_executor().timer(wait).await;
                let keep = this
                    .update_in(cx, |this, window, cx| {
                        if this.turn.ticking != Some(generation) {
                            return false;
                        }
                        if this.turn.follow_generation != generation || !this.turn.wait_for_end {
                            this.turn.ticking = None;
                            return false;
                        }
                        this.redraw_turn_clock(window, cx);
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn redraw_turn_clock(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.turn.lines.borrow().iter().rposition(|line| matches!(line, ChatLine::Live { .. })) {
            self.turn.list.invalidate_paint(ix);
        }
        self.notify_activity(window, cx);
    }

    fn notify_activity(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.moving_rows.needs_full_activity_frame() {
            cx.notify();
        } else {
            window.only_moves(|_| cx.notify());
        }
    }

    /// Derive the rows from what arrived since the last frame.
    fn sync_streamed(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.turn.streamed {
            return;
        }
        let Some(wait) = self.turn.derive_pause() else {
            if !self.turn.derive_streamed_rows() {
                self.turn.derive_rows(Change::Arrived);
            }
            return;
        };
        if std::mem::replace(&mut self.turn.derive_waits, true) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.turn.derive_waits = false;
                this.notify_activity(window, cx);
            });
        })
        .detach();
    }

    pub(super) fn refresh_projections(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.read_projections(false, window, cx);
    }

    fn read_projections(&mut self, from_step: bool, window: &Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        if self.turn.projections_pending {
            self.turn.projections_dirty = Some(from_step && self.turn.projections_dirty.unwrap_or(true));
            return;
        }
        self.turn.projections_pending = true;
        let generation = self.turn.follow_generation;
        let permission_revision = self.permission.projection_request();
        let team = self.team_changes.read_mark(&session_id);
        let ultracode = self.ultracode_changes.read_mark(&session_id);
        cx.spawn_in(window, async move |this, cx| {
            #[derive(Deserialize)]
            struct Projections {
                #[serde(default, rename = "asOfSeq")]
                as_of_seq: Option<i64>,
                #[serde(default)]
                values: Value,
            }
            let result = transport::unary_within::<Projections>(
                "session/projections",
                json!({ "request": { "sessionId": session_id } }),
                transport::LIST_BYTES,
            )
            .await
            .and_then(|read| {
                let mut values = ProjectionValues::deserialize(&read.values)
                    .map_err(|error| format!("session/projections: {error}"))?;
                values.timeline = super::timeline_ui::read_view(&read.values);
                Ok((values, read.as_of_seq, read.values))
            });
            let _ = this.update_in(cx, |this, window, cx| {
                if this.turn.follow_generation != generation {
                    return;
                }
                this.turn.projections_pending = false;
                this.turn.projections_read = true;
                let stood_in = this.turn.stand_in.take().is_some();
                let access_changed = this.permission.projection_answer(permission_revision, result.is_ok());
                match result {
                    Ok((mut values, as_of_seq, mut wire)) => {
                        crate::diagnostics::note_projection_refresh(Ok(()));
                        if values.model().is_some_and(|model| model.provider == super::claude_context::PROVIDER) {
                            values.claude_context = this.turn.projections.borrow().claude_context.clone();
                        }
                        this.team_changes.settle(&session_id, team);
                        this.ultracode_changes.settle(&session_id, ultracode);
                        *this.turn.projections.borrow_mut() = values;
                        this.sync_action_cards(cx);
                        this.sync_timeline(window, cx);
                        this.turn.rail.read_outlines(as_of_seq, &mut wire);
                        this.refresh_conversation_chrome(&session_id, wire, from_step && !stood_in, window, cx);
                    }
                    Err(error) => {
                        crate::diagnostics::note_projection_refresh(Err(&error));
                        log::warn!("{error}");
                        if stood_in || access_changed {
                            this.sync_composer(window, cx);
                        }
                    }
                }
                this.admit_waiting_files(window, cx);
                if let Some(from_step) = this.turn.projections_dirty.take() {
                    this.read_projections(from_step, window, cx);
                }
            });
        })
        .detach();
    }

    // Children in the chat header and the composer do not change the content
    // inside kept panes. Timeline, cards and other projection consumers keep
    // their own notifications, including a full redraw where needed.
    pub(super) fn refresh_conversation_chrome(
        &mut self, session: &str, wire: Value, from_step: bool,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let local = from_step && self.turn.wait_for_end && !self.turn.moving_rows.needs_full_activity_frame();
        let adopt = |window: &mut Window| self.adopt_subagents(session, wire, window, cx);
        if local {
            window.only_moves(adopt);
        } else {
            adopt(window);
        }
        self.turn.sync_rail();
        self.sync_goal_activation(window, cx);
        self.load_claude_context(window, cx);
        self.predict(window, cx);
        if self.model_catalog.borrow().is_none() {
            self.load_model_names(window, cx);
        }
        let mut update = |window: &mut Window| {
            self.sync_composer(window, cx);
            cx.notify();
        };
        if local {
            window.only_moves(update);
        } else {
            update(window);
        }
    }

    /// Stop the running turn through the Host cancel endpoint.
    pub(super) fn cancel_turn(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        if !self.turn.wait_for_end {
            return;
        }
        // Stop also ends full control of the chat, so the next turn asks
        // again before using the real pointer and keyboard.
        #[cfg(target_os = "macos")]
        dsh_experimental_computer_use_cua_driver_native::live::end_full_control(&session_id);
        let (method, args) = if self.subagents.address_of(&session_id).is_some() {
            (
                "subagents/interruptByUser",
                json!({ "childSessionId": session_id }),
            )
        } else {
            (
                "session/cancel",
                json!({ "request": { "sessionId": session_id } }),
            )
        };
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::unary::<Value>(method, args).await;
            if let Err(error) = result {
                let _ = this.update_in(cx, |this, window, cx| {
                    if this.turn.session.as_ref() == Some(&session_id) {
                        this.turn_failed(error, window, cx);
                    } else {
                        log::warn!("{error}");
                    }
                });
            }
        })
        .detach();
    }

    /// Adopt conversation-facing General settings and re-derive the transcript.
    pub(super) fn turn_settings_changed(&mut self) {
        use dsh_client_ui_settings_general::units::u158b::general_controls::{
            CollapseTiming, FoldedReplies, PerformanceUsageMode,
        };
        let general = &self.settings.general;
        let prefs = chat::ChatPrefs {
            detail: general.transcript_view,
            collapse_on_next_input: general.collapse_timing == CollapseTiming::NextInput,
            final_reply_only: general.folded_replies == FoldedReplies::Final,
            font_size: general.text_font_size as f32,
            compact_usage: general.performance_usage == PerformanceUsageMode::Compact,
        };
        if self.turn.prefs != prefs {
            if self.turn.parked_reader() {
                self.restore_local_for_reader();
            }
            if self.turn.prefs.compact_usage != prefs.compact_usage {
                self.turn.composer_stat = None;
            }
            self.turn.prefs = prefs;
            self.turn.sync_lines();
        }
    }

    pub(super) fn set_composer_stat(
        &mut self,
        stat: Option<ComposerStat>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if stat == Some(ComposerStat::Context) && self.turn.composer_stat != Some(ComposerStat::ContextSizes) {
            self.load_claude_context(window, cx);
        }
        self.turn.composer_stat = stat;
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_turn(&mut self, key: String, cx: &mut Context<Self>) {
        if self.turn.parked_reader() {
            self.restore_local_for_reader();
        }
        if self.turn.expanded.remove(&key) {
            self.turn.moving_rows.retire_program(&key, &self.turn.lines.borrow());
        } else {
            self.turn.moving_rows.reopen_program(&key);
            self.turn.expanded.insert(key);
        }
        self.turn.derive_rows(Change::Toggled);
        cx.notify();
    }

    pub(super) fn close_from_gutter(&mut self, key: &str, cx: &mut Context<Self>) {
        use super::steps::{GROUP_BODY_GAP, ROW_GAP, pin_member_header};
        if !self.turn.expanded.contains(key) {
            return;
        }
        if self.turn.parked_reader() {
            self.restore_local_for_reader();
        }
        let top = self.turn.list.logical_scroll_top();
        let height = self.turn.prefs.font_size + 10.0;
        let anchor = {
            let lines = self.turn.lines.borrow();
            lines.iter().enumerate().find_map(|(ix, line)| {
                if line.key() == Some(key) {
                    let inset = match line {
                        ChatLine::Step { top, member } => *top + if member.depth > 0 { ROW_GAP } else { 0.0 },
                        ChatLine::Retry { top, .. } | ChatLine::Summary { top, .. } => *top,
                        ChatLine::Command { .. } => if ix == 0 { 16.0 } else { 4.0 },
                        ChatLine::Compact { .. } => if ix == 0 { 18.0 } else { 4.0 },
                        _ => 0.0,
                    };
                    return Some(collapsed_header(top, ix, inset, height));
                }
                if let ChatLine::Summary { key: group, top: gap, members, .. } = line
                    && let Some(member) = members.iter().position(|member| member.key == key)
                {
                    let inner_inset = if member > 0 || members[member].depth > 0 { ROW_GAP } else { 0.0 };
                    let pinned = pin_member_header(group, member, px(inner_inset), px(height));
                    let inset = *gap + height + GROUP_BODY_GAP;
                    return Some(pinned.then(|| collapsed_header(top, ix, inset, height)).flatten());
                }
                None
            }).flatten()
        };
        self.turn.follow.release();
        self.toggle_turn(key.to_owned(), cx);
        if let Some(anchor) = anchor {
            self.turn.list.scroll_to(anchor);
        }
    }

    pub(super) fn reveal_program(&mut self, key: &str, total: usize, cx: &mut Context<Self>) {
        if self.turn.parked_reader() {
            self.restore_local_for_reader();
        }
        super::program_call::reveal(key, total);
        self.turn.derive_rows(Change::Revealed);
        cx.notify();
    }

    /// Close the open turn usage dialog; whether one was open.
    pub(super) fn dismiss_turn_usage(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self
            .turn
            .expanded
            .iter()
            .find(|key| key.ends_with(chat::USAGE_KEY_SUFFIX))
            .cloned();
        let Some(key) = open else { return false };
        self.toggle_turn(key, cx);
        true
    }

    pub(super) fn set_feedback(&mut self, key: String, positive: bool, cx: &mut Context<Self>) {
        if self.turn.feedback.get(&key) == Some(&positive) {
            self.turn.feedback.remove(&key);
        } else {
            self.turn.feedback.insert(key, positive);
        }
        self.turn.sync_lines();
        cx.notify();
    }

    /// Branch into a new Session at the reply's durable sequence and open it.
    pub(super) fn fork_session(
        &mut self,
        at_seq: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        self.fork_session_id(session_id, at_seq, window, cx);
    }

    /// Fork any listed session, optionally at a sequence, and open the fork.
    pub(super) fn fork_session_id(
        &mut self,
        session_id: String,
        at_seq: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.locked() && self.turn.session.as_ref() == Some(&session_id) {
            return;
        }
        let opened_from = self.turn.session.clone();
        let mut request = json!({ "sessionId": session_id });
        if let Some(seq) = at_seq {
            request["atSeq"] = json!(seq);
        }
        cx.spawn_in(window, async move |this, cx| {
            let result =
                transport::unary::<CreatedSession>("session/fork", json!({ "request": request }))
                    .await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(forked) => {
                    // Another chat opened meanwhile stays; the list shows the fork.
                    if this.turn.session == opened_from {
                        this.open_session(Some(&forked.session_id), window, cx);
                    }
                    this.refresh_sessions(window, cx);
                }
                Err(error) => {
                    log::warn!("session/fork: {error}");
                    this.show_composer_toast(error.into(), window, cx);
                }
            });
        })
        .detach();
    }

    fn session_title(&self) -> SharedString {
        let id = self.turn.session.as_deref();
        id.map(|id| self.title_of_session(id)).unwrap_or_default()
    }

    fn title_of_session(&self, id: &str) -> SharedString {
        self.sessions
            .title_of(id)
            .or_else(|| self.subagents.title_of(id))
            .or_else(|| {
                self.sessions
                    .cwd_of(id)
                    .map(|cwd| workspace_title_of(&cwd))
                    .filter(|title| !title.is_empty())
                    .map(Into::into)
            })
            .unwrap_or_else(|| id.to_owned().into())
    }

    fn preset_label(&self, cx: &App) -> SharedString {
        if self.offers_composer_preset() {
            return SharedString::default();
        }
        let projections = self.turn.projections.borrow();
        let preset = projections
            .agent_preset
            .as_deref()
            .or((!self.presets.current.is_empty()).then_some(self.presets.current.as_str()));
        dsh_client_ui_agent_preset::units::u154a::model::header_label(
            preset,
            &self.presets.options,
            &dsh_client_ui_agent_preset::units::u154a::AgentPresetCopy::new(
                cx.global::<dsh_ui_prelude::Catalog>().locale(),
            ),
        )
        .map(|(label, _)| label.into())
        .unwrap_or_default()
    }

    /// Load the host model catalog used by the model picker.
    /// Choose the session's model through `session/selectModel`, creating the
    /// session first on the New Session screen.
    pub(super) fn select_model(
        &mut self,
        provider: String,
        model: String,
        effort: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.turn.session.clone() else {
            self.turn.pending_model = Some((provider, model, effort));
            self.ensure_composer_session(window, cx);
            return;
        };
        self.turn.selecting_model += 1;
        let claude = provider == super::claude_context::PROVIDER;
        cx.spawn_in(window, async move |this, cx| {
            let mut request =
                json!({ "sessionId": &session_id, "provider": provider, "model": model });
            if let Some(effort) = effort {
                request["reasoningEffort"] = json!(effort);
            }
            let result =
                transport::unary_result::<Value>("session/selectModel", json!({ "request": request }))
                    .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.turn.session.as_ref() != Some(&session_id) {
                    return;
                }
                this.turn.selecting_model = this.turn.selecting_model.saturating_sub(1);
                match result {
                    Ok(_) => {
                        // Claude Code has commands and skills of its own.
                        this.trigger.forget_catalog();
                        this.refresh_projections(window, cx);
                        if claude {
                            this.read_claude_usage(false, window, cx);
                        } else {
                            super::codex::quota::ChipSource::Claude.show(this, false, false, window, cx);
                        }
                        if this.turn.snapshot_ready {
                            this.send_prompt(window, cx);
                        }
                    }
                    Err(error) => {
                        super::effort_slider::clear_pending();
                        let error = super::model_menu::refusal(error, cx);
                        this.turn_failed(error, window, cx);
                    }
                }
                this.sync_composer(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The rows of `self.turn`, and what floats over them.
    fn transcript(
        &mut self,
        content_width: f32,
        column: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (gpui::AnyElement, Vec<gpui::AnyElement>) {
        if self.turn.trim_history(cx) {
            window.request_motion_frame();
        }
        // The rows that a still frame shows again did not leave.
        if !window.still() {
            if self.turn.moving_rows.finish_program_closes() {
                self.turn.derive_rows(Change::Placed);
            }
            self.turn.moving_rows.begin_frame();
        }
        let mut over: Vec<gpui::AnyElement> = self.turn_rail(column, content_width, window, cx).into_iter().collect();
        over.extend(self.to_bottom_button(content_width, column, cx));
        let lines = self.turn.lines.clone();
        let selection = self.turn.selection.clone();
        let selects = selection.is_dragging() || !selection.is_empty();
        let font_size = self.turn.prefs.font_size;
        let session = self.turn.session.clone();
        // A side chat lies on its panel.
        let ground = (!self.embedded()).then(|| cx.theme().palette.alias_bg_base.into());
        let row_hero = cx.weak_entity();
        let count = lines.borrow().len();
        // The rows a sent message adds to the transcript.
        let sent = lines.borrow().iter().rposition(ChatLine::flying);
        let running = lines.borrow().iter().rposition(|line| matches!(line, ChatLine::Live { .. }));
        let above = |line: &usize| flight::pushes() && sent.is_some_and(|sent| sent < *line);
        let end = running.filter(above).unwrap_or(count);
        let row = Rc::new(move |ix: usize, window: &mut Window, cx: &mut App| {
            let lines = lines.borrow();
            let line = lines.get(ix)?;
            Some(chat::render_line(
                line,
                ix,
                ix == 0,
                ix + 1 == lines.len(),
                window.viewport_size().height,
                content_width,
                column,
                font_size,
                ground,
                session.as_deref(),
                row_hero.clone(),
                cx,
            ))
        });
        let added = {
            let row = row.clone();
            move |width, window: &mut Window, cx: &mut App| {
                let space = gpui::size(
                    gpui::AvailableSpace::Definite(width),
                    gpui::AvailableSpace::MinContent,
                );
                let rows = (sent?..end).filter_map(|ix| row(ix, window, cx));
                let rows: Vec<_> = rows.collect();
                let heights = rows.into_iter().map(|mut row| row.layout_as_root(space, window, cx).height);
                Some(heights.fold(px(0.0), |sum, height| sum + height))
            }
        };
        let seats = self.turn.lines.clone();
        let moving = self.turn.moving_rows.clone();
        let rows = move |ix: usize, window: &mut Window, cx: &mut App| {
            moving.take_moving();
            let Some(row) = row(ix, window, cx) else {
                return div().into_any_element();
            };
            if moving.take_moving() {
                window.request_frame_here();
            }
            let row = super::selection::without_labels(seats.borrow().get(ix), row);
            let row = gpui::selectable_row(&selection, ix, row).into_any_element();
            let lines = seats.borrow();
            let Some((line, key)) = lines.get(ix).filter(|line| !line.flying())
                .and_then(|line| Some((line, line.key()?))) else { return row };
            let direct = matches!(line, ChatLine::Summary { members, expanded: true, .. }
                if moving.children_moving(&members[super::steps::mounted_members(key, members.len())]));
            moving.seat_following(key, row, column, direct)
        };
        let list = list(self.turn.list.clone(), move |ix, window, cx| rows(ix, window, cx))
            .pb(self.turn.rail.landing_room);
        // A selection reads where its text is from the rows as they paint.
        let list = match selects {
            true => list,
            false => list.keep_items(super::stamp((
                chat::rows_stamp(content_width, column, font_size),
                self.mention_view.revision(self.turn.session.as_deref()),
                super::app_chips::revision(cx),
            ))),
        };
        let list =
            flight::glide(self.turn.list.clone(), list.size_full().into_any_element(), added);
        (list, over)
    }

    pub(super) fn conversation(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // Before the panel, which follows the page that this picture shows.
        let page = self.tab_page(window, cx);
        let panel = self.session_panel_frame(window);
        // The header jobs pill reads this roster, so it follows the open
        // session whether or not the panel is shown (oracle `JobListAction`
        // calls `watchRows(sessionId)` on mount).
        self.sync_jobs(true, window, cx);
        self.sync_computer_apps(window, cx);
        self.sync_subagents(cx);
        self.sync_streamed(window, cx);
        self.settle_transcript(window);
        let environment_overlay = self.environment_overlay(window, cx);
        let chat_page = page.page == super::tab_change::Page::Chat;
        let visible = chat_page
            && (panel.is_some() || environment_overlay.is_some());
        self.environment_visibility(visible, false, cx);
        let (inset, opacity) = panel.map_or((0.0, 0.0), |(inset, _, opacity)| (inset, opacity));
        crate::diagnostics::set_session_panel_frame(inset, opacity);
        let column = self.column_width(window);
        // The bar caps its card at the column it was last given. A refresh
        // made while the window was resizing can leave it a width the window
        // no longer has, and nothing refreshes it until the next event; the
        // card then stays that narrow. Give it the column drawn now.
        let (given, narrow) = self.composer.read(cx).laid_out_for();
        if (given - column).abs() > 0.5 || narrow != self.narrow_frame() {
            // Animations move the column a little each frame; a jump this
            // large is a width left over from a resize.
            if (given - column).abs() > 100.0 {
                eprintln!("DSH composer: column {given:.0} -> {column:.0} at draw");
            }
            self.sync_composer(window, cx);
        }
        self.fit_text(window, cx);
        let (clearance, gutter) = self.seat_clearance();
        let width = self.card_width(window) + 2.0 * clearance;
        let content_width = self.content_width(window);
        let shown = self.transcript_shows(window);
        let chatting = chat_page && !page.leaving;
        if chatting && !matches!(shown, Shown::Left(_)) {
            self.load_older_near_top(false, window, cx);
            if matches!(shown, Shown::Open(..)) {
                self.check_older_after_layout(window, cx);
            }
        }
        let scrollbar = (chat_page && matches!(shown, Shown::Open(..))).then(|| self.transcript_scrollbar(cx));
        let drawn = match shown {
            _ if !chat_page => None,
            Shown::Waiting(_) => None,
            Shown::Left(_) => self.with_left(|hero| Some(hero.transcript(content_width, column - inset, window, cx))),
            Shown::Open(..) => Some(self.transcript(content_width, column - inset, window, cx)),
        };
        let (rows, over) = drawn.unzip();
        let transcript = super::switching::place(shown, rows, cx);
        let over = over.unwrap_or_default().into_iter().map(move |over| super::switching::over(shown, over));
        let crumbs = self.subagent_crumbs(cx);
        let title = self.session_title();
        let preset = self.preset_label(cx);
        let titles = self.turn.session.as_deref().map(|id| self.subagents.ancestry(id)).unwrap_or_default();
        // The title row names a subagent after the conversations it belongs to.
        let titles: Vec<SharedString> = titles.iter()
            .filter(|id| self.turn.session.as_deref() != Some(id.as_str()))
            .map(|id| self.title_of_session(id))
            .chain([title.clone()])
            .collect();
        let activity = self.activity_pills(column, &titles, &preset, window, cx);
        let counted = activity.is_some();
        // A question or approval takes the composer seat; Live View then
        // shows only its toolbar so the card and the transcript keep room.
        let takeover = self.takeover(window, cx);
        let asking = takeover.is_some();
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        let (live_view, typing_into_view) =
            (self.live_view_row(asking, window, cx), self.typing_into_view(window, cx));
        #[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
        let (live_view, typing_into_view) = (None::<gpui::AnyElement>, false);
        let theme = cx.theme();
        let p = theme.palette;
        crate::diagnostics::set_card_count("dockedEnvironment", usize::from(panel.is_some()));
        crate::diagnostics::set_assistant_bytes(
            self.turn
                .lines
                .borrow()
                .iter()
                .map(ChatLine::assistant_bytes)
                .sum(),
        );
        if !self.embedded() {
            super::plugin_bridge::conversation_activity(
                self.turn.session.as_deref(),
                self.turn.lines.borrow().len(),
                self.turn.running(),
            );
        }
        let hero = cx.weak_entity();
        let floating = page.page == super::tab_change::Page::Trajectory;
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .when(self.embedded() || !super::uses_shell_background(cx), |body| {
                body.bg(p.alias_bg_base)
            })
            .font_family(theme.typography.text_family.clone())
            .text_color(p.alias_label_primary)
            .children((!self.embedded()).then(|| chat::header(
                format!("header-title-{}", self.turn.session.as_deref().unwrap_or_default()).into(),
                title,
                crumbs,
                self.session_island(cx),
                window.viewport_size().width < px(768.0)
                    || column < chat::PANEL_LABEL_MIN_COLUMN
                    || (counted && column < super::activity_bar::COUNTS_AND_NAME_MIN_COLUMN),
                preset,
                activity,
                self.panels.is_open(),
                column,
                self.trajectory.is_some(),
                self.plugin_view.clone(),
                &self.tab_change.line,
                if self.session_panel_layout(window, true).is_some() {
                    self.session_panel_pinned
                } else {
                    self.header_menu == Some(super::header_menus::HeaderMenu::Panel)
                },
                self.drawer(),
                self.leading_inset(window),
                hero.clone(),
                cx,
            )))
            .children(self.trajectory_page(&page, window, cx))
            .when_some(page.plugin(), |body, id| {
                body.child(
                    // It takes the column's width by stretching: a percentage comes
                    // out as nothing in a narrow window.
                    div().debug_selector(|| "plugin-view".into()).flex_1().min_h_0().child(super::plugin_bridge::surface(
                        format!("view-{id}"),
                        serde_json::json!({ "kind": "slot", "slot": "conversation.view", "only": id }).to_string(),
                    )),
                )
            })
            .when(chat_page, |conversation| {
                conversation.child(page.moved(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .pr(px(inset))
                        .on_scroll_wheel(cx.listener(
                            |hero, event: &gpui::ScrollWheelEvent, window, cx| {
                                let delta = event.delta.pixel_delta(window.line_height()).y;
                                super::wheel::reached_transcript(
                                    event.delta.pixel_delta(window.line_height()),
                                );
                                hero.transcript_wheeled(delta, window, cx);
                            },
                        ))
                        .child(self.selection_layer(cx))
                        .children(super::selection::knobs(&self.turn.selection, cx).map(|knobs| {
                            deferred(knobs).with_priority(1).into_any_element()
                        }))
                        .children(self.quote_action(cx).map(|action| {
                            // Painted after the transcript list so its rows
                            // never draw over the floating button.
                            deferred(action).with_priority(1).into_any_element()
                        }))
                        .children(self.width_handles(column, column - inset, cx))
                        .child(transcript)
                        .children(over)
                        .when_some(panel, |body, (_, width, opacity)| {
                            body.child(self.docked_environment(width, opacity, cx))
                        })
                        .children(environment_overlay),
                ))
            })
            .child(
                div()
                    .w_full()
                    .pr(px(gutter + inset))
                    .when(floating, |seat| {
                        // The ledger runs under the composer and fades out.
                        seat.absolute()
                            .bottom_0()
                            .left_0()
                            .child(page.faded(seat_fade(p.alias_bg_base)))
                    })
                    // Measured while the chat still shows, so that the ledger
                    // is laid out with its clearance from the start.
                    .when(self.trajectory.is_some(), |seat| seat.child(measure_seat(cx.weak_entity())))
                    .child(
                    div()
                        .w_full()
                        .max_w(px(width))
                        .mx_auto()
                        .pb(px(0.0))
                        .relative()
                        .children((live_view.is_some() && dsh_ui_prelude::touch::is()).then(|| self.touch_keyboard.measure_seat()))
                        .children(self.voice_stage(true, cx))
                        .children(self.microphone_notice(cx))
                        // Live View sits over the composer it is steered from.
                        .children(live_view)
                        .map(|seat| match takeover {
                            // The oracle takeover occupies the composer seat.
                            Some(card) => seat.child(card),
                            None if self.subagent_read_only().is_some() => {
                                seat.children(self.subagent_read_only())
                            }
                            None if typing_into_view => seat,
                            None => seat
                                .children(self.composer_dock(window, cx))
                                .child(flight::seat(
                                    self.reference_file_target(cx).into_any_element(),
                                    (!self.embedded()).then_some(flight::Page::Chat),
                                ))
                                .child(self.measure_beside_text(self.above_message_box(), cx)),
                        })
                ),
            )
            .children(scrollbar.map(|scrollbar| page.moved(scrollbar)))
    }
}

/// The oracle scroll body reserves its 2 px margin and 5 px stable scrollbar
/// gutter beside the transcript and the composer seat.
const SCROLL_GUTTER: f32 = 7.0;

/// The space that the transcript's scrollbar takes at the right. A touch screen's
/// bar lies over the edge of the page.
pub(super) fn scroll_gutter() -> f32 {
    dsh_ui_prelude::touch::pick(SCROLL_GUTTER, 0.0)
}

/// The space between the message box and the sides of its column.
pub(super) fn seat_side() -> f32 {
    dsh_ui_prelude::touch::pick(cm::SIDE_CLEARANCE, 8.0)
}

/// The space between the transcript's text and the sides of its column.
pub(super) fn text_side() -> f32 {
    dsh_ui_prelude::touch::pick(cm::SIDE_CLEARANCE + 16.0, 16.0)
}

impl Hero {
    /// Whether the conversation fills a narrow frame of its own: DSH's small
    /// pinned chat. Its seat then takes the side chat's spacing.
    pub(super) fn narrow_frame(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.compact_shrunk();
        #[cfg(not(target_os = "macos"))]
        false
    }

    /// The composer seat's side clearance and the scroll gap it leaves at its
    /// end. A wide column centres the card well inside both; in the small chat
    /// the card fills the column, so the fixed 16px a side and the 7px gap
    /// would squeeze it, the end more than the start. There the seat takes
    /// 8px a side and no gap: the transcript's bar runs in the 8px clearance.
    pub(super) fn seat_clearance(&self) -> (f32, f32) {
        if self.narrow_frame() {
            (dsh_client_ui_conversation::units::u117c::styles::composer::EMBEDDED_SIDE_CLEARANCE, 0.0)
        } else {
            (seat_side(), scroll_gutter())
        }
    }
}

/// Height of the band over which content fades out under the composer.
const SEAT_FADE: f32 = 36.0;

/// Background of a composer seat that floats over its view.
fn seat_fade(base: gpui::Rgba) -> impl IntoElement {
    div()
        .absolute()
        .size_full()
        .top_0()
        .left_0()
        .flex()
        .flex_col()
        .child(div().flex_none().w_full().h(px(SEAT_FADE)).bg(
            gpui::linear_gradient(
                180.0,
                gpui::linear_color_stop(gpui::Rgba { a: 0.0, ..base }, 0.0),
                gpui::linear_color_stop(base, 1.0),
            ),
        ))
        .child(div().flex_1().w_full().bg(base))
}

/// Reports the seat's height so that the view below can scroll clear of it.
fn measure_seat(hero: gpui::WeakEntity<Hero>) -> impl IntoElement {
    gpui::canvas(
        move |bounds, window, cx| {
            let height = f32::from(bounds.size.height);
            window.defer(cx, move |_, cx| {
                let _ = hero.update(cx, |hero, cx| hero.set_trajectory_clearance(height, cx));
            });
        },
        |_, (), _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Sample the browser zone for one outbound prompt, as the oracle's
/// `Intl.DateTimeFormat().resolvedOptions().timeZone` does.
fn resolved_client_time_zone() -> Option<String> {
    Some(crate::platform::system_zone_name()).filter(|zone| !zone.is_empty())
}

/// Toast text of a prompt that never reached the Host: the browser's fetch failure.
fn prompt_transport_text(error: &str) -> String {
    let reason = error
        .split_once("TypeError: ")
        .map_or(error, |(_, rest)| rest.lines().next().unwrap_or(rest));
    format!("client api: session/prompt failed: {reason} (gateway/internal)")
}

const COMPOSER_LEFT: &str = "composer-input-left";
const COMPOSER_RIGHT: &str = "composer-input-right";
const COMPOSER_ACTIVITY: &str = "composer-input-activity";
pub(super) const COMPOSER_DOCK: &str = "composer-input-dock";
/// Surfaces of the composer seats, whose plugins may restyle the composer text.
const COMPOSER_SEATS: [&str; 4] = [COMPOSER_LEFT, COMPOSER_RIGHT, COMPOSER_ACTIVITY, COMPOSER_DOCK];

/// The slots of the message box, whose entries belong to a Session.
const COMPOSER_SLOTS: [&str; 5] = [
    "conversation.input.left",
    "conversation.input.right",
    "conversation.input.activity",
    "conversation.input.dock",
    "conversation.input.overlay",
];

/// The third-party entries of composer tool-row `slot`, in a seat as large as
/// they measure; `None` while no plugin registers there.
fn composer_row_seat(
    id: &'static str,
    slot: &str,
    owner: Value,
    handler: Option<super::plugin_bridge::CallbackHandler>,
) -> Option<gpui::AnyElement> {
    if !super::plugin_bridge::has_slot(slot) {
        return None;
    }
    // A tool-row seat is a standard-control-sized box until its intrinsic
    // measurement arrives; a 1px seed would circularly measure its own clip.
    let (width, height) = super::plugin_bridge::measure(id).unwrap_or((28.0, 28.0));
    let content = json!({ "kind": "slot", "slot": slot, "owner": owner }).to_string();
    let seat = div().flex_none().w(px(width.max(1.0))).h(px(height.max(1.0)));
    Some(match handler {
        Some(handler) => seat
            .child(super::plugin_bridge::surface_with_callbacks(id.to_owned(), content, handler))
            .into_any_element(),
        None => seat
            .child(super::plugin_bridge::surface(id.to_owned(), content))
            .into_any_element(),
    })
}

#[cfg(test)]
mod start_tests {
    use super::*;
    use gpui::{TestAppContext, px, size};

    /// What is typed and sent before the Host has named the folders and chats
    /// stays, and waits for them.
    #[gpui::test]
    fn the_first_message_waits_for_the_lists(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        cx.simulate_resize(size(px(900.0), px(700.0)));
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| chat.focus_composer(window, cx));
        cx.simulate_input("hello");
        assert_eq!(chat.read_with(cx, |chat, _| chat.turn.draft.clone()), "hello");

        cx.simulate_keystrokes("enter");
        let held = |cx: &mut gpui::VisualTestContext| chat.read_with(cx, |chat, _| chat.startup_submit.clone());
        assert_eq!(held(cx), Some(("hello".to_owned(), false)));
        chat.update_in(cx, |chat, window, cx| {
            chat.workspace_baseline_ready = true;
            chat.sessions.baseline_ready = true;
            chat.reconcile_startup_composer(window, cx);
        });
        assert_eq!(held(cx), Some(("hello".to_owned(), false)), "no folder to open a chat in yet");
        assert_eq!(chat.read_with(cx, |chat, _| chat.turn.draft.clone()), "hello", "and it is still in the box");
    }

    /// A long draft on a phone stays where it was typed when the keyboard closes.
    #[gpui::test]
    fn closing_the_keyboard_does_not_move_a_long_draft(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        dsh_ui_prelude::touch::set(true);
        let page = |cx: &mut gpui::VisualTestContext, height: f32| {
            cx.simulate_resize(size(px(393.0), px(height)));
            cx.run_until_parked();
            cx.debug_bounds("start-message-box").expect("the start page")
        };
        let empty = page(cx, 740.0);
        page(cx, 412.0);
        chat.update_in(cx, |chat, window, cx| chat.focus_composer(window, cx));
        cx.simulate_input(&"a long prompt for the agent ".repeat(30));
        let typed = page(cx, 413.0);
        assert!(typed.size.height > empty.size.height, "the box grew: {typed:?} {empty:?}");
        assert_eq!(page(cx, 740.0), typed);

        // Without a draft the box is in the middle of the page again.
        cx.simulate_keystrokes("cmd-a backspace");
        assert_eq!(chat.read_with(cx, |chat, _| chat.turn.draft.clone()), "");
        assert_eq!(page(cx, 739.0).size, empty.size);
        assert_eq!(page(cx, 740.0), empty);
        dsh_ui_prelude::touch::set(false);
    }

    /// The message box asks in the interface language, also after it changes.
    #[gpui::test]
    fn the_message_box_speaks_the_interface_language(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        chat.update_in(cx, |chat, window, cx| {
            let view = json!({"ns": "locale", "revision": 1, "value": {"preference": "de"}});
            chat.adopt_settings_view(&view, window, cx);
            assert_eq!(Hero::composer_props(700.0, cx).language, "de");
        });
    }

    /// The card is as high as a suggestion that takes more than one line, and
    /// keeps its height when a short one comes.
    #[gpui::test]
    fn the_message_box_grows_with_a_long_suggestion(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        dsh_ui_prelude::touch::set(true);
        cx.simulate_resize(size(px(393.0), px(740.0)));
        let mut card = |text: &str| {
            chat.update_in(cx, |chat, window, cx| {
                chat.turn.session = Some("chat".to_owned());
                chat.turn.opening = true;
                chat.prompt_suggestions.remove("chat");
                if !text.is_empty() {
                    chat.prompt_suggestions.insert("chat".to_owned(), text.to_owned());
                }
                chat.sync_composer(window, cx);
                cx.notify();
            });
            cx.run_until_parked();
            // A new suggestion grows the box; this looks at it at rest.
            let rest = gpui::Instant::now() + std::time::Duration::from_secs(2);
            gpui::at_test_frame(rest, || {
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear();
                })
            });
            let card = cx.debug_bounds("composer-card").expect("a message box");
            let send = cx.debug_bounds("composer-primary").expect("its button");
            assert!(send.bottom() < card.bottom(), "{text:?}: {send:?} in {card:?}");
            card.size.height
        };
        let short = card("Run the tests");
        assert_eq!(card(""), short);
        let long = "and again on the staging copy, ";
        let (three, five) = (card(&long.repeat(3)), card(&long.repeat(5)));
        assert!(short < three && three < five, "{short:?} {three:?} {five:?}");
        assert_eq!(card("Run the tests"), short);
        dsh_ui_prelude::touch::set(false);
    }
}

#[cfg(test)]
mod model_save_regression {
    use super::*;

    #[derive(Clone, Copy)]
    enum Setting {
        Teamwork,
        Ultracode,
    }

    impl Setting {
        fn start(
            self, chat: &mut Hero, session: &str, enabled: bool, window: &mut Window, cx: &mut Context<Hero>,
        ) -> u64 {
            match self {
                Self::Teamwork => chat.save_team(session.to_owned(), enabled, false, window, cx),
                Self::Ultracode => chat.save_ultracode(session.to_owned(), enabled, window, cx),
            }
            self.changes(chat).in_flight(session).expect("a save was started")
        }

        fn finish(
            self, chat: &mut Hero, session: &str, version: u64, result: Result<(), String>,
            window: &mut Window, cx: &mut Context<Hero>,
        ) {
            match self {
                Self::Teamwork => chat.finish_team_save(session, version, false, result, window, cx),
                Self::Ultracode => chat.finish_ultracode_save(session, version, result, window, cx),
            }
        }

        fn changes(self, chat: &Hero) -> &super::super::model_menu::ToggleChanges {
            match self {
                Self::Teamwork => &chat.team_changes,
                Self::Ultracode => &chat.ultracode_changes,
            }
        }
    }

    fn chat_fixture(cx: &mut gpui::TestAppContext) -> (gpui::Entity<Hero>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        cx.add_window_view(|window, cx| Hero::new(window, cx))
    }

    fn exercise_two_chats(setting: Setting, cx: &mut gpui::TestAppContext) {
        let (chat, cx) = chat_fixture(cx);
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("a".into());
            chat.turn.snapshot_ready = true;
            let a = setting.start(chat, "a", true, window, cx);
            chat.open_session(Some("b"), window, cx);
            assert_eq!(chat.turn.session.as_deref(), Some("b"));
            chat.turn.snapshot_ready = true;
            chat.turn.queued = Some("B's first message".into());
            chat.send_queued_prompt(window, cx);
            assert!(chat.turn.queued.is_none(), "A's save must not hold back B's message");
            assert!(matches!(chat.turn.submission_phase, InputPhase::Sending));
            chat.submission_failed("fixture: finish the first transport attempt");

            assert_eq!(setting.changes(chat).target("b"), None);
            let b = setting.start(chat, "b", false, window, cx);
            chat.turn.queued = Some("B's own queued message".into());
            chat.send_queued_prompt(window, cx);
            assert!(chat.turn.queued.is_some(), "B waits for its own save");
            setting.finish(chat, "a", a, Ok(()), window, cx);
            assert_eq!(chat.turn.queued.as_deref(), Some("B's own queued message"));
            assert_eq!(setting.changes(chat).target("b"), Some(false));
            chat.open_session(Some("a"), window, cx);
            assert_eq!(chat.turn.session.as_deref(), Some("b"), "the waiting send cannot be left behind");
            setting.finish(chat, "b", b, Ok(()), window, cx);
            assert!(chat.turn.queued.is_none(), "B sends once its save is acknowledged");
            let request = chat.turn.opening_request.clone().expect("B started a request");
            chat.send_queued_prompt(window, cx);
            assert_eq!(chat.turn.opening_request.as_ref(), Some(&request));
            chat.submission_failed("fixture: finish B's transport attempt");
            chat.open_session(Some("a"), window, cx);
            assert_eq!(chat.turn.session.as_deref(), Some("a"));
            assert_eq!(setting.changes(chat).target("a"), Some(true), "A keeps its new value until read");
        });
    }

    #[gpui::test]
    fn a_teamwork_save_is_local_to_its_chat(cx: &mut gpui::TestAppContext) {
        exercise_two_chats(Setting::Teamwork, cx);
    }

    #[gpui::test]
    fn an_ultracode_save_is_local_to_its_chat(cx: &mut gpui::TestAppContext) {
        exercise_two_chats(Setting::Ultracode, cx);
    }

    #[gpui::test]
    fn a_failed_setting_save_leaves_the_message_in_its_own_draft(cx: &mut gpui::TestAppContext) {
        let (chat, cx) = chat_fixture(cx);
        chat.update_in(cx, |chat, window, cx| {
            for (session, setting) in [("a", Setting::Teamwork), ("c", Setting::Ultracode)] {
                chat.turn = Turn::new();
                chat.turn.session = Some(session.into());
                chat.turn.snapshot_ready = true;
                chat.turn.draft = "wait for this setting".into();
                let version = setting.start(chat, session, true, window, cx);
                chat.submit_text("wait for this setting", false, window, cx);
                chat.open_session(Some("b"), window, cx);
                assert_eq!(chat.turn.session.as_deref(), Some(session), "an unaccepted message stays put");
                setting.finish(chat, session, version, Err("fixture refused the save".into()), window, cx);
                assert!(matches!(chat.turn.submission_phase, InputPhase::Plain), "do not send under the old value");
                assert!(chat.turn.queued.is_none() && chat.turn.unaccepted.is_none());
                assert_eq!(chat.turn.draft, "wait for this setting");
                assert_eq!(setting.changes(chat).target(session), None, "roll back the toggle");
            }
        });
    }
}

#[cfg(test)]
mod plugin_chat_tests {
    use super::*;
    use gpui::{AppContext as _, TestAppContext, px, size};

    fn entry(slot: &str) -> crate::app::plugin_bridge::SlotEntry {
        crate::app::plugin_bridge::SlotEntry {
            slot: slot.to_owned(),
            id: Some("mine".to_owned()),
            ..Default::default()
        }
    }

    /// The new chat gets its Session early for a plugin in the message box,
    /// once, and not for plugins elsewhere.
    #[gpui::test]
    fn a_plugin_in_the_message_box_opens_the_new_chat_early(cx: &mut TestAppContext) {
        use crate::platform::plugin_bridge::{PRETEND_FULL_CLIENT, pretend_catalog};
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(size(px(900.0), px(700.0)));
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            chat.open_chat_for_plugins(window, cx);
            pretend_catalog(vec![entry("settings.section"), entry("conversation.chat.assistant-actions")]);
            chat.open_chat_for_plugins(window, cx);
            assert!(!chat.turn.has_or_awaits_session());

            // The original's page is about to take the window and opens its own.
            PRETEND_FULL_CLIENT.set(true);
            pretend_catalog(vec![entry("conversation.input.right")]);
            chat.open_chat_for_plugins(window, cx);
            assert!(!chat.turn.has_or_awaits_session());

            PRETEND_FULL_CLIENT.set(false);
            chat.open_chat_for_plugins(window, cx);
            assert!(chat.turn.has_or_awaits_session());

            // A Host that refused is not asked again for the same new chat.
            (chat.turn.creating, chat.turn.create_when_ready) = (false, false);
            chat.open_chat_for_plugins(window, cx);
            assert!(!chat.turn.has_or_awaits_session());
            pretend_catalog(Vec::new());
        });
    }
}

#[cfg(test)]
mod reconnect_tests {
    use super::*;
    use gpui::{TestAppContext, px, size};

    #[gpui::test]
    fn a_long_chat_caps_saved_result_text_even_inside_one_running_turn(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            for many_turns in [false, true] {
                let mut chat = Turn::new();
                let mut seq = 0u64;
                let mut input = 0;
                let text = "fixture result only search word \n".repeat(8192);
                let mut feed = |chat: &mut Turn, kind: &str, data: Value| {
                    let event = json!({"type": kind, "seq": seq, "time": seq, "surfaceOp": "append", "data": data});
                    seq += 1;
                    input += event.to_string().len();
                    chat.fold_record(&event);
                };
                for i in 0..800 {
                    let turn = if many_turns { i / 10 + 1 } else { 1 };
                    if i == 0 || many_turns && i % 10 == 0 {
                        feed(&mut chat, "turn/start", json!({"turn": turn}));
                    }
                    let id = format!("fixture-{i}");
                    feed(&mut chat, "assistant/message", json!({"turn": turn, "message": {"content": [
                        {"type": "tool-call", "id": id, "name": "fixture", "arguments": {}}
                    ]}}));
                    feed(&mut chat, "tool/result", json!({"turn": turn, "message": {
                        "source": {"callId": id}, "content": [{"type": "text", "text": text}]}}));
                    if many_turns && i % 10 == 9 {
                        feed(&mut chat, "turn/end", json!({"turn": turn, "reason": {"kind": "completed"}}));
                    }
                    while chat.trim_history(cx) {}
                }
                assert!(input >= 200 << 20);
                assert_eq!(chat.activity.is_running(), !many_turns);
                assert_eq!(chat.activity.settled_calls().count(), 800);
                assert!(chat.events.iter().any(|entry| entry.replay.is_some()));
                let held: usize = chat.events.iter().map(|event| event.raw.len()).sum();
                assert_eq!(held, chat.history_bytes);
                eprintln!("many turns: {many_turns}; held {held} of {input} event bytes");
                assert!(held <= super::super::history::CHAT_HISTORY_BYTES);
            }
        });
    }

    fn snapshot(kinds: &[&str]) -> Value {
        let records: Vec<_> = (1..)
            .zip(kinds)
            .map(|(seq, kind)| {
                let data = json!({"turn": 1, "reason": {"kind": "completed"}});
                json!({"type": "event", "seq": seq, "time": seq,
                    "event": {"type": kind, "seq": seq, "time": seq, "data": data, "surfaceOp": "append"}})
            })
            .collect();
        json!({"type": "snapshot", "cursor": records.len(), "hasMore": false, "records": records, "projections": {}})
    }

    /// The first composer after a launch reads the draft of the next new
    /// conversation, so one that has a Session but no message saves there too.
    #[gpui::test]
    fn a_draft_belongs_to_a_session_once_the_conversation_started(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            assert_eq!(chat.draft_session(), None);
            chat.turn.session = Some("chat".to_owned());
            assert_eq!(chat.draft_session(), None, "nothing was sent yet");
            chat.receive_session(snapshot(&["turn/start"]), window, cx);
            assert_eq!(chat.draft_session(), Some("chat"));
        });
    }

    /// A chat with many subagents gets far more events than the screen has
    /// frames, and to derive the rows of a long chat takes several frames.
    #[gpui::test]
    fn events_between_two_frames_derive_the_rows_once(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(size(px(900.0), px(700.0)));
        cx.run_until_parked();
        let message = |seq: u64| {
            json!({"type": "event", "seq": seq, "time": seq, "event": {
                "type": "user/message", "seq": seq, "time": seq, "surfaceOp": "append",
                "data": {"id": format!("m{seq}"), "role": "user", "source": {"kind": "user"},
                    "content": [{"type": "text", "text": format!("message {seq}")}]}}})
        };
        let derived = chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("chat".to_owned());
            chat.receive_session(snapshot(&["turn/start"]), window, cx);
            chat.receive_session(message(2), window, cx);
            let before = chat.turn.derived.map(|(at, _)| at);
            for seq in 3..40 {
                chat.receive_session(message(seq), window, cx);
            }
            assert_eq!(chat.turn.derived.map(|(at, _)| at), before, "no frame was drawn");
            before
        });
        cx.run_until_parked();
        chat.update_in(cx, |chat, _, _| {
            assert_eq!(chat.turn.lines.borrow().len(), 38 + 1, "every message has its row, and the turn its line");
            assert_ne!(chat.turn.derived.map(|(at, _)| at), derived);
            assert!(!chat.turn.streamed && !chat.turn.derive_waits);
        });
    }

    #[gpui::test]
    fn reconnect_keeps_loaded_history_and_uses_fresh_overlapping_events(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        let history = |range: std::ops::RangeInclusive<u64>, fresh: bool| {
            let last = *range.end();
            let records: Vec<_> = range.map(|seq| json!({"type": "event", "event": {
                "type": "user/message", "seq": seq, "time": seq, "surfaceOp": "append",
                "data": {"id": format!("m{seq}"), "role": "user", "source": {"kind": "user"},
                    "content": [{"type": "text", "text": format!("message {seq}, fresh: {fresh}")}]}
            }})).collect();
            json!({"type": "snapshot", "cursor": last, "hasMore": fresh, "records": records, "projections": {}})
        };
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("chat".to_owned());
            chat.receive_session(history(1..=12, false), window, cx);
            chat.turn.follow.release();
            chat.turn.list.scroll_to(gpui::ListOffset { item_ix: 1, offset_in_item: px(3.0) });
            let anchor = |chat: &Hero| {
                let top = chat.turn.list.logical_scroll_top();
                let key = chat.turn.lines.borrow()[top.item_ix].key().unwrap().to_owned();
                (key, top.offset_in_item)
            };
            let position = anchor(chat);

            chat.turn.snapshot_ready = false; // The per-chat stream ended; the reader stays here.
            chat.receive_session(history(10..=15, true), window, cx);
            let seqs: Vec<_> = chat.turn.events.iter().filter_map(|saved| saved.seq).collect();
            assert_eq!(seqs, (1..=15).collect::<Vec<_>>(), "keep the loaded prefix, without duplicates");
            assert!(chat.turn.events[9].raw.contains("message 10, fresh: true"));
            assert!(!chat.turn.has_more, "the retained page reached the start of history");
            chat.settle_transcript(window);
            assert_eq!(anchor(chat), position);

            chat.receive_session(history(20..=25, true), window, cx);
            assert_eq!(chat.turn.events.len(), 6, "do not join pages across a gap");
            assert!(chat.turn.has_more);
        });
    }

    #[gpui::test]
    fn follow_extends_the_visible_preview_without_refolding_or_repeating_it(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(Hero::new);
        let record = |seq| json!({"type":"event", "event": {"seq":seq,"time":seq,"type":"user/message",
            "surfaceOp":"append","data":{"id":format!("message-{seq}"),"source":{"kind":"user"},"role":"user",
                "content":[{"type":"text","text":format!("message {seq}")}]}}});
        chat.update_in(cx, |chat, window, cx| {
            chat.show_history_page(json!({"cursor":9,"hasMore":true,"records":[record(8), record(9)]}), cx);
            let first = chat.turn.events[0].raw.clone();
            let before = chat.turn.lines.borrow().len();
            chat.turn.requested_resume = chat.turn.preview_cursor.take();
            assert_eq!(chat.turn.requested_resume, Some(9));
            chat.receive_session(json!({"type":"snapshot","cursor":11,"resumedAfterSeq":9,
                "hasMore":false,"records":[record(10),record(11)],"projections":{}}), window, cx);
            assert_eq!(chat.turn.lines.borrow().len(), before + 2);
            assert!(chat.turn.has_more && chat.turn.snapshot_ready);
            assert!(std::sync::Arc::ptr_eq(&chat.turn.events[0].raw, &first), "the preview was not built again");
            chat.receive_session(record(12), window, cx);
            chat.receive_session(record(12), window, cx);
            assert_eq!(chat.turn.events.iter().filter_map(|row| row.seq).collect::<Vec<_>>(), (8..=12).collect::<Vec<_>>());

            chat.turn.requested_resume = Some(12);
            chat.receive_session(json!({"type":"snapshot","cursor":14,"resumedAfterSeq":12,
                "records":[record(14)],"hasMore":false,"projections":{}}), window, cx);
            assert_eq!(chat.turn.events.last().unwrap().seq, Some(12), "a discontinuous suffix is not added");
        });
    }

    #[gpui::test]
    fn damaged_history_keeps_the_newest_page_and_the_unsent_message(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(Hero::new);
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("chat".into());
            chat.turn.opening = true;
            let newest = json!({"type": "user/message", "seq": 80, "time": 80, "surfaceOp": "append",
                "data": {"id": "newest", "role": "user", "source": {"kind": "user"},
                    "content": [{"type": "text", "text": "The newest message"}]}});
            let page = json!({"records": [{"event": &newest}], "cursor": 80, "hasMore": true});
            chat.show_history_page(page, cx);
            let row_count = chat.turn.lines.borrow().len();
            assert!(row_count > 0, "the preview was drawn");

            let error = "The older log contains a damaged record";
            let toasts = chat.toast_seq;
            chat.follow_ended(error.into(), window, cx);
            assert_eq!(chat.toast_seq, toasts + 1);
            assert!(chat.turn.history_preview && chat.turn.has_more);
            assert_eq!(chat.turn.lines.borrow().len(), row_count);

            let draft = "Keep this if sending is refused";
            chat.turn.draft = draft.into();
            chat.turn.draft_revision += 1;
            // A send waiting on a follow reply. The fixture does not open a Host transport.
            chat.turn.submitted = Some((draft.to_owned(), Vec::new()));
            chat.echo_prompt(draft, cx);
            chat.turn.queued = Some(draft.to_owned());
            chat.sync_composer(window, cx);
            assert!(chat.turn.busy() && chat.turn.unaccepted.is_some());
            chat.follow_ended(error.into(), window, cx);
            assert!(!chat.turn.busy() && !chat.turn.snapshot_ready);
            assert!(chat.turn.unaccepted.is_none() && chat.turn.echoes.is_empty());
            assert_eq!(chat.turn.lines.borrow().len(), row_count);
            assert_eq!(chat.composer.read(cx).editor().read(cx).draft().text(), draft);
        });
    }

    /// Rows that take longer than a frame leave time for everything else, and
    /// still show the last event.
    #[gpui::test]
    fn slow_rows_wait_before_they_are_derived_again(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("chat".to_owned());
            chat.receive_session(snapshot(&["turn/start"]), window, cx);
            let slow = std::time::Duration::from_secs(1);
            chat.turn.derived = Some((gpui::Instant::now(), slow));
            chat.turn.streamed = true;
            chat.sync_streamed(window, cx);
            assert!(chat.turn.streamed && chat.turn.derive_waits, "not yet");
            chat.turn.derived = Some((gpui::Instant::now(), SLOW_DERIVE / 2));
        });
        cx.executor().advance_clock(std::time::Duration::from_secs(5));
        cx.run_until_parked();
        chat.update_in(cx, |chat, _, _| {
            assert!(!chat.turn.streamed && !chat.turn.derive_waits, "the timer asked for a frame");
        });
    }

    /// The connection drops while a Turn runs and the Turn ends meanwhile: the
    /// chat must not go on as running, and the job list stays where it is.
    #[gpui::test]
    fn a_turn_that_ended_while_the_stream_was_away_is_over(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(size(px(900.0), px(700.0)));
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("chat".to_owned());
            chat.receive_session(snapshot(&["turn/start"]), window, cx);
            assert!(chat.turn.running());
            chat.sync_jobs(true, window, cx);
            let jobs = chat.jobs_section().map(|view| view.entity_id());

            chat.mux_lost(window, cx);
            chat.mux_ready(window, cx);
            // Drawing the sidebar takes this mark.
            chat.sessions.overflow_pressed = Some("mark".into());
            chat.receive_session(snapshot(&["turn/start", "turn/end"]), window, cx);
            assert!(!chat.turn.running(), "the Turn is over");
            assert!(chat.sessions.overflow_pressed.is_none(), "the sidebar row stops too");
            chat.sync_jobs(true, window, cx);
            assert_eq!(chat.jobs_section().map(|view| view.entity_id()), jobs);
        });
    }

    /// Speech, the timeline and the files are followed on streams of their own,
    /// which end with the connection. Without a new one the microphone goes on
    /// saying that speech recognition is not ready.
    #[gpui::test]
    fn what_was_followed_is_followed_again_after_the_connection_was_lost(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            let follows = chat.voice.follows();
            chat.mux_ready(window, cx);
            assert_eq!(chat.voice.follows(), follows, "the connection was there all along");
            chat.mux_lost(window, cx);
            chat.mux_ready(window, cx);
            assert_eq!(chat.voice.follows(), follows + 1);
            chat.voice_bundle_changed(false, window, cx);
            let off = chat.voice.follows();
            chat.mux_lost(window, cx);
            chat.mux_ready(window, cx);
            assert_eq!(chat.voice.follows(), off, "the voice bundle is off");
        });
    }

    /// iOS moves the caret in a field of the page's own, which holds the rows
    /// that the message box shows.
    #[gpui::test]
    fn the_keyboard_sees_the_rows_of_the_message_box(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        dsh_ui_prelude::touch::set(true);
        cx.simulate_resize(size(px(393.0), px(740.0)));
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| chat.focus_composer(window, cx));
        cx.run_until_parked();
        let empty = cx.shown_field().expect("the message box");
        assert_eq!((empty.rows.len(), empty.rows[0].text.as_str(), empty.selection), (1, "", 0..0));

        let text = "a long prompt for the agent \u{1F44D} ".repeat(30);
        cx.simulate_input(&text);
        let units = text.encode_utf16().count();
        // The keyboard opens, and the box gets smaller.
        cx.simulate_resize(size(px(393.0), px(412.0)));
        // The box scrolls to the caret with the next frame.
        chat.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let shown = cx.shown_field().expect("the message box");
        assert_eq!(shown.selection, units..units);
        let first = shown.rows.first().unwrap().range.start;
        let last = shown.rows.last().unwrap();
        assert!(first > 0, "the rows scrolled out of the box are left out");
        assert_eq!(last.range.end, units);
        for pair in shown.rows.windows(2) {
            assert!(pair[0].range.end <= pair[1].range.start, "{:?}", shown.rows);
            assert!(pair[1].range.start - pair[0].range.end <= 1, "no text is lost between rows");
        }
        for row in &shown.rows {
            assert_eq!(row.text.encode_utf16().count(), row.range.len());
            assert!(row.width <= shown.width, "{row:?}");
        }
        let bottom = shown.origin.y + shown.row_height * shown.rows.len() as f32;
        assert!(bottom <= px(412.0) + shown.row_height, "on the screen: {bottom:?}");

        assert!(cx.select_in_field(first + 2..first + 2));
        assert_eq!(cx.shown_field().unwrap().selection, first + 2..first + 2);
        cx.simulate_keystrokes("backspace");
        assert_eq!(cx.shown_field().unwrap().selection, first + 1..first + 1);
        dsh_ui_prelude::touch::set(false);
    }
}
