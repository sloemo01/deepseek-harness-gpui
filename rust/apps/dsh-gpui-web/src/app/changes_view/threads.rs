//! Review threads among the lines of the files.
//!
//! Port of ReviewThreads.tsx and of the thread parts of ChangesTab.tsx.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::atoms::{
    ButtonSize, ButtonVariant, TagTone, button, tag,
};
use dsh_experimental_client_ui_forge::units::u044::types::{
    DiffSide, ForgeAnchor, ForgeReviewComment, ForgeReviewData, ForgeReviewThread,
    ReviewThreadSubject,
};
use dsh_experimental_client_ui_forge::units::u048a::diff_rows::text_lines;
use dsh_experimental_client_ui_forge::units::u048a::format::format_ago;
use dsh_experimental_client_ui_forge::units::u050c::review_threads::{
    ThreadFilter, ThreadPlace, ThreadView, anchor_range, hunk_excerpt, in_file_order,
};
use dsh_experimental_client_ui_forge::units::u050c::thread_state::{
    PlacedThread, PlacedThreads, ThreadRead, ThreadReadResult, place_threads,
};
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{
    AnyElement, App, Context, FocusHandle, FontWeight, ListHorizontalSizingBehavior,
    ScrollStrategy, SharedString, UniformListScrollHandle, Window, div, prelude::*, px,
    uniform_list,
};
use serde_json::json;

use super::host::Call;
use super::model::{Between, Body, Card, Cell, Drawn};
use super::rows::{Columns, tint};
use super::toolbar::short;
use super::writes::{Rights, Writes};
use super::{ChangesEvent, ChangesView, Chosen, Quote, Track, lines, records};
use crate::app::forge_panel::{ForgeCopy, Source, unary};
use crate::app::md::{self, Mentions};
use crate::app::motion;
use crate::app::review_page::avatar;

/// Widest a thread among the lines gets.
pub(super) const WIDEST: f32 = 720.0;
/// Tallest the file at a thread's commit gets.
const ORIGINAL: f32 = 320.0;
const ORIGINAL_LINE: f32 = 20.0;
/// View width below which the cards move closer to the edges.
const NARROW: f32 = 480.0;

/// The file a thread was written on, as its commit holds it.
struct Original {
    /// `None` while it is read, and why it could not be.
    lines: Option<Result<Rc<Vec<SharedString>>, SharedString>>,
    scroll: UniformListScrollHandle,
}

/// A thread the reader opened whose changes may still be read.
struct Wanted {
    id: String,
    path: String,
    url: Option<String>,
}

/// The review threads of the change request and what the reader opened of them.
pub(super) struct Threads {
    read: ThreadRead,
    /// What the read that started last was for.
    asked: Option<String>,
    pub(super) placed: Rc<PlacedThreads>,
    /// Commits the code host does not have anymore.
    gone: HashSet<String>,
    /// Resolved threads that show whole.
    open: HashSet<String>,
    /// Files whose outdated threads are folded.
    folded: HashSet<String>,
    originals: HashMap<String, Original>,
    /// The thread shown last.
    pub(super) focus: Option<String>,
    wanted: Option<Wanted>,
    /// The thread to center once its card is laid out.
    centering: Option<String>,
    pub(super) list_open: bool,
    pub(super) list_focus: FocusHandle,
    pub(super) filter: ThreadFilter,
    /// The threads show, so that the toolbar offers their list.
    shown: Option<(usize, bool)>,
    /// What the user can do with them, while they are those of the head.
    rights: Option<Rights>,
    pub(super) writes: Writes,
    failure: Option<String>,
}

impl Threads {
    pub(super) fn new(cx: &App) -> Self {
        Self {
            read: ThreadRead::new(),
            asked: None,
            placed: Rc::default(),
            gone: HashSet::new(),
            open: HashSet::new(),
            folded: HashSet::new(),
            originals: HashMap::new(),
            focus: None,
            wanted: None,
            centering: None,
            list_open: false,
            list_focus: cx.focus_handle(),
            filter: ThreadFilter::Unresolved,
            shown: None,
            rights: None,
            writes: Writes::default(),
            failure: None,
        }
    }

    /// Offer the list of `count` threads.
    #[cfg(test)]
    pub(super) fn show(&mut self, count: usize) {
        self.shown = Some((count, false));
    }

    #[cfg(test)]
    pub(super) fn allow(&mut self, rights: Rights) {
        self.rights = Some(rights);
    }

    /// How many threads there are, or `None` while none can be listed.
    pub(super) fn count(&self) -> Option<usize> {
        let (count, truncated) = self.shown?;
        (count > 0 || truncated).then_some(count)
    }

    /// Whether the code host has more threads than it listed.
    pub(super) fn truncated(&self) -> bool {
        self.shown.is_some_and(|(_, truncated)| truncated)
    }

    pub(super) fn rights(&self) -> Option<&Rights> {
        self.rights.as_ref()
    }

    pub(super) fn failure(&self) -> Option<String> {
        self.failure.clone()
    }

    pub(super) fn unresolved(&self, path: &str) -> u32 {
        self.placed.unresolved.get(path).copied().unwrap_or(0)
    }

    fn unfolded(&self, thread: &ForgeReviewThread) -> bool {
        !thread.resolved || self.open.contains(&thread.id) || self.writes.drafts(&thread.id)
    }
}

/// The threads of one open file by what they stand under.
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Beside {
    pub(super) above: Vec<Between>,
    pub(super) rows: HashMap<usize, Vec<Between>>,
    pub(super) below: Vec<Between>,
}

