//! How the rows and texts of a running turn come into the transcript.
//!
//! Received text is shown at a speed that follows what is still to be shown, so
//! it trails the model by about the same time at any number of tokens a second.
//! Every row eases to its height, which moves the rows under it and, at the
//! floor, the whole transcript.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_core::spring::Spring;
use dsh_ui_prelude::markdown;
use gpui::{
    AnyElement, App, Bounds, ContentMask, Element, ElementId, GlobalElementId, HighlightStyle,
    InspectorElementId, Instant, InteractiveElement, IntoElement, LayoutId, ParentElement, Pixels, SharedString, Style,
    Styled, WeakEntity, Window, div, point, px, relative,
};

use super::chat::ChatLine;
use super::steps::Member;

/// Seconds that shown text trails received text by, for a steady stream.
const LAG: f32 = 0.14;
/// Longest lag, for a stream that arrives in widely spaced parts.
const LAG_MAX: f32 = 0.45;
/// Seconds over which the speed changes.
const EASE: f32 = 0.07;
/// Lag of a text that is complete, and when its rest is shown at once.
const END_LAG: f32 = 0.09;
const END_MAX: f32 = 0.7;
/// Least speed in bytes a second.
const CRAWL: f32 = 40.0;
/// Seconds in which a new word becomes opaque.
const FADE: f32 = 0.24;
/// Words that appear within this time fade together.
const FADE_STEP: f32 = 0.024;
/// How long after a row came its texts still start empty. One that is opened or
/// scrolled to later shows what it has.
const FRESH: f32 = 0.5;
/// Longest run of bytes held back to show a word as a whole.
const WORD: usize = 32;
/// How long an unfinished word is held back when nothing more arrives.
const HOLD: f32 = 0.15;

/// Least seconds a preview stays: some, and more for each character it has.
const LINE_HOLD: f32 = 0.8;
const LINE_READ: f32 = 0.012;
const LINE_HOLD_MAX: f32 = 1.8;
/// Seconds in which the next preview takes over.
const LINE_SWAP: f32 = 0.48;
/// Least time a group's title stays while the group works.
const TITLE_HOLD: Duration = Duration::from_millis(1_000);
/// How long thinking or preparing lasts before the title names it. A shorter
/// pause between two calls keeps the title and the detail of the last call.
const TITLE_PAUSE: Duration = Duration::from_millis(2_000);
/// Time in which the glyph and the detail of the next title take over. Its
/// words keep their own time.
const TITLE_SWAP: Duration = Duration::from_millis(530);

/// Spring seconds of a row's height.
const GROW: f32 = 0.26;
/// Farthest a row's height may be from where it goes.
const GROW_MAX: f32 = 320.0;
/// Seconds in which a new row becomes opaque.
const ENTER: f32 = 0.2;
/// Delay between rows that come together, and how many of them take part.
const STAGGER: f32 = 0.03;
const ENTERING: usize = 8;
/// How long the rows of a chat that was just opened take their height at once,
/// while its pictures load.
const SETTLING: Duration = Duration::from_millis(1_200);
/// How long room under the last row waits for the rows of the next update.
const TAIL_HOLD: Duration = Duration::from_millis(500);
/// The same for a row whose column became wider or narrower. The parts of it
/// that are out of sight are measured a frame later.
const REFLOWING: Duration = Duration::from_millis(100);

/// Why the rows of a transcript change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Change {
    /// Another session, loaded history or a change of settings: nothing moves.
    #[default]
    Placed,
    /// A running turn added them.
    Arrived,
    /// The reader opened or closed something.
    Toggled,
    /// The reader requested more of a program's sub-calls.
    Revealed,
}

/// What of a text shows now.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pace {
    /// Byte where the shown part ends.
    pub(super) end: usize,
    /// Bytes that are not opaque yet, with how transparent they are.
    pub(super) fades: Vec<(Range<usize>, f32)>,
}

impl Pace {
    /// Highlights of the fading part of `text`, which starts at byte `source`
    /// of the paced text and at byte `at` of the drawn one.
    pub(super) fn highlights(
        &self,
        source: usize,
        at: usize,
        text: &str,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let inside = |offset: usize| {
            let mut offset = offset.saturating_sub(source).min(text.len());
            while !text.is_char_boundary(offset) {
                offset -= 1;
            }
            at + offset
        };
        self.fades
            .iter()
            .map(|(range, out)| (inside(range.start)..inside(range.end), *out))
            .filter(|(range, _)| !range.is_empty())
            .map(|(range, out)| {
                (range, HighlightStyle { fade_out: Some(out), ..HighlightStyle::default() })
            })
            .collect()
    }
}

/// One text on its way into the transcript.
struct Reveal {
    text: String,
    shown: f32,
    /// Bytes a second.
    speed: f32,
    at: Instant,
    arrived: Instant,
    /// Seconds between arrivals.
    gap: f32,
    ended: Option<Instant>,
    /// Where the shown part ended, and when.
    trail: VecDeque<(Instant, usize)>,
    /// Byte before which everything is opaque.
    opaque: usize,
    done: bool,
}

impl Reveal {
    fn new(now: Instant) -> Self {
        Self {
            text: String::new(),
            shown: 0.0,
            speed: 0.0,
            at: now,
            arrived: now,
            gap: 0.0,
            ended: None,
            trail: VecDeque::new(),
            opaque: 0,
            done: false,
        }
    }

    /// A text of which `text` was shown before.
    fn after(text: &str, now: Instant) -> Self {
        Self {
            text: text.to_owned(),
            shown: text.len() as f32,
            opaque: text.len(),
            ..Self::new(now)
        }
    }

    fn receive(&mut self, text: &str, live: bool, now: Instant) {
        if self.text != text {
            if let Some(more) = text.strip_prefix(self.text.as_str()) {
                if self.shown >= self.text.len() as f32 {
                    // Nothing was left to show, so the time since does not count.
                    self.at = now;
                    self.speed *= 0.5;
                }
                self.text.push_str(more);
            } else {
                let kept = shared_prefix(&self.text, text);
                self.text = text.to_owned();
                self.shown = self.shown.min(kept as f32);
                self.opaque = self.opaque.min(kept);
                self.trail.retain(|(_, end)| *end <= kept);
                self.at = now;
            }
            let gap = seconds(self.arrived, now).min(1.0);
            self.gap += (gap - self.gap) * if gap > self.gap { 0.5 } else { 0.1 };
            self.arrived = now;
            self.done = false;
        }
        if live {
            self.ended = None;
        } else {
            self.ended.get_or_insert(now);
        }
    }

    fn step(&mut self, now: Instant) {
        let whole = self.text.len() as f32;
        let mut left = seconds(self.at, now);
        self.at = now;
        let ended = self.ended.map(|at| seconds(at, now));
        if left > 1.0 || ended.is_some_and(|since| since > END_MAX) {
            self.shown = whole;
        }
        let lag = match ended {
            Some(_) => END_LAG,
            None => (self.gap * 1.6).clamp(LAG, LAG_MAX),
        };
        while left > 0.0 && self.shown < whole {
            let dt = left.min(1.0 / 120.0);
            left -= dt;
            let wanted = ((whole - self.shown) / lag).max(CRAWL);
            self.speed += (wanted - self.speed) * (1.0 - (-dt / EASE).exp());
            self.shown = (self.shown + self.speed.max(CRAWL) * dt).min(whole);
        }
    }

    fn pace(&mut self, text: &str, live: bool, now: Instant) -> Option<Pace> {
        self.receive(text, live, now);
        if self.done {
            return None;
        }
        self.step(now);
        let all = self.shown >= self.text.len() as f32
            && (!live || seconds(self.arrived, now) > HOLD);
        let last = self.trail.back().map_or(self.opaque, |(_, end)| *end);
        let end = if all {
            self.text.len()
        } else {
            word_end(&self.text, self.shown as usize).max(last)
        };
        if end > last {
            match self.trail.back_mut() {
                Some((at, to)) if seconds(*at, now) < FADE_STEP => *to = end,
                _ => self.trail.push_back((now, end)),
            }
        }
        while let Some((at, to)) = self.trail.front().copied()
            && seconds(at, now) >= FADE
        {
            self.opaque = to;
            self.trail.pop_front();
        }
        if !live && end == self.text.len() && self.trail.is_empty() {
            self.done = true;
            return None;
        }
        let mut from = self.opaque;
        let fades = self
            .trail
            .iter()
            .map(|&(at, to)| {
                let share = seconds(at, now) / FADE;
                let range = from..to;
                from = to;
                (range, (1.0 - share) * (1.0 - share))
            })
            .collect();
        Some(Pace { end, fades })
    }

    fn moving(&self) -> bool {
        !self.done && (self.shown < self.text.len() as f32 || !self.trail.is_empty() || {
            let last = self.trail.back().map_or(self.opaque, |(_, end)| *end);
            last < self.text.len()
        })
    }
}

/// Seconds that preview `line` stays at least.
fn hold(line: &str) -> f32 {
    (LINE_HOLD + line.chars().count() as f32 * LINE_READ).min(LINE_HOLD_MAX)
}

fn seconds(from: Instant, to: Instant) -> f32 {
    to.saturating_duration_since(from).as_secs_f32()
}

/// Bytes that `a` and `b` start with alike.
fn shared_prefix(a: &str, b: &str) -> usize {
    a.char_indices()
        .zip(b.chars())
        .find(|((_, a), b)| a != b)
        .map_or(a.len().min(b.len()), |((at, _), _)| at)
}

