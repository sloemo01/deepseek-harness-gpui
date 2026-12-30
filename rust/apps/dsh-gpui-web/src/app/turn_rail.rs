//! Fixed-pitch navigation for turns and delivered messages at the transcript's
//! start edge.
//!
//! Loaded marks scroll to their row; unloaded marks from the Host outline
//! page in history while their tick pulses. Hovering shows a preview.
//! Overflow scrolls inside the rail, with fades over the scrollable ends, and
//! the active mark recenters only outside the fade-free band while the pointer
//! is elsewhere.

use std::collections::{BTreeMap, HashMap};

use dsh_client_ui_core::chat::format::preview_text;
use dsh_client_ui_core::layout::metrics::motion::cubic_bezier;
use dsh_ui_prelude::{ActiveTheme, Localize, metrics::composer as cm};
use gpui::{
    AnyElement, App, FontWeight, Hsla, IntoElement, MouseButton, ParentElement, Rgba,
    ScrollDelta, SharedString, Styled, WeakEntity, Window, div, prelude::*, px,
};
use dsh_client_ui_core::conversation::browser::{SessionWireEvent, TranscriptProjection, TranscriptRow, TranscriptRowContent, TranscriptRowKind};
use serde::Deserialize;
use serde_json::Value;

use super::{Hero, history::Entry};

/// One `session/events` page.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryPage {
    #[serde(default)]
    records: Vec<Value>,
    #[serde(default)]
    has_more: bool,
    #[serde(default)]
    opening_turn: Option<super::activity::OpeningTurn>,
}

/// Pages waiting for one prepend keep serialized records, not decoded trees.
struct HistoryEntries {
    records: Vec<Entry>,
    opening_turn: Option<super::activity::OpeningTurn>,
}

impl From<HistoryPage> for HistoryEntries {
    fn from(page: HistoryPage) -> Self {
        Self {
            records: page.records.into_iter().map(|event| Entry::new(&event)).collect(),
            opening_turn: page.opening_turn,
        }
    }
}

fn value_seq(event: &Value) -> Option<u64> {
    event.get("seq").and_then(Value::as_u64)
}

fn needs_older_page(empty: bool, measured: bool, scrolled: bool, height: f32, max: f32, offset: f32) -> bool {
    empty || measured && height > 0.0 && max <= 0.5
        || scrolled && height > 0.0 && offset <= height && (offset <= 0.5 || max - offset > 25.0)
}

/// One older `session/events` page before `before`, oldest first, with the
/// Host's `hasMore`. `min_messages` is the oracle turn-window floor: 50 for
/// ordinary paging, 200 per jump page.
async fn fetch_page(
    address: &Value,
    before: u64,
    min_messages: usize,
    known_turn_start: Option<i64>,
) -> Result<HistoryPage, String> {
    use super::super::transport::{UnaryFailure, unary_result_within};
    // An older page of a long Session can exceed the default 1 MiB RPC cap,
    // as the newest page can.
    let mut request = serde_json::json!({
            "address": address,
            "beforeSeq": before,
            "maxMessages": 500,
            "turnWindow": {"minMessages": min_messages, "minTurns": 2},
    });
    if let Some(start) = known_turn_start.filter(|start| *start >= 0 && (*start as u64) < before) {
        request["knownTurnStart"] = start.into();
    }
    let mut page = unary_result_within::<HistoryPage>(
        "session/events",
        serde_json::json!({"request": request}),
        super::composer::HISTORY_PAGE_LIMIT,
    )
    .await
    .map_err(|error| match error {
        UnaryFailure::Transport(message) => message,
        UnaryFailure::Remote(error) => error.to_string(),
    })?
    .ok_or_else(|| "session/events returned no value".to_owned())?;
    page.records = page
        .records
        .into_iter()
        .map(|mut record| record.as_object_mut().and_then(|entry| entry.remove("event")).unwrap_or(record))
        .filter(|event| value_seq(event).is_some_and(|seq| seq < before))
        .collect();
    let after = |event: &Value| value_seq(event)?.checked_add(1);
    if page.records.last().is_some_and(|last| after(last) != Some(before))
        || page.records.windows(2).any(|pair| after(&pair[0]) != value_seq(&pair[1])) {
        return Err("session/events returned a noncontiguous history page".into());
    }
    Ok(page)
}

/// Fixed pitch between neighbouring marks.
const TURN_SPACING: f32 = 10.0;
/// Rail padding above the first mark and below the last one, per end.
const RAIL_INSET: f32 = 6.0;
/// Fade band reserved at a scrollable end.
const FADE: f32 = 24.0;
/// Marks materialized beyond each visible end.
const OVERSCAN: usize = 3;
const MAX_RAIL: f32 = 420.0;
const FRAME_LEFT: f32 = 12.0;
const FRAME_WIDTH: f32 = 28.0;
const TICK_WIDTH: f32 = 20.0;
const LANDING_INSET: f32 = 24.0;
const PREVIEW_WIDTH: f32 = 300.0;
const PREVIEW_HEIGHT: f32 = 100.0;
const PREVIEW_GAP: f32 = 10.0;
const PREVIEW_EDGE: f32 = 8.0;
/// Previews mirror the loaded rail and the host outline bounds.
const PROMPT_PREVIEW_LIMIT: usize = 50;
const RESPONSE_PREVIEW_LIMIT: usize = 120;

/// `.mark::before` transform and background transitions.
const MARK_TRANSITION_MS: f64 = 140.0;
/// `dsh-turn-preview-enter`: 120 ms ease-out.
const PREVIEW_ENTER_MS: f64 = 120.0;
/// `.preview` `top` transition: 140 ms `cubic-bezier(0.2, 0.8, 0.2, 1)`.
const PREVIEW_MOVE_MS: f64 = 140.0;
/// `dsh-turn-mark-busy`: 1 s ease-in-out, infinite.
const BUSY_PULSE_MS: f64 = 1_000.0;
/// Browser smooth scrolling has no CSS duration; this approximates Chromium's.
const SMOOTH_SCROLL_MS: f64 = 300.0;

/// One loaded Turn and the transcript line its mark scrolls to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LoadedTurn {
    pub(super) turn: u32,
    caption: Option<super::activity::TriggerCaption>,
    pub(super) line: usize,
    pub(super) prompt: String,
    pub(super) response: String,
}

impl LoadedTurn {
    /// Bound one loaded Turn's prompt and reply texts as the rail previews them.
    pub(super) fn new(turn: u32, line: usize, prompt: Option<&str>, response: Option<&str>, caption: Option<super::activity::TriggerCaption>) -> Self {
        Self {
            turn,
            caption,
            line,
            prompt: prompt.map_or_else(String::new, |text| {
                preview_text([text], PROMPT_PREVIEW_LIMIT)
            }),
            response: response.map_or_else(String::new, |text| {
                preview_text([text], RESPONSE_PREVIEW_LIMIT)
            }),
        }
    }
}

/// A delivered user row, with its final line position and bounded fallback preview.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct LoadedMessage {
    turn: u32,
    seq: u64,
    line: usize,
    first: bool,
    prompt: String,
    response: String,
}

impl LoadedMessage {
    pub(super) fn line(&self) -> usize { self.line }
}

/// The same marker identity is used for clicks, hover, activity and animation.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct MarkKey {
    turn: u32,
    extra: Option<u64>,
}

impl MarkKey {
    fn turn(turn: u32) -> Self {
        Self { turn, extra: None }
    }

    fn name(self) -> String {
        match self.extra {
            Some(seq) => format!("turn-mark-{}-message-{seq}", self.turn),
            None => format!("turn-mark-{}", self.turn),
        }
    }
}

/// Locate the delivered rows after layout seats retiring work rows. An older
/// Host can only tell us about messages present in this window.
pub(super) fn loaded_messages(
    projection: &TranscriptProjection, lines: &[super::chat::ChatLine], activity: &super::activity::Activity,
) -> Vec<LoadedMessage> {
    let turn = super::chat::ProjectionHead::read(projection, activity).turn;
    loaded_messages_at(&projection.rows, lines, activity, turn, 0)
}

pub(super) fn loaded_messages_at(
    rows: &[TranscriptRow], lines: &[super::chat::ChatLine], activity: &super::activity::Activity,
    leading_turn: Option<u64>, start: usize,
) -> Vec<LoadedMessage> {
    use super::chat::ChatLine;
    let seats: HashMap<_, _> = lines.iter().enumerate().filter_map(|(line, row)| match row {
        ChatLine::User { key, waiting: false, .. } => Some((key.as_str(), start + line)),
        _ => None,
    }).collect();
    let mut messages: Vec<LoadedMessage> = Vec::with_capacity(seats.len());
    let mut turn = leading_turn.and_then(|turn| u32::try_from(turn).ok());
    let mut first = false; // The prefix of a clipped opening may already contain a prompt.
    let mut pending = None::<usize>;
    let mut draft = Vec::new();
    let mut draft_seq = None;
    let settle = |messages: &mut [LoadedMessage], pending: Option<usize>, draft: &mut Vec<&str>| {
        if let Some(at) = pending {
            messages[at].response = preview_text(draft.iter().copied(), RESPONSE_PREVIEW_LIMIT);
        }
        draft.clear();
    };
    for row in rows {
        match (&row.kind, &row.content) {
            (_, TranscriptRowContent::TurnStarted) => {
                turn = row.seq.and_then(|seq| activity.turn_of_start(seq)).and_then(|turn| u32::try_from(turn).ok());
                first = true;
                pending = None;
                draft.clear();
            }
            (_, TranscriptRowContent::TurnFinished) => {
                settle(&mut messages, pending.take(), &mut draft);
                turn = None;
            }
            (TranscriptRowKind::User, TranscriptRowContent::UserMessage { text, .. }) => {
                settle(&mut messages, pending.take(), &mut draft);
                let first = std::mem::take(&mut first);
                if let (Some(turn), Some(seq), Some(&line)) = (turn,
                    row.seq.and_then(|seq| u64::try_from(seq).ok()), seats.get(row.key.as_str()))
                {
                    pending = Some(messages.len());
                    messages.push(LoadedMessage { turn, seq, line, first,
                        prompt: preview_text([text.as_str()], PROMPT_PREVIEW_LIMIT), response: String::new() });
                }
            }
            (TranscriptRowKind::Assistant, TranscriptRowContent::Raw(text))
                if pending.is_some() && row.seq.is_some() && !text.trim().is_empty() =>
            {
                if row.seq != draft_seq {
                    draft.clear();
                    draft_seq = row.seq;
                }
                draft.push(text.as_str());
            }
            _ => {}
        }
    }
    messages
}

/// How a mark reaches its Turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Anchor {
    Loaded { line: usize },
    Unloaded { seq: u64 },
}

/// One rail mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RailItem {
    key: MarkKey,
    input: MarkInput,
    pub(super) prompt: String,
    pub(super) response: String,
    pub(super) anchor: Anchor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkInput {
    /// The delivered row even when this is the first mark of its turn.
    Message(u64),
    Command,
    LegacyPrompt,
    Automatic(Option<super::activity::TriggerCaption>),
}

impl RailItem {
    fn message_seq(&self) -> Option<u64> {
        match self.input { MarkInput::Message(seq) => Some(seq), _ => None }
    }

    fn is_prompt(&self) -> bool { !matches!(self.input, MarkInput::Automatic(_)) }

    fn length_factor(&self, mixed: bool, active: bool) -> f32 {
        if mixed && !active && !self.is_prompt() { 0.5 } else { 1.0 }
    }

    fn preview_title(&self, cx: &App) -> SharedString {
        match self.input {
            MarkInput::Automatic(Some(caption)) => cx.t("chat", caption.key()),
            _ if self.prompt.is_empty() => cx.t_with("chat", "chat.turnNavigation.turn", &[("turn", &self.key.turn.to_string())]),
            _ => self.prompt.clone().into(),
        }
    }
}

fn safe_index(value: &Value) -> Option<u64> {
    let number = value.as_f64()?;
    (number.is_finite()
        && number.fract() == 0.0
        && number >= 0.0
        && number <= 9_007_199_254_740_991.0
        && !(number == 0.0 && number.is_sign_negative()))
    .then_some(number as u64)
}