/// Put the threads of a file among the rows of its body. A thread whose line no
/// row shows or hides follows them.
fn beside<'a>(
    own: impl Iterator<Item = (usize, &'a ThreadPlace)>,
    written: &[(Card, DiffSide, u32)],
    body: &Body,
    folded: bool,
) -> Beside {
    let mut beside = Beside::default();
    let mut lines: HashMap<usize, [Vec<Card>; 2]> = HashMap::new();
    let mut outdated = Vec::new();
    let mut stand = |card, side, line, below: &mut Vec<Between>| match body.row_of(side, line) {
        Some(row) => {
            let sides = lines.entry(row).or_default();
            sides[usize::from(side == DiffSide::R)].push(card);
        }
        None => below.push(Between::Card(card)),
    };
    for (card, side, line) in written {
        stand(*card, *side, *line, &mut beside.below);
    }
    for (at, place) in own {
        match place {
            ThreadPlace::File => beside.above.push(Between::Card(Card::Thread(at))),
            ThreadPlace::Outdated { .. } => outdated.push(at),
            ThreadPlace::Elsewhere => {}
            ThreadPlace::Line { side, end_line, .. } => {
                stand(Card::Thread(at), *side, *end_line, &mut beside.below);
            }
        }
    }
    for (row, [left, right]) in lines {
        let notes = if matches!(body.rows[row], Drawn::Pair { .. }) {
            vec![Between::Sides { row, left, right }]
        } else {
            left.into_iter().chain(right).map(Between::Card).collect()
        };
        beside.rows.insert(row, notes);
    }
    if !outdated.is_empty() {
        beside.below.push(Between::Outdated(outdated.len()));
        if !folded {
            beside
                .below
                .extend(outdated.into_iter().map(Card::Thread).map(Between::Card));
        }
    }
    beside
}

impl ChangesView {
    // ---- reading ----

    /// Read the threads with every status that arrives while the view shows.
    pub(super) fn read_threads(&mut self, cx: &mut Context<Self>) {
        let Source::Change(url) = &self.source else {
            return;
        };
        let Some(head) = self.head().filter(|head| !head.is_empty()) else {
            return;
        };
        let entry = self.entry.as_ref();
        let revision = entry.map_or(0, |entry| entry.review_revision);
        let updated = entry
            .and_then(|entry| entry.snapshot.as_ref())
            .map(|snapshot| snapshot.updated_at.as_str())
            .unwrap_or_default();
        let asked = format!(
            "{head}\n{updated}\n{}\n{}\n{revision}\n{}",
            self.status(),
            self.attempt,
            self.threads.writes.revision
        );
        if self.threads.asked.as_ref() == Some(&asked) {
            return;
        }
        let url = url.clone();
        let fresh = self.threads.read.begin_read(u64::from(self.attempt));
        self.threads.asked = Some(asked.clone());
        let args = json!({"url": url, "headSha": head, "fresh": fresh});
        let (method, args) = self.remote(Call::Threads, args);
        cx.spawn(async move |this, cx| {
            let result = unary::<ForgeReviewData>(method, args).await;
            let _ = this.update(cx, |view, cx| {
                if view.threads.asked.as_ref() != Some(&asked) {
                    return;
                }
                let result = match result {
                    Ok(review) => ThreadReadResult::Ok(review),
                    Err(failure) => {
                        log::warn!("forge thread read failed: {}", failure.message);
                        ThreadReadResult::Failed {
                            code: failure.code.unwrap_or_default(),
                            message: failure.message,
                        }
                    }
                };
                view.threads.read.apply(&url, result);
                view.place_again();
                cx.notify();
            });
        })
        .detach();
    }

    /// Place the threads in the files that were read last. Returns whether any
    /// of them moved.
    pub(super) fn place_threads(&mut self) -> bool {
        let Source::Change(url) = &self.source else {
            return false;
        };
        let read = self.threads.read.shown(url);
        self.threads.failure = read.failure;
        let head = self.head().unwrap_or_default();
        let placed = self.data.as_ref().and_then(|data| {
            let end = data.head_sha.clone()?;
            let whole = data.commits == super::ShownCommits::All;
            let review = read
                .review
                .filter(|review| review.head_sha == head && (!whole || end == head))?;
            let rights = Rights {
                head: head.clone(),
                pending: review.pending_review.clone(),
                can_review: review.viewer_can_review,
                events: review.review_events.clone(),
            };
            let view = ThreadView {
                head,
                end,
                commits: data.commits,
                gone: self.threads.gone.clone(),
            };
            let shown = (review.threads.len(), review.truncated);
            let placed = place_threads(Some(&review), Some(&view));
            Some((placed, (shown, rights)))
        });
        let (placed, known) = placed.unzip();
        let (shown, rights) = known.unzip();
        let placed = placed.unwrap_or_default();
        self.threads.shown = shown;
        self.threads.rights = rights;
        let moved = *self.threads.placed != placed;
        if moved {
            self.threads.placed = Rc::new(placed);
        }
        moved
    }

    /// Place the threads and lay the files out again when that moves any.
    pub(super) fn place_again(&mut self) {
        if self.place_threads() {
            self.selection.clear();
            self.arrange();
        }
    }

    /// The code host does not have `commit` anymore.
    pub(super) fn lose_commit(&mut self, commit: String) {
        self.threads.gone.insert(commit);
        self.threads.wanted = None;
    }

    // ---- where they stand ----

    pub(super) fn threads_beside(
        &self,
        path: &str,
        records: &[(usize, DiffSide, u32)],
        body: &Body,
    ) -> Beside {
        let own = self.threads.placed.entries.iter().enumerate();
        let own = own
            .filter(|(_, entry)| entry.thread.path == path)
            .map(|(at, entry)| (at, &entry.place));
        let forms = self.lines.forms_of(path).into_iter();
        let forms = forms.map(|(at, side, line)| (Card::Form(at), side, line));
        let records = records.iter();
        let records = records.map(|(at, side, line)| (Card::Record(*at), *side, *line));
        let written: Vec<_> = forms.chain(records).collect();
        beside(own, &written, body, self.threads.folded.contains(path))
    }