/// The last place at or before `at` where `text` can end without cutting a
/// word, or a character where no word ends near.
fn word_end(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let mut place = at;
    while place > 0 && at - place < WORD {
        let next = text[place..].chars().next();
        let before = text[..place].chars().next_back();
        let joins = |c: char| {
            matches!(c as u32, 0x200d | 0xfe00..=0xfe0f | 0x0300..=0x036f | 0x1f3fb..=0x1f3ff | 0x20e3)
        };
        // Scripts without spaces, and symbols, may end anywhere between them.
        let wide = |c: char| c as u32 >= 0x2e80;
        let free = match next {
            Some(next) => {
                !joins(next)
                    && before.is_none_or(|before| before as u32 != 0x200d)
                    && (next.is_whitespace() || wide(next) || before.is_some_and(wide))
            }
            // More of the last word may come.
            None => before.is_none_or(|before| before.is_whitespace() || wide(before)),
        };
        if free {
            return place;
        }
        place -= before.map_or(1, char::len_utf8);
    }
    if place == 0 && at < WORD { 0 } else { at }
}

#[derive(Default)]
struct Row {
    /// When it came with the running turn. Its texts start empty then.
    came: Option<Instant>,
    born: Option<Instant>,
    height: Option<Box<Height>>,
    /// Height that rows which went away leave above this one.
    hole: Option<Box<Gap>>,
    /// The same under the row, for rows that went from the end.
    tail: Option<Box<Gap>>,
    texts: Vec<(&'static str, Reveal)>,
    preview: Option<Box<Preview>>,
    heading: Option<Box<GroupHeading>>,
    disclosure: Disclosure,
    retiring: bool,
}

/// The body is laid out only when open. A closing body is painted at its old
/// position until its seat reaches the height of the closed row.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Disclosure {
    #[default]
    Closed,
    Open,
    Closing,
}

#[derive(Clone)]
pub(super) struct HeadingText {
    pub(super) label: SharedString,
    pub(super) glyph: &'static str,
    pub(super) detail: SharedString,
    /// No call runs: the model thinks or prepares the next one.
    pub(super) pausing: bool,
}

pub(super) struct Heading {
    pub(super) id: SharedString,
    pub(super) text: HeadingText,
    pub(super) due: Option<Instant>,
    /// Glyph that gives way, and for how many seconds it has.
    pub(super) swap: Option<(&'static str, f32)>,
    /// The same for the title and the detail of a group that still works.
    pub(super) before: Option<(HeadingText, f32)>,
    /// Grows with each title that took over from a whole line.
    pub(super) turn: u32,
}

struct GroupHeading {
    // Keep the element id when a live row takes its saved key.
    id: SharedString,
    shown: HeadingText,
    since: Instant,
    /// Since when the group pauses without the title saying so.
    pause: Option<Instant>,
    outgoing: Option<Outgoing>,
    turn: u32,
    frame: u64,
}

struct Outgoing {
    text: HeadingText,
    since: Instant,
    /// The line goes as a whole. The letters of a finished title change in place.
    whole: bool,
}

impl GroupHeading {
    fn new(id: SharedString, shown: HeadingText, since: Instant, frame: u64) -> Self {
        Self { id, shown, since, pause: None, outgoing: None, turn: 0, frame }
    }

    fn sample(&mut self, next: HeadingText, running: bool, still: bool, now: Instant) -> Heading {
        let changed = self.shown.label != next.label || self.shown.glyph != next.glyph;
        let pause = (running && changed && next.pausing).then(|| self.pause.unwrap_or(now));
        self.pause = pause;
        let ready = pause.map_or(now, |since| since + TITLE_PAUSE).max(self.since + TITLE_HOLD);
        let mut due = None;
        if still {
            self.shown = next;
            self.since = now;
            self.pause = None;
            self.outgoing = None;
        } else if !changed {
            self.shown = next;
        } else if running && now < ready {
            due = Some(ready);
        } else {
            self.outgoing = Some(Outgoing {
                text: std::mem::replace(&mut self.shown, next), since: now, whole: running,
            });
            self.since = now;
            self.pause = None;
            self.turn += u32::from(running);
        }
        let (mut swap, mut before) = (None, None);
        if let Some(Outgoing { text, since, whole }) = &self.outgoing {
            let spent = seconds(*since, now);
            if spent < TITLE_SWAP.as_secs_f32() {
                swap = (text.glyph != self.shown.glyph).then_some((text.glyph, spent));
                before = whole.then(|| (text.clone(), spent));
            } else {
                self.outgoing = None;
            }
        }
        Heading { id: self.id.clone(), text: self.shown.clone(), due, swap, before, turn: self.turn }
    }
}

/// A line that gives way to others as a whole.
struct Preview {
    shown: SharedString,
    before: SharedString,
    since: Instant,
}

/// A preview on screen.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Previewed {
    pub(super) text: SharedString,
    /// The line that `text` takes over from.
    pub(super) before: SharedString,
    /// How far it has, from 0 to 1.
    pub(super) share: f32,
}

struct Gap {
    spring: Spring,
    /// Set while it waits to be taken over.
    until: Option<Instant>,
    at: Option<Instant>,
}

impl Gap {
    fn new(room: f32, until: Option<Instant>) -> Box<Self> {
        let mut spring = Spring::from_duration(room.min(GROW_MAX), GROW, 0.0);
        spring.set_target(0.0);
        Box::new(Self { spring, until, at: None })
    }

    /// Whether it has not closed yet. Its first step is empty, as that of a
    /// row which comes in the same frame, so the two add up.
    fn advance(&mut self, now: Instant) -> bool {
        if self.until.is_some_and(|until| now < until) {
            return true;
        }
        let dt = self.at.replace(now).map_or(0.0, |at| seconds(at, now));
        self.spring.step(dt)
    }
}

struct Height {
    spring: Spring,
    /// Width of the transcript.
    column: f32,
    /// End of [`REFLOWING`].
    reflows: Option<Instant>,
    /// [`State::frame`] in which it was drawn last.
    frame: u64,
    visible: bool,
    at: Instant,
}

#[derive(Default)]
struct State {
    rows: HashMap<String, Row>,
    tool_bodies: HashMap<String, (super::tool_call::ToolCall, u64)>,
    closing_groups: HashMap<String, Rc<[Member]>>,
    closing_programs: HashMap<String, Vec<(f32, Member)>>,
    frame: u64,
    moving: bool,
    /// End of [`SETTLING`].
    still: Option<Instant>,
}

/// The rows of one transcript that move, or may.
#[derive(Clone, Default)]
pub(super) struct Rows(Rc<RefCell<State>>);

/// The rows of the transcript `hero` shows.
pub(super) fn of(hero: &WeakEntity<super::Hero>, cx: &App) -> Option<Rows> {
    Some(hero.upgrade()?.read(cx).turn.moving_rows.clone())
}

/// A row's key, and those of the steps inside it.
fn keys(line: &ChatLine) -> impl Iterator<Item = &str> {
    let members: &[Member] = match line {
        ChatLine::Summary { members, .. } => members,
        _ => &[],
    };
    line.key().into_iter().chain(members.iter().map(|member| member.key.as_str()))
}

impl Rows {
    /// Open card bodies and retiring seats are swept by a full transcript
    /// picture. While one is held, keep that sweep on incoming activity.
    pub(super) fn needs_full_activity_frame(&self) -> bool {
        let state = self.0.borrow();
        !state.tool_bodies.is_empty() || !state.closing_groups.is_empty() || !state.closing_programs.is_empty()
    }

    /// Another transcript is shown.
    pub(super) fn clear(&self) {
        let mut state = self.0.borrow_mut();
        for (_, (call, _)) in state.tool_bodies.drain() {
            call.release_body();
        }
        state.rows.clear();
        state.closing_groups.clear();
        state.closing_programs.clear();
    }

    /// A frame that builds every row in sight is about to be drawn.
    pub(super) fn begin_frame(&self) {
        let mut state = self.0.borrow_mut();
        state.frame += 1;
        let State { frame, rows, closing_groups, tool_bodies, .. } = &mut *state;
        closing_groups.retain(|key, _| rows.get(key).is_some_and(|row| row.seen(*frame)));
        let closing: HashSet<_> = closing_groups.values().flat_map(|members| members.iter())
            .map(|member| member.key.as_str()).collect();
        tool_bodies.retain(|key, (call, drawn)| {
            let keep = closing.contains(key.as_str()) || *drawn + 1 >= *frame;
            if !keep {
                call.release_body();
            }
            keep
        });
    }

    pub(super) fn keep_tool_body(&self, key: &str, call: &super::tool_call::ToolCall) {
        let mut state = self.0.borrow_mut();
        let frame = state.frame;
        if let Some((old, drawn)) = state.tool_bodies.get_mut(key) {
            if old != call {
                old.release_body();
                *old = call.clone();
            }
            *drawn = frame;
        } else {
            state.tool_bodies.insert(key.to_owned(), (call.clone(), frame));
        }
    }

    pub(super) fn release_tool_body(&self, key: &str) {
        if let Some((call, _)) = self.0.borrow_mut().tool_bodies.remove(key) {
            call.release_body();
        }
    }

    pub(super) fn tool_body_seqs(&self) -> Vec<i64> {
        self.0.borrow().tool_bodies.values().filter_map(|(call, _)| call.result_seq()).collect()
    }