/// Merge the `turnOutline` projection with the loaded window into the full
/// ladder. Loaded anchors win unless the visible turn has a clipped start.
/// Outline text fills only empty loaded previews.
/// Entries without a valid `turn` or `seq` drop; malformed previews read as
/// empty.
fn merge(
    loaded: &[LoadedTurn], messages: &[LoadedMessage], outline: Option<&Value>, message_outline: Option<&Value>,
    head: Option<ClippedHead>,
) -> Vec<RailItem> {
    let parse = |raw: &Value| {
        let Some(object) = raw.as_object() else {
            return None;
        };
        let Some(turn) = object
            .get("turn")
            .and_then(safe_index)
            .and_then(|turn| u32::try_from(turn).ok())
        else {
            return None;
        };
        let Some(seq) = object.get("seq").and_then(safe_index) else {
            return None;
        };
        let text = |key: &str| {
            object
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Some((turn, seq, text("prompt"), text("response")))
    };
    let mut by_key = BTreeMap::<MarkKey, RailItem>::new();
    for (turn, seq, prompt, response) in outline.and_then(Value::as_array).into_iter().flatten().filter_map(parse) {
        let key = MarkKey::turn(turn);
        let input = if prompt.is_empty() { MarkInput::Automatic(None) } else { MarkInput::LegacyPrompt };
        by_key.insert(key, RailItem { key, input, prompt, response, anchor: Anchor::Unloaded { seq } });
    }
    for item in loaded {
        let key = MarkKey::turn(item.turn);
        let outline = by_key.get(&key);
        let hidden_start = head.filter(|head| head.turn == item.turn).and_then(|head| {
            head.start_seq.or_else(|| outline.and_then(|item| match item.anchor {
                Anchor::Unloaded { seq } if seq < head.first_seq => Some(seq),
                _ => None,
            }))
        });
        let fill = |own: &str, other: Option<&String>| {
            if own.is_empty() {
                other.cloned().unwrap_or_default()
            } else {
                own.to_owned()
            }
        };
        let prompt = fill(&item.prompt, outline.map(|entry| &entry.prompt));
        let input = if prompt.is_empty() { MarkInput::Automatic(item.caption) } else { MarkInput::LegacyPrompt };
        let merged = RailItem {
            key,
            input,
            prompt,
            response: fill(&item.response, outline.map(|entry| &entry.response)),
            anchor: hidden_start.map_or(Anchor::Loaded { line: item.line }, |seq| Anchor::Unloaded { seq }),
        };
        by_key.insert(key, merged);
    }

    let mut delivered = BTreeMap::new();
    for item in messages {
        delivered.insert((item.turn, item.seq),
            (item.first, item.prompt.clone(), item.response.clone(), Anchor::Loaded { line: item.line }));
    }
    for raw in message_outline.and_then(Value::as_array).into_iter().flatten() {
        let Some((turn, seq, prompt, response)) = parse(raw) else { continue; };
        if raw["trigger"].is_object() || raw["command"] == true {
            let key = MarkKey::turn(turn);
            let existing = by_key.remove(&key);
            let input = if raw["command"] == true {
                MarkInput::Command
            } else {
                let caption = super::activity::TriggerCaption::outline(&raw["trigger"])
                    .or_else(|| existing.as_ref().and_then(|item| match item.input {
                        MarkInput::Automatic(caption) => caption,
                        _ => None,
                    }));
                MarkInput::Automatic(caption)
            };
            let (anchor, response) = match existing {
                Some(old) => (old.anchor, if response.is_empty() { old.response } else { response }),
                None => (Anchor::Unloaded { seq }, response),
            };
            by_key.insert(key, RailItem { key, input, prompt, response, anchor });
            continue;
        }
        let at = (turn, seq);
        let loaded = delivered.get(&at);
        let anchor = loaded.map_or(Anchor::Unloaded { seq }, |item| item.3);
        let response = if response.is_empty() && let Some(item) = loaded { item.2.clone() } else { response };
        // A newly delivered row can settle a preview ahead of the last Host
        // snapshot. Never borrow another prompt for an image-only message.
        delivered.insert(at, (true, prompt, response, anchor));
    }
    let mut preceding_turn = None;
    for ((turn, seq), (can_replace_turn, prompt, response, anchor)) in delivered {
        let base = MarkKey::turn(turn);
        let first = preceding_turn.replace(turn) != Some(turn);
        let prior = by_key.get(&base);
        let key = if first && (prior.is_none() || can_replace_turn && prior.is_some_and(|item| item.input != MarkInput::Command)) {
            base
        } else {
            MarkKey { turn, extra: Some(seq) }
        };
        by_key.insert(key, RailItem { key, input: MarkInput::Message(seq), prompt, response, anchor });
    }
    by_key.into_values().collect()
}

fn mark_start(index: usize) -> f32 {
    RAIL_INSET - TURN_SPACING / 2.0 + index as f32 * TURN_SPACING
}

fn total_size(count: usize) -> f32 {
    if count == 0 {
        0.0
    } else {
        mark_start(count - 1) + TURN_SPACING + RAIL_INSET - TURN_SPACING / 2.0
    }
}

fn mark_center(index: usize) -> f32 {
    mark_start(index) + TURN_SPACING / 2.0
}

/// Visible indexes plus the overscan on each end.
fn materialized(count: usize, scroll_top: f32, height: f32) -> std::ops::Range<usize> {
    let first = ((scroll_top - TURN_SPACING * OVERSCAN as f32) / TURN_SPACING)
        .floor()
        .max(0.0) as usize;
    let last = ((scroll_top + height + TURN_SPACING * OVERSCAN as f32) / TURN_SPACING).ceil()
        as usize;
    first.min(count)..last.min(count)
}

/// Scroll top that centers `index`, or `None` when `if_needed` and its
/// center already lies in the fade-free band.
fn center_target(index: usize, count: usize, scroll_top: f32, height: f32, if_needed: bool) -> Option<f32> {
    if index >= count || height <= 0.0 {
        return None;
    }
    let center = mark_center(index);
    if if_needed && center >= scroll_top + FADE && center <= scroll_top + height - FADE {
        return None;
    }
    let max = (total_size(count) - height).max(0.0);
    let target = (center - height / 2.0).clamp(0.0, max);
    (target != scroll_top).then_some(target)
}

/// A mark's resting tick: `scaleX`, background and opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    scale: f32,
    color: Hsla,
    opacity: f32,
}

#[derive(Clone, Copy, Debug)]
struct ScrollMotion {
    from: f32,
    to: f32,
    start: f64,
}

#[derive(Clone, Copy, Debug)]
struct MarkMotion {
    from: Look,
    to: Look,
    start: f64,
}

/// Per-session rail state.
/// The drawn window starts inside this turn, not at its navigation target.
#[derive(Clone, Copy)]
struct ClippedHead {
    turn: u32,
    first_seq: u64,
    start_seq: Option<u64>,
}

#[derive(Default)]
pub(super) struct TurnRail {
    pub(super) items: Vec<RailItem>,
    turn_outline: Option<Value>,
    message_outline: Option<Value>,
    outline_seq: Option<i64>,
    head: Option<ClippedHead>,
    has_prompts: bool,
    scroll_top: f32,
    height: f32,
    placed: bool,
    scroll: Option<ScrollMotion>,
    pointer_inside: bool,
    preview: Option<MarkKey>,
    /// When the preview mounted, and where its `top` moves from.
    preview_enter: f64,
    preview_top: Option<(f32, f32, f64)>,
    follow: Option<(usize, usize, f32)>,
    marks: HashMap<MarkKey, MarkMotion>,
    /// Turn whose jump is still paging history in; its tick pulses.
    busy: Option<MarkKey>,
    /// An older history page is in flight.
    loading_older: bool,
    /// This page's layout was checked for filling a short viewport.
    pub(super) checked_fill: bool,
    /// The last older page failed; the reader's next scroll asks again.
    pub(super) older_failed: bool,
    /// The reader wheeled the transcript since the session opened; only then
    /// does nearing the top page older history.
    pub(super) reader_scrolled: bool,
    /// Only a new reading gesture can expand the local projection cache.
    pub(super) local_page_requested: bool,
    /// Frames still to draw after a landing, so the active Turn is read from
    /// the list's laid-out position rather than the previous frame's.
    settle: u8,
    /// Last landing line, for diagnostics.
    landed: Option<usize>,
    /// The landing's 24 px inset is still to be applied.
    inset_pending: bool,
    /// Temporary room after the last row when a jump puts a short tail at the top.
    pub(super) landing_room: gpui::Pixels,
}

impl TurnRail {
    #[cfg(test)]
    pub(super) fn fixture_scroll(&self) -> (f32, f32) {
        (self.scroll_top, self.max_scroll())
    }

    /// The follow and unary baselines may arrive in either order. Keep the
    /// previews with the rail, not in the cache of recently opened chats.
    pub(super) fn read_outlines(&mut self, seq: Option<i64>, values: &mut Value) {
        if seq < self.outline_seq { return; }
        let Some(values) = values.as_object_mut() else { return };
        self.outline_seq = seq;
        self.turn_outline = values.remove("turnOutline");
        self.message_outline = values.remove("messageOutline");
    }

    pub(super) fn sync_loaded(&mut self, turns: &[LoadedTurn], messages: &[LoadedMessage]) {
        self.items = merge(turns, messages, self.turn_outline.as_ref(), self.message_outline.as_ref(), self.head);
        self.has_prompts = self.items.iter().any(RailItem::is_prompt);
    }

    pub(super) fn set_clipped_head(&mut self, turn: Option<u64>, projection: &TranscriptProjection, activity: &super::activity::Activity) {
        self.head = turn.and_then(|turn| {
            let first_seq = projection.rows.iter().find_map(|row| row.seq).and_then(|seq| u64::try_from(seq).ok())?;
            Some(ClippedHead {
                turn: u32::try_from(turn).ok()?,
                first_seq,
                start_seq: activity.start_seq(turn).and_then(|seq| u64::try_from(seq).ok()).filter(|seq| *seq < first_seq),
            })
        });
    }

    fn preceding_mark(&self) -> Option<MarkKey> {
        let head = self.head?;
        self.items.iter().rev().find_map(|item| match item.anchor {
            Anchor::Unloaded { seq } if item.key.turn == head.turn && seq < head.first_seq => Some(item.key),
            _ => None,
        })
    }

    /// Reads of the feed this chat followed before never report back.
    pub(super) fn forget_reads(&mut self) {
        self.loading_older = false;
        self.checked_fill = false;
        self.busy = None;
    }

    fn max_scroll(&self) -> f32 {
        (total_size(self.items.len()) - self.height).max(0.0)
    }

    fn scroll_at(&mut self, now: f64) -> (f32, bool) {
        let Some(motion) = self.scroll else {
            return (self.scroll_top, false);
        };
        let t = ((now - motion.start) / SMOOTH_SCROLL_MS).clamp(0.0, 1.0) as f32;
        let value = motion.from + (motion.to - motion.from) * cubic_bezier((0.42, 0.0, 0.58, 1.0), t);
        self.scroll_top = value;
        if t >= 1.0 {
            self.scroll = None;
            (value, false)
        } else {
            (value, true)
        }
    }

    fn scroll_to(&mut self, target: f32, smooth: bool, now: f64) {
        let target = target.clamp(0.0, self.max_scroll());
        if smooth && !super::motion::reduced() {
            self.scroll = Some(ScrollMotion {
                from: self.scroll_top,
                to: target,
                start: now,
            });
        } else {
            self.scroll = None;
            self.scroll_top = target;
        }
    }

    /// Recenter the active mark outside the fade-free band, instantly after a
    /// count or height change, smoothly otherwise.
    fn follow_active(&mut self, active: Option<MarkKey>, now: f64) {
        if self.height <= 0.0 {
            self.follow = None;
            return;
        }
        let Some(index) = active.and_then(|turn| self.index_of(turn)) else {
            return;
        };
        if !self.placed {
            // First placement centers the active mark unconditionally.
            self.placed = true;
            let center = mark_center(index);
            self.scroll_top = (center - self.height / 2.0).clamp(0.0, self.max_scroll());
            self.follow = Some((index, self.items.len(), self.height));
            return;
        }
        if self.pointer_inside {
            return;
        }
        let key = (index, self.items.len(), self.height);
        if self.follow == Some(key) {
            return;
        }
        let smooth = self
            .follow
            .is_some_and(|(_, count, height)| count == key.1 && height == key.2);
        self.follow = Some(key);
        if let Some(target) =
            center_target(index, self.items.len(), self.scroll_top, self.height, true)
        {
            self.scroll_to(target, smooth, now);
        }
    }

    fn index_of(&self, key: MarkKey) -> Option<usize> {
        self.items.binary_search_by_key(&key, |item| item.key).ok()
    }

    fn item(&self, key: MarkKey) -> Option<&RailItem> {
        self.index_of(key).and_then(|at| self.items.get(at))
    }

    fn landing_for(&self, key: MarkKey, seq: Option<u64>) -> Option<usize> {
        self.items.iter().filter(|item| match seq {
            Some(seq) => item.key.turn == key.turn && item.message_seq() == Some(seq),
            None => item.key == key,
        }).find_map(|item| match item.anchor {
            Anchor::Loaded { line } => Some(line),
            Anchor::Unloaded { .. } => None,
        })
    }