    /// About how tall a note is, before it was laid out.
    pub(super) fn note_height(&self, note: &Between) -> f32 {
        let card = |card: &Card| {
            let at = match card {
                Card::Thread(at) => at,
                Card::Form(_) => return 210.0,
                Card::Record(_) => return records::HEIGHT,
            };
            let thread = &self.threads.placed.entries[*at].thread;
            if self.threads.unfolded(thread) {
                100.0 + 54.0 * thread.comments.len() as f32
            } else {
                42.0
            }
        };
        match note {
            Between::Card(one) => card(one),
            Between::Outdated(_) => 32.0,
            Between::Sides { left, right, .. } => {
                let tall = |side: &[Card]| side.iter().map(card).sum::<f32>();
                tall(left).max(tall(right))
            }
        }
    }

    /// The item that holds the card of a thread.
    pub(super) fn card_item(&self, id: &str) -> Option<usize> {
        let is = |card: &Card| match card {
            Card::Thread(at) => self.threads.placed.entries[*at].thread.id == id,
            Card::Form(_) | Card::Record(_) => false,
        };
        self.items.iter().position(|item| match item {
            super::Item::Note(_, note) => match &*self.notes[*note] {
                Between::Card(card) => is(card),
                Between::Sides { left, right, .. } => left.iter().chain(right).any(is),
                Between::Outdated(_) => false,
            },
            _ => false,
        })
    }

    // ---- going to one ----

    /// Show a thread in its file, unfolded and centered. With `written` an
    /// outdated one shows in the changes up to the commit it was written on,
    /// where its lines still are. Chosen commits that do not show the thread
    /// give way to all commits. A thread on a file that all commits lack opens
    /// on the code host.
    pub(super) fn open_thread(
        &mut self,
        entry: &PlacedThread,
        written: bool,
        cx: &mut Context<Self>,
    ) {
        let PlacedThread { thread, place } = entry;
        let url = thread
            .comments
            .first()
            .and_then(|comment| comment.url.clone());
        let held = self
            .current()
            .is_some_and(|data| data.files.iter().any(|file| file.path == thread.path));
        let based = self
            .entry
            .as_ref()
            .and_then(|entry| entry.snapshot.as_ref())
            .is_some_and(|snapshot| snapshot.base_sha.is_some());
        let original = thread
            .original
            .as_ref()
            .filter(|_| written && based && *place == ThreadPlace::Outdated { lost: false });
        if let Some(original) = original {
            self.choose_commits(Chosen::UpTo(original.commit.clone()), cx);
        } else if *place == ThreadPlace::Elsewhere || (!held && self.commits.chosen != Chosen::All)
        {
            self.choose_commits(Chosen::All, cx);
        } else if !held && self.current().is_some() {
            if let Some(url) = url {
                crate::platform::open_url(&url);
            }
            return;
        }
        self.threads.open.insert(thread.id.clone());
        self.threads.folded.remove(&thread.path);
        self.threads.focus = Some(thread.id.clone());
        self.threads.wanted = Some(Wanted {
            id: thread.id.clone(),
            path: thread.path.clone(),
            url,
        });
        self.settle(cx);
    }

    /// Go to the thread the reader opened, once its changes are read.
    pub(super) fn settle(&mut self, cx: &mut Context<Self>) {
        if self.current().is_none() {
            return;
        }
        let Some(wanted) = self.threads.wanted.take() else {
            return;
        };
        let mut files = self.data.iter().flat_map(|data| &data.files);
        let file = files.find(|file| file.path == wanted.path);
        let Some(file) = file.cloned() else {
            if let Some(url) = wanted.url {
                crate::platform::open_url(&url);
            }
            return;
        };
        if !self.passes(&file, &self.lens) {
            self.lens = super::ChangesLens::All;
            if self
                .filters
                .kept()
                .is_some_and(|files| !files.contains_key(&file.path))
            {
                self.choose_filter(None, cx);
            }
            self.hide_tests = self.hide_tests && self.passes(&file, &self.lens);
        }
        self.picked = Some(wanted.path.clone());
        self.expansion.chosen.insert(wanted.path.clone(), true);
        self.expansion.revealed.insert(wanted.path.clone());
        self.bodies.remove(&wanted.path);
        self.selection.clear();
        self.arrange();
        match self.card_item(&wanted.id) {
            Some(ix) => {
                // Close to the middle by the estimated heights, then exactly.
                let viewport = f32::from(self.list.viewport_bounds().size.height);
                let (top, end) = (self.tops[ix], self.tops[ix + 1]);
                let track = Track {
                    list: self.list.clone(),
                    tops: self.tops.clone(),
                };
                let at = top - ((viewport - (end - top)) / 2.0).max(0.0);
                dsh_ui_prelude::scrollbar::Scroller::scroll_to(&track, at.max(0.0));
                self.threads.centering = Some(wanted.id);
            }
            None => self.jump(&wanted.path, cx),
        }
        cx.notify();
    }

    /// Center the thread gone to once this frame laid its card out.
    pub(super) fn center_thread(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(id) = self.threads.centering.take() else {
            return;
        };
        let view = cx.weak_entity();
        window.on_next_frame(move |_, cx| {
            let _ = view.update(cx, |view, cx| {
                let card = view
                    .card_item(&id)
                    .and_then(|ix| view.list.bounds_for_item(ix));
                let Some(card) = card else { return };
                let viewport = view.list.viewport_bounds();
                let by = if card.size.height > viewport.size.height {
                    card.top() - viewport.top()
                } else {
                    card.center().y - viewport.center().y
                };
                // Rows further above were not laid out and count as no height.
                let reach = px(super::OVERDRAW - 20.0);
                view.list.scroll_by(by.clamp(-reach, reach));
                cx.notify();
            });
        });
    }