    /// The list may scroll without drawing the old rows once more.
    pub(super) fn retain_tool_bodies_near(&self, nearby: &[ChatLine]) {
        let mut state = self.0.borrow_mut();
        if state.tool_bodies.is_empty() {
            return;
        }
        let State { closing_groups, tool_bodies, .. } = &mut *state;
        let mut keys: HashSet<_> = nearby.iter().flat_map(keys).collect();
        for group in nearby.iter().filter_map(ChatLine::key) {
            if let Some(members) = closing_groups.get(group) {
                keys.extend(members.iter().map(|member| member.key.as_str()));
            }
        }
        tool_bodies.retain(|key, (call, _)| {
            let keep = keys.contains(key.as_str());
            if !keep {
                call.release_body();
            }
            keep
        });
    }

    /// When the row `key` came with the running turn; `None` for one that was
    /// there when the chat was opened.
    pub(super) fn came(&self, key: &str) -> Option<Instant> {
        self.0.borrow().rows.get(key)?.came
    }

    /// Whether a text drawn since the last call has more to show.
    pub(super) fn take_moving(&self) -> bool {
        std::mem::take(&mut self.0.borrow_mut().moving)
    }

    /// The transcript's rows `before` become `next`.
    #[cfg(test)]
    pub(super) fn update(&self, before: &[ChatLine], next: &[ChatLine], change: Change) {
        self.update_tail(&[], before, next, change);
    }

    /// A stable leading slice keeps its motion state while the suffix changes.
    pub(super) fn update_tail(&self, prefix: &[ChatLine], before: &[ChatLine], next: &[ChatLine], change: Change) {
        super::steps::regroup(before, next);
        let mut state = self.0.borrow_mut();
        let state = &mut *state;
        if change == Change::Toggled && !super::motion::reduced() {
            let closed: HashSet<&str> = next.iter().filter_map(|line| match line {
                ChatLine::Summary { key, expanded: false, .. } => Some(key.as_str()),
                _ => None,
            }).collect();
            for line in before {
                if let ChatLine::Summary { key, expanded: true, members, .. } = line
                    && closed.contains(key.as_str())
                    && !members.is_empty()
                    && state.rows.get(key).is_some_and(|row| row.seen(state.frame))
                {
                    state.closing_groups.insert(key.clone(), Rc::from(members.as_slice()));
                }
            }
        }
        let old: HashSet<&str> = before.iter().flat_map(keys).collect();
        let new: HashSet<&str> = next.iter().flat_map(keys).collect();
        let added = |key: &&str| !old.contains(key);
        let gone: Vec<(usize, &ChatLine)> = before
            .iter()
            .enumerate()
            .filter(|(_, line)| line.key().is_some_and(|key| !new.contains(key)))
            .collect();
        // A saved row takes over from the live one it replaces.
        let (mut live_reply, mut user, mut turn_alias) = (false, false, false);
        for (_, line) in &gone {
            live_reply |= matches!(line, ChatLine::Assistant { live: true, .. });
            user |= matches!(line, ChatLine::User { .. });
            turn_alias |= line.key().is_some_and(|key| key.starts_with("turn:"));
        }
        let mut taken: HashSet<&str> = HashSet::new();
        // The key each of those goes on under.
        let mut renamed: HashMap<&str, &str> = HashMap::new();
        let mut arrivals: Vec<(usize, &ChatLine)> = Vec::new();
        for (ix, line) in next.iter().enumerate() {
            let Some(key) = line.key().filter(added) else {
                continue;
            };
            let can_replace = live_reply && matches!(line, ChatLine::Assistant { .. })
                || user && matches!(line, ChatLine::User { .. })
                || turn_alias && !key.starts_with("turn:") && turn_row_suffix(key).is_some();
            let from = if can_replace {
                gone.iter().map(|(_, line)| *line).find(|old| {
                    old.key().is_some_and(|key| !taken.contains(key)) && replaces(old, line)
                })
            } else {
                None
            };
            match from.and_then(ChatLine::key) {
                Some(from) => {
                    taken.insert(from);
                    renamed.insert(from, key);
                    if let Some(row) = state.rows.remove(from) {
                        state.rows.insert(key.to_owned(), row);
                    }
                }
                None => arrivals.push((ix, line)),
            }
        }
        if change != Change::Placed && !super::motion::reduced() {
            let now = Instant::now();
            let fresh = change == Change::Arrived;
            for key in next.iter().flat_map(keys).filter(added) {
                let row = state.rows.entry(key.to_owned()).or_default();
                row.came = row.came.or(fresh.then_some(now));
            }
            arrivals.retain(|(_, line)| !matches!(line, ChatLine::Live { .. }) && !line.flying());
            // Rows out of sight need no entrance: those of a turn are read at
            // its end, those of a fold from its start.
            let skip = if fresh { arrivals.len().saturating_sub(ENTERING) } else { 0 };
            let shown = state.frame;
            for (nth, (_, line)) in arrivals.iter().skip(skip).enumerate() {
                if nth >= ENTERING && change != Change::Revealed {
                    break;
                }
                let row = state.rows.entry(line.key().unwrap_or_default().to_owned()).or_default();
                row.enter(nth, now);
            }
            if matches!(change, Change::Arrived | Change::Revealed) {
                let open: HashSet<&str> = before.iter().filter_map(|line| match line {
                    ChatLine::Summary { key, expanded: true, .. } => Some(key.as_str()),
                    _ => None,
                }).collect();
                for line in next {
                    let ChatLine::Summary { key, expanded: true, members, .. } = line else { continue };
                    if !open.contains(key.as_str()) || !state.rows.get(key).is_some_and(|row| row.seen(shown)) {
                        continue;
                    }
                    for (nth, member) in members.iter().filter(|member| !old.contains(member.key.as_str())).enumerate() {
                        state.rows.entry(member.key.clone()).or_default().enter(nth, now);
                    }
                }
            }
            // Rows that come under waiting room grow into it: it moves below
            // the last of them and closes as they open.
            let keys_next: Vec<&str> = next.iter().filter_map(ChatLine::key).collect();
            let holder = keys_next.iter().position(|key| state.rows.get(*key).is_some_and(|row| row.tail.is_some()));
            if let Some((holder, last)) = holder.zip(keys_next.last().copied())
                && !old.contains(last)
                && !renamed.values().any(|to| *to == last)
                && let Some(tail) = state.rows.get_mut(keys_next[holder]).and_then(|row| row.tail.take())
            {
                for key in &keys_next[holder + 1..] {
                    if let Some(row) = state.rows.get_mut(*key)
                        && row.born.is_some_and(|born| born > now)
                    {
                        row.born = Some(now);
                    }
                }
                state.rows.entry(last.to_owned()).or_default().tail = Some(Gap::new(tail.spring.value(), None));
            }
            // The room of rows that went stays over the next row that is still
            // there, under its old key or a new one, and closes while the new
            // rows grow. Over any other row, what is between would jump.
            let mut holes: Vec<(Option<&str>, f32)> = Vec::new();
            let mut room = 0.0;
            for key in before.iter().filter_map(ChatLine::key) {
                if let Some(stays) = renamed.get(key).or_else(|| new.get(key)) {
                    if room > 0.0 {
                        holes.push((Some(*stays), room));
                        room = 0.0;
                    }
                } else if let Some(height) = state.rows.get(key).and_then(|row| row.height.as_ref())
                    && height.frame + 1 >= shown
                {
                    room += height.spring.value()
                        + state.rows.get(key).and_then(|row| row.tail.as_ref()).map_or(0.0, |tail| tail.spring.value());
                }
            }
            if room > 0.0 {
                let last = prefix.iter().chain(next).rev().find_map(ChatLine::key);
                // Nothing came under the rows that went from the end: their
                // room stays below, or the rows above would move down.
                let below = last.filter(|&key| {
                    old.contains(key) || !new.contains(key) || renamed.values().any(|to| *to == key)
                });
                if let Some(key) = below {
                    if !prefix.iter().chain(next).any(ChatLine::flying) {
                        let row = state.rows.entry(key.to_owned()).or_default();
                        let room = room + row.tail.as_ref().map_or(0.0, |tail| tail.spring.value());
                        // A fold closed by hand closes at once.
                        row.tail = Some(Gap::new(room, (change == Change::Arrived).then(|| now + TAIL_HOLD)));
                    }
                } else {
                    holes.push((last, room));
                }
            }
            if !prefix.iter().chain(next).any(ChatLine::flying) {
                for (holder, room) in holes {
                    let Some(holder) = holder else { continue };
                    let row = state.rows.entry(holder.to_owned()).or_default();
                    // A new row under its own hole starts as the hole does.
                    if row.born.is_some_and(|born| born > now) {
                        row.born = Some(now);
                    }
                    let room = room + row.hole.as_ref().map_or(0.0, |hole| hole.spring.value());
                    row.hole = Some(Gap::new(room, None));
                }
            }
        }
        let live = |line: &ChatLine| {
            matches!(line, ChatLine::Live { .. } | ChatLine::Assistant { live: true, .. })
        };
        match change {
            Change::Placed if prefix.is_empty() && before.is_empty() => state.still = Some(Instant::now() + SETTLING),
            Change::Placed => {}
            Change::Arrived if !new.iter().any(added) && !next.iter().any(live) => {}
            Change::Arrived | Change::Toggled | Change::Revealed => state.still = None,
        }
        if prefix.is_empty() {
            state.rows.retain(|key, _| new.contains(key.as_str()));
            state.closing_groups.retain(|key, _| new.contains(key.as_str()));
        } else {
            for key in old.difference(&new) {
                state.rows.remove(*key);
                state.closing_groups.remove(*key);
            }
        }
    }