    /// Advance one mark's tick toward `to`, restarting its 140 ms transition
    /// whenever the resting look changes.
    fn look_at(&mut self, key: MarkKey, to: Look, now: f64) -> (Look, bool) {
        let entry = self.marks.entry(key).or_insert(MarkMotion {
            from: to,
            to,
            start: now - MARK_TRANSITION_MS,
        });
        if entry.to != to {
            let current = interpolate(entry, now);
            *entry = MarkMotion {
                from: current,
                to,
                start: now,
            };
        }
        let look = interpolate(entry, now);
        (look, now - entry.start < MARK_TRANSITION_MS)
    }
}

fn ease(t: f32) -> f32 {
    cubic_bezier((0.25, 0.1, 0.25, 1.0), t)
}

fn interpolate(motion: &MarkMotion, now: f64) -> Look {
    let t = ((now - motion.start) / MARK_TRANSITION_MS).clamp(0.0, 1.0) as f32;
    if super::motion::reduced() || t >= 1.0 {
        return motion.to;
    }
    let e = ease(t);
    let mix = |a: f32, b: f32| a + (b - a) * e;
    let from = Rgba::from(motion.from.color);
    let to = Rgba::from(motion.to.color);
    Look {
        scale: mix(motion.from.scale, motion.to.scale),
        color: Rgba {
            r: mix(from.r, to.r),
            g: mix(from.g, to.g),
            b: mix(from.b, to.b),
            a: mix(from.a, to.a),
        }
        .into(),
        // Opacity is not in the transition list; it switches at once.
        opacity: motion.to.opacity,
    }
}

fn busy_opacity(now: f64) -> f32 {
    // 0%, 100% → 1; 50% → 0.35; each half eased with `ease-in-out`.
    let phase = (now % BUSY_PULSE_MS) / BUSY_PULSE_MS;
    let (local, from, to) = if phase < 0.5 {
        (phase * 2.0, 1.0, 0.35)
    } else {
        ((phase - 0.5) * 2.0, 0.35, 1.0)
    };
    let e = cubic_bezier((0.42, 0.0, 0.58, 1.0), local as f32);
    from + (to - from) * e
}

/// Whether the rail has room beside the transcript at this width.
fn fits(column: f32, text: f32, main: bool) -> bool {
    // The main chat also has a handle for resizing the text column.
    (column - text) / 2.0 >= if main { 74.0 } else { 48.0 }
}

fn preview_size(
    column: f32,
    frame_top: f32,
    transcript: gpui::Bounds<gpui::Pixels>,
    window: gpui::Size<gpui::Pixels>,
) -> gpui::Size<gpui::Pixels> {
    let left = FRAME_LEFT + FRAME_WIDTH + PREVIEW_GAP;
    let room = f32::from(window.width - transcript.origin.x).min(column);
    let width = (room - left - PREVIEW_EDGE).clamp(0.0, PREVIEW_WIDTH);
    let bottom = window.height.min(transcript.bottom());
    let height = (f32::from(bottom - transcript.top()) - frame_top).clamp(0.0, PREVIEW_HEIGHT);
    gpui::size(px(width), px(height))
}

impl Hero {
    /// The last loaded mark near the floor, otherwise the mark of the last
    /// row starting above the reading line
    /// (`min(96px, 20%)` below the viewport top).
    fn active_turn(&self) -> Option<MarkKey> {
        let list = &self.turn.list;
        let loaded = self
            .turn
            .rail
            .items
            .iter()
            .filter_map(|item| match item.anchor {
                Anchor::Loaded { line } => Some((item.key, line)),
                Anchor::Unloaded { .. } => None,
            });
        let max = f32::from(list.max_offset_for_scrollbar().height);
        let offset = -f32::from(list.scroll_px_offset_for_scrollbar().y);
        if (max - offset).abs() <= 25.0 {
            return loaded.max_by_key(|(_, line)| *line).map(|(mark, _)| mark)
                .or_else(|| self.turn.rail.preceding_mark());
        }
        let viewport = list.viewport_bounds();
        let height = f32::from(viewport.size.height);
        let line_y = f32::from(viewport.top()) + (96.0_f32).min(height * 0.2);
        let top = list.logical_scroll_top().item_ix;
        let mut reading = top;
        let mut ix = top;
        while let Some(bounds) = list.bounds_for_item(ix) {
            if f32::from(bounds.top()) > line_y {
                break;
            }
            reading = ix;
            ix += 1;
        }
        loaded
            .clone()
            .filter(|(_, line)| *line <= reading)
            .max_by_key(|(_, line)| *line)
            .map(|(mark, _)| mark)
            .or_else(|| self.turn.rail.preceding_mark())
            .or_else(|| loaded.min_by_key(|(_, line)| *line).map(|(mark, _)| mark))
    }

    /// Scroll a loaded Turn's first row 24 px below the transcript top.
    pub(super) fn land_on_line(&mut self, line: usize) {
        self.turn.follow.release();
        self.turn.list.scroll_to(gpui::ListOffset {
            item_ix: line,
            offset_in_item: px(0.0),
        });
        // The inset waits until the row is laid out: rows above an unmeasured
        // row have no height yet, so an early offset lands on the wrong row.
        self.turn.rail.landing_room = self.turn.list.viewport_bounds().size.height;
        self.turn.rail.inset_pending = true;
        self.turn.rail.settle = 3;
        self.turn.rail.landed = Some(line);
    }

    /// Release a running jump and its pulse; a late page is then ignored.
    pub(super) fn cancel_jump(&mut self) {
        self.turn.jump_generation += 1;
        self.turn.rail.busy = None;
    }