    /// Go to the next unresolved thread of a file after the one shown last.
    pub(super) fn next_thread(&mut self, path: &str, cx: &mut Context<Self>) {
        let own: Vec<PlacedThread> = self
            .threads
            .placed
            .entries
            .iter()
            .filter(|entry| entry.thread.path == path && !entry.thread.resolved)
            .cloned()
            .collect();
        let file = self.shown.iter().find(|file| file.path == path);
        let own = in_file_order(&own, file.map(|file| &**file), |entry| &entry.place);
        let shown = self.threads.focus.as_ref();
        let next = own
            .iter()
            .position(|entry| Some(&entry.thread.id) == shown)
            .map_or(0, |at| (at + 1) % own.len());
        if let Some(entry) = own.get(next).cloned() {
            self.open_thread(&entry, false, cx);
        }
    }

    /// Show the whole of a resolved thread, or its one line.
    fn unfold_thread(&mut self, id: &str, open: bool, cx: &mut Context<Self>) {
        if open {
            self.threads.open.insert(id.to_owned());
        } else {
            self.threads.open.remove(id);
        }
        self.arrange();
        cx.notify();
    }

    fn toggle_outdated(&mut self, path: &str, cx: &mut Context<Self>) {
        if !self.threads.folded.remove(path) {
            self.threads.folded.insert(path.to_owned());
        }
        self.arrange();
        cx.notify();
    }

    /// Show or hide the file at the commit a thread was written on.
    fn toggle_original(
        &mut self,
        thread: &ForgeReviewThread,
        original: &ForgeAnchor,
        cx: &mut Context<Self>,
    ) {
        let id = thread.id.clone();
        match self.threads.originals.get(&id) {
            Some(Original { lines: None, .. }) => return,
            Some(_) => {
                self.threads.originals.remove(&id);
                self.arrange();
                cx.notify();
                return;
            }
            None => {}
        }
        let Source::Change(url) = &self.source else {
            return;
        };
        let scroll = UniformListScrollHandle::new();
        self.threads.originals.insert(
            id.clone(),
            Original {
                lines: None,
                scroll: scroll.clone(),
            },
        );
        let args = json!({"url": url, "commit": original.commit, "path": thread.path});
        let (method, args) = self.remote(Call::Text, args);
        let first = original.start_line.saturating_sub(1) as usize;
        cx.spawn(async move |this, cx| {
            let result = unary::<String>(method, args).await;
            let _ = this.update(cx, |view, cx| {
                let Some(original) = view.threads.originals.get_mut(&id) else {
                    return;
                };
                original.lines = Some(match result {
                    Ok(text) => {
                        let lines = text_lines(&text).into_iter().map(SharedString::from);
                        Ok(Rc::new(lines.collect()))
                    }
                    Err(failure) => Err(failure.message.into()),
                });
                scroll.scroll_to_item(first, ScrollStrategy::Center);
                view.arrange();
                cx.notify();
            });
        })
        .detach();
        self.arrange();
        cx.notify();
    }

    // ---- drawing ----

    /// The count of a file's unresolved threads, which goes to the next one.
    pub(super) fn unresolved_pill(
        &self,
        path: &str,
        place: &str,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let count = self.threads.unresolved(path);
        if count == 0 {
            return None;
        }
        let ink = cx.theme().palette.alias_state_business_primary;
        let wash = gpui::Hsla::from(ink);
        let label = if self.width.get() < NARROW {
            count.to_string().into()
        } else {
            copy.t_with("thread.unresolvedCount", &[("count", &count.to_string())])
        };
        let id = format!("changes-{place}-threads-{path}");
        let path = path.to_owned();
        Some(
            div()
                .id(SharedString::from(id.clone()))
                .relative()
                .flex_none()
                .h(px(20.0))
                .px(px(6.0))
                .rounded(px(radius::XS))
                .bg(wash.opacity(0.12))
                .hover(move |style| style.bg(wash.opacity(0.2)))
                .text_size(px(11.0))
                .line_height(px(20.0))
                .whitespace_nowrap()
                .text_color(ink)
                .cursor_pointer()
                .child(label)
                .child(hint(format!("{id}-tip"), copy.t("thread.next"), Side::Bottom).delay(500))
                .on_click(cx.listener(move |view, _, _, cx| view.next_thread(&path, cx)))
                .into_any_element(),
        )
    }

    /// One note among the rows of a file. `follows` is whether a thread stands
    /// right above it, so that the space between them is not doubled.
    pub(super) fn note(
        &self,
        note: &Between,
        path: &str,
        body: &Rc<Body>,
        follows: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match note {
            Between::Outdated(count) => self.outdated_header(path, *count, copy, cx),
            Between::Card(card) => {
                let widest = match card {
                    Card::Thread(_) | Card::Record(_) => WIDEST,
                    Card::Form(_) => lines::WIDEST,
                };
                let edge = if self.width.get() < NARROW { 6.0 } else { 10.0 };
                div()
                    .w_full()
                    .px(px(edge))
                    .pb(px(edge))
                    .pt(px(if follows { 0.0 } else { edge }))
                    .child(
                        div()
                            .w_full()
                            .max_w(px(widest))
                            .child(self.card(*card, copy, cx)),
                    )
                    .into_any_element()
            }
            Between::Sides { row, left, right } => {
                let columns = self.columns(body, cx);
                let (old, new) = match body.rows.get(*row) {
                    Some(Drawn::Pair { left, right }) => (*left, *right),
                    _ => (None, None),
                };
                let line = cx.theme().palette.alias_border_l3;
                let left = self.side(old, left, columns, copy, cx);
                let right = self
                    .side(new, right, columns, copy, cx)
                    .border_l(hairline())
                    .border_color(line);
                div()
                    .flex()
                    .w_full()
                    .child(left)
                    .child(right)
                    .into_any_element()
            }
        }
    }

    fn card(&self, card: Card, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        match card {
            Card::Thread(at) => self.thread_card(at, copy, cx),
            Card::Record(at) => self.record_card(at, copy, cx),
            Card::Form(at) => self
                .lines_form(at, copy, cx)
                .unwrap_or_else(|| div().into_any_element()),
        }
    }