    /// What shows of `text`, the `part` of row `key`; all of it when `None`.
    /// `live` while more of it may arrive.
    pub(super) fn pace(&self, key: &str, part: &'static str, text: &str, live: bool) -> Option<Pace> {
        if super::motion::reduced() {
            return None;
        }
        self.pace_at(key, part, text, live, gpui::frame_now())
    }

    fn pace_at(
        &self,
        key: &str,
        part: &'static str,
        text: &str,
        live: bool,
        now: Instant,
    ) -> Option<Pace> {
        let mut state = self.0.borrow_mut();
        let state = &mut *state;
        if !live && !state.rows.contains_key(key) {
            return None;
        }
        let row = state.rows.entry(key.to_owned()).or_default();
        let at = match row.texts.iter().position(|(name, _)| *name == part) {
            Some(at) => at,
            None => {
                let start = if row.came.is_some_and(|came| seconds(came, now) < FRESH) {
                    Reveal::new(now)
                } else if live {
                    Reveal::after(text, now)
                } else {
                    return None;
                };
                row.texts.push((part, start));
                row.texts.len() - 1
            }
        };
        let reveal = &mut row.texts[at].1;
        let pace = reveal.pace(text, live, now);
        state.moving |= reveal.moving();
        pace
    }

    /// [`Self::pace`] of one line of plain text.
    pub(super) fn line(
        &self,
        key: &str,
        part: &'static str,
        text: SharedString,
        live: bool,
    ) -> SharedString {
        match self.pace(key, part, &text, live) {
            Some(pace) if pace.end < text.len() => text[..pace.end].trim_end().to_owned().into(),
            _ => text,
        }
    }

    /// [`Self::pace`] of a Markdown text, of which nothing shows that more of
    /// it could turn into something else.
    pub(super) fn document(
        &self,
        key: &str,
        part: &'static str,
        text: &str,
        live: bool,
    ) -> Option<Pace> {
        let ready = if live { markdown::tail(text).ready } else { text.len() };
        self.pace(key, part, &text[..ready], live)
    }

    /// The preview that row `key` shows while `next` is the newest one. Each
    /// stays long enough to read, so some are passed over in a fast stream.
    pub(super) fn preview(&self, key: &str, next: SharedString, live: bool) -> Previewed {
        self.preview_at(key, next, live, gpui::frame_now())
    }

    /// Title of a visible work group. While the title stays, its detail changes
    /// at the preview's own reading pace; a new title brings its detail along.
    pub(super) fn heading(&self, key: &str, next: HeadingText, running: bool) -> Heading {
        let mut state = self.0.borrow_mut();
        let now = gpui::frame_now();
        let frame = state.frame;
        let reduced = super::motion::reduced();
        let row = state.rows.entry(key.to_owned()).or_default();
        let title = row.heading.get_or_insert_with(|| {
            Box::new(GroupHeading::new(key.to_owned().into(), next.clone(), now, frame))
        });
        let unseen = title.frame + 1 < frame;
        title.frame = frame;
        if unseen || reduced {
            row.preview = None;
        }
        let turn = title.turn;
        let mut heading = title.sample(next, running, reduced || unseen, now);
        if heading.turn != turn {
            let since = now.checked_sub(Duration::from_secs_f32(LINE_SWAP)).unwrap_or(now);
            let shown = heading.text.detail.clone();
            let read = row.preview.replace(Box::new(Preview { shown, before: SharedString::default(), since }));
            // The old line leaves with the detail that was on screen.
            if let (Some(Outgoing { text, .. }), Some(read)) = (&mut title.outgoing, read) {
                text.detail = read.shown;
                heading.before = Some((text.clone(), 0.0));
            }
        }
        heading
    }

    /// Keep a body only when its open row was visible. Its seat drops it at rest.
    pub(super) fn disclosure(&self, key: &str, open: bool) -> Disclosure {
        let mut state = self.0.borrow_mut();
        if open || super::motion::reduced() {
            state.closing_groups.remove(key);
        }
        if open {
            state.rows.entry(key.to_owned()).or_default().disclosure = Disclosure::Open;
            return Disclosure::Open;
        }
        let frame = state.frame;
        let Some(row) = state.rows.get_mut(key) else { return Disclosure::Closed };
        row.disclosure = if row.disclosure != Disclosure::Closed && row.seen(frame) && !super::motion::reduced() {
            Disclosure::Closing
        } else {
            Disclosure::Closed
        };
        row.disclosure
    }

    pub(super) fn closing_members(&self, key: &str) -> Option<Rc<[Member]>> {
        self.0.borrow().closing_groups.get(key).cloned()
    }

    /// Keep only the branch members that were drawn. They remain siblings of
    /// the header, so their existing heights and positions survive the click.
    pub(super) fn retire_program(&self, key: &str, before: &[ChatLine]) {
        if super::motion::reduced() {
            return;
        }
        let active = |member: &Member| member.key == key && member.expanded
            && matches!(member.seat, super::steps::Seat::Program { collapsible: true, .. });
        let children = before.iter().enumerate().find_map(|(ix, line)| {
            let tail: Box<dyn Iterator<Item = (f32, &Member)>> = match line {
                ChatLine::Step { member, .. } if active(member) => Box::new(
                    before[ix + 1..].iter().map_while(|line| match line {
                        ChatLine::Step { top, member: child } if child.depth > member.depth => Some((*top, child)),
                        _ => None,
                    }),
                ),
                ChatLine::Summary { members, expanded: true, .. } => {
                    let at = members.iter().position(active)?;
                    let depth = members[at].depth;
                    Box::new(members[at + 1..].iter().take_while(move |child| child.depth > depth).map(|child| (0.0, child)))
                }
                _ => return None,
            };
            Some(tail)
        });
        let Some(children) = children else { return };
        let mut state = self.0.borrow_mut();
        let frame = state.frame;
        let mut visible = Vec::new();
        for (top, member) in children {
            // A parent close takes over a nested close, including its current height.
            state.closing_programs.remove(&member.key);
            if let Some(row) = state.rows.get_mut(&member.key).filter(|row| row.seen(frame)) {
                row.born = None;
                row.retiring = true;
                visible.push((top, member.clone()));
            }
        }
        if !visible.is_empty() {
            state.closing_programs.insert(key.to_owned(), visible);
        }
    }

    pub(super) fn reopen_program(&self, key: &str) {
        let mut state = self.0.borrow_mut();
        if let Some(children) = state.closing_programs.remove(key) {
            for (_, member) in children {
                if let Some(row) = state.rows.get_mut(&member.key) {
                    row.retiring = false;
                }
            }
        }
    }

    pub(super) fn has_retiring_programs(&self) -> bool {
        !self.0.borrow().closing_programs.is_empty()
    }

    pub(super) fn seat_retiring_programs(&self, lines: &mut Vec<ChatLine>) {
        let state = self.0.borrow();
        let closing = &state.closing_programs;
        if closing.is_empty() {
            return;
        }
        let mut ix = 0;
        while ix < lines.len() {
            match &mut lines[ix] {
                ChatLine::Step { member, .. } if !member.expanded => {
                    if let Some(children) = closing.get(&member.key) {
                        lines.splice(ix + 1..ix + 1, children.iter().map(|(top, member)| ChatLine::Step {
                            top: *top, member: member.clone(),
                        }));
                        ix += children.len();
                    }
                }
                ChatLine::Summary { members, expanded: true, .. } => {
                    let mut at = 0;
                    while at < members.len() {
                        if !members[at].expanded && let Some(children) = closing.get(&members[at].key) {
                            members.splice(at + 1..at + 1, children.iter().map(|(_, member)| member.clone()));
                            at += children.len();
                        }
                        at += 1;
                    }
                }
                _ => {}
            }
            ix += 1;
        }
    }

    /// Report completed branches once so the list can drop their seats together.
    pub(super) fn finish_program_closes(&self) -> bool {
        let mut state = self.0.borrow_mut();
        let State { closing_programs, rows, frame, .. } = &mut *state;
        if closing_programs.is_empty() {
            return false;
        }
        let before = closing_programs.len();
        let reduce = super::motion::reduced();
        closing_programs.retain(|_, children| !reduce && children.iter().any(|(_, child)| {
            rows.get(&child.key).is_some_and(|row| row.seen(*frame) && !row.closed_seat())
        }));
        before != closing_programs.len()
    }

    fn preview_at(&self, key: &str, next: SharedString, live: bool, now: Instant) -> Previewed {
        let whole = |text| Previewed { text, before: SharedString::default(), share: 1.0 };
        let mut state = self.0.borrow_mut();
        let state = &mut *state;
        if super::motion::reduced() || (!live && !state.rows.contains_key(key)) {
            return whole(next);
        }
        let row = state.rows.entry(key.to_owned()).or_default();
        let fresh = row.came.is_some_and(|came| seconds(came, now) < FRESH);
        let Some(preview) = &mut row.preview else {
            if live {
                let shown = if fresh { SharedString::default() } else { next.clone() };
                // Long ago, so nothing holds the next one back.
                let since = now.checked_sub(Duration::from_secs_f32(LINE_HOLD_MAX)).unwrap_or(now);
                row.preview = Some(Box::new(Preview { shown, before: SharedString::default(), since }));
                state.moving |= fresh && !next.is_empty();
                return whole(if fresh { SharedString::default() } else { next });
            }
            return whole(next);
        };
        let held = !live || preview.shown.is_empty() || seconds(preview.since, now) >= hold(&preview.shown);
        if preview.shown != next && held {
            preview.before = std::mem::replace(&mut preview.shown, next.clone());
            preview.since = now;
        }
        let share = (seconds(preview.since, now) / LINE_SWAP).min(1.0);
        state.moving |= share < 1.0 || preview.shown != next;
        if share >= 1.0 {
            return whole(preview.shown.clone());
        }
        Previewed { text: preview.shown.clone(), before: preview.before.clone(), share }
    }