    /// Page backwards to the existing mark's sequence and land on its row.
    fn jump_to_unloaded(
        &mut self,
        key: MarkKey,
        seq: u64,
        message_seq: Option<u64>,
        mut fetch: impl AsyncFnMut(&Value, u64, Option<i64>) -> Result<HistoryPage, String> + 'static,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        self.cancel_jump();
        let first_seq = self.window_first_seq();
        if first_seq.is_some_and(|first| first <= seq) {
            if i64::try_from(seq).ok().is_some_and(|seq| {
                self.turn.events.iter().any(|entry| entry.seq == Some(seq))
            }) {
                self.restore_local_for_reader();
                self.finish_jump(key, message_seq);
            }
            cx.notify();
            return;
        }
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let generation = self.turn.jump_generation;
        let follow = self.turn.follow_generation;
        self.turn.rail.busy = Some(key);
        let has_more = self.turn.has_more;
        let address = self.subagents.wire_address(&session);
        let known = self.known_turn_start();
        cx.spawn_in(window, async move |owner, cx| {
            let mut pages = Vec::new();
            let mut before = first_seq;
            let mut more = has_more;
            while more && before.is_some_and(|before| before > seq) {
                let result = fetch(&address, before.unwrap_or_default(), known).await;
                let stale = owner
                    .read_with(cx, |hero, _| {
                        hero.turn.jump_generation != generation
                            || hero.turn.follow_generation != follow
                    })
                    .unwrap_or(true);
                if stale {
                    return;
                }
                let page = match result {
                    Ok(page) => page,
                    Err(error) => {
                        log::warn!(
                            "session/events before {}: {error}",
                            before.unwrap_or_default()
                        );
                        break;
                    }
                };
                more = page.has_more;
                // An empty page that still claims more history ends the
                // loop instead of spinning it.
                let Some(first) = page.records.first().and_then(value_seq) else {
                    break;
                };
                before = Some(first);
                pages.push(HistoryEntries::from(page));
            }
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.turn.jump_generation != generation || hero.turn.follow_generation != follow {
                    return;
                }
                if hero.window_first_seq() != first_seq {
                    hero.turn.rail.busy = None;
                    cx.notify();
                    return;
                }
                if before.is_some_and(|before| before <= seq) && !pages.is_empty() {
                    hero.prepend_keeping_place(|hero| { hero.prepend_jump(pages, more); });
                    hero.load_changes(window, cx);
                    hero.finish_jump(key, message_seq);
                } else {
                    hero.turn.rail.busy = None;
                }
                hero.sync_composer(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn finish_jump(&mut self, key: MarkKey, seq: Option<u64>) {
        self.turn.rail.busy = None;
        if let Some(line) = self.turn.rail.landing_for(key, seq) {
            self.land_on_line(line);
        }
    }

    /// Check the measured list once per page, including the first one.
    pub(super) fn check_older_after_layout(&mut self, window: &Window, cx: &mut gpui::Context<Self>) {
        let local = self.turn.rail.local_page_requested && self.turn.transcript.dropped()
            && !self.turn.follow.is_following();
        if (!self.turn.has_more && !local) || !self.turn.snapshot_ready || self.turn.rail.loading_older
            || self.turn.rail.older_failed || self.turn.rail.checked_fill
        {
            return;
        }
        self.turn.rail.checked_fill = true;
        let follow = self.turn.follow_generation;
        let owner = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = owner.update(cx, |hero, cx| {
                if hero.turn.follow_generation == follow {
                    hero.load_older_near_top(true, window, cx);
                }
            });
        });
    }

    /// Fill a short first screen, or page as the reader approaches the top.
    pub(super) fn load_older_near_top(&mut self, measured: bool, window: &Window, cx: &mut gpui::Context<Self>) {
        let local = self.turn.rail.local_page_requested && self.turn.transcript.dropped()
            && !self.turn.follow.is_following();
        if (!local && (!self.turn.has_more || self.turn.rail.older_failed))
            || self.turn.rail.loading_older
            || self.turn.rail.busy.is_some()
            || !self.turn.can_page_history()
        {
            return;
        }
        let list = &self.turn.list;
        let height = f32::from(list.viewport_bounds().size.height);
        let offset = -f32::from(list.scroll_px_offset_for_scrollbar().y);
        let max = f32::from(list.max_offset_for_scrollbar().height);
        if !needs_older_page(!self.turn.has_rows(), measured, self.turn.rail.reader_scrolled, height, max, offset) {
            return;
        }
        if local {
            self.restore_local_for_reader();
            cx.notify();
            return;
        }
        let (Some(session), Some(before)) = (self.turn.session.clone(), self.window_first_seq())
        else {
            return;
        };
        self.turn.rail.loading_older = true;
        let follow = self.turn.follow_generation;
        let jump = self.turn.jump_generation;
        let address = self.subagents.wire_address(&session);
        let known = self.known_turn_start();
        cx.spawn_in(window, async move |owner, cx| {
            let result = fetch_page(&address, before, 50, known).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.turn.follow_generation != follow {
                    return;
                }
                hero.turn.rail.loading_older = false;
                // A jump started meanwhile owns the next prepend.
                if hero.turn.jump_generation != jump || hero.window_first_seq() != Some(before) {
                    cx.notify();
                    return;
                }
                let page = match result {
                    Ok(page) => page,
                    Err(error) => {
                        log::warn!("session/events before {before}: {error}");
                        hero.turn.rail.older_failed = true;
                        return;
                    }
                };
                if page.records.is_empty() {
                    hero.turn.has_more = false;
                } else {
                    hero.prepend_keeping_place(|hero| hero.prepend_history(page.records, page.has_more, page.opening_turn));
                    hero.load_changes(window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn prepend_keeping_place(&mut self, prepend: impl FnOnce(&mut Self)) {
        let anchor = self.turn.list.logical_scroll_top();
        let before_lines = self.turn.lines.borrow().len();
        let position = self.turn.follow.position(&self.turn.list, &self.turn.lines.borrow());
        prepend(self);
        if !self.turn.follow.is_following() {
            let lines = self.turn.lines.borrow();
            let added = lines.len().saturating_sub(before_lines);
            self.turn.list.scroll_to(position.and_then(|position| position.find(&lines)).unwrap_or(gpui::ListOffset {
                item_ix: anchor.item_ix + added,
                offset_in_item: anchor.offset_in_item,
            }));
        }
    }

    fn window_first_seq(&self) -> Option<u64> {
        self.turn.events.iter().find_map(|entry| entry.seq.and_then(|seq| u64::try_from(seq).ok()))
    }

    fn known_turn_start(&self) -> Option<i64> {
        self.turn.opening_turn.as_ref().filter(|opening| opening.can_clip_usage()).map(|opening| opening.start_seq)
    }

    fn prepend_jump(&mut self, mut pages: Vec<HistoryEntries>, more: bool) -> bool {
        let Some(oldest) = pages.last_mut() else { return false };
        self.turn.remember_local_budget();
        let opening = oldest.opening_turn.take();
        let older = pages.into_iter().rev().flat_map(|page| page.records).collect();
        self.prepend_entries(older, more, opening);
        true
    }

    /// Fold an older history page ahead of the loaded window.
    pub(super) fn prepend_history(
        &mut self, older: Vec<Value>, has_more: bool, opening_turn: Option<super::activity::OpeningTurn>,
    ) {
        let entries = HistoryEntries::from(HistoryPage { records: older, has_more, opening_turn });
        self.prepend_entries(entries.records, has_more, entries.opening_turn);
    }

    fn prepend_entries(
        &mut self, mut older: Vec<Entry>, has_more: bool, opening_turn: Option<super::activity::OpeningTurn>,
    ) {
        self.turn.has_more = has_more;
        self.turn.rail.checked_fill = false;
        let previous = self.turn.opening_turn.take();
        self.turn.opening_turn = older.first().and_then(|first| first.seq).and_then(|seq| {
            opening_turn.filter(|opening| opening.accepts_first_seq(seq))
                .or_else(|| previous.and_then(|opening| opening.before(seq)))
        });
        self.prepend_projected_history(&older);
        self.turn.history_bytes += older.iter().map(|entry| entry.raw.len()).sum::<usize>();
        older.append(&mut self.turn.events);
        self.turn.events = older;
        let cwd = self
            .turn
            .session
            .as_deref()
            .and_then(|id| self.sessions.cwd_of(id));
        self.turn.activity.clear();
        self.turn.activity.set_cwd(cwd);
        self.turn.activity.seed_history(self.turn.opening_turn.as_ref());
        for saved in &self.turn.events {
            if let Ok(event) = serde_json::from_str::<Value>(&saved.raw) {
                saved.fold(&event, &mut self.turn.activity);
            }
        }
        self.turn.activity.refresh_inbox_times();
        self.turn.sync_lines();
    }

    /// Reopen rows from still-loaded records without refolding session state.
    fn restore_local_rows(&mut self) {
        self.turn.remember_local_budget();
        self.prepend_projected_history(&[]);
        self.turn.sync_lines();
    }

    pub(super) fn restore_local_for_reader(&mut self) -> bool {
        if !self.turn.transcript.dropped() {
            return false;
        }
        self.turn.rail.local_page_requested = false;
        self.prepend_keeping_place(|hero| hero.restore_local_rows());
        true
    }

    fn prepend_projected_history(&mut self, older: &[Entry]) {
        let dropped = self.turn.transcript.dropped();
        let first = self.turn.transcript.rows.iter().find_map(|row| row.seq);
        if dropped {
            self.turn.transcript.reopen_dropped();
        }
        let rebuild = self.turn.events.iter().take_while(|entry| {
            dropped && first.is_none_or(|first| entry.seq.is_none_or(|seq| seq < first))
        });
        self.turn.transcript.prepend_events(older.iter().chain(rebuild)
            .filter_map(|entry| serde_json::from_str::<SessionWireEvent>(&entry.raw).ok()));
    }

    /// Activate one mark: a loaded Turn scrolls; an unloaded one pages
    /// history through its sequence first.
    fn navigate_turn(&mut self, key: MarkKey, window: &mut Window, cx: &mut gpui::Context<Self>) {
        self.navigate_turn_with(key, async |address, before, known| fetch_page(address, before, 200, known).await, window, cx);
    }

    fn navigate_turn_with(
        &mut self, key: MarkKey,
        fetch: impl AsyncFnMut(&Value, u64, Option<i64>) -> Result<HistoryPage, String> + 'static,
        window: &mut Window, cx: &mut gpui::Context<Self>,
    ) {
        let Some(item) = self.turn.rail.item(key).cloned() else {
            return;
        };
        match item.anchor {
            Anchor::Loaded { line } => {
                self.cancel_jump();
                self.land_on_line(line);
            }
            Anchor::Unloaded { seq } => self.jump_to_unloaded(key, seq, item.message_seq(), fetch, window, cx),
        }
        cx.notify();
    }

    /// The rail over the transcript, when at least two marks fit beside the text.
    pub(super) fn turn_rail(
        &mut self,
        column: f32,
        content_width: f32,
        window: &Window,
        cx: &mut gpui::Context<Self>,
    ) -> Option<AnyElement> {
        let viewport = self.turn.list.viewport_bounds();
        let band = f32::from(viewport.size.height);
        if self.turn.rail.inset_pending
            && let Some(line) = self.turn.rail.landed
            && let Some(target) = self.turn.list.bounds_for_item(line)
        {
            let list = &self.turn.list;
            self.turn.rail.inset_pending = false;
            self.turn.rail.landing_room = list.item_count().checked_sub(1)
                .and_then(|last| list.bounds_for_item(last))
                .map_or(px(0.0), |last| (viewport.size.height - px(LANDING_INSET) - (last.bottom() - target.top())).max(px(0.0)));
            let inset = px(LANDING_INSET);
            list.scroll_to(gpui::ListOffset { item_ix: line, offset_in_item: px(0.0) });
            list.scroll_by(-inset);
            if let Some(target) = list.bounds_for_item(line) {
                let visible = target.top() - viewport.top();
                let top = list.logical_scroll_top();
                if visible < inset && top.item_ix == 0 && top.offset_in_item == px(0.0) {
                    list.scroll_to(gpui::ListOffset { item_ix: 0, offset_in_item: visible - inset });
                }
            }
            self.turn.rail.settle = self.turn.rail.settle.max(2);
        }
        if self.turn.rail.inset_pending {
            window.request_motion_frame();
        }
        if self.turn.rail.items.len() < 2 || !fits(column, content_width, !self.embedded()) || band <= 0.0 {
            crate::diagnostics::set_turn_rail(|| serde_json::json!({
                "hidden": true,
                "count": self.turn.rail.items.len(),
            }));
            self.turn.rail.height = 0.0;
            self.turn.rail.follow = None;
            self.turn.rail.pointer_inside = false;
            self.turn.rail.preview = None;
            self.turn.rail.preview_top = None;
            return None;
        }
        let now = crate::platform::date_now();
        let count = self.turn.rail.items.len();
        let max_height = (band - 64.0).max(0.0).min(MAX_RAIL);
        let height = total_size(count).min(max_height);
        if height <= 0.0 {
            return None;
        }
        self.turn.rail.height = height;
        if self.turn.rail.settle > 0 {
            self.turn.rail.settle -= 1;
            window.request_motion_frame();
        }
        let active = self.active_turn();
        self.turn.rail.follow_active(active, now);
        let (scroll_top, mut moving) = self.turn.rail.scroll_at(now);
        let scroll_top = scroll_top.clamp(0.0, self.turn.rail.max_scroll());
        self.turn.rail.scroll_top = scroll_top;
        let fade_top = scroll_top > 1.0;
        let fade_bottom = scroll_top < total_size(count) - height - 1.0;
        let reduced = super::motion::reduced();

        let p = cx.theme().palette;
        let resting = |unloaded: bool, preview: bool, active: bool| -> Look {
            if active {
                Look { scale: 1.0, color: p.alias_label_primary.into(), opacity: 1.0 }
            } else if preview {
                Look { scale: 0.9, color: p.alias_label_tertiary.into(), opacity: 1.0 }
            } else if unloaded {
                Look { scale: 0.4, color: p.alias_border_l4.into(), opacity: 0.6 }
            } else {
                Look { scale: 0.6, color: p.alias_border_l4.into(), opacity: 1.0 }
            }
        };
        let preview_turn = self.turn.rail.preview;
        let busy_turn = self.turn.rail.busy;
        let range = materialized(count, scroll_top, height);
        let hero = cx.weak_entity();
        let mut marks = Vec::with_capacity(range.len());
        for index in range {
            let item = &self.turn.rail.items[index];
            let key = item.key;
            let is_active = active == Some(key);
            let mut look = resting(
                matches!(item.anchor, Anchor::Unloaded { .. }),
                !is_active && preview_turn == Some(key),
                is_active,
            );
            look.scale *= item.length_factor(self.turn.rail.has_prompts, is_active);
            let (look, transitioning) = self.turn.rail.look_at(key, look, now);
            moving |= transitioning;
            let busy = busy_turn == Some(key) && !reduced;
            moving |= busy;
            let top = mark_start(index) - scroll_top;
            let center = top + TURN_SPACING / 2.0;
            let mut opacity = look.opacity * if busy { busy_opacity(now) } else { 1.0 };
            if fade_top && center < FADE {
                opacity *= (center / FADE).clamp(0.0, 1.0);
            }
            if fade_bottom && center > height - FADE {
                opacity *= ((height - center) / FADE).clamp(0.0, 1.0);
            }
            marks.push(mark(key, top, look, opacity, hero.clone()));
        }
        // The merge already keeps the outline sorted by mark identity.
        let items = &self.turn.rail.items;
        self.turn.rail.marks.retain(|key, _| items.binary_search_by_key(key, |item| item.key).is_ok());

        let frame_top = band / 2.0 - height / 2.0;
        let size = preview_size(column, frame_top, viewport, window.viewport_size());
        let preview = preview_turn
            .filter(|_| size.width > px(0.0) && size.height > px(0.0))
            .and_then(|turn| self.turn.rail.index_of(turn))
            .filter(|index| materialized(count, scroll_top, height).contains(index))
            .map(|index| {
                let item = self.turn.rail.items[index].clone();
                let center = mark_center(index) - scroll_top;
                let card_height = f32::from(size.height);
                let max_top = (height - card_height).max(0.0);
                let target = (center - card_height / 2.0).clamp(0.0, max_top);
                let rail = &mut self.turn.rail;
                let top = match rail.preview_top {
                    Some((from, to, start)) if to == target || reduced => {
                        if reduced {
                            target
                        } else {
                            let t = ((now - start) / PREVIEW_MOVE_MS).clamp(0.0, 1.0) as f32;
                            from + (to - from) * cubic_bezier((0.2, 0.8, 0.2, 1.0), t)
                        }
                    }
                    Some((from, to, start)) => {
                        let t = ((now - start) / PREVIEW_MOVE_MS).clamp(0.0, 1.0) as f32;
                        let current = from + (to - from) * cubic_bezier((0.2, 0.8, 0.2, 1.0), t);
                        rail.preview_top = Some((current, target, now));
                        current
                    }
                    None => {
                        rail.preview_top = Some((target, target, now));
                        target
                    }
                };
                if let Some((_, to, start)) = rail.preview_top
                    && (top - to).abs() > f32::EPSILON
                    && now - start < PREVIEW_MOVE_MS
                {
                    moving = true;
                }
                let entered = if reduced {
                    1.0
                } else {
                    let t = ((now - rail.preview_enter) / PREVIEW_ENTER_MS).clamp(0.0, 1.0) as f32;
                    if t < 1.0 {
                        moving = true;
                    }
                    cubic_bezier((0.0, 0.0, 0.58, 1.0), t)
                };
                preview_card(&item, top.clamp(0.0, max_top), size, entered, cx)
            });
        if moving {
            window.request_motion_frame();
        }
        crate::diagnostics::set_turn_rail(|| {
            let origin = self.turn.list.viewport_bounds().origin;
            let (origin_x, origin_y) = (f32::from(origin.x), f32::from(origin.y));
            serde_json::json!({
                "frame": [origin_x + FRAME_LEFT, origin_y + frame_top, FRAME_WIDTH, height],
                "scrollTop": scroll_top,
                "topLine": self.turn.list.logical_scroll_top().item_ix,
                "lines": self.turn.lines.borrow().len(),
                "landed": self.turn.rail.landed,
                "hasMore": self.turn.has_more,
                "firstSeq": self.window_first_seq(),
                "outline": self.turn.rail.turn_outline.as_ref().and_then(Value::as_array).map(Vec::len),
                "active": active.map(|mark| mark.turn),
                "preview": preview_turn.map(|mark| mark.turn),
                "busy": busy_turn.map(|mark| mark.turn),
                "activeMessageSeq": active.and_then(|mark| self.turn.rail.item(mark)).and_then(RailItem::message_seq),
                "marks": self.turn.rail.items.iter().enumerate().map(|(index, item)| serde_json::json!({
                    "turn": item.key.turn,
                    "messageSeq": item.message_seq(),
                    "loaded": matches!(item.anchor, Anchor::Loaded { .. }),
                    "line": match item.anchor { Anchor::Loaded { line } => Some(line), Anchor::Unloaded { .. } => None },
                    "y": origin_y + frame_top + mark_center(index) - scroll_top,
                })).collect::<Vec<_>>(),
            })
        });
        let hover_hero = cx.weak_entity();
        let wheel_hero = cx.weak_entity();
        Some(
            div()
                .id("turn-rail")
                .debug_selector(|| "conversation-turn-rail".into())
                .absolute()
                .top(px(frame_top))
                .left(px(FRAME_LEFT))
                .w(px(FRAME_WIDTH))
                .h(px(height))
                // The frame owns pointer input over its box: wheel events
                // scroll the rail, never the transcript beneath it.
                .occlude()
                .cursor_pointer()
                .on_hover(move |hovered, _, cx| {
                    let hovered = *hovered;
                    let _ = hover_hero.update(cx, |hero, cx| {
                        hero.turn.rail.pointer_inside = hovered;
                        if !hovered {
                            hero.turn.rail.preview = None;
                            hero.turn.rail.preview_top = None;
                        }
                        cx.notify();
                    });
                })
                .on_scroll_wheel_local(move |event, _, cx| {
                    cx.stop_propagation();
                    let delta = match event.delta {
                        ScrollDelta::Pixels(point) => f32::from(point.y),
                        ScrollDelta::Lines(point) => point.y * 20.0,
                    };
                    wheel_hero.update(cx, |hero, _| {
                        let rail = &mut hero.turn.rail;
                        rail.scroll = None;
                        let next = (rail.scroll_top - delta).clamp(0.0, rail.max_scroll());
                        std::mem::replace(&mut rail.scroll_top, next) != next
                    }).unwrap_or(false)
                })
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .overflow_hidden()
                        .children(marks),
                )
                .children(preview)
                .into_any_element(),
        )
    }
}

fn mark(
    key: MarkKey,
    top: f32,
    look: Look,
    opacity: f32,
    hero: WeakEntity<Hero>,
) -> AnyElement {
    let preview_hero = hero.clone();
    div()
        .id(SharedString::from(key.name()))
        .absolute()
        .top(px(top))
        .left_0()
        .right_0()
        .h(px(TURN_SPACING))
        .rounded(px(8.0))
        .debug_selector(move || key.name())
        .on_mouse_move(move |_, _, cx| {
            let _ = preview_hero.update(cx, |hero, cx| {
                let rail = &mut hero.turn.rail;
                if rail.preview != Some(key) {
                    if rail.preview.is_none() {
                        rail.preview_enter = crate::platform::date_now();
                    }
                    rail.preview = Some(key);
                    cx.notify();
                }
            });
        })
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .on_click(move |_, window, cx| {
            let _ = hero.update(cx, |hero, cx| hero.navigate_turn(key, window, cx));
        })
        .child(
            div()
                .absolute()
                .left_0()
                .top(px(TURN_SPACING / 2.0 - 1.0))
                .w(px(TICK_WIDTH * look.scale))
                .h(px(2.0))
                .rounded(px(2.0))
                .bg(look.color)
                .opacity(opacity),
        )
        .into_any_element()
}

fn preview_card(item: &RailItem, top: f32, size: gpui::Size<gpui::Pixels>, entered: f32, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    let prompt = item.preview_title(cx);
    div()
        .absolute()
        .top(px(top))
        .left(px(FRAME_WIDTH + PREVIEW_GAP - 4.0 * (1.0 - entered)))
        .w(size.width)
        .max_h(size.height)
        .overflow_hidden()
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(dsh_ui_prelude::metrics::radius::LG))
        .bg(p.alias_bg_layer_1)
        .shadow(theme.elevation_panel(p.alias_border_l3))
        .text_color(p.alias_label_primary)
        .opacity(entered)
        .debug_selector(|| "turn-preview".to_owned())
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .font_weight(FontWeight::MEDIUM)
                .line_clamp(1)
                .child(prompt),
        )
        .when(!item.response.is_empty(), |card| {
            card.child(
                div()
                    .mt(px(4.0))
                    .text_color(p.alias_label_caption)
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .line_clamp(3)
                    .child(item.response.clone()),
            )
        })
        .into_any_element()
}

#[cfg(test)]
#[path = "turn_rail/message_jump_tests.rs"]
mod message_jump_tests;

#[cfg(test)]
#[path = "turn_rail/run_memory.rs"]
mod run_memory;

#[cfg(test)]
#[path = "turn_rail/reader_tests.rs"]
mod reader_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[gpui::test]
    fn mixed_goal_rounds_keep_short_labels_and_last_replies_across_reopen(cx: &mut gpui::TestAppContext) {
        use dsh_ui_prelude::{Appearance, Catalog, Locale, Theme};
        use super::run_memory::record;

        let mut log = Vec::new();
        let mut outline = Vec::new();
        for turn in 1..=12 {
            let start = log.len();
            let human = turn <= 2;
            log.push(record(start, "turn/start", json!({"turn":turn})));
            log.push(record(start + 1, "user/message", json!({"role":"user","id":format!("user-{turn}"),
                "source":{"kind":if human { "user" } else { "goal" }},
                "content":[{"type":"text","text":if human { "Check the fixture" } else { "Continue the fixture" }}]})));
            for (step, text) in [(1, "Intermediate"), (2, "The last answer")] {
                log.push(record(log.len(), "assistant/message", json!({"turn":turn,"step":step,"stream":[],
                    "message":{"id":format!("reply-{turn}-{step}"),"role":"assistant","source":{"kind":"model"},
                    "content":[{"type":"text","text":text}]}})));
            }
            log.push(record(log.len(), "turn/end", json!({"turn":turn,"reason":{"kind":"completed"}})));
            let bar = if human {
                json!({"turn":turn,"seq":start + 1,"prompt":"Check the fixture","response":"The last answer"})
            } else {
                json!({"turn":turn,"seq":start,"prompt":"","trigger":{"kind":"goal"},"response":"The last answer"})
            };
            outline.push(bar);
        }
        let cursor = log.len() - 1;
        cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
        let (view, cx) = cx.add_window_view(Hero::new);
        cx.simulate_resize(gpui::size(px(1600.0), px(900.0)));
        for cold in [false, true] {
            view.update_in(cx, |hero, window, cx| {
                Theme::init(cx, if cold { Appearance::Light } else { Appearance::Dark });
                hero.turn = super::super::composer::Turn::new();
                let cut = if cold { log.len() - 5 } else { 0 };
                hero.receive_session(json!({"type":"snapshot","cursor":cursor,"hasMore":cold,"records":log[cut..],
                    "projections":{"asOfSeq":cursor,"values":{"messageOutline":outline}}}), window, cx);
                let rail = &hero.turn.rail;
                assert_eq!(rail.items.len(), 12);
                assert!(rail.has_prompts);
                assert_eq!(rail.items.iter().filter(|item| item.is_prompt()).count(), 2);
                assert_eq!(matches!(rail.items[2].anchor, Anchor::Unloaded { .. }), cold);
                for item in &rail.items[2..] {
                    assert_eq!(item.length_factor(true, false), 0.5);
                    assert_eq!(item.length_factor(true, true), 1.0);
                    assert_eq!(item.length_factor(false, false), 1.0);
                    assert_eq!(item.response, "The last answer");
                }
                for locale in Locale::ALL {
                    Catalog::init(cx, locale);
                    let expected = match locale {
                        Locale::En => "Continuing goal", Locale::De => "Weiterführendes Ziel",
                        Locale::Es => "Objetivo continuo", Locale::Fr => "Objectif continu",
                        Locale::Ja => "目標を継続中", Locale::Pt => "Objetivo contínuo",
                        Locale::Ru => "Продолжение работы над целью", Locale::Zh => "继续执行目标",
                    };
                    assert_eq!(rail.items[2].preview_title(cx).as_ref(), expected);
                }
                Catalog::init(cx, Locale::En);
            });
            for _ in 0..3 { cx.update(|window, cx| window.draw(cx).clear()); }
            view.read_with(cx, |hero, _| {
                let rail = &hero.turn.rail;
                // The last round is active, so it keeps its full 20px length.
                assert_eq!(rail.marks[&MarkKey::turn(12)].to.scale, 1.0);
                let rest = if cold { 0.4 } else { 0.6 };
                assert_eq!(rail.marks[&MarkKey::turn(3)].to.scale, rest / 2.0);
                assert_eq!(rail.marks[&MarkKey::turn(2)].to.scale, rest);
            });
        }
        view.update_in(cx, |hero, window, cx| {
            hero.turn = super::super::composer::Turn::new();
            hero.receive_session(json!({"type":"snapshot","cursor":cursor,"hasMore":false,"records":log[10..],
                "projections":{"asOfSeq":cursor,"values":{"messageOutline":outline[2..]}}}), window, cx);
            assert!(!hero.turn.rail.has_prompts);
        });
        for _ in 0..3 { cx.update(|window, cx| window.draw(cx).clear()); }
        view.read_with(cx, |hero, _| assert_eq!(hero.turn.rail.marks[&MarkKey::turn(3)].to.scale, 0.6));
    }

    #[test]
    fn a_command_only_prompt_is_full_length_and_uses_its_turn_anchor() {
        assert!(size_of::<MarkInput>() <= size_of::<Option<u64>>());
        assert!(size_of::<LoadedTurn>() <= 2 * size_of::<usize>() + 2 * size_of::<String>());
        let turn = LoadedTurn::new(2, 7, None, Some("Answered"), Some(super::super::activity::TriggerCaption::Goal));
        let wire = json!([
            {"turn":1,"seq":2,"prompt":"make it faster","response":"Planned"},
            {"turn":2,"seq":6,"prompt":"fix the tests","response":"Answered","command":true},
        ]);
        let lines = merge(&[turn], &[], None, Some(&wire), None);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(RailItem::is_prompt));
        assert_eq!(lines[0].prompt, "make it faster");
        assert_eq!(lines[1].prompt, "fix the tests");
        assert_eq!(lines[1].anchor, Anchor::Loaded { line: 7 });
        assert_eq!(merge(&[], &[], None, Some(&wire), None)[1].anchor, Anchor::Unloaded { seq: 6 });
    }

    #[test]
    fn a_short_opening_pages_without_a_scroll() {
        assert!(needs_older_page(true, false, false, 0.0, 0.0, 0.0));
        assert!(!needs_older_page(false, false, false, 500.0, 0.0, 0.0), "not laid out yet");
        assert!(needs_older_page(false, true, false, 500.0, 0.0, 0.0));
        assert!(!needs_older_page(false, true, false, 500.0, 15.0, 15.0));
        assert!(needs_older_page(false, true, true, 500.0, 15.0, 0.0), "a short scroll still reaches the top");
        assert!(!needs_older_page(false, true, true, 500.0, 530.0, 515.0), "near the floor");
    }

    #[gpui::test]
    fn a_clipped_follow_has_exact_usage_before_and_after_prepending(cx: &mut gpui::TestAppContext) {
        use super::super::chat::ChatLine;
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(Hero::new);
        let event = |seq: i64, kind, data| json!({"type": kind, "seq": seq,
            "time": 3_000 + seq * 1_000, "surfaceOp": "append", "data": data});
        let assistant = |seq, step, content| event(seq, "assistant/message", json!({
            "turn": 4, "step": step, "message": {"content": content},
            "usage": {"inputTokens": 10 * step, "outputTokens": step, "totalTokens": 11 * step}
        }));
        let start = vec![
            event(0, "turn/start", json!({"turn": 4})),
            event(1, "user/message", json!({"turn": 4, "source": {"kind": "user"},
                "content": [{"type": "text", "text": "Read the files"}]})),
            event(2, "step/start", json!({"turn": 4, "step": 1})),
            assistant(3, 1, json!([{"type": "reasoning", "text": "First step"}])),
            event(4, "step/end", json!({"turn": 4, "step": 1})),
            event(5, "step/start", json!({"turn": 4, "step": 2})),
        ];
        let tail = [
            assistant(6, 2, json!([{"type": "text", "text": "Read them."}])),
            event(7, "step/end", json!({"turn": 4, "step": 2})),
            event(8, "turn/end", json!({"turn": 4, "reason": {"kind": "completed"}})),
        ];
        let records: Vec<_> = tail.iter().map(|event| json!({"type": "event", "event": event})).collect();
        let usage: Vec<_> = start.iter().filter(|event| event["type"] != "user/message").collect();
        let snapshot = json!({"type": "snapshot", "cursor": 8, "hasMore": true, "records": records,
            "openingTurn": {"turn": 4, "startSeq": 0, "startedAt": 3_000, "usagePrefix": usage}, "projections": {}});
        chat.update_in(cx, |chat, window, cx| {
            chat.receive_session(snapshot, window, cx);
            let check = |chat: &Hero| {
                assert_eq!(chat.turn.activity.began(4), Some(3_000));
                assert_eq!(chat.turn.activity.duration(4), Some(8_000));
                assert_eq!(chat.turn.activity.usage(4).unwrap().total_tokens, 33);
                assert!(chat.turn.lines.borrow().iter().any(|line| matches!(line,
                    ChatLine::Actions { total_tokens: 33, .. })));
            };
            check(chat);
            assert!(chat.conversing() && !chat.turn.has_no_turns());
            chat.prepend_history(start[3..].to_vec(), true, None);
            check(chat);
            assert_eq!(chat.turn.opening_turn.as_ref().unwrap().start_seq, 0);
            chat.prepend_history(start[..3].to_vec(), false, None);
            check(chat);
            assert_eq!(chat.turn.activity.steps(4).len(), 1);
            assert_eq!(chat.turn.events.iter().filter_map(|entry| entry.seq).collect::<Vec<_>>(),
                (0..=8).collect::<Vec<_>>());
            assert!(chat.turn.opening_turn.is_none() && !chat.turn.has_more);
        });
    }

    use super::super::chat::ChatLine;
    use dsh_client_ui_settings_general::units::u158b::general_controls::TranscriptViewMode;

    const RUNNING_START: i64 = 3_000;
    const CLIPPED_AT: usize = 3;
    const FIRST_CUT: usize = 15;
    const LIVE_CUT: usize = 20;

    fn running_fixture() -> Vec<Value> {
        let mut records = Vec::new();
        let mut event = |kind, surface: bool, data| {
            let seq = records.len() as i64;
            let mut event = json!({"type":kind,"seq":seq,"time":RUNNING_START + seq * 1000,"data":data});
            if surface { event["surfaceOp"] = json!("append"); }
            records.push(event);
        };
        event("turn/start", false, json!({"turn":4}));
        event("user/message", true, json!({"id":"u1","role":"user","source":{"kind":"user"},
            "content":[{"type":"text","text":"Read and update the files"}]}));
        for (step, progress, tool) in [(1, "", "read"), (2, "First update", "write"),
            (3, "Second update", "read"), (4, "Third update", "read")]
        {
            let call = format!("c{step}");
            event("step/start", false, json!({"turn":4,"step":step}));
            let mut content = Vec::new();
            if !progress.is_empty() { content.push(json!({"type":"text","text":progress})); }
            content.push(json!({"type":"tool-call","id":call,"name":tool,
                "arguments":format!("{{\"file_path\":\"file{step}.txt\"}}") }));
            event("assistant/message", true, json!({"turn":4,"step":step,"stream":[],"message":{
                "id":format!("a{step}"),"role":"assistant","source":{"kind":"model","provider":"fixture","model":"fixture"},"content":content}}));
            event("tool/call", false, json!({"turn":4,"step":step,"callId":call,"name":tool,"arguments":"{}"}));
            event("tool/result", true, json!({"turn":4,"step":step,"message":{"id":format!("r{step}"),
                "role":"tool","toolCallId":call,"source":{"kind":"tool","callId":call},
                "content":[{"type":"text","text":format!("Result {step}")}]}}));
            event("step/end", false, json!({"turn":4,"step":step}));
        }
        event("step/start", false, json!({"turn":4,"step":5}));
        event("assistant/message", true, json!({"turn":4,"step":5,"stream":[],
            "message":{"id":"a5","role":"assistant","content":[{"type":"text","text":"Done"}]}}));
        event("step/end", false, json!({"turn":4,"step":5}));
        event("turn/end", false, json!({"turn":4,"reason":{"kind":"completed"}}));
        records
    }

    fn frame(event: &Value) -> Value {
        json!({"type":"event","event":event})
    }

    fn running_snapshot(log: &[Value], first: usize, end: usize, metadata: bool) -> Value {
        let mut snapshot = json!({"type":"snapshot","records":log[first..end].iter().map(frame).collect::<Vec<_>>(),
            "hasMore":first > 0,"cursor":log[end-1]["seq"],"projections":{}});
        if metadata && first > 0 {
            snapshot["openingTurn"] = json!({"turn":4,"startSeq":0,"startedAt":RUNNING_START,"usagePrefix":[]});
        }
        snapshot
    }

    fn init_window(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
    }

    fn running_rows(chat: &Hero) -> Vec<String> {
        let lines = chat.turn.lines.borrow();
        assert_eq!(lines.iter().filter(|line| matches!(line, ChatLine::Live { .. })).count(), 1);
        assert!(matches!(lines.last(), Some(ChatLine::Live { .. })), "the running line follows the work");
        lines.iter().filter_map(|line| match line {
            ChatLine::Step { member, .. } => Some(format!("work at {}", member.step.seq)),
            ChatLine::Summary { history_span: Some((first, last)), .. } => {
                assert_eq!(first, last, "the text on each side separates tool groups");
                Some(format!("work at {first}"))
            }
            ChatLine::Assistant { text, .. } => Some(text.to_string()),
            _ => None,
        }).collect()
    }

    #[gpui::test]
    fn a_run_that_outgrows_its_projection_keeps_visible_work_and_live_status(cx: &mut gpui::TestAppContext) {
        init_window(cx);
        let (view, cx) = cx.add_window_view(Hero::new);
        let log = running_fixture();
        view.update_in(cx, |chat, window, cx| {
            chat.receive_session(running_snapshot(&log, 0, 2, false), window, cx);
            chat.turn.transcript.budget.max_rows = 7;
            for event in &log[2..LIVE_CUT] {
                chat.receive_session(frame(event), window, cx);
            }
            assert!(chat.turn.transcript.dropped());
            assert!(!chat.turn.has_more, "the entire record history is local");
            assert!(chat.turn.running(), "the composer still offers Stop");
            for mode in TranscriptViewMode::ALL {
                chat.turn.prefs.detail = mode;
                chat.turn.sync_lines();
                let lines = chat.turn.lines.borrow();
                let replies: Vec<_> = lines.iter().enumerate().filter_map(|(i, line)| {
                    matches!(line, ChatLine::Assistant { .. }).then_some(i)
                }).collect();
                assert!(replies.len() >= 2, "the projection retains several replies in {mode:?}");
                for pair in replies.windows(2) {
                    assert!(lines[pair[0] + 1..pair[1]].iter().any(|line| {
                        matches!(line, ChatLine::Step { .. } | ChatLine::Summary { .. })
                    }), "visible replies lost their intervening work in {mode:?}");
                }
                assert_eq!(lines.iter().filter(|line| matches!(line, ChatLine::Live { .. })).count(), 1);
                assert!(matches!(lines.last(), Some(ChatLine::Live { .. })));
            }
        });
    }

    #[gpui::test]
    fn approaching_the_top_reopens_clipped_local_rows_without_a_host_page(cx: &mut gpui::TestAppContext) {
        init_window(cx);
        let (view, cx) = cx.add_window_view(Hero::new);
        let log = running_fixture();
        view.update_in(cx, |chat, window, cx| {
            chat.receive_session(running_snapshot(&log, 0, 2, false), window, cx);
            chat.turn.transcript.budget.max_rows = 7;
            for event in &log[2..LIVE_CUT] {
                chat.receive_session(frame(event), window, cx);
            }
            chat.turn.sync_lines();
            assert!(chat.turn.transcript.dropped() && !chat.turn.has_more);
            chat.turn.follow.release();
            chat.turn.list.scroll_to(gpui::ListOffset { item_ix: 0, offset_in_item: px(0.0) });
        });
        cx.update(|window, cx| window.draw(cx).clear());
        view.update_in(cx, |chat, window, cx| {
            chat.turn.rail.reader_scrolled = true;
            chat.turn.rail.local_page_requested = true;
            chat.turn.list.scroll_to(gpui::ListOffset { item_ix: 0, offset_in_item: px(0.0) });
            assert!(chat.turn.list.viewport_bounds().size.height > px(0.0), "the reading viewport is measured");
            let anchor = chat.turn.follow.position(&chat.turn.list, &chat.turn.lines.borrow()).unwrap();
            chat.load_older_near_top(true, window, cx);
            assert!(!chat.turn.rail.loading_older && !chat.turn.has_more);
            assert_eq!(chat.turn.lines.borrow().iter().filter(|line| matches!(line,
                ChatLine::User { text, .. } if text.as_ref() == "Read and update the files")).count(), 1,
                "the first prompt is recoverable from local records");
            assert_eq!(running_rows(chat), ["work at 3", "First update", "work at 8", "Second update",
                "work at 13", "Third update", "work at 18"]);
            assert_eq!(chat.turn.events.len(), LIVE_CUT, "replay doesn't append records");
            let at = |offset: gpui::ListOffset| (offset.item_ix, offset.offset_in_item);
            let landing = anchor.find(&chat.turn.lines.borrow()).unwrap();
            assert_eq!(at(chat.turn.list.logical_scroll_top()), at(landing));
            for event in &log[LIVE_CUT..LIVE_CUT + 2] {
                chat.receive_session(frame(event), window, cx);
            }
            chat.turn.sync_lines();
            assert_eq!(at(chat.turn.list.logical_scroll_top()), at(anchor.find(&chat.turn.lines.borrow()).unwrap()));
            assert!(!chat.turn.transcript.dropped());

            chat.turn.follow.start();
            chat.settle_transcript(window);
            assert_eq!(chat.turn.transcript.budget.max_rows, 7);
            assert!(chat.turn.transcript.rows.len() <= 7 && chat.turn.transcript.dropped());
            assert!(!chat.turn.has_local_read_page());
        });
    }

    #[gpui::test]
    fn the_clipped_head_follows_the_new_turn_not_the_opening_turn(cx: &mut gpui::TestAppContext) {
        init_window(cx);
        let (view, cx) = cx.add_window_view(Hero::new);
        let log = running_fixture();
        let next_turn: Vec<_> = log[..LIVE_CUT].iter().cloned().map(|mut event| {
            event["seq"] = json!(event["seq"].as_u64().unwrap() + log.len() as u64);
            event["time"] = json!(event["time"].as_i64().unwrap() + 50_000);
            if event["data"].get("turn").is_some() {
                event["data"]["turn"] = json!(5);
            }
            if event["type"] == "user/message" {
                event["data"]["id"] = json!("goal-round");
                event["data"]["source"] = json!({"kind":"goal"});
            }
            event
        }).collect();
        view.update_in(cx, |chat, window, cx| {
            chat.receive_session(running_snapshot(&log, CLIPPED_AT, log.len(), true), window, cx);
            assert_eq!(chat.turn.activity.leading_turn(), Some(4));
            chat.turn.transcript.budget.max_rows = 7;
            for event in &next_turn {
                chat.receive_session(frame(event), window, cx);
            }
            chat.turn.sync_lines();
            assert!(chat.turn.transcript.dropped() && chat.turn.running());
            assert_eq!(super::super::chat::ProjectionHead::read(&chat.turn.transcript, &chat.turn.activity).turn, Some(5));
            let work: Vec<_> = running_rows(chat).into_iter().filter_map(|row| {
                row.strip_prefix("work at ").map(|seq| seq.parse::<i64>().unwrap())
            }).collect();
            assert!(!work.is_empty());
            let first = chat.turn.transcript.rows.iter().find_map(|row| row.seq).unwrap();
            assert!(work.iter().all(|seq| *seq >= first && *seq >= log.len() as i64));
        });
    }

    #[gpui::test]
    fn a_clipped_running_turn_keeps_work_between_updates_in_each_view(cx: &mut gpui::TestAppContext) {
        use dsh_client_ui_subagent::units::u156a::{SubagentAddress, SubagentMode};
        init_window(cx);
        let (view, cx) = cx.add_window_view(Hero::new);
        let log = running_fixture();
        for child in [false, true] {
            view.update_in(cx, |chat, window, cx| {
                if child {
                    chat.turn = super::super::composer::Turn::new();
                    chat.turn.session = Some("fixture-child".into());
                    chat.subagents.know(&SubagentAddress { parent_session_id: "fixture-parent".into(),
                        child_session_id: "fixture-child".into(), mode: SubagentMode::Continuable });
                    assert_eq!(chat.subagents.wire_address("fixture-child")["kind"], "subagent");
                } else {
                    chat.turn.session = Some("fixture-parent".into());
                }
                chat.receive_session(running_snapshot(&log, CLIPPED_AT, FIRST_CUT, true), window, cx);
                let before = ["work at 3", "First update", "work at 8", "Second update", "work at 13"];
                assert!(chat.turn.running(), "the button still stops the open turn");
                for mode in TranscriptViewMode::ALL.into_iter().chain([TranscriptViewMode::Detailed]) {
                    chat.turn.prefs.detail = mode;
                    chat.turn.sync_lines();
                    assert_eq!(running_rows(chat), before, "{mode:?}, child={child}");
                    assert!(matches!(chat.turn.lines.borrow().last(), Some(ChatLine::Live { started_at: Some(RUNNING_START), .. })));
                }
                assert_eq!(chat.turn.activity.settled_calls().count(), 2);
                for event in &log[FIRST_CUT..LIVE_CUT] {
                    chat.receive_session(frame(event), window, cx);
                }
                chat.turn.sync_lines();
                let ongoing = ["work at 3", "First update", "work at 8", "Second update", "work at 13", "Third update", "work at 18"];
                assert_eq!(running_rows(chat), ongoing);
                assert_eq!(chat.turn.activity.settled_calls().count(), 3);
                assert_eq!(chat.turn.activity.steps(4).len(), 4, "one turn owns each call");
                chat.turn.snapshot_ready = false; // The transport closed; a later cut overlaps the displayed one.
                chat.receive_session(running_snapshot(&log, 7, LIVE_CUT, true), window, cx);
                assert_eq!(running_rows(chat), ongoing);
                assert!(chat.turn.running());
                assert_eq!(chat.turn.events.iter().filter_map(|record| record.seq).collect::<Vec<_>>(),
                    (CLIPPED_AT as i64..LIVE_CUT as i64).collect::<Vec<_>>());
                if !child {
                    chat.prepend_history(log[1..CLIPPED_AT].to_vec(), true, None);
                    assert_eq!(running_rows(chat), ongoing);
                    chat.prepend_history(log[..1].to_vec(), false, None);
                    assert_eq!(running_rows(chat), ongoing);
                    assert!(chat.turn.opening_turn.is_none());
                }
                for event in &log[LIVE_CUT..] {
                    chat.receive_session(frame(event), window, cx);
                }
                assert!(!chat.turn.running());
                assert!(!chat.turn.lines.borrow().iter().any(|line| matches!(line, ChatLine::Live { .. })));
                assert_eq!(chat.turn.activity.duration(4), Some((log.len() as u64 - 1) * 1_000));
                assert_eq!(chat.turn.activity.settled(), Some(4));
            });
        }
    }

    #[gpui::test]
    fn a_clipped_running_turn_from_an_older_host_still_shows_a_live_row(cx: &mut gpui::TestAppContext) {
        init_window(cx);
        let (view, cx) = cx.add_window_view(Hero::new);
        let log = running_fixture();
        view.update_in(cx, |chat, window, cx| {
            chat.receive_session(running_snapshot(&log, CLIPPED_AT, FIRST_CUT, false), window, cx);
            assert!(chat.turn.running());
            assert_eq!(chat.turn.activity.asked_at(4), None, "the Host did not supply a start time");
            assert_eq!(running_rows(chat), ["work at 3", "First update", "work at 8", "Second update", "work at 13"]);
            assert!(matches!(chat.turn.lines.borrow().last(), Some(ChatLine::Live { started_at: None, .. })));
            assert_eq!(dsh_client_ui_core::chat::browser_transcript::browser_running_status_label(
                None, 10_000, dsh_ui_prelude::Locale::En), "Deep diving");
            chat.prepend_history(log[..CLIPPED_AT].to_vec(), false, None);
            assert_eq!(running_rows(chat), ["work at 3", "First update", "work at 8", "Second update", "work at 13"]);
            assert!(matches!(chat.turn.lines.borrow().last(), Some(ChatLine::Live { started_at: Some(RUNNING_START), .. })));
        });
    }

    #[gpui::test]
    fn progress_notes_are_context_and_assistant_updates_stay_between_work_groups(cx: &mut gpui::TestAppContext) {
        use super::super::activity::StepKind;

        init_window(cx);
        let (view, cx) = cx.add_window_view(Hero::new);
        let log = running_fixture();
        view.update_in(cx, |chat, window, cx| {
            chat.receive_session(running_snapshot(&log, CLIPPED_AT, 8, true), window, cx);
            let event = |seq: i64, kind, data| json!({"type":kind,"seq":seq,"time":RUNNING_START + seq * 1_000,"surfaceOp":"append","data":data});
            let note = |seq, kind| event(seq, "user/message", json!({"id":kind,"role":"user",
                "source":{"kind":kind},"content":[{"type":"text","text":"Internal progress note"}]}));
            chat.receive_session(frame(&note(8, "progress-reminder")), window, cx);
            chat.receive_session(json!({"type":"assistant-stream","frame":{"type":"start",
                "attemptId":"fixture-progress","revision":1,"startedAfterSeq":8,"turn":4,"step":2}}), window, cx);
            chat.receive_session(json!({"type":"assistant-stream","frame":{"type":"chunk",
                "attemptId":"fixture-progress","revision":1,"index":0,"time":12_000,
                "chunk":{"type":"text-delta","index":0,"text":"First update"}}}), window, cx);
            for mode in TranscriptViewMode::ALL {
                chat.turn.prefs.detail = mode;
                chat.turn.sync_lines();
                assert!(chat.turn.lines.borrow().iter().any(|line| matches!(line,
                    ChatLine::Assistant { live: true, text, .. } if text.as_ref() == "First update")), "{mode:?}");
            }
            for original in &log[8..12] {
                let mut shifted = original.clone();
                shifted["seq"] = (original["seq"].as_i64().unwrap() + 1).into();
                chat.receive_session(frame(&shifted), window, cx);
            }
            assert_eq!(chat.turn.activity.asked_at(4), Some(RUNNING_START));
            assert!(chat.turn.activity.trigger(4).is_none(), "the prompt is before the cut, but the note didn't wake this turn");
            for mode in TranscriptViewMode::ALL {
                chat.turn.prefs.detail = mode;
                chat.turn.sync_lines();
                let lines = chat.turn.lines.borrow();
                assert!(!lines.iter().any(|line| matches!(line, ChatLine::User { .. } | ChatLine::Trigger { .. })));
                let visible = lines.iter().filter_map(|line| match line {
                    ChatLine::Summary { kinds, .. } if kinds == &[StepKind::Read] => Some("read"),
                    ChatLine::Summary { kinds, .. } if kinds == &[StepKind::Write] => Some("write"),
                    ChatLine::Step { member, .. } => match member.step.kind {
                        StepKind::Read => Some("read"),
                        StepKind::Write => Some("write"),
                        _ => None,
                    },
                    ChatLine::Assistant { text, .. } => Some(text.as_ref()),
                    _ => None,
                }).collect::<Vec<_>>();
                assert_eq!(visible, ["read", "First update", "write"], "{mode:?}");
            }

            // A commentary-only reply admitted a note for the next step. Until
            // more work arrives there must not be an extra work group.
            let commentary = event(13, "assistant/message", json!({"turn":4,"step":3,
                "message":{"id":"commentary","role":"assistant","content":[{"type":"text","text":"The edit is in"}],
                    "source":{"kind":"model","replayState":{"blocks":[{"type":"text","phase":"commentary"}]}}}}));
            chat.receive_session(frame(&commentary), window, cx);
            chat.receive_session(frame(&note(14, "progress-continuation")), window, cx);
            for mode in TranscriptViewMode::ALL {
                chat.turn.prefs.detail = mode;
                chat.turn.sync_lines();
                let lines = chat.turn.lines.borrow();
                assert_eq!(lines.iter().filter(|line| matches!(line, ChatLine::Summary { .. })).count(),
                    if matches!(mode, TranscriptViewMode::Compact | TranscriptViewMode::Standard) { 2 } else { 0 });
                assert!(lines.iter().any(|line| matches!(line, ChatLine::Step { member, .. }
                    if member.step.seq == 14 && member.step.kind == StepKind::Context)));
                assert!(lines.iter().any(|line| matches!(line, ChatLine::Assistant { text, .. } if text.as_ref() == "The edit is in")));
                assert!(matches!(lines.last(), Some(ChatLine::Live { .. })));
            }
            let done = event(15, "assistant/message", json!({"turn":4,"step":4,"message":{"id":"done","role":"assistant",
                "content":[{"type":"text","text":"Done"}]}}));
            chat.receive_session(frame(&done), window, cx);
            chat.receive_session(frame(&event(16, "turn/end", json!({"turn":4,"reason":{"kind":"completed"}}))), window, cx);
            for mode in TranscriptViewMode::ALL {
                chat.turn.prefs.detail = mode;
                chat.turn.prefs.final_reply_only = true;
                chat.turn.sync_lines();
                let lines = chat.turn.lines.borrow();
                let replies: Vec<_> = lines.iter().filter_map(|line| match line {
                    ChatLine::Assistant { text, .. } => Some(text.as_ref()),
                    _ => None,
                }).collect();
                if mode == TranscriptViewMode::Verbose {
                    assert_eq!(replies, ["First update", "The edit is in", "Done"]);
                } else {
                    assert_eq!(replies, ["Done"], "{mode:?}");
                    assert!(lines.iter().any(|line| matches!(line, ChatLine::Disclosure { expanded: false, .. })));
                }
            }
        });
    }

    #[gpui::test]
    fn delivered_steering_gets_its_own_marks_in_one_running_turn(cx: &mut gpui::TestAppContext) {
        init_window(cx);
        let (view, cx) = cx.add_window_view(Hero::new);
        let log = running_fixture();
        view.update_in(cx, |chat, window, cx| {
            chat.receive_session(running_snapshot(&log, 0, FIRST_CUT, true), window, cx);
            let steer = |id: &str, text: &str| json!({"id":id,"role":"user","source":{"kind":"user"},
                "content":[{"type":"text","text":text}]});
            let batch = [steer("s1", "Check the first file"), steer("s2", "Then check the tests")];
            let event = |seq: i64, kind, data, append: bool| {
                let mut event = json!({"type":kind,"seq":seq,"time":RUNNING_START+seq*1000,"data":data});
                if append { event["surfaceOp"] = json!("append"); }
                frame(&event)
            };
            let deleted = steer("cancelled", "Never deliver this");
            chat.receive_session(event(15, "agent/inbox/spliced", json!({"target":"next-turn","start":0,"removedCount":0,"inserted":[deleted]}), false), window, cx);
            chat.receive_session(event(16, "agent/inbox/spliced", json!({"target":"next-turn","start":0,"removedCount":1,"inserted":[]}), false), window, cx);
            chat.receive_session(event(17, "agent/inbox/spliced", json!({"target":"next-step","start":0,"removedCount":0,"inserted":batch}), false), window, cx);
            chat.turn.sync_lines();
            assert_eq!(chat.turn.rail.items.len(), 1, "waiting rows get no marks");
            chat.receive_session(event(18, "agent/inbox/spliced", json!({"target":"next-step","start":0,"removedCount":2,"inserted":[]}), false), window, cx);
            for (index, input) in batch.into_iter().enumerate() {
                chat.receive_session(event(19 + index as i64, "user/message", input, true), window, cx);
            }
            chat.turn.sync_lines();
            assert_eq!(chat.turn.rail.items.iter().map(|item| item.prompt.as_str()).collect::<Vec<_>>(),
                ["Read and update the files", "Check the first file", "Then check the tests"]);
            for mode in TranscriptViewMode::ALL {
                chat.turn.prefs.detail = mode;
                chat.turn.sync_lines();
                for (turn_key, seq) in [(MarkKey::turn(4), 1), (MarkKey { turn: 4, extra: Some(19) }, 19),
                    (MarkKey { turn: 4, extra: Some(20) }, 20)]
                {
                    chat.navigate_turn(turn_key, window, cx);
                    let line = chat.turn.rail.landed.unwrap();
                    assert!(matches!(&chat.turn.lines.borrow()[line], ChatLine::User { key, .. }
                        if key == &format!("seq:{seq}:0")), "{mode:?}, seq {seq}");
                }
            }
        });
    }

    #[gpui::test]
    fn whole_log_marks_survive_clipping_reopening_and_claude_steering(cx: &mut gpui::TestAppContext) {
        use super::super::composer::Turn;

        init_window(cx);
        let (view, cx) = cx.add_window_view(Hero::new);
        let mut log = Vec::new();
        let mut push = |kind, data, surface: bool| {
            let seq = log.len();
            let mut event = json!({"type":kind,"seq":seq,"time":RUNNING_START + seq as i64*1000,"data":data});
            if surface { event["surfaceOp"] = json!("append"); }
            log.push(event);
        };
        let input = |id, bit| json!({"id":id,"role":"user","source":{"kind":"user"},"content":[bit]});
        let text = |text| json!({"type":"text","text":text});
        let reply = |step, content| json!({"turn":4,"step":step,"stream":[],"message":{"id":format!("a{step}"),
            "role":"assistant","source":{"kind":"model","provider":"claude-code","model":"fixture"},"content":[text(content)]}});
        let image = input("image", json!({"type":"image","mediaType":"image/png","data":"iVBORw0KGgo="}));
        let steer = input("answer", text("Check the output"));
        let splice = |target, removed, inserted| json!({"target":target,"start":0,"removedCount":removed,"inserted":inserted});
        push("turn/start", json!({"turn":4}), false);
        push("user/message", input("opening", text("Start Claude")), true);
        push("agent/inbox/spliced", splice("next-step", 0, json!([image])), false);
        push("agent/inbox/spliced", splice("next-step", 1, json!([])), false);
        push("user/message", image, true);
        push("step/start", json!({"turn":4,"step":1}), false);
        push("assistant/message", reply(1, "I can see the picture"), true);
        push("step/end", json!({"turn":4,"step":1}), false);
        push("agent/inbox/spliced", splice("next-step", 0, json!([steer])), false);
        push("agent/inbox/spliced", splice("next-step", 1, json!([])), false);
        push("user/message", steer, true);
        push("step/start", json!({"turn":4,"step":2}), false);
        push("assistant/message", reply(2, "Output checked"), true);
        push("step/end", json!({"turn":4,"step":2}), false);
        push("turn/end", json!({"turn":4,"reason":{"kind":"completed"}}), false);

        view.update_in(cx, |chat, window, cx| {
            for finished in [false, true] {
                let end = log.len() - usize::from(!finished);
                let answer = if finished { "Output checked" } else { "" };
                let open = |cut| {
                    let mut snapshot = running_snapshot(&log, cut, end, true);
                    snapshot["projections"] = json!({"asOfSeq":end-1,"values":{
                        "turnOutline":[{"turn":4,"seq":0,"prompt":"Start Claude","response":answer}],
                        "messageOutline":[{"turn":4,"seq":1,"prompt":"Start Claude","response":""},
                            {"turn":4,"seq":4,"prompt":"","response":"I can see the picture"},
                            {"turn":4,"seq":10,"prompt":"Check the output","response":answer}],
                    }});
                    snapshot
                };
                let check = |chat: &Hero| {
                    let content = chat.turn.rail.items.iter().map(|item|
                        (item.message_seq(), item.prompt.as_str(), item.response.as_str())).collect::<Vec<_>>();
                    assert_eq!(content, [(Some(1), "Start Claude", ""),
                        (Some(4), "", "I can see the picture"), (Some(10), "Check the output", answer)]);
                };
                for mode in TranscriptViewMode::ALL {
                    for which in 0..3 {
                        chat.turn = Turn::new();
                        chat.turn.prefs.detail = mode;
                        chat.receive_session(open(12), window, cx);
                        check(chat);
                        assert!(chat.turn.rail.items.iter().all(|item| matches!(item.anchor, Anchor::Unloaded { .. })));
                        let mark = chat.turn.rail.items[which].clone();
                        let Anchor::Unloaded { seq } = mark.anchor else { unreachable!() };
                        // An older unary result must not remove marks obtained by follow.
                        chat.turn.rail.read_outlines(Some(8), &mut json!({"turnOutline":[]}));
                        chat.turn.sync_rail();
                        check(chat);
                        let (cut, opening) = if seq == 1 { (0, Value::Null) } else {
                            (seq as usize, open(12)["openingTurn"].clone())
                        };
                        let page: HistoryPage = serde_json::from_value(json!({"records":log[cut..12],
                            "hasMore":cut>0,"openingTurn":opening})).unwrap();
                        chat.turn.rail.busy = Some(mark.key);
                        assert!(chat.prepend_jump(vec![page.into()], cut > 0));
                        chat.finish_jump(mark.key, mark.message_seq());
                        assert_eq!(chat.turn.rail.busy, None);
                        assert!(chat.turn.rail.inset_pending);
                        let line = chat.turn.rail.landed.expect("exact message row after prepend");
                        assert!(matches!(&chat.turn.lines.borrow()[line], ChatLine::User { key, .. }
                            if key == &format!("seq:{seq}:0")), "{mode:?} {finished} {seq}");
                        check(chat);
                    }
                    // The first fresh follow after a reload may be uncut.
                    chat.turn = Turn::new();
                    chat.turn.prefs.detail = mode;
                    chat.receive_session(open(0), window, cx);
                    check(chat);
                    assert!(chat.turn.rail.items.iter().all(|item| matches!(item.anchor, Anchor::Loaded { .. })));
                }
            }
        });
    }

    #[test]
    fn automation_turns_keep_their_original_marks_without_human_input() {
        let turns = json!([
            {"turn":2,"seq":0,"prompt":"","response":"First scheduled run"},
            {"turn":3,"seq":7,"prompt":"","response":"Second scheduled run"},
        ]);
        let items = merge(&[], &[], Some(&turns), Some(&json!([])), None);
        assert_eq!(items.iter().map(|item| (item.key, item.message_seq())).collect::<Vec<_>>(),
            [(MarkKey::turn(2), None), (MarkKey::turn(3), None)]);
        assert_eq!(items[1].response, "Second scheduled run");
    }

    #[gpui::test]
    fn enter_and_command_enter_keep_their_running_turn_delivery_after_reopen(cx: &mut gpui::TestAppContext) {
        init_window(cx);
        let log = running_fixture();
        for first in [0, CLIPPED_AT] {
            for (keys, lane) in [("enter", "next-turn"), ("cmd-enter", "next-step")] {
                let (view, cx) = cx.add_window_view(Hero::new);
                cx.simulate_resize(gpui::size(px(900.0), px(700.0)));
                view.update_in(cx, |chat, window, cx| {
                    chat.turn.session = Some("fixture-parent".into());
                    chat.sync_composer(window, cx);
                });
                cx.run_until_parked();
                view.update_in(cx, |chat, window, cx| chat.focus_composer(window, cx));
                cx.simulate_input("While you work");
                view.update_in(cx, |chat, window, cx| {
                    assert_eq!(chat.turn.draft, "While you work");
                    chat.receive_session(running_snapshot(&log, first, FIRST_CUT, true), window, cx);
                    // Leave send at the existing model-selection gate and replay the
                    // accepted inbox event without starting a Host.
                    chat.turn.selecting_model = 1;
                });
                // Dispatch once; the test executor cannot park while a
                // running transcript requests new animation frames.
                cx.update(|window, cx| window.dispatch_keystroke(gpui::Keystroke::parse(keys).unwrap(), cx));
                view.update_in(cx, |chat, window, cx| {
                    let echo = chat.turn.echoes.last().unwrap_or_else(|| panic!("no message submitted for {keys}"));
                    assert_eq!(echo.queued, lane == "next-turn");
                    assert_eq!(chat.sending_rows(&[]).len(), usize::from(lane == "next-turn"));
                    let seq = FIRST_CUT;
                    let event = json!({"type":"agent/inbox/spliced","seq":seq,"time":RUNNING_START + seq as i64 * 1_000,
                        "data":{"target":lane,"start":0,"removedCount":0,"inserted":[{"id":"queued-message","role":"user",
                            "source":{"kind":"user","rpcId":echo.request},"content":[{"type":"text","text":"While you work"}]}]}});
                    chat.receive_session(frame(&event), window, cx);
                    chat.turn.sync_lines();
                    if lane == "next-turn" {
                        let queued = chat.queued_rows();
                        assert_eq!(queued.len(), 1);
                        assert_eq!(queued[0].text.as_ref(), "While you work");
                        assert!(!queued[0].sending && chat.sending_rows(&queued).is_empty());
                    } else {
                        assert!(chat.queued_rows().is_empty());
                        assert!(chat.turn.lines.borrow().iter().any(|line| matches!(line,
                            ChatLine::User { waiting: true, text, .. } if text.as_ref() == "While you work")));
                    }
                    assert!(chat.turn.running());
                    window.remove_window();
                });
            }
        }
    }

    #[gpui::test]
    fn an_evicted_result_survives_prepend_and_reconnect_as_the_same_step(cx: &mut gpui::TestAppContext) {
        use dsh_ui_prelude::{Appearance, Catalog, Locale, Theme};
        use serde_json::json;

        cx.update(|cx| {
            Theme::init(cx, Appearance::Dark);
            Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(Hero::new);
        let event = |seq, kind, data: Value| json!({"type":kind,"seq":seq,"time":seq,"surfaceOp":"append","data":data});
        let prompt = event(1, "user/message", json!({"turn":1,"id":"u1","source":{"kind":"user"},
            "content":[{"type":"text","text":"fixture prompt"}]}));
        let call = event(2, "assistant/message", json!({"turn":1,"message":{"content":[
            {"type":"tool-call","id":"c1","name":"read","arguments":{"file_path":"file.txt"}}
        ]}}));
        let result = event(3, "tool/result", json!({"turn":1,"message":{"source":{"callId":"c1"},
            "content":[{"type":"text","text":"a readable result\n".repeat(4096)}]}}));
        let reply = event(4, "assistant/message", json!({"turn":1,"message":{"content":[{"type":"text","text":"Done"}]}}));
        let end = event(5, "turn/end", json!({"turn":1,"reason":{"kind":"completed"}}));
        let snapshot = |events: &[&Value], has_more| json!({"type":"snapshot","cursor":events.last().unwrap()["seq"],
            "records":events.iter().map(|event| json!({"type":"event","event":event})).collect::<Vec<_>>(),
            "hasMore":has_more,"projections":{}});
        chat.update_in(cx, |chat, window, cx| {
            chat.receive_session(snapshot(&[&prompt, &call, &result, &reply, &end], true), window, cx);
            let kept = chat.turn.activity.settled_calls().next().unwrap().clone();
            let freed = chat.turn.events[2].slim_result(&kept, cx);
            assert!(freed > 64 * 1024);
            chat.turn.history_bytes -= freed;
            let start = event(0, "turn/start", json!({"turn":1}));
            chat.prepend_history(vec![start], false, None);
            assert_eq!(chat.turn.activity.steps(1).len(), 1);
            assert_eq!(chat.turn.activity.settled_calls().next(), Some(&kept));
            chat.receive_session(snapshot(&[&reply, &end], true), window, cx);
            assert_eq!(chat.turn.events.iter().filter_map(|row| row.seq).collect::<Vec<_>>(), (0..=5).collect::<Vec<_>>());
            assert_eq!(chat.turn.activity.steps(1).len(), 1);
            assert_eq!(chat.turn.activity.settled_calls().next(), Some(&kept));
            assert!((kept.for_plugin("c1").read)().is_none());
        });
    }

    #[test]
    fn loaded_anchor_wins_and_borrows_empty_previews() {
        let loaded = [LoadedTurn {
            turn: 2,
            caption: None,
            line: 7,
            prompt: String::new(),
            response: "loaded".into(),
        }];
        let merged = merge(
            &loaded,
            &[],
            Some(&json!([
                {"turn": 1, "seq": 3, "prompt": "first", "response": ""},
                {"turn": 2, "seq": 20, "prompt": "outline", "response": "outline response"},
                {"turn": -1, "seq": 0},
                {"turn": 4, "seq": -0.0}
            ])),
            None,
            None,
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].anchor, Anchor::Unloaded { seq: 3 });
        assert_eq!(merged[1].prompt, "outline");
        assert_eq!(merged[1].response, "loaded");
        assert_eq!(merged[1].anchor, Anchor::Loaded { line: 7 });
    }

    #[test]
    fn centers_only_outside_the_fade_free_band() {
        assert_eq!(center_target(20, 100, 150.0, 100.0, true), None);
        assert_eq!(center_target(10, 100, 0.0, 100.0, true), Some(56.0));
    }

    #[test]
    fn a_main_chat_with_680_pixels_of_text_fits_the_rail_at_828_pixels() {
        assert!(!fits(827.0, 680.0, true));
        assert!(fits(828.0, 680.0, true), "74 pixels beside the text is enough");
        assert!(!fits(828.0, 681.0, true), "the actual text width, not a viewport breakpoint");
        let (column, panel) = (1_148.0, 320.0);
        assert!(fits(column, 680.0, true));
        assert!(fits(column - panel, 680.0, true));
        assert!(!fits(column - panel - 1.0, 680.0, true));
        assert!(!fits(775.0, 680.0, false));
        assert!(fits(776.0, 680.0, false));
        assert!(!fits(390.0, 358.0, true));
    }

    #[test]
    fn the_preview_fits_between_the_rail_and_visible_edges() {
        let window = gpui::size(px(828.0), px(220.0));
        let ample = gpui::Bounds::new(gpui::point(px(0.0), px(0.0)), window);
        assert_eq!(preview_size(828.0, 40.0, ample, window), gpui::size(px(300.0), px(100.0)));
        let near_edge = gpui::Bounds::new(gpui::point(px(650.0), px(160.0)), window);
        assert_eq!(preview_size(828.0, 40.0, near_edge, window), gpui::size(px(120.0), px(20.0)));
        assert_eq!(preview_size(90.0, 40.0, ample, window).width, px(32.0));
    }

    #[test]
    fn busy_pulse_dims_to_its_midpoint() {
        assert!((busy_opacity(0.0) - 1.0).abs() < 1e-6);
        assert!((busy_opacity(500.0) - 0.35).abs() < 1e-6);
    }
}