    /// The cards under one cell, on the background its line has.
    fn side(
        &self,
        cell: Option<Cell>,
        cards: &[Card],
        columns: Columns,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut empty = cx.theme().palette.alias_interactive_bg_hover;
        empty.a *= 0.5;
        let tint = cell.and_then(|cell| tint(cell.kind, cx));
        let cards: Vec<_> = cards
            .iter()
            .map(|card| self.card(*card, copy, cx))
            .collect();
        div()
            .flex()
            .flex_1()
            .flex_basis(px(0.0))
            .min_w_0()
            .when(cell.is_none(), |side| side.bg(empty))
            .when_some(tint.as_ref(), |side, tint| side.bg(tint.line))
            .child(
                div()
                    .flex_none()
                    .w(px(columns.number))
                    .when_some(tint.as_ref(), |gutter, tint| gutter.bg(tint.gutter)),
            )
            .when(!cards.is_empty(), |side| {
                side.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(8.0))
                        .pt(px(8.0))
                        .pb(px(10.0))
                        .pl(px(columns.sign + 6.0))
                        .pr(px(12.0))
                        .children(cards),
                )
            })
    }

    fn outdated_header(
        &self,
        path: &str,
        count: usize,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let open = !self.threads.folded.contains(path);
        let key = format!("changes-outdated-{path}");
        let label = copy.t(if open {
            "thread.collapse"
        } else {
            "thread.expand"
        });
        let path = path.to_owned();
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .min_h(px(32.0))
            .px(px(12.0))
            .border_t(hairline())
            .border_color(p.alias_border_l3)
            .text_size(px(13.0))
            .text_color(p.alias_label_secondary)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(copy.t_with("thread.outdatedSection", &[("count", &count.to_string())])),
            )
            .child(
                link(key.clone(), label, cx)
                    .child(motion::folding_chevron(
                        &key,
                        open,
                        120,
                        12.0,
                        p.alias_state_business_primary,
                    ))
                    .on_click(cx.listener(move |view, _, _, cx| view.toggle_outdated(&path, cx))),
            )
            .into_any_element()
    }

    fn thread_card(&self, at: usize, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let placed = self.threads.placed.clone();
        let Some(PlacedThread { thread, place }) = placed.entries.get(at) else {
            return div().into_any_element();
        };
        let p = cx.theme().palette;
        let key = |part: &str| SharedString::from(format!("thread-{}-{part}", thread.id));
        let card = div()
            .w_full()
            .border(hairline())
            .border_color(p.alias_border_l3)
            .rounded(px(radius::MD))
            .bg(p.alias_bg_layer_1)
            .font_family(cx.theme().typography.text_family.clone())
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            .px(px(12.0));
        let first = thread.comments.first();
        if !self.threads.unfolded(thread) {
            let author = author_of(first, copy);
            let id = thread.id.clone();
            return card
                .flex()
                .items_center()
                .gap(px(6.0))
                .min_h(px(32.0))
                .py(px(4.0))
                .text_color(p.alias_label_secondary)
                .child(
                    icon("check-outline")
                        .size(14.0)
                        .color(p.alias_state_success_primary),
                )
                .child(div().min_w_0().child(truncated(
                    copy.t_with("thread.resolvedRow", &[("author", &author)]),
                )))
                .child(
                    link(key("expand"), copy.t("thread.expand"), cx).on_click(
                        cx.listener(move |view, _, _, cx| view.unfold_thread(&id, true, cx)),
                    ),
                )
                .into_any_element();
        }
        let lost = match place {
            ThreadPlace::Outdated { lost } => Some(*lost),
            _ => None,
        };
        let original = thread.original.as_ref().filter(|_| lost.is_some());
        let excerpt = original.zip(thread.diff_hunk.as_deref()).map(|(at, hunk)| {
            let lines = (at.end_line - at.start_line + 1) as usize;
            excerpt(key("excerpt"), hunk, thread.side, lines, cx)
        });
        // The width of a comment's text, for its pictures.
        let column = (self.region - 100.0).clamp(80.0, WIDEST - 60.0);
        let mentions = Mentions::hosted(self.hero.clone(), column);
        let comments: Vec<_> = thread
            .comments
            .iter()
            .enumerate()
            .map(|(ix, _)| self.comment(&key(&ix.to_string()), thread, ix, &mentions, copy, cx))
            .collect();
        card.when(thread.resolved, |card| card.bg(p.alias_bg_layer_2))
            .py(px(10.0))
            .child(self.card_header(thread, place, original, copy, cx))
            .children(self.original_file(thread, original, copy, cx))
            .children(excerpt)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .w_full()
                    .children(comments),
            )
            .children(self.reply(thread, copy, cx))
            .child(self.card_actions(thread, place, copy, cx))
            .into_any_element()
    }

    fn card_header(
        &self,
        thread: &ForgeReviewThread,
        place: &ThreadPlace,
        original: Option<&ForgeAnchor>,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let key = |part: &str| SharedString::from(format!("thread-{}-{part}", thread.id));
        let label = place_label(thread, place, copy);
        let resolved = thread.resolved;
        let shown = self.threads.originals.get(&thread.id);
        let whole = original
            .filter(|_| {
                thread.side == DiffSide::R && *place == ThreadPlace::Outdated { lost: false }
            })
            .map(|original| {
                let label = copy.t(if shown.is_some() {
                    "thread.hideOriginal"
                } else {
                    "thread.viewOriginal"
                });
                let (thread, original) = (thread.clone(), original.clone());
                let waits = shown.is_some_and(|original| original.lines.is_none());
                link(key("original"), label, cx)
                    .when(waits, |link| {
                        link.text_color(p.alias_label_dimmed).cursor_default()
                    })
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.toggle_original(&thread, &original, cx);
                    }))
            });
        let id = thread.id.clone();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .mb(px(8.0))
            .children(label.map(|label| {
                div()
                    .min_w_0()
                    .text_size(px(12.0))
                    .text_color(p.alias_label_secondary)
                    .child(label)
            }))
            .children(outdated_tag(place, copy, cx))
            .when(resolved, |row| {
                let label = copy.t("thread.filter.resolved");
                row.child(tag(TagTone::Success, label, cx))
            })
            .child(div().flex_1())
            .when(resolved, |row| {
                row.child(
                    link(key("collapse"), copy.t("thread.collapse"), cx).on_click(
                        cx.listener(move |view, _, _, cx| view.unfold_thread(&id, false, cx)),
                    ),
                )
            })
            .children(whole)
            .into_any_element()
    }

    /// The whole file as the thread's commit holds it, with the thread's lines
    /// marked.
    fn original_file(
        &self,
        thread: &ForgeReviewThread,
        anchor: Option<&ForgeAnchor>,
        copy: ForgeCopy,
        cx: &App,
    ) -> Option<AnyElement> {
        let p = cx.theme().palette;
        let original = self.threads.originals.get(&thread.id)?;
        let anchor = anchor?;
        let region = div()
            .w_full()
            .mb(px(10.0))
            .border(hairline())
            .border_color(p.alias_border_l2)
            .rounded(px(radius::SM))
            .overflow_hidden();
        let note = |text: SharedString| {
            div()
                .px(px(10.0))
                .py(px(8.0))
                .text_color(p.alias_label_secondary)
                .child(text)
        };
        let lines = match &original.lines {
            None => {
                return Some(
                    region
                        .child(note(copy.t("thread.originalLoading")))
                        .into_any_element(),
                );
            }
            Some(Err(message)) => {
                let text = copy.t_with("thread.originalFailed", &[("message", message)]);
                return Some(region.child(note(text)).into_any_element());
            }
            Some(Ok(lines)) => lines.clone(),
        };
        let marked = anchor.start_line as usize - 1..anchor.end_line as usize;
        let family = cx.theme().typography.code_family.clone();
        let size = cx.theme().typography.code_font_size;
        let digits = lines.len().to_string().len().max(3) as f32;
        let number = digits * self.character(size, cx);
        let count = lines.len();
        let widest = lines
            .iter()
            .enumerate()
            .max_by_key(|(_, line)| line.chars().count())
            .map(|(ix, _)| ix);
        let rows = uniform_list(
            SharedString::from(format!("thread-{}-file", thread.id)),
            count,
            move |range, _, _| {
                range
                    .map(|ix| {
                        div()
                            .flex()
                            .gap(px(12.0))
                            .min_w_full()
                            .h(px(ORIGINAL_LINE))
                            .px(px(10.0))
                            .whitespace_nowrap()
                            .when(marked.contains(&ix), |line| {
                                line.bg(p.alias_interactive_bg_hover)
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(number))
                                    .text_right()
                                    .text_color(p.alias_label_tertiary)
                                    .child((ix + 1).to_string()),
                            )
                            .child(div().flex_none().child(lines[ix].clone()))
                    })
                    .collect()
            },
        )
        .track_scroll(original.scroll.clone())
        .with_width_from_item(widest)
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .w_full()
        .h(px((count as f32 * ORIGINAL_LINE).min(ORIGINAL)))
        .font_family(family)
        .text_size(px(size))
        .line_height(px(ORIGINAL_LINE));
        Some(region.child(rows).into_any_element())
    }

    fn comment(
        &self,
        id: &str,
        thread: &ForgeReviewThread,
        at: usize,
        mentions: &Mentions,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let comment = &thread.comments[at];
        let p = cx.theme().palette;
        let author = comment.author.as_ref();
        let login = author_of(Some(comment), copy);
        let snapshot = self
            .entry
            .as_ref()
            .and_then(|entry| entry.snapshot.as_ref());
        let opener = snapshot.and_then(|snapshot| snapshot.author.as_deref());
        let wrote = author.is_some_and(|author| Some(author.login.as_str()) == opener);
        let now = crate::platform::date_now() as i64;
        let ago = format_ago(&comment.created_at, now, copy.locale.code());
        let menu = self.comment_menu(&thread.id, comment, &login, copy, cx);
        let editor = self.comment_editor(comment, copy, cx);
        let last = thread.comments.len() == 1;
        let question = self.delete_question(comment, last, copy, cx);
        div()
            .flex()
            .gap(px(8.0))
            .w_full()
            .min_w_0()
            .child(avatar(
                author.and_then(|author| author.avatar_url.as_deref()),
                &login,
                20.0,
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .min_h(px(20.0))
                            .child(div().font_weight(FontWeight::MEDIUM).child(login))
                            .children(ago.map(|ago| {
                                div()
                                    .id(SharedString::from(format!("{id}-time")))
                                    .relative()
                                    .text_size(px(12.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(ago)
                                    .child(
                                        hint(
                                            format!("{id}-time-tip"),
                                            comment.created_at.clone(),
                                            Side::Bottom,
                                        )
                                        .delay(500),
                                    )
                            }))
                            .when(wrote, |row| {
                                row.child(tag(TagTone::Outline, copy.t("thread.author"), cx))
                            })
                            .when(author.is_some_and(|author| author.bot), |row| {
                                row.child(tag(TagTone::Outline, copy.t("thread.bot"), cx))
                            })
                            .when(comment.pending, |row| {
                                row.child(tag(TagTone::Warning, copy.t("review.pending"), cx))
                            })
                            .when_some(menu, |row, menu| row.child(div().flex_1()).child(menu)),
                    )
                    .child(match editor {
                        Some(editor) => editor,
                        None => div()
                            .w_full()
                            .mt(px(2.0))
                            .child(md::render_compact_with(&comment.body, id, mentions, cx))
                            .into_any_element(),
                    })
                    .children(question),
            )
            .into_any_element()
    }

    fn card_actions(
        &self,
        thread: &ForgeReviewThread,
        place: &ThreadPlace,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        type Press = Rc<dyn Fn(&mut Window, &mut App)>;
        let action = |part, label, mark, press: Press, cx: &mut Context<Self>| {
            button(
                SharedString::from(format!("thread-{}-{part}", thread.id)),
                label,
                ButtonVariant::Ghost,
                ButtonSize::Sm,
                mark,
                false,
                Some(press),
                cx,
            )
        };
        let view = cx.weak_entity();
        let (quoted, range) = (Box::new(thread.clone()), quoted_range(thread, place));
        let quote: Press = Rc::new(move |_, cx| {
            let (thread, range) = (quoted.clone(), range.clone());
            let quote = ChangesEvent::Quote(Quote::Thread { thread, range });
            let _ = view.update(cx, |_, cx| cx.emit(quote));
        });
        let quote = action("quote", copy.t(self.quote_copy().add), None, quote, cx);
        let page = thread.comments.first().and_then(|first| first.url.clone());
        let page = page.map(|url| {
            let ink = cx.theme().palette.alias_label_primary;
            let mark = icon(self.forge_glyph()).size(14.0).color(ink);
            let label = copy.t_with("thread.openOnHost", &[("forge", &self.forge(copy))]);
            let open: Press = Rc::new(move |_, _| crate::platform::open_url(&url));
            action("page", label, Some(mark.into_any_element()), open, cx)
        });
        let (resolution, refusal) = self.resolution(thread, copy, cx).unzip();
        div()
            .flex()
            .flex_wrap()
            .gap(px(4.0))
            .mt(px(10.0))
            .mx(px(-8.0))
            .mb(px(-4.0))
            .child(quote)
            .children(page)
            .children(resolution)
            .children(refusal.flatten())
            .into_any_element()
    }

    /// The mark of a known code host, else of a link that leaves the app.
    pub(super) fn forge_glyph(&self) -> &'static str {
        let forge = self.entry.as_ref().and_then(|entry| entry.forge.as_ref());
        match forge.map(|forge| forge.forge.as_str()) {
            Some("github" | "gitlab") => "globe-outline",
            _ => "right-up-outline",
        }
    }
}