    /// `row`, drawn under `key` in a transcript `column` wide, with its height
    /// easing to the one it needs.
    pub(super) fn seat(&self, key: &str, row: AnyElement, column: f32) -> AnyElement {
        self.seat_following(key, row, column, false)
    }

    /// The group follows its moving members' measured heights directly.
    pub(super) fn children_moving(&self, members: &[Member]) -> bool {
        let state = self.0.borrow();
        members.iter().any(|member| state.rows.get(&member.key).is_some_and(|row| {
            row.born.is_some() || row.disclosure == Disclosure::Closing || row.retiring
                || row.height.as_ref().is_some_and(|height| !height.spring.resting())
        }))
    }

    pub(super) fn seat_following(&self, key: &str, row: AnyElement, column: f32, direct: bool) -> AnyElement {
        if super::motion::reduced() {
            return row;
        }
        let now = gpui::frame_now();
        let (born, closing, retiring, closed) = self.0.borrow().rows.get(key).map_or((None, false, false, false), |row| {
            (row.born, row.disclosure == Disclosure::Closing, row.retiring, row.closed_seat())
        });
        if closed {
            return div().size(px(0.0)).into_any_element();
        }
        let row = if retiring {
            div().relative().child(gpui::unselectable(row))
                .child(div().absolute().inset_0().occlude()).into_any_element()
        } else {
            row
        };
        let share = born.map_or(1.0, |born| (seconds(born, now) / ENTER).min(1.0));
        let row = if share < 1.0 {
            div().w_full().opacity(share * (2.0 - share)).child(row).into_any_element()
        } else {
            row
        };
        Seat { rows: self.clone(), key: key.to_owned(), row, column, hole: 0.0, tail: 0.0, direct, closing, retiring }.into_any_element()
    }
}

impl Row {
    fn enter(&mut self, nth: usize, now: Instant) {
        self.born = Some(now + Duration::from_secs_f32(nth.min(ENTERING - 1) as f32 * STAGGER));
        self.height = None;
    }

    fn seen(&self, frame: u64) -> bool {
        self.height.as_ref().is_some_and(|height| height.visible && height.frame + 1 >= frame)
    }

    fn closed_seat(&self) -> bool {
        self.retiring && self.height.as_ref().is_none_or(|height| height.spring.target() == 0.0 && height.spring.resting())
    }
}

fn turn_row_suffix(key: &str) -> Option<&str> {
    let at = [":step:", ":live", ":trigger", ":process"]
        .iter()
        .find_map(|mark| key.find(mark))?;
    Some(&key[at..])
}

/// Whether `new` shows what `old` did under another key.
pub(super) fn replaces(old: &ChatLine, new: &ChatLine) -> bool {
    match (old, new) {
        (
            ChatLine::Assistant { text: old, live: true, .. },
            ChatLine::Assistant { text: new, .. },
        ) => {
            let same = shared_prefix(old, new);
            same > 0 && same * 10 >= old.len().min(new.len()) * 9
        }
        (ChatLine::User { text: old, .. }, ChatLine::User { text: new, .. }) => old == new,
        _ => {
            // A turn's rows are named after the turn until its message is saved.
            match (old.key(), new.key()) {
                (Some(old), Some(new)) if old.starts_with("turn:") && !new.starts_with("turn:") => {
                    turn_row_suffix(old).is_some_and(|old| turn_row_suffix(new) == Some(old))
                }
                _ => false,
            }
        }
    }
}

/// A row in its place.
struct Seat {
    rows: Rows,
    key: String,
    row: AnyElement,
    column: f32,
    hole: f32,
    tail: f32,
    direct: bool,
    closing: bool,
    retiring: bool,
}

impl Seat {
    /// The height to draw now; `None` for the one the row needs.
    fn height(&mut self, window: &mut Window) -> Option<f32> {
        let mut state = self.rows.0.borrow_mut();
        let now = gpui::frame_now();
        if state.still.is_some_and(|until| now < until) {
            return None;
        }
        let frame = state.frame;
        let row = state.rows.get_mut(&self.key)?;
        if let Some(hole) = &mut row.hole {
            let moving = hole.advance(now);
            self.hole = hole.spring.value();
            if moving {
                window.request_frame_here();
            } else {
                row.hole = None;
            }
        }
        if let Some(tail) = &mut row.tail {
            let moving = tail.advance(now);
            self.tail = tail.spring.value();
            if moving {
                window.request_frame_here();
            } else {
                row.tail = None;
            }
        }
        if self.direct {
            return None;
        }
        let waiting = row.born.is_some_and(|born| born > now);
        if row.born.is_some_and(|born| seconds(born, now) < ENTER) {
            window.request_frame_here();
        }
        let Some(height) = &mut row.height else {
            return row.born.is_some().then_some(0.0);
        };
        // A row that was out of sight did not move.
        if height.frame + 1 < frame {
            row.height = None;
            row.born = None;
            return None;
        }
        if height.column != self.column {
            height.column = self.column;
            height.reflows = Some(now + REFLOWING);
        }
        if !self.retiring && height.reflows.is_some_and(|until| now < until) {
            return None;
        }
        let dt = seconds(std::mem::replace(&mut height.at, now), now);
        if !waiting && height.spring.step(dt) {
            window.request_frame_here();
        }
        Some(height.spring.value())
    }

    /// Ease to the height the row needs from the one `shown`, if it differs.
    fn settle(&self, natural: f32, shown: Option<f32>, visible: bool, window: &mut Window) {
        let mut state = self.rows.0.borrow_mut();
        let frame = state.frame;
        let row = state.rows.entry(self.key.clone()).or_default();
        let start = if row.born.is_some() { (natural - GROW_MAX).max(0.0) } else { natural };
        let height = row.height.get_or_insert_with(|| Box::new(Height {
            spring: Spring::from_duration(start, GROW, 0.0),
            column: self.column,
            reflows: None,
            frame,
            visible,
            at: gpui::frame_now(),
        }));
        height.frame = frame;
        height.visible = visible;
        if shown.is_none() {
            height.spring.snap(natural);
        }
        if height.spring.target() == natural && height.spring.value() == natural {
            if row.born.is_some_and(|born| seconds(born, gpui::frame_now()) >= ENTER) {
                row.born = None;
            }
            if row.disclosure == Disclosure::Closing {
                row.disclosure = Disclosure::Closed;
                state.closing_groups.remove(&self.key);
                window.request_frame_here();
            }
            if self.retiring {
                window.request_frame_here();
            }
            return;
        }
        if height.spring.resting() {
            height.at = gpui::frame_now();
        }
        height.spring.set_target(natural);
        height.spring.hold_within(GROW_MAX);
        window.request_frame_here();
    }
}