/// The lines a thread is or was on and the commit it was written on.
fn place_label(
    thread: &ForgeReviewThread,
    place: &ThreadPlace,
    copy: ForgeCopy,
) -> Option<SharedString> {
    let label = match (place, &thread.original) {
        (ThreadPlace::Outdated { .. }, Some(original)) => {
            let range = anchor_range(thread.side, original.start_line, original.end_line);
            copy.t_with("thread.originally", &[("range", &range)])
        }
        (
            ThreadPlace::Line {
                side,
                start_line,
                end_line,
            },
            _,
        ) => anchor_range(*side, *start_line, *end_line).into(),
        _ if thread.subject == ReviewThreadSubject::File => copy.t("thread.fileLevel"),
        _ => return None,
    };
    let Some(original) = &thread.original else {
        return Some(label);
    };
    let commit = [("commit", short(&original.commit))];
    let commit = copy.t_with("thread.onCommit", &[(commit[0].0, commit[0].1.as_str())]);
    Some(format!("{label} · {commit}").into())
}

pub(super) fn outdated_tag(place: &ThreadPlace, copy: ForgeCopy, cx: &App) -> Option<gpui::Div> {
    match place {
        ThreadPlace::Outdated { lost: true } => {
            Some(tag(TagTone::Neutral, copy.t("thread.lostTag"), cx))
        }
        ThreadPlace::Outdated { lost: false } => {
            Some(tag(TagTone::Warning, copy.t("thread.outdatedTag"), cx))
        }
        _ => None,
    }
}

/// The login of who wrote a comment, or words for an account that is gone.
pub(super) fn author_of(comment: Option<&ForgeReviewComment>, copy: ForgeCopy) -> String {
    comment
        .and_then(|comment| comment.author.as_ref())
        .map_or_else(
            || copy.t("thread.deletedAuthor").to_string(),
            |author| author.login.clone(),
        )
}

/// Text that acts when it is pressed.
pub(super) fn link(
    id: impl Into<SharedString>,
    label: SharedString,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.0))
        .text_size(px(12.0))
        .text_color(cx.theme().palette.alias_state_business_primary)
        .cursor_pointer()
        .hover(|style| style.underline())
        .child(label)
}

/// The end of a recorded hunk: the lines a thread was written on and a few
/// before them.
fn excerpt(id: SharedString, hunk: &str, side: DiffSide, lines: usize, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let (header, lines) = hunk_excerpt(hunk, side, lines);
    let line = |text: String| {
        div()
            .min_w_full()
            .h(px(ORIGINAL_LINE))
            .px(px(10.0))
            .whitespace_nowrap()
            .child(text)
    };
    let header = header.map(|header| line(header).text_color(p.alias_label_tertiary));
    let lines = lines.into_iter().map(|text| {
        let fill = match text.as_bytes().first() {
            Some(b'+') => Some(p.alias_file_diff_added_bg),
            Some(b'-') => Some(p.alias_file_diff_deleted_bg),
            _ => None,
        };
        line(text).when_some(fill, |line, fill| line.bg(fill))
    });
    let typography = &cx.theme().typography;
    div()
        .id(id)
        .w_full()
        .mb(px(10.0))
        .border(hairline())
        .border_color(p.alias_border_l2)
        .rounded(px(radius::SM))
        .overflow_x_scroll()
        .font_family(typography.code_family.clone())
        .text_size(px(typography.code_font_size))
        .line_height(px(ORIGINAL_LINE))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_full()
                .children(header)
                .children(lines),
        )
        .into_any_element()
}