impl IntoElement for Seat {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Seat {
    type RequestLayoutState = (Option<f32>, LayoutId);
    type PrepaintState = Option<ContentMask<Pixels>>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let height = self.height(window);
        let row = self.row.request_layout(window, cx);
        // Stacked from the top, a row keeps its own height under a smaller one.
        let mut inner = Style {
            display: gpui::Display::Flex,
            flex_direction: gpui::FlexDirection::Column,
            flex_shrink: 0.0,
            ..Style::default()
        };
        inner.size.width = relative(1.0).into();
        let inner = window.request_layout(inner, [row], cx);
        let mut style = Style {
            display: gpui::Display::Flex,
            flex_direction: gpui::FlexDirection::Column,
            ..Style::default()
        };
        style.size.width = relative(1.0).into();
        style.padding.top = px(self.hole).into();
        style.padding.bottom = px(self.tail).into();
        if let Some(height) = height {
            style.size.height = px(height + self.hole + self.tail).into();
        }
        (window.request_layout(style, [inner], cx), (height, inner))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (height, inner): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<ContentMask<Pixels>> {
        let natural = window.layout_bounds(*inner).size.height;
        self.settle(if self.retiring { 0.0 } else { f32::from(natural) }, *height,
            bounds.intersects(&window.sight()), window);
        let cut = self.closing || self.retiring || height.is_some_and(|height| height + 0.5 < f32::from(natural));
        // Only the bottom is cut: shadows and marks reach over the sides.
        let mask = cut.then(|| {
            let all = window.content_mask().bounds;
            ContentMask {
                bounds: Bounds::from_corners(
                    all.origin,
                    point(all.right(), bounds.bottom().max(all.top())),
                ),
            }
        });
        window.with_content_mask(mask.clone(), |window| self.row.prepaint(window, cx));
        mask
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        mask: &mut Option<ContentMask<Pixels>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(mask.take(), |window| self.row.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        Context, InteractiveElement, ListAlignment, ListState, Render,
        TestAppContext, VisualTestContext, list, size,
    };

    const FRAME: f32 = 1.0 / 120.0;

    fn after(start: Instant, seconds: f32) -> Instant {
        start + Duration::from_secs_f32(seconds)
    }

    fn heading_text(label: &'static str, glyph: &'static str, pausing: bool) -> HeadingText {
        HeadingText { label: label.into(), glyph, detail: "".into(), pausing }
    }

    #[test]
    fn work_heading_holds_three_titles_then_shows_only_the_latest() {
        let start = Instant::now();
        let first = heading_text("Reading files", "browse-outline", false);
        let last = heading_text("Calling tools", "sparkle", false);
        let mut heading = GroupHeading::new("group".into(), first.clone(), start, 0);
        let held = heading.sample(heading_text("Searching code", "search-outline", false), true, false, after(start, 0.1));
        assert_eq!(held.text.label, first.label);
        assert_eq!(held.due, Some(start + TITLE_HOLD));
        assert_eq!(heading.sample(last.clone(), true, false, after(start, 0.2)).text.label, first.label);
        let deadline = start + TITLE_HOLD;
        let next = heading.sample(last.clone(), true, false, deadline);
        assert_eq!((next.text.label, next.turn), (last.label.clone(), 1));
        assert_eq!(next.swap, Some((first.glyph, 0.0)));
        let halfway = heading.sample(last.clone(), true, false, deadline + TITLE_SWAP / 2);
        assert_eq!(halfway.swap, Some((first.glyph, 0.265)));
        let (leaving, spent) = halfway.before.expect("the old line goes");
        assert_eq!((leaving.label, spent), (first.label.clone(), 0.265));
        let done = heading.sample(last.clone(), true, false, deadline + TITLE_SWAP);
        assert!(done.swap.is_none() && done.before.is_none());

        let finished = heading_text("Read files", "browse-outline", false);
        let end = heading.sample(finished.clone(), false, false, deadline + Duration::from_millis(300));
        assert_eq!((end.text.label, end.turn), (finished.label, 1), "the finished title waits for nothing");
        assert!(end.swap.is_some() && end.before.is_none(), "its letters change in place");
        let reduced = heading.sample(last.clone(), true, true, after(start, 1.31));
        assert_eq!(reduced.text.label, last.label);
        assert!(reduced.swap.is_none() && reduced.before.is_none() && reduced.due.is_none());
    }

    #[test]
    fn a_short_pause_between_two_calls_keeps_the_title() {
        let start = Instant::now();
        let running = heading_text("Running commands", "api-outline", false);
        let thinking = heading_text("Ran commands, thinking about the next step", "think-outline", true);
        let preparing = heading_text("Preparing to run commands", "api-outline", true);
        let mut heading = GroupHeading::new("group".into(), running.clone(), start, 0);
        // Ten calls of 0.3 s with pauses of 1.7 s between them.
        for call in 0..10 {
            let begin = call as f32 * 2.0;
            for (at, next) in [(0.0, &running), (0.29, &running), (0.3, &thinking), (1.2, &thinking), (1.9, &preparing)] {
                let shown = heading.sample(next.clone(), true, false, after(start, begin + at));
                assert_eq!((shown.text.label, shown.turn), (running.label.clone(), 0), "call {call} at {at}");
            }
        }
        // A long pause is named, and the next call takes over from it at once.
        let long = after(start, 20.0);
        assert_eq!(heading.sample(running.clone(), true, false, long).turn, 0);
        let waiting = heading.sample(thinking.clone(), true, false, long);
        assert_eq!((waiting.turn, waiting.due), (0, Some(long + TITLE_PAUSE)));
        let named = heading.sample(thinking.clone(), true, false, long + TITLE_PAUSE);
        assert_eq!((named.text.label, named.turn), (thinking.label, 1));
        let next = heading.sample(running.clone(), true, false, long + TITLE_PAUSE + TITLE_HOLD);
        assert_eq!((next.text.label, next.turn), (running.label, 2));
    }

    #[test]
    fn work_heading_detail_remains_readable_during_fast_updates() {
        let start = Instant::now();
        let rows = Rows::default();
        let first = HeadingText { detail: "One".into(), ..heading_text("Thinking", "think-outline", true) };
        let mut title = GroupHeading::new("group".into(), first.clone(), start, 0);
        let mut readable = Vec::new();
        for tick in 0..30 {
            let now = start + Duration::from_millis(100 * tick);
            let detail = format!("Word {tick}").into();
            let next = title.sample(HeadingText { detail, ..first.clone() }, true, false, now);
            assert_eq!(next.text.label, first.label);
            assert!(next.swap.is_none() && next.due.is_none());
            let preview = rows.preview_at("group", next.text.detail, true, now);
            if preview.share == 1.0 && readable.last() != Some(&preview.text) {
                readable.push(preview.text);
            }
        }
        assert!(readable.len() >= 3, "{readable:?}");
    }

    /// Bytes shown in each frame of a text of `rate` bytes a second, which
    /// arrives every `every` seconds for `length` seconds and then ends.
    fn run(rate: f32, every: f32, length: f32) -> (Vec<usize>, f32) {
        let start = Instant::now();
        let mut reveal = Reveal::new(start);
        let (mut text, mut parts) = (String::new(), 0);
        let mut shown = Vec::new();
        for frame in 0.. {
            let time = frame as f32 * FRAME;
            while parts as f32 * every <= time.min(length) {
                parts += 1;
                let wanted = (parts as f32 * every * rate) as usize;
                while text.len() < wanted {
                    text.push(if text.len() % 6 == 5 { ' ' } else { 'a' });
                }
            }
            match reveal.pace(&text, time <= length, after(start, time)) {
                Some(pace) => shown.push(pace.end),
                None => return (shown, time - length),
            }
            assert!(time < length + 3.0, "it ends");
        }
        unreachable!()
    }

    #[test]
    fn a_preview_stays_and_never_goes_blank() {
        let rows = Rows::default();
        let start = Instant::now();
        rows.0.borrow_mut().rows.entry("r".into()).or_default().came = Some(start);
        let show = |next: &str, live, time| {
            rows.preview_at("r", next.to_owned().into(), live, after(start, time))
        };
        assert_eq!(show("", true, 0.0).text, "");
        let first = show("one", true, 0.1);
        assert_eq!((first.text.as_ref(), first.share), ("one", 0.0));
        // Lines that come too soon wait, and only the newest of them shows.
        assert_eq!(show("two", true, 0.1 + hold("one") - 0.01), Previewed { text: "one".into(), before: "".into(), share: 1.0 });
        assert!(rows.take_moving());
        let next = show("three", true, 0.1 + hold("one") + 0.01);
        assert_eq!((next.text.as_ref(), next.before.as_ref()), ("three", "one"));
        // The end does not wait.
        let last = show("one", false, 1.2);
        assert_eq!((last.text.as_ref(), last.before.as_ref()), ("one", "three"));
        // It is still coming in for a frame that did not build its row.
        rows.begin_frame();
        assert!(rows.take_moving());
        assert_eq!(show("one", false, 2.0).share, 1.0);
        assert!(!rows.take_moving());
        // A row that is opened again shows its line at once.
        rows.clear();
        assert_eq!(show("one", true, 3.0).text, "one");
    }

    #[test]
    fn text_keeps_up_with_any_number_of_tokens() {
        for rate in [20.0, 80.0, 400.0, 4_000.0, 40_000.0, 400_000.0] {
            for every in [0.005, 0.05, 0.25] {
                let (shown, rest) = run(rate, every, 2.0);
                assert!(shown.windows(2).all(|pair| pair[0] <= pair[1]), "it only grows");
                // Half way through it trails by a short time, not by an amount.
                let behind = rate - shown[(1.0 / FRAME) as usize] as f32;
                assert!(behind <= rate * 0.75 + WORD as f32, "{rate} {every}: {behind}");
                assert!(rest <= END_MAX + FADE + 0.1, "{rate} {every}: {rest}");
                // No frame shows much more than its share of the stream.
                let most = shown.windows(2).map(|pair| pair[1] - pair[0]).max().unwrap() as f32;
                let share = (rate * FRAME).max(rate * every / LAG * FRAME);
                assert!(most <= share * 4.0 + 12.0, "{rate} {every}: {most} in a frame");
            }
        }
    }

    #[test]
    fn a_long_answer_at_once_still_comes_in() {
        let start = Instant::now();
        let mut reveal = Reveal::new(start);
        let text = "word ".repeat(40_000);
        let first = reveal.pace(&text, false, after(start, FRAME)).unwrap();
        assert!(first.end < text.len() / 10);
        let mut frames = 1;
        while reveal.pace(&text, false, after(start, frames as f32 * FRAME)).is_some() {
            frames += 1;
        }
        assert!((0.2..1.1).contains(&(frames as f32 * FRAME)), "{frames}");
    }

    #[test]
    fn words_show_as_a_whole() {
        let text = "Hello wonderful world";
        assert_eq!(word_end(text, 3), 0);
        assert_eq!(word_end(text, 5), 5);
        assert_eq!(word_end(text, 12), 5);
        // The last word may go on.
        assert_eq!(word_end(text, 21), 15);
        assert_eq!(word_end("你好世界", 7), 6);
        let flag = "👩\u{200d}🚀 ok";
        assert_eq!(word_end(flag, 7), 0);
        let long = "a".repeat(100);
        assert_eq!(word_end(&long, 50), 50);
    }

    #[test]
    fn a_pause_shows_the_last_word_and_a_changed_text_keeps_what_is_alike() {
        let start = Instant::now();
        let mut reveal = Reveal::new(start);
        let mut end = 0;
        for frame in 0..60 {
            end = reveal.pace("Hello wor", true, after(start, frame as f32 * FRAME)).unwrap().end;
            assert!(end != 8, "no part of a word");
        }
        assert_eq!(end, 9);
        let now = after(start, 60.0 * FRAME);
        assert!(reveal.pace("Hello you", true, now).unwrap().end <= 6);
        assert!(!Reveal::after("shown", start).moving());
    }

    fn step(key: &str) -> ChatLine {
        ChatLine::MaxTokens { key: key.into() }
    }

    fn open_group(count: usize) -> ChatLine {
        ChatLine::Summary {
            key: "work:step:0:group".into(), history_span: None, top: 0.0, kinds: Vec::new(), live: None, expanded: true,
            members: (0..count).map(|ix| super::super::steps::Member {
                key: format!("work:step:{ix}"), step: super::super::activity::Step::new(super::super::activity::StepKind::Read),
                expanded: false, depth: 0, seat: super::super::steps::Seat::Row, guides: Vec::new(),
            }).collect(),
        }
    }

    #[test]
    fn open_group_members_arrive_in_a_bounded_stagger() {
        let rows = Rows::default();
        let before = [open_group(1)];
        let after = [open_group(11)];
        rows.update(&[], &before, Change::Placed);
        let now = Instant::now();
        rows.0.borrow_mut().rows.entry(before[0].key().unwrap().into()).or_default().height = Some(Box::new(Height {
            spring: Spring::from_duration(50.0, GROW, 0.0), column: 500.0, reflows: None, frame: 0,
            visible: true, at: now,
        }));
        assert!(rows.0.borrow().rows.get("work:step:0").is_none_or(|row| row.born.is_none()));
        rows.update(&before, &after, Change::Arrived);
        let state = rows.0.borrow();
        let born = |ix| state.rows.get(&format!("work:step:{ix}")).and_then(|row| row.born);
        let first = born(1).expect("new member has an entrance");
        for ix in 1..=10 {
            let delay = Duration::from_secs_f32((ix - 1).min(ENTERING - 1) as f32 * STAGGER);
            assert_eq!(born(ix), Some(first + delay));
        }
        drop(state);
        let restored = Rows::default();
        restored.update(&[], &after, Change::Placed);
        assert!(restored.0.borrow().rows.values().all(|row| row.born.is_none()));
    }

    #[test]
    fn program_close_keeps_painted_children_in_their_seats() {
        use super::super::steps;
        let program = "work:step:0";
        let visible = "work:step:1";
        let hidden = "work:step:2";
        for grouped in [false, true] {
            let rows = Rows::default();
            let ChatLine::Summary { mut members, .. } = open_group(3) else { unreachable!() };
            members[0].seat = steps::Seat::Program { sub_calls: Vec::new(), collapsible: true };
            members[0].expanded = true;
            members[1].depth = 1;
            members[2].depth = 1;
            steps::assign_guides(&mut members);
            let lines = |members: Vec<Member>| {
                if grouped {
                    vec![ChatLine::Summary {
                        key: "program-group".into(), history_span: None, top: 0.0, kinds: Vec::new(),
                        live: None, expanded: true, members,
                    }]
                } else {
                    members.into_iter().map(|member| ChatLine::Step { top: 0.0, member }).collect()
                }
            };
            let before = lines(members.clone());
            rows.update(&[], &before, Change::Placed);
            rows.0.borrow_mut().rows.entry(visible.into()).or_default().height = Some(Box::new(Height {
                spring: Spring::from_duration(74.0, GROW, 0.0), column: 500.0, reflows: None,
                frame: 0, visible: true, at: Instant::now(),
            }));
            members[0].expanded = false;
            members.truncate(1);
            let closed = lines(members);
            let mut next = closed.clone();
            rows.retire_program(program, &before);
            rows.seat_retiring_programs(&mut next);
            let keys: Vec<_> = next.iter().flat_map(keys).collect();
            assert!(keys.contains(&visible), "the painted child must remain during collapse");
            assert!(!keys.contains(&hidden), "nothing offscreen needs a retiring row");
            rows.update(&before, &next, Change::Toggled);
            let move_child = |height| {
                let mut state = rows.0.borrow_mut();
                let child = state.rows.get_mut(visible).unwrap();
                assert!(child.retiring);
                child.height.as_mut().unwrap().spring.snap(height);
            };
            move_child(32.0);
            rows.reopen_program(program);
            rows.update(&next, &before, Change::Toggled);
            let state = rows.0.borrow();
            let child = &state.rows[visible];
            assert!(!child.retiring && child.born.is_none());
            assert_eq!(child.height.as_ref().unwrap().spring.value(), 32.0);
            drop(state);

            rows.retire_program(program, &before);
            move_child(0.0);
            assert!(rows.finish_program_closes());
            assert!(!rows.finish_program_closes(), "the completed close is reported once");
            rows.update(&next, &closed, Change::Placed);
            assert!(!rows.0.borrow().rows.contains_key(visible));
        }
    }

    #[gpui::test]
    fn a_retiring_program_seat_paints_until_its_height_reaches_zero(cx: &mut TestAppContext) {
        struct Branch {
            rows: Rows,
            painted: Rc<std::cell::Cell<bool>>,
        }
        impl Render for Branch {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                self.rows.begin_frame();
                let painted = self.painted.clone();
                let child = gpui::canvas(|_, _, _| (), move |_, _, window, _| {
                    painted.set(window.content_mask().bounds.size.height > px(0.0));
                }).h(px(80.0)).w_full();
                div().size_full().child(self.rows.seat("child", child.into_any_element(), 400.0))
            }
        }
        let painted = Rc::new(std::cell::Cell::new(false));
        let (branch, cx) = cx.add_window_view(|_, _| Branch { rows: Rows::default(), painted: painted.clone() });
        let draw = |cx: &mut VisualTestContext| {
            painted.set(false);
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            painted.get()
        };
        assert!(draw(cx));
        branch.update(cx, |branch, cx| {
            branch.rows.0.borrow_mut().rows.get_mut("child").unwrap().retiring = true;
            cx.notify();
        });
        assert!(draw(cx), "the first closing frame still draws the content");
        let until = Instant::now() + Duration::from_secs(5);
        while draw(cx) {
            assert!(Instant::now() < until, "the child still paints after the seat closed");
            std::thread::yield_now();
        }
        assert!(!draw(cx));
    }