/// The lines a quote of the thread is named by: those that show, or those an
/// outdated thread was written on.
fn quoted_range(thread: &ForgeReviewThread, place: &ThreadPlace) -> Option<SharedString> {
    match (place, &thread.original) {
        (
            ThreadPlace::Line {
                side,
                start_line,
                end_line,
            },
            _,
        ) => Some(anchor_range(*side, *start_line, *end_line).into()),
        (ThreadPlace::Outdated { .. }, Some(original)) => {
            Some(anchor_range(thread.side, original.start_line, original.end_line).into())
        }
        _ => None,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::app::changes_view::model::{self, Context as Around};

    /// An unresolved thread with one comment.
    pub(in super::super) fn thread(id: &str, place: ThreadPlace) -> PlacedThread {
        let current = match &place {
            ThreadPlace::Line {
                start_line,
                end_line,
                ..
            } => Some((*start_line, *end_line)),
            _ => None,
        };
        let anchor = |(start_line, end_line)| ForgeAnchor {
            commit: "a".into(),
            start_line,
            end_line,
        };
        PlacedThread {
            thread: ForgeReviewThread {
                id: id.into(),
                path: "src/greet.ts".into(),
                side: DiffSide::R,
                subject: if place == ThreadPlace::File {
                    ReviewThreadSubject::File
                } else {
                    ReviewThreadSubject::Line
                },
                current: current.map(anchor),
                original: Some(anchor(current.unwrap_or((4, 4)))),
                diff_hunk: Some("@@ -3 +3 @@\n-const b = 2\n+const b = 3".into()),
                resolved: false,
                viewer_can_reply: true,
                viewer_can_resolve: true,
                comments: vec![ForgeReviewComment {
                    id: format!("{id}-1"),
                    author: None,
                    body: "Why **three**?".into(),
                    created_at: "2026-01-01T00:00:00Z".into(),
                    pending: false,
                    url: None,
                    viewer_can_edit: false,
                    viewer_can_delete: false,
                }],
            },
            place,
        }
    }

    pub(in super::super) fn on(side: DiffSide, start_line: u32, end_line: u32) -> ThreadPlace {
        ThreadPlace::Line {
            side,
            start_line,
            end_line,
        }
    }

    const PLACES: [fn() -> ThreadPlace; 8] = [
        || ThreadPlace::File,
        || on(DiffSide::R, 4, 5),
        || on(DiffSide::L, 4, 4),
        || on(DiffSide::R, 4, 4),
        || on(DiffSide::R, 1, 2),
        || on(DiffSide::L, 40, 41),
        || ThreadPlace::Outdated { lost: false },
        || ThreadPlace::Elsewhere,
    ];

    fn placed(split: bool, folded: bool) -> Beside {
        let body = Body::of(&model::tests::file(), &Around::default(), split, false);
        let places = PLACES.map(|place| place());
        beside(places.iter().enumerate(), &[], &body, folded)
    }

    #[test]
    fn a_thread_follows_the_row_of_its_last_line() {
        let card = |at| Between::Card(Card::Thread(at));
        let beside = placed(false, false);
        assert_eq!(beside.above, [card(0)]);
        assert_eq!(beside.rows[&4], [card(1)]);
        assert_eq!(beside.rows[&2], [card(2)]);
        assert_eq!(beside.rows[&3], [card(3)]);
        // Hidden lines give their threads to the row that hides them.
        assert_eq!(beside.rows[&0], [card(4)]);
        assert_eq!(beside.rows[&6], [card(5)]);
        assert_eq!(beside.below, [Between::Outdated(1), card(6)]);
    }

    #[test]
    fn side_by_side_each_thread_stands_under_its_own_side() {
        let beside = placed(true, true);
        let sides = |row, left: &[usize], right: &[usize]| {
            [Between::Sides {
                row,
                left: left.iter().copied().map(Card::Thread).collect(),
                right: right.iter().copied().map(Card::Thread).collect(),
            }]
        };
        assert_eq!(beside.rows[&2], sides(2, &[2], &[3]));
        assert_eq!(beside.rows[&3], sides(3, &[], &[1]));
        assert_eq!(beside.rows[&0], [Between::Card(Card::Thread(4))]);
        assert_eq!(beside.below, [Between::Outdated(1)], "folded");
    }

    #[test]
    fn a_thread_without_a_row_follows_the_lines() {
        let file = dsh_experimental_client_ui_forge::units::u044::types::ForgeDiffFile {
            binary: true,
            ..model::tests::file()
        };
        let body = Body::of(&file, &Around::default(), true, false);
        let place = on(DiffSide::R, 4, 4);
        let beside = beside([(0, &place)].into_iter(), &[], &body, false);
        assert_eq!(beside.below, [Between::Card(Card::Thread(0))]);
    }

    #[test]
    fn forms_and_records_stand_above_the_threads_of_their_line() {
        let place = on(DiffSide::R, 4, 4);
        let own = || [(0, &place)].into_iter();
        let written = [
            (Card::Form(0), DiffSide::R, 4),
            (Card::Record(0), DiffSide::R, 4),
            (Card::Record(1), DiffSide::L, 99),
        ];
        let body = Body::of(&model::tests::file(), &Around::default(), false, false);
        let beside = beside(own(), &written, &body, false);
        let cards = [Card::Form(0), Card::Record(0), Card::Thread(0)].map(Between::Card);
        assert_eq!(beside.rows[&3], cards);
        assert!(beside.below.len() + beside.rows.len() == 2, "{beside:?}");
    }

    #[test]
    fn a_quote_names_the_lines_that_show() {
        let range = |place| {
            let placed = thread("t", place);
            quoted_range(&placed.thread, &placed.place)
        };
        let left = range(on(DiffSide::L, 3, 5));
        assert_eq!(left, Some("L3–5".into()));
        let old = range(ThreadPlace::Outdated { lost: false });
        assert_eq!(old, Some("R4".into()));
        assert_eq!(range(ThreadPlace::File), None);
    }
}