    fn reply(key: &str, text: &str, live: bool) -> ChatLine {
        ChatLine::Assistant {
            key: key.into(),
            top: 0.0,
            text: SharedString::from(text.to_owned()),
            live,
            stopped: false,
            files: Vec::new(),
        }
    }

    #[test]
    fn a_saved_reply_goes_on_where_the_live_one_was() {
        let rows = Rows::default();
        let now = Instant::now();
        let text = "one two three four five six seven eight nine ten".repeat(20);
        let live = [reply("live:a:0", &text, true)];
        rows.update(&[], &live, Change::Arrived);
        let shown = |key: &str, live: bool, seconds: f32| {
            rows.pace_at(key, "", &text, live, after(now, seconds)).map(|pace| pace.end)
        };
        shown("live:a:0", true, 0.0);
        let before = shown("live:a:0", true, 0.05).unwrap();
        assert!(before > 0 && before < text.len());
        let saved = [reply("seq:4:0", &text, false)];
        rows.update(&live, &saved, Change::Arrived);
        let next = shown("seq:4:0", false, 0.06).unwrap();
        assert!(next >= before && next < text.len(), "{before} {next}");
        assert_eq!(shown("seq:4:0", false, 2.0), Some(text.len()));
        assert_eq!(shown("seq:4:0", false, 3.0), None);
    }

    #[test]
    fn only_what_a_running_turn_adds_comes_in() {
        let text = "some words that were there before".to_owned();
        let shown = |change: Change, live: bool| {
            let rows = Rows::default();
            rows.update(&[], &[reply("r", &text, live)], change);
            rows.pace("r", "", &text, live).map(|pace| pace.end)
        };
        assert_eq!(shown(Change::Arrived, false), Some(0));
        assert_eq!(shown(Change::Placed, false), None);
        assert_eq!(shown(Change::Toggled, false), None);
        let came = |change: Change| {
            let rows = Rows::default();
            rows.update(&[], &[reply("r", &text, false)], change);
            rows.came("r").is_some()
        };
        assert!(came(Change::Arrived));
        assert!(!came(Change::Placed) && !came(Change::Toggled));
        // A turn that runs when the chat opens goes on from what it has.
        assert_eq!(shown(Change::Placed, true), Some(text.len()));
    }

    /// A chat of 40 px rows at its floor, with a last row under the new ones.
    struct Chat {
        list: ListState,
        lines: Vec<ChatLine>,
        rows: Rows,
        tall: f32,
    }

    impl Render for Chat {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.rows.begin_frame();
            self.list.scroll_to(gpui::ListOffset { item_ix: self.lines.len(), offset_in_item: px(0.0) });
            let keys: Vec<String> = self.lines.iter().map(|line| line.key().unwrap().to_owned()).collect();
            let (rows, tall) = (self.rows.clone(), self.tall);
            // 40 px high in a wide column and 80 px in a narrow one.
            let wrapping = |ix: u64| {
                let word = || div().w(px(150.0)).h(px(40.0));
                gpui::lazy_block(ix as usize, 9000 + ix, px(0.0), move |_, _| {
                    div().flex().flex_wrap().child(word()).child(word()).into_any_element()
                })
                .within(px(0.0))
            };
            list(self.list.clone(), move |at, window, _| {
                let name = keys[at].clone();
                let row = match name.as_str() {
                    "long" => div().flex().flex_col().children((0..8).map(wrapping)),
                    "tall" => div().h(px(tall)),
                    _ => div().h(px(40.0)),
                };
                let row = row.w_full().debug_selector(move || name.clone());
                rows.seat(&keys[at], row.into_any_element(), f32::from(window.viewport_size().width))
            })
            .size_full()
        }
    }

    impl Chat {
        fn set(&mut self, keys: &[&str], change: Change, cx: &mut Context<Self>) {
            self.put(keys.iter().map(|key| step(key)).collect(), change, cx);
        }

        fn put(&mut self, next: Vec<ChatLine>, change: Change, cx: &mut Context<Self>) {
            self.rows.update(&self.lines, &next, change);
            let before = self.lines.len();
            let kept = before.min(next.len());
            for ix in (0..kept).filter(|&ix| self.lines[ix] != next[ix]) {
                self.list.remeasure(ix..ix + 1);
            }
            self.list.splice(kept..before, next.len() - kept);
            self.lines = next;
            cx.notify();
        }
    }

    fn chat(cx: &mut TestAppContext) -> (gpui::Entity<Chat>, &mut VisualTestContext) {
        let (view, cx) = cx.add_window_view(|_, _| Chat {
            list: ListState::new(0, ListAlignment::Top, px(200.0)),
            lines: Vec::new(),
            rows: Rows::default(),
            tall: 40.0,
        });
        cx.simulate_resize(size(px(400.0), px(200.0)));
        view.update(cx, |chat, cx| {
            chat.set(&["a", "b", "c", "d", "e", "f", "tall", "last"], Change::Placed, cx);
            // It was opened long ago.
            chat.rows.0.borrow_mut().still = None;
        });
        cx.run_until_parked();
        (view, cx)
    }

    /// Tops of the rows `names` in every frame until nothing moves.
    /// Where the rows were in each frame, and how long the frame let wait.
    struct Frames<const N: usize>(Vec<[f32; N]>, Vec<Duration>);

    impl<const N: usize> std::ops::Deref for Frames<N> {
        type Target = Vec<[f32; N]>;

        fn deref(&self) -> &Self::Target {
            &self.0
        }
    }

    impl<const N: usize> Frames<N> {
        /// No jump in the way of the first row. The rows follow the clock, so
        /// a frame that came late may show a longer step.
        fn smooth(&self) {
            for (pair, waited) in self.0.windows(2).zip(&self.1[1..]) {
                let step = 12.0 * (waited.as_secs_f32() / 0.016).max(1.0);
                assert!((pair[1][0] - pair[0][0]).abs() < step, "{waited:?} {:?}", self.0);
            }
        }
    }

    fn watch<const N: usize>(names: [&'static str; N], cx: &mut VisualTestContext) -> Frames<N> {
        let mut frames = Frames(Vec::new(), Vec::new());
        let mut last = Instant::now();
        for _ in 0..80 {
            let now = Instant::now();
            frames.1.push(now - std::mem::replace(&mut last, now));
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            frames.0.push(names.map(|name| cx.debug_bounds(name).map_or(0.0, |at| f32::from(at.top()))));
            std::thread::sleep(Duration::from_millis(8));
        }
        frames
    }

    #[gpui::test]
    fn a_new_row_moves_the_chat_and_not_the_row_under_it(cx: &mut TestAppContext) {
        let (view, cx) = chat(cx);
        assert_eq!(watch(["f", "last"], cx)[0], [80.0, 160.0]);
        view.update(cx, |chat, cx| {
            chat.set(&["a", "b", "c", "d", "e", "f", "tall", "new", "last"], Change::Arrived, cx);
        });
        let frames = watch(["f", "last"], cx);
        assert_eq!(frames.last(), Some(&[40.0, 160.0]));
        assert!(frames[0][0] > 70.0, "it starts where it was: {:?}", *frames);
        frames.smooth();
        assert!(frames.iter().all(|frame| (frame[1] - 160.0).abs() < 1.0), "{:?}", *frames);
    }

    #[gpui::test]
    fn a_row_that_grows_or_goes_moves_smoothly(cx: &mut TestAppContext) {
        let (view, cx) = chat(cx);
        watch(["f"], cx);
        view.update(cx, |chat, cx| {
            chat.tall = 90.0;
            cx.notify();
        });
        let frames = watch(["f", "last"], cx);
        assert_eq!(frames.last(), Some(&[30.0, 160.0]));
        frames.smooth();
        view.update(cx, |chat, cx| {
            chat.set(&["a", "b", "c", "d", "e", "f", "last"], Change::Toggled, cx);
        });
        let frames = watch(["f", "last"], cx);
        assert_eq!(frames.last(), Some(&[120.0, 160.0]));
        frames.smooth();
    }

    #[gpui::test]
    fn the_end_of_a_run_glides_the_answer_to_its_place(cx: &mut TestAppContext) {
        let (view, cx) = chat(cx);
        // Short enough to show from its top, as a new chat does.
        cx.simulate_resize(size(px(400.0), px(400.0)));
        let text = "an answer that is on its way";
        view.update(cx, |chat, cx| {
            let next = vec![step("a"), step("b"), step("read"), step("write"), reply("turn:1:r", text, true), step("wait")];
            chat.put(next, Change::Placed, cx);
        });
        assert_eq!(watch(["turn:1:r"], cx).last(), Some(&[160.0]));
        // The work folds behind one row, the reply is saved under another key
        // and the waiting row gives way to the actions.
        view.update(cx, |chat, cx| {
            let next = vec![step("a"), step("b"), step("took"), reply("r", text, false), step("actions")];
            chat.put(next, Change::Arrived, cx);
        });
        let frames = watch(["r"], cx);
        assert_eq!(frames.last(), Some(&[120.0]));
        frames.smooth();
        assert!(frames[0][0] > 150.0, "it starts where it was: {:?}", *frames);
        assert!(frames.windows(2).all(|pair| pair[1][0] <= pair[0][0] + 0.5), "one way only: {:?}", *frames);
    }

    #[gpui::test]
    fn buttons_that_come_after_the_waiting_row_left_move_nothing_back(cx: &mut TestAppContext) {
        let (view, cx) = chat(cx);
        let running = ["a", "b", "c", "d", "r", "wait"];
        let answered = ["a", "b", "c", "d", "r"];
        let ended = ["a", "b", "c", "d", "r", "actions"];
        // A chat that shows from its top, then one that follows its bottom.
        for (height, top) in [(400.0, 160.0), (200.0, 120.0)] {
            cx.simulate_resize(size(px(400.0), px(height)));
            view.update(cx, |chat, cx| chat.set(&running, Change::Placed, cx));
            assert_eq!(watch(["r"], cx).last(), Some(&[top]));
            view.update(cx, |chat, cx| chat.set(&answered, Change::Arrived, cx));
            for _ in 0..5 {
                cx.update(|window, _| window.refresh());
                cx.run_until_parked();
                assert_eq!(f32::from(cx.debug_bounds("r").unwrap().top()), top, "at {height}");
                std::thread::sleep(Duration::from_millis(8));
            }
            view.update(cx, |chat, cx| chat.set(&ended, Change::Arrived, cx));
            let frames = watch(["r"], cx);
            assert!(frames.iter().all(|frame| (frame[0] - top).abs() < 1.0), "at {height}: {:?}", *frames);
        }
        // With no buttons the room closes, and the rows go down once.
        view.update(cx, |chat, cx| chat.set(&running, Change::Placed, cx));
        watch(["r"], cx);
        view.update(cx, |chat, cx| chat.set(&answered, Change::Arrived, cx));
        let mut frames = watch(["r"], cx);
        std::thread::sleep(TAIL_HOLD);
        let rest = watch(["r"], cx);
        frames.0.extend(rest.0);
        frames.1.extend(rest.1);
        assert_eq!(frames.last(), Some(&[160.0]));
        assert!(frames.windows(2).all(|pair| pair[1][0] + 0.5 >= pair[0][0]), "one way only: {:?}", *frames);
    }

    #[gpui::test]
    fn a_picture_that_loads_in_an_opened_chat_takes_its_room_at_once(cx: &mut TestAppContext) {
        let (view, cx) = chat(cx);
        watch(["f"], cx);
        view.update(cx, |chat, cx| {
            chat.rows.0.borrow_mut().still = Some(Instant::now() + SETTLING);
            chat.tall = 90.0;
            cx.notify();
        });
        assert!(watch(["f", "last"], cx).iter().all(|frame| *frame == [30.0, 160.0]));
    }

    #[gpui::test]
    fn rows_of_an_opened_chat_do_not_move(cx: &mut TestAppContext) {
        let (view, cx) = chat(cx);
        view.update(cx, |chat, cx| {
            chat.set(&["a", "b", "c", "d", "e", "f", "g", "tall", "last"], Change::Placed, cx);
        });
        assert!(watch(["last", "f"], cx).iter().all(|frame| *frame == [160.0, 40.0]));
    }

    #[gpui::test]
    fn a_reply_that_wraps_anew_leaves_no_gap(cx: &mut TestAppContext) {
        let (view, cx) = chat(cx);
        view.update(cx, |chat, cx| chat.set(&["a", "long", "last"], Change::Placed, cx));
        watch(["last"], cx);
        for width in [250.0, 400.0] {
            cx.simulate_resize(size(px(width), px(200.0)));
            let gaps: Vec<f32> = (0..30)
                .map(|_| {
                    let (long, last) = (cx.debug_bounds("long").unwrap(), cx.debug_bounds("last").unwrap());
                    cx.update(|window, _| window.refresh());
                    cx.run_until_parked();
                    std::thread::sleep(Duration::from_millis(8));
                    f32::from(last.top() - long.bottom())
                })
                .collect();
            assert!(gaps.iter().all(|gap| *gap == 0.0), "at {width}: {gaps:?}");
        }
    }
}
