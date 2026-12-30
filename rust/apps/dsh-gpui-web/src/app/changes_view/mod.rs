//! The files one change request or checkout changes, with their diffs.
//!
//! Port of packages/experimental/client-ui-forge/src/client/ChangesTab.tsx and
//! DiffFile.tsx. The rows of every open file are items of one list, so a large
//! change lays out only what shows.

mod branches;
mod files;
mod filters;
mod host;
mod lines;
mod local;
mod local_writes;
mod model;
mod read_ahead;
mod records;
mod rows;
mod submit;
mod text_field;
mod thread_list;
mod threads;
mod toolbar;
mod viewed;
mod writes;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::{TextInput, TextInputEvent};
use dsh_experimental_client_ui_forge::units::u044::types::{
    DiffSide, ForgeBaseBranch, ForgeChangeRequestDiff, ForgeDiffFile, ForgeReviewThread,
    ForgeViewedFiles,
};
use dsh_experimental_client_ui_forge::units::u048a::changes_store::{ChangesHead, ChangesLens};
use dsh_experimental_client_ui_forge::units::u048a::diff_rows::{
    GapExpansion, drawn_lines, matches_hunks, reveal_gap, text_lines,
};
use dsh_experimental_client_ui_forge::units::u048a::file_tree::{
    changed_file_tree, files_in_tree_order,
};
use dsh_experimental_client_ui_forge::units::u048a::review::ReviewSelection;
use dsh_experimental_client_ui_forge::units::u050c::host_viewed::{HostViewed, host_viewed_of};
use dsh_experimental_client_ui_forge::units::u050c::review_threads::ShownCommits;
use dsh_experimental_client_ui_forge::units::u054c::model::{
    FileExpansionState, LARGE_FILE_LINES, ViewedMarks, shown_by,
};
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::scrollbar::{Scrollbar, Scroller};
use gpui::{
    Bounds, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Instant, KeystrokeEvent,
    ListAlignment, ListOffset, ListState, MouseButton, Pixels, SharedString, Subscription,
    TextSelection, WeakEntity, Window, canvas, div, prelude::*, px,
};
use serde_json::{Value, json};

use super::forge_panel::model::{self as panel, ChangesFailure, CommitList, CommitRange};
use super::forge_panel::{self, ForgePanel, ReadFailure, Source, unary};
use super::live_mark::{ChangeMark, Moves};
use super::toast::Undo;
use host::Call;
use model::{Between, Body, Item, Text};
use threads::Threads;
use toolbar::Open;
pub(super) use toolbar::measure;
use viewed::Viewed;

/// Pixels beyond the viewport whose rows are laid out.
const OVERDRAW: f32 = 400.0;
/// View width from which the file tree can stand beside the files.
const TREE_FROM: f32 = 760.0;

/// What the view asks of the window around it.
#[derive(Clone, Debug)]
pub(super) enum ChangesEvent {
    Notice {
        text: SharedString,
        success: bool,
    },
    /// Undo a record removal or restore the previous index entries.
    Removed {
        text: SharedString,
        undo: Undo,
    },
    Quote(Quote),
    /// Show the whole file at this path.
    OpenFile(String),
    /// Put the change-request prompt into the chat's composer.
    CreateChangeRequest,
    /// Redraw the dock tab's icon for a changed count.
    CountsChanged,
}

/// What the chat is asked to quote.
#[derive(Clone, Debug)]
pub(super) enum Quote {
    /// A review thread; `range` names its lines.
    Thread {
        thread: Box<ForgeReviewThread>,
        range: Option<SharedString>,
    },
    /// Lines of a file with the reader's comment on them, from its form or
    /// from a record.
    Lines {
        lines: Box<ReviewSelection>,
        record: Option<usize>,
    },
}

/// The files of one read.
struct Data {
    /// Computed in host order, before the file tree groups paths.
    lens_version: String,
    /// Identity of the comparison the files belong to.
    key: String,
    commits: ShownCommits,
    files: Vec<Rc<ForgeDiffFile>>,
    /// Commits of the checkout the code host does not have.
    ahead: u64,
    head_sha: Option<String>,
    /// Pages of the files on the code host, by path.
    urls: HashMap<String, String>,
    /// What the changes of the checkout's branch are compared with.
    base: Option<String>,
    /// Top-level directory of the worktree a chosen head was read in.
    worktree: Option<String>,
    /// Untracked files the checkout has beside the listed ones.
    omitted: u64,
}

impl Data {
    fn counts(&self) -> (usize, u64, u64) {
        let (added, deleted) = self.files.iter().fold((0, 0), |(added, deleted), file| {
            (added + file.additions, deleted + file.deletions)
        });
        (self.files.len(), added, deleted)
    }
}

/// One read of the files that the host refused because the head had moved. It
/// starts again with a later status.
struct Refused {
    read: String,
    status: f64,
}

/// Which commits of the change request show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Chosen {
    #[default]
    All,
    Range(CommitRange),
    /// Every commit up to the one a thread was written on.
    UpTo(String),
}

impl Chosen {
    fn range(&self) -> Option<&CommitRange> {
        match self {
            Self::Range(range) => Some(range),
            _ => None,
        }
    }

    fn wire(&self) -> Value {
        match self {
            Self::UpTo(commit) => json!({ "upTo": commit }),
            _ => forge_panel::range_value(self.range()),
        }
    }

    fn shown(&self) -> ShownCommits {
        match self {
            Self::All => ShownCommits::All,
            Self::Range(_) => ShownCommits::Range,
            Self::UpTo(_) => ShownCommits::UpTo,
        }
    }
}

/// The commits the header's menu lists.
#[derive(Default)]
struct Commits {
    chosen: Chosen,
    /// Commit a Shift press extends from.
    anchor: Option<String>,
    /// The commits pressed last do not follow one another.
    rejected: bool,
    listing: Option<CommitList>,
    failed: bool,
    /// What the listing was read for, also while the read runs.
    read_for: Option<String>,
}

/// Where the file tree stands in a wide view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tree {
    #[default]
    Left,
    Right,
    Hidden,
}

/// Scroll position of the list in estimated pixels. The real heights of rows
/// that never showed are unknown.
#[derive(Clone)]
struct Track {
    list: ListState,
    /// Where every item starts, and last where the list ends.
    tops: Rc<Vec<f32>>,
}

impl Scroller for Track {
    fn span(&self) -> f32 {
        let viewport = f32::from(self.list.viewport_bounds().size.height);
        self.tops
            .last()
            .map_or(0.0, |end| (end - viewport).max(0.0))
    }

    fn at(&self) -> f32 {
        let top = self.list.logical_scroll_top();
        self.tops.get(top.item_ix).copied().unwrap_or_default() + f32::from(top.offset_in_item)
    }

    fn scroll_to(&self, at: f32) {
        let item_ix = self
            .tops
            .partition_point(|top| *top <= at)
            .saturating_sub(1);
        let offset_in_item = px(at - self.tops.get(item_ix).copied().unwrap_or_default());
        self.list.scroll_to(ListOffset {
            item_ix,
            offset_in_item,
        });
    }
}

pub(super) struct ChangesView {
    source: Source,
    /// The Session whose sidebar shows the view, unless the review page does.
    session: Option<host::Session>,
    /// State of the shown change request.
    entry: Option<panel::ChangeRequest>,

    data: Option<Data>,
    diff_mark: ChangeMark,
    failure: Option<(String, ChangesFailure)>,
    /// The read that runs, and the one that ended last.
    running: Option<String>,
    finished: Option<String>,
    refused: Option<Refused>,
    /// Bumped by every refresh the reader asks for.
    attempt: u32,
    /// The refresh whose read ended last.
    attempted: u32,

    commits: Commits,
    /// Branch the local changes show in place of the Session's own checkout.
    head: Option<ChangesHead>,
    /// Branch the local `branch` scope compares with.
    base: Option<ForgeBaseBranch>,
    /// Open searchable branch picker.
    head_menu: Option<branches::BranchMenu>,
    base_menu: Option<branches::BranchMenu>,
    filters: filters::Filters,
    lens: ChangesLens,
    hide_tests: bool,
    split: bool,
    wrap: bool,
    /// The viewed marks that apply to the shown files.
    marks: ViewedMarks,
    viewed: Viewed,
    /// File the reader pressed last, which the keyboard marks.
    pressed: Option<String>,
    expansion: FileExpansionState,
    contexts: HashMap<String, model::Context>,
    context_reads: HashSet<String>,
    bodies: HashMap<String, Rc<Body>>,

    /// The files that pass the filters, in tree order.
    shown: Vec<Rc<ForgeDiffFile>>,
    items: Vec<Item>,
    /// The item that is the header of every shown file.
    heads: Vec<usize>,
    notes: Vec<Rc<Between>>,
    threads: Threads,
    local_writes: local_writes::LocalWrites,
    submission: submit::Submission,
    lines: lines::Lines,
    records: records::Records,
    /// Files that the changes do not have, with the records on them.
    orphans: Vec<(String, Vec<usize>)>,
    list: ListState,
    tops: Rc<Vec<f32>>,
    bar: Scrollbar,
    /// Width of the list. Its rows cannot ask for it while it lays them out.
    region: f32,
    /// How far the lines of a file are moved aside while they do not wrap.
    slides: HashMap<String, f32>,
    selection: TextSelection,
    /// The side of a side-by-side row the selection was begun on.
    selected_side: Rc<Cell<DiffSide>>,
    selection_bounds: Rc<RefCell<Bounds<Pixels>>>,
    focus: FocusHandle,

    open: Option<Open>,
    tree: Tree,
    tree_width: f32,
    /// Pointer position and width the drag of the tree's edge began with.
    tree_drag: Option<(f32, f32)>,
    closed_folders: HashSet<String>,
    picked: Option<String>,
    search: Entity<TextInput>,
    /// The window's main view, which shows pictures large.
    hero: WeakEntity<super::Hero>,

    width: Rc<Cell<f32>>,
    _copy: Subscription,
    _search: Subscription,
}

impl EventEmitter<ChangesEvent> for ChangesView {}

impl ChangesView {
    /// The changes of one change request on the review page.
    pub(super) fn review(
        url: String,
        entry: panel::ChangeRequest,
        hero: WeakEntity<super::Hero>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let submission = submit::Submission::of_page(&url);
        let viewed = Viewed::new(viewed::PAGE);
        let source = Source::Change(url);
        let mut view = Self::new(source, submission, viewed, hero, window, cx);
        view.entry = Some(entry);
        view.sync(cx);
        view
    }

    /// The changes of `source` in the right sidebar of the Session `panel`
    /// follows. The files are read once the view shows.
    pub(super) fn of_session(
        source: Source,
        panel: Entity<ForgePanel>,
        hero: WeakEntity<super::Hero>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let id = panel.read(cx).session.clone();
        let submission = submit::Submission::of_tab(&id, &source.tab());
        let viewed = Viewed::new(&id);
        let mut view = Self::new(source, submission, viewed, hero, window, cx);
        view.session = Some(host::Session::new(id, panel, cx));
        view.follow(cx);
        view
    }

    fn new(
        source: Source,
        submission: submit::Submission,
        viewed: Viewed,
        hero: WeakEntity<super::Hero>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = forge_panel::copy(cx).t("diff.filterFiles");
        let search = cx.new(|cx| {
            let mut input = TextInput::new("", 12.0, window, cx);
            input.placeholder = placeholder.to_string();
            input
        });
        let searched = cx.subscribe(&search, |_, _, event, cx| {
            if matches!(event, TextInputEvent::Changed) {
                cx.notify();
            }
        });
        Self {
            source,
            session: None,
            entry: None,
            data: None,
            diff_mark: ChangeMark::default(),
            failure: None,
            running: None,
            finished: None,
            refused: None,
            attempt: 0,
            attempted: 0,
            commits: Commits::default(),
            head: None,
            base: None,
            head_menu: None,
            base_menu: None,
            filters: filters::Filters::default(),
            lens: ChangesLens::All,
            hide_tests: false,
            split: true,
            wrap: true,
            marks: ViewedMarks::new(),
            viewed,
            pressed: None,
            expansion: FileExpansionState::default(),
            contexts: HashMap::new(),
            context_reads: HashSet::new(),
            bodies: HashMap::new(),
            shown: Vec::new(),
            items: Vec::new(),
            heads: Vec::new(),
            notes: Vec::new(),
            threads: Threads::new(cx),
            local_writes: Default::default(),
            submission,
            lines: lines::Lines::default(),
            records: Default::default(),
            orphans: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)),
            tops: Rc::default(),
            bar: Scrollbar::default(),
            region: 0.0,
            slides: HashMap::new(),
            selection: TextSelection::default(),
            selected_side: Rc::new(Cell::new(DiffSide::R)),
            selection_bounds: Rc::default(),
            focus: cx.focus_handle(),
            open: None,
            tree: Tree::default(),
            tree_width: 240.0,
            tree_drag: None,
            closed_folders: HashSet::new(),
            picked: None,
            search,
            hero,
            width: Rc::default(),
            _copy: Self::copy_shortcut(cx),
            _search: searched,
        }
    }

    /// Copy the selected lines on the platform shortcut.
    fn copy_shortcut(cx: &mut Context<Self>) -> Subscription {
        let view = cx.weak_entity();
        cx.intercept_keystrokes(move |event: &KeystrokeEvent, _, cx| {
            let pressed = event.keystroke.modifiers;
            let copies = event.keystroke.key == "c"
                && (pressed.platform || pressed.control)
                && !pressed.shift
                && !pressed.alt;
            if !copies || crate::app::plugin_bridge::full_client_active() {
                return;
            }
            if let Ok(Some(text)) = view.read_with(cx, |view, _| view.selection.text()) {
                // Rows of one file follow one another without the empty line
                // that parts paragraphs.
                cx.write_to_clipboard(ClipboardItem::new_string(text.replace("\n\n", "\n")));
                cx.stop_propagation();
            }
        })
    }

    /// Take the latest state of the change request.
    pub(super) fn set_entry(&mut self, entry: panel::ChangeRequest, cx: &mut Context<Self>) {
        self.entry = Some(entry);
        self.place_again();
        self.sync(cx);
        cx.notify();
    }

    /// Read the files again. A Session also inspects its checkout and asks the
    /// code host for its change requests.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.attempt += 1;
        if let Some(session) = &self.session {
            let cut_off = self.cut_off(cx);
            session.panel.update(cx, |panel, cx| {
                if cut_off {
                    panel.reconnect(cx);
                } else {
                    panel.refresh(cx);
                }
            });
        }
        self.sync(cx);
        cx.notify();
    }

    /// Close the open menu, else the thread list over the files. Returns
    /// whether one was open.
    pub(super) fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.local_writes.asked.take().is_some() {
            cx.notify();
            return true;
        }
        let open = self.open.is_some();
        if open {
            self.close_menu(cx);
        }
        open || self.close_covering_list(cx)
    }

    /// Show one commit alone.
    pub(super) fn show_commit(&mut self, sha: &str, cx: &mut Context<Self>) {
        self.commits.anchor = Some(sha.to_owned());
        let range = CommitRange {
            from: sha.to_owned(),
            to: sha.to_owned(),
        };
        self.choose_commits(Chosen::Range(range), cx);
    }

    fn choose_commits(&mut self, chosen: Chosen, cx: &mut Context<Self>) {
        self.commits.chosen = chosen;
        self.commits.rejected = false;
        self.open = None;
        self.sync(cx);
        cx.notify();
    }

    fn notice(&self, key: &str, params: &[(&str, &str)], success: bool, cx: &mut Context<Self>) {
        let text = forge_panel::copy(cx).t_with(key, params);
        cx.emit(ChangesEvent::Notice { text, success });
    }

    // ---- reading ----

    /// Identity of the comparison the choices ask for.
    fn data_key(&self) -> String {
        match &self.source {
            Source::Local(scope) => json!([
                "local",
                scope.encode(),
                self.head.as_ref().map(|head| head.r#ref.as_str()),
                if *scope == forge_panel::Scope::Branch {
                    self.base.as_ref().map(|base| base.r#ref.as_str())
                } else {
                    None
                },
                self.commits.chosen.wire(),
            ])
            .to_string(),
            Source::Change(url) => format!(
                "change:{url}\n{}",
                self.commits.chosen.wire()
            ),
        }
    }

    /// Head of the change request, or `None` before its first status.
    fn head(&self) -> Option<String> {
        let Some(entry) = &self.entry else {
            // The Host says why it does not know a change request.
            let known = self.session.as_ref().is_some_and(|session| session.known);
            return known.then(String::new);
        };
        if entry.reference.is_some() && entry.update.is_none() {
            return None;
        }
        Some(
            entry
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.head_sha.clone())
                .unwrap_or_default(),
        )
    }

    /// When the latest status was read.
    fn status(&self) -> f64 {
        self.entry
            .as_ref()
            .and_then(|entry| entry.update.as_ref())
            .map_or(0.0, |update| update.fetched_at)
    }

    /// Start the reads the source, the commits and the head ask for. What was
    /// read before shows until they end.
    fn sync(&mut self, cx: &mut Context<Self>) {
        match self.source.clone() {
            Source::Local(scope) => self.sync_local(scope, cx),
            Source::Change(url) => self.sync_change(url, cx),
        }
    }

    fn sync_change(&mut self, url: String, cx: &mut Context<Self>) {
        let Some(head) = self.head() else { return };
        let listing = self.remote(Call::Commits, json!({ "url": url }));
        self.read_commits(&head, listing, cx);
        let key = self.data_key();
        // A review change any plugin announced can have moved the marks the
        // code host keeps.
        let revision = self.entry.as_ref().map_or(0, |entry| entry.review_revision);
        let read = format!("{key}\n{}\n{head}\n{revision}", self.attempt);
        let status = self.status();
        let waits = self
            .refused
            .as_ref()
            .is_some_and(|refused| refused.read == read && refused.status == status);
        if waits || self.running.as_ref().or(self.finished.as_ref()) == Some(&read) {
            return;
        }
        self.running = Some(read.clone());
        self.refused = None;
        let args = json!({"url": url, "commits": self.commits.chosen.wire()});
        let (diff, args) = self.remote(Call::Diff, args);
        let commits = self.commits.chosen.shown();
        // The code host keeps marks for the whole change request only.
        let whole = self.commits.chosen == Chosen::All && !head.is_empty();
        let fresh = self.attempted != self.attempt;
        let marks = json!({"url": url, "headSha": head, "fresh": fresh});
        let (viewed, marks) = self.remote(Call::Viewed, marks);
        cx.spawn(async move |this, cx| {
            let files = unary::<ForgeChangeRequestDiff>(diff, args);
            let marks = async move {
                if whole {
                    let read = unary::<Option<ForgeViewedFiles>>(viewed, marks);
                    Some(read.await)
                } else {
                    None
                }
            };
            let result = match futures::future::join(files, marks).await {
                (Err(failure), _) => Err(failure),
                (Ok(_), Some(Err(failure)))
                    if failure.code.as_deref() == Some("forgePanel/stale-head") =>
                {
                    Err(failure)
                }
                (Ok(diff), marks) => {
                    let marks = marks.map(|read| read.map_err(|failure| failure.message));
                    let host = host_viewed_of(marks.as_ref(), &diff.head_sha);
                    let data = Data {
                        lens_version: filters::version(&diff.files),
                        key: key.clone(),
                        commits,
                        files: files_in_tree_order(&changed_file_tree(&diff.files))
                            .into_iter()
                            .map(Rc::new)
                            .collect(),
                        ahead: diff.local_ahead.unwrap_or_default(),
                        head_sha: Some(diff.head_sha),
                        urls: diff.file_urls,
                        base: None,
                        worktree: None,
                        omitted: 0,
                    };
                    Ok((data, host))
                }
            };
            let _ = this.update(cx, |view, cx| {
                if view.running.as_ref() == Some(&read) {
                    view.received(read, key, status, result, cx);
                }
            });
        })
        .detach();
    }

    /// Take the worktree the host read for a chosen head. Returns whether the
    /// scope fell back to `branch` and the data must be read again.
    fn shown_head_changed(&mut self, data: &Data) -> bool {
        if !matches!(self.source, Source::Local(_)) {
            return false;
        }
        let Some(head) = self.head.as_mut() else {
            return false;
        };
        if head.worktree == data.worktree {
            return false;
        }
        let no_worktree = data.worktree.is_none();
        head.worktree = data.worktree.clone();
        if no_worktree && !matches!(self.source, Source::Local(forge_panel::Scope::Branch)) {
            self.source = Source::Local(forge_panel::Scope::Branch);
            return true;
        }
        false
    }

    /// Clear the chosen head's worktree after the host said no worktree has
    /// it checked out; a scope other than `branch` falls back to its commits.
    fn forget_missing_worktree(&mut self) -> bool {
        let head = self.head.as_ref();
        let had_worktree = head.is_some_and(|head| head.worktree.is_some());
        if !had_worktree && matches!(self.source, Source::Local(forge_panel::Scope::Branch)) {
            return false;
        }
        if let Some(head) = self.head.as_mut() {
            head.worktree = None;
        }
        if !matches!(self.source, Source::Local(forge_panel::Scope::Branch)) {
            self.source = Source::Local(forge_panel::Scope::Branch);
        }
        true
    }

    fn received(
        &mut self,
        read: String,
        key: String,
        status: f64,
        result: Result<(Data, Option<HostViewed>), ReadFailure>,
        cx: &mut Context<Self>,
    ) {
        self.running = None;
        match result {
            Ok((data, host)) => {
                if self.shown_head_changed(&data) {
                    self.failure = None;
                    self.finished = None;
                    self.sync(cx);
                    cx.notify();
                    return;
                }
                if self.session.is_some() {
                    let before = self.data.as_ref().filter(|old| old.key == data.key).map(Data::counts);
                    if self.diff_mark.compare(before, Some(data.counts()), Instant::now()) {
                        cx.emit(ChangesEvent::CountsChanged);
                    }
                }
                self.load(data, host);
                self.failure = None;
                self.attempted = self.attempt;
                self.finished = Some(read);
                self.settle(cx);
            }
            Err(failure) if failure.code.as_deref() == Some("forgePanel/no-working-tree") => {
                // The worktree that had the shown branch checked out is gone;
                // the branch is read from its commits now.
                if self.forget_missing_worktree() {
                    self.data = None;
                    self.failure = None;
                    self.finished = None;
                    self.sync(cx);
                    cx.notify();
                    return;
                }
                log::warn!("forge changes read failed: {}", failure.message);
                self.failure = Some((key, panel::changes_failure(failure.code.as_deref())));
                self.attempted = self.attempt;
                self.finished = Some(read);
            }
            Err(failure) if failure.code.as_deref() == Some("forgePanel/stale-head") => {
                // The status that arrived meanwhile can already name the new head.
                self.refused = Some(Refused { read, status });
                self.failure = None;
                self.sync(cx);
            }
            // The commit a thread was written on is not there anymore.
            Err(failure)
                if failure.code.as_deref() == Some("forgePanel/commits-missing")
                    && let Chosen::UpTo(commit) = self.commits.chosen.clone() =>
            {
                self.notice(
                    "toast.commitGone",
                    &[("commit", &toolbar::short(&commit))],
                    false,
                    cx,
                );
                self.lose_commit(commit);
                self.choose_commits(Chosen::All, cx);
            }
            Err(failure) => {
                log::warn!("forge changes read failed: {}", failure.message);
                self.failure = Some((key, panel::changes_failure(failure.code.as_deref())));
                self.attempted = self.attempt;
                self.finished = Some(read);
            }
        }
        cx.notify();
    }

    /// Show the files of `data`. A file that did not change keeps the lines the
    /// reader opened around its hunks.
    fn load(&mut self, data: Data, host: Option<HostViewed>) {
        let digests: HashMap<&str, &str> = self
            .data
            .iter()
            .filter(|before| before.key == data.key)
            .flat_map(|before| &before.files)
            .map(|file| (file.path.as_str(), file.digest.as_str()))
            .collect();
        let same: HashSet<String> = data
            .files
            .iter()
            .filter(|file| digests.get(file.path.as_str()) == Some(&file.digest.as_str()))
            .map(|file| file.path.clone())
            .collect();
        let fresh = self
            .data
            .as_ref()
            .is_none_or(|before| before.key != data.key);
        // Unchanged hunks can have different text outside the diff after a
        // checkout refresh. Local context belongs to this snapshot alone.
        if self.scope().is_some() {
            self.contexts.clear();
            self.context_reads.clear();
        } else {
            self.contexts.retain(|path, _| same.contains(path));
        }
        self.slides.retain(|path, _| same.contains(path));
        self.bodies.clear();
        self.selection.clear();
        let files: Vec<ForgeDiffFile> = data.files.iter().map(|file| (**file).clone()).collect();
        if fresh {
            self.expansion = FileExpansionState::default();
        }
        self.filters.loaded(&data.key, &data.lens_version);
        if self.filters.failure.as_ref().is_some_and(|(code, _)| code == "forgePanel/lens-stale") {
            self.filters.failure = None;
        }
        self.data = Some(data);
        self.viewed.load(host);
        self.marks = self.marks_for(&files);
        self.expansion.load(&files, &self.marks);
        self.place_threads();
        self.arrange();
        if fresh {
            self.list.scroll_to(ListOffset::default());
        }
    }

    /// The data of the chosen comparison, once read.
    fn current(&self) -> Option<&Data> {
        let key = self.data_key();
        self.data.as_ref().filter(|data| data.key == key)
    }

    pub(super) fn tab_moves(&self, key: &str) -> Moves {
        if self.current().is_some() { self.diff_mark.with_press(key) } else { Moves::on_press(key) }
    }

    /// List the commits as of `revision`, with the call that names them.
    fn read_commits(
        &mut self,
        revision: &str,
        (method, args): (&'static str, Value),
        cx: &mut Context<Self>,
    ) {
        let wanted = format!("{}\n{revision}", self.attempt);
        if self.commits.read_for.as_ref() == Some(&wanted) {
            return;
        }
        self.commits.read_for = Some(wanted.clone());
        self.commits.failed = false;
        cx.spawn(async move |this, cx| {
            let result = unary::<CommitList>(method, args).await;
            let _ = this.update(cx, |view, cx| {
                if view.commits.read_for.as_ref() != Some(&wanted) {
                    return;
                }
                match result {
                    Ok(listing) => view.commits.listing = Some(listing),
                    Err(failure) => {
                        log::warn!("forge commits read failed: {}", failure.message);
                        view.commits.listing = None;
                        view.commits.failed = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---- what shows ----

    fn passes(&self, file: &ForgeDiffFile, lens: &ChangesLens) -> bool {
        shown_by(file, lens, self.hide_tests, self.filters.kept())
    }

    fn is_large(file: &ForgeDiffFile) -> bool {
        drawn_lines(file) > LARGE_FILE_LINES
    }

    fn body(&mut self, file: &Rc<ForgeDiffFile>) -> Rc<Body> {
        if let Some(body) = self.bodies.get(&file.path) {
            return body.clone();
        }
        let folded = Self::is_large(file) && !self.expansion.revealed.contains(&file.path);
        let none = model::Context::default();
        let context = self.contexts.get(&file.path).unwrap_or(&none);
        let folds = self.filters.folds(file);
        let body = Rc::new(Body::with_folds(file, context, self.split, folded, &folds));
        self.bodies.insert(file.path.clone(), body.clone());
        body
    }

    /// Lay the shown files out as items again, with the file at the top of the
    /// viewport where it was.
    fn arrange(&mut self) {
        let top = self.list.logical_scroll_top();
        // At the very top, what comes in above the first file shows.
        let moved = top.item_ix > 0 || top.offset_in_item > px(0.0);
        let anchor = self.items.get(top.item_ix).filter(|_| moved);
        let anchor = anchor.and_then(|item| {
            let index = item.file()?;
            let file = self.shown.get(index)?;
            let head = self.head_of(index)?;
            let row = match item {
                Item::Row(_, row) => Some(*row),
                _ => None,
            };
            Some((
                file.path.clone(),
                top.item_ix - head,
                row,
                top.offset_in_item,
            ))
        });
        let files: Vec<_> = self
            .data
            .iter()
            .flat_map(|data| data.files.clone())
            .collect();
        self.shown = files
            .into_iter()
            .filter(|file| self.passes(file, &self.lens))
            .collect();
        // Every item with about how tall it is.
        let mut laid: Vec<(Item, f32)> = Vec::new();
        let mut heads = Vec::new();
        let mut notes = Vec::new();
        self.forget_places();
        self.orphans = self.place_orphans();
        for (index, (_, cards)) in self.orphans.iter().enumerate() {
            let height = 42.0 + (cards.len() as f32) * (records::HEIGHT + 10.0);
            laid.push((Item::Orphan(index), height));
        }
        for (index, file) in self.shown.clone().iter().enumerate() {
            heads.push(laid.len());
            laid.push((Item::Head(index), rows::HEAD + rows::GAP));
            if !self.expansion.is_expanded(file, &self.marks) {
                continue;
            }
            let body = self.body(file);
            let records = self.place_records(file);
            let mut beside = self.threads_beside(&file.path, &records, &body);
            let mut place = |own: Vec<Between>, laid: &mut Vec<(Item, f32)>| {
                for note in own {
                    laid.push((Item::Note(index, notes.len()), self.note_height(&note)));
                    notes.push(Rc::new(note));
                }
            };
            place(beside.above, &mut laid);
            for row in 0..body.rows.len() {
                laid.push((Item::Row(index, row), rows::LINE));
                if let Some(own) = beside.rows.remove(&row) {
                    place(own, &mut laid);
                }
            }
            place(beside.below, &mut laid);
        }
        let mut tops = vec![0.0];
        let mut end = 0.0;
        let mut items = Vec::with_capacity(laid.len());
        for (item, height) in laid {
            end += height;
            tops.push(end);
            items.push(item);
        }
        self.items = items;
        self.heads = heads;
        self.notes = notes;
        self.tops = Rc::new(tops);
        self.list.reset(self.items.len());
        if let Some((path, ahead, row, offset_in_item)) = anchor
            && let Some(index) = self.shown.iter().position(|file| file.path == path)
            && let Some(head) = self.head_of(index)
        {
            let last = self.head_of(index + 1).unwrap_or(self.items.len()) - 1;
            // Threads that came or went above a row leave it where it was.
            let same = row.and_then(|row| {
                let file = head..=last;
                file.into_iter()
                    .find(|ix| self.items[*ix] == Item::Row(index, row))
            });
            let wanted = same.unwrap_or(head + ahead);
            let item_ix = wanted.min(last);
            let offset_in_item = if item_ix == wanted {
                offset_in_item
            } else {
                px(0.0)
            };
            self.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item,
            });
        }
    }

    /// The item that is the header of the `file`th shown file.
    fn head_of(&self, file: usize) -> Option<usize> {
        self.heads.get(file).copied()
    }

    /// Draw the bodies afresh, after a choice that changes their rows.
    fn redraw(&mut self, cx: &mut Context<Self>) {
        self.bodies.clear();
        self.selection.clear();
        self.arrange();
        cx.notify();
    }

    fn toggle_file(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(index) = self.shown.iter().position(|file| file.path == path) else {
            return;
        };
        let file = self.shown[index].clone();
        // The header of a file that closes while its lines are at the top
        // stays at the top.
        let stuck = self
            .head_of(index)
            .filter(|head| self.list.logical_scroll_top().item_ix > *head);
        self.expansion.toggle(&file, &self.marks);
        self.selection.clear();
        self.arrange();
        if let Some(item_ix) = stuck {
            self.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.0),
            });
        }
        cx.notify();
    }

    /// Whether any shown file is open, which is when the toolbar closes all.
    fn any_open(&self) -> bool {
        self.shown
            .iter()
            .any(|file| self.expansion.is_expanded(file, &self.marks))
    }

    fn toggle_all(&mut self, cx: &mut Context<Self>) {
        let open = !self.any_open();
        let files: Vec<ForgeDiffFile> = self.shown.iter().map(|file| (**file).clone()).collect();
        self.expansion.set_all(&files, open);
        self.redraw(cx);
    }

    fn reveal(&mut self, path: &str, cx: &mut Context<Self>) {
        self.expansion.revealed.insert(path.to_owned());
        self.redraw(cx);
    }

    /// Open `path` and bring it to the top.
    fn jump(&mut self, path: &str, cx: &mut Context<Self>) {
        self.picked = Some(path.to_owned());
        if let Some(index) = self.shown.iter().position(|file| file.path == path) {
            if !self.expansion.is_expanded(&self.shown[index], &self.marks) {
                self.expansion.chosen.insert(path.to_owned(), true);
                self.arrange();
            }
            if let Some(item_ix) = self.head_of(index) {
                self.list.scroll_to(ListOffset {
                    item_ix,
                    offset_in_item: px(0.0),
                });
            }
        }
        cx.notify();
    }

    /// The shown file at the top of the viewport.
    fn at_top(&self) -> Option<usize> {
        let top = self.list.logical_scroll_top();
        self.items.get(top.item_ix)?.file()
    }

    /// Go to the next file, or back to the one before.
    fn step(&mut self, ahead: bool, cx: &mut Context<Self>) {
        let Some(now) = self.at_top() else { return };
        let next = if ahead {
            now + 1
        } else {
            now.saturating_sub(1)
        };
        if let Some(file) = self.shown.get(next) {
            let path = file.path.clone();
            self.jump(&path, cx);
        }
    }

    // ---- the lines around the hunks ----

    /// Show lines of the gap `index`, after reading the file when no gap of it
    /// was opened before.
    fn expand(
        &mut self,
        file: &Rc<ForgeDiffFile>,
        index: usize,
        expansion: GapExpansion,
        cx: &mut Context<Self>,
    ) {
        let path = file.path.clone();
        let context = self.contexts.entry(path.clone()).or_default();
        context.open = reveal_gap(Some(&context.open), index, expansion);
        if context.text.is_some() {
            self.redraw_file(&path, cx);
            return;
        }
        context.text = Some(Text::Loading);
        self.redraw_file(&path, cx);
        let Some((method, args)) = self.text_request(&path) else {
            return;
        };
        let key = self.data_key();
        let file = file.clone();
        cx.spawn(async move |this, cx| {
            let result = unary::<String>(method, args).await;
            let _ = this.update(cx, |view, cx| {
                let same = view.data_key() == key
                    && view
                        .data
                        .iter()
                        .flat_map(|data| &data.files)
                        .any(|now| if view.scope().is_some() { Rc::ptr_eq(now, &file) } else { now.path == file.path && now.digest == file.digest });
                if !same {
                    return;
                }
                let lines = result.map(|text| text_lines(&text));
                match lines {
                    Ok(lines) if matches_hunks(&lines, &file.hunks) => {
                        let context = view.contexts.entry(file.path.clone()).or_default();
                        context.text = Some(Text::Lines(Rc::new(lines)));
                    }
                    Ok(_) => {
                        view.contexts.remove(&file.path);
                        view.notice("toast.expandStale", &[], false, cx);
                    }
                    Err(failure) => {
                        view.contexts.remove(&file.path);
                        let message = [("message", failure.message.as_str())];
                        view.notice("toast.expandFailed", &message, false, cx);
                    }
                }
                view.redraw_file(&file.path, cx);
            });
        })
        .detach();
    }

    fn redraw_file(&mut self, path: &str, cx: &mut Context<Self>) {
        self.bodies.remove(path);
        self.selection.clear();
        self.arrange();
        cx.notify();
    }
}

impl Render for ChangesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A tab that does not show is not drawn, and so reads nothing.
        if self.session.is_some() {
            self.sync(cx);
            self.sync_filters(window, cx);
        }
        self.read_threads(cx);
        self.center_thread(window, cx);
        let copy = forge_panel::copy(cx);
        let p = cx.theme().palette;
        let measured = self.width.clone();
        let view = cx.weak_entity();
        let width = self.width.get();
        let wide = width >= TREE_FROM;
        let has_files = self.current().is_some_and(|data| !data.files.is_empty());
        let tree = (wide && has_files && self.tree != Tree::Hidden)
            .then(|| self.tree_pane(width, copy, window, cx));
        let files = self.files(copy, cx);
        let threads = self.thread_list(width, copy, cx);
        let review = self.review_dialog(copy, window, cx);
        let (left, right) = match self.tree {
            Tree::Left => (tree, None),
            _ => (None, tree),
        };
        div()
            .id("changes-view")
            .debug_selector(|| "changes-view".into())
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .bg(p.alias_bg_base)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_primary)
            // A press and its release can come before the next drawing.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, window, cx| view.release_lines(window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view, _, window, cx| view.release_lines(window, cx)),
            )
            .child(
                canvas(
                    move |bounds, window, _| {
                        let now = f32::from(bounds.size.width);
                        if measured.replace(now) != now {
                            window.on_next_frame(move |_, cx| {
                                let _ = view.update(cx, |_, cx| cx.notify());
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(match self.scope() {
                Some(scope) => self.local_header(scope, width, copy, window, cx),
                None => self.header(copy, cx),
            })
            .children(self.review_notice(copy, cx))
            .child(self.toolbar(width, copy, window, cx))
            .children(self.notices(copy, cx))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .children(left)
                    .child(files)
                    .children(right)
                    .children(threads),
            )
            .children(review)
            .children(self.restore_dialog(copy, window, cx))
    }
}

#[cfg(test)]
mod heavy;

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use dsh_experimental_client_ui_forge::units::u050c::review_threads::ThreadPlace;
    use dsh_experimental_client_ui_forge::units::u050c::thread_state::PlacedThreads;
    use dsh_experimental_client_ui_forge::units::u054c::model::ViewedState;
    use gpui::{TestAppContext, size};

    /// A view of one changed file that reads nothing.
    pub(in crate::app::changes_view) fn shown(
        cx: &mut TestAppContext,
        host: Option<HostViewed>,
    ) -> (Entity<ChangesView>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        // Without a status nothing is read.
        let entry: panel::ChangeRequest = serde_json::from_value(json!({
            "url": "https://code.example.com/acme/greeter/pull/1",
            "ref": {
                "repository": {"forge": "example", "host": "code.example.com", "owner": "acme", "name": "greeter"},
                "number": 1,
            },
        }))
        .unwrap();
        cx.add_window_view(|window, cx| {
            let mut view = ChangesView::review(
                entry.url.clone(),
                entry,
                WeakEntity::new_invalid(),
                window,
                cx,
            );
            let data = Data {
                lens_version: String::new(),
                key: view.data_key(),
                commits: ShownCommits::All,
                files: vec![Rc::new(model::tests::file())],
                ahead: 0,
                head_sha: Some("a".into()),
                urls: HashMap::new(),
                base: None,
                worktree: None,
                omitted: 0,
            };
            view.load(data, host);
            view
        })
    }

    /// A viewed file closes and keeps its mark until its change is another.
    #[gpui::test]
    fn a_viewed_file_closes_until_it_changes(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        view.update(cx, |view, cx| {
            let lines = view.items.len();
            assert!(lines > 1);
            view.toggle_viewed(cx);
            assert_eq!(view.items.len(), 1);
            let file = view.shown[0].clone();
            assert_eq!(view.state_of(&file), ViewedState::Viewed);
            let changed = ForgeDiffFile {
                digest: "other".into(),
                ..(*file).clone()
            };
            assert_eq!(view.state_of(&changed), ViewedState::Changed);
            view.toggle_viewed(cx);
            assert_eq!(view.state_of(&file), ViewedState::Unviewed);
            assert_eq!(view.items.len(), lines);
        });
    }

    /// Without the code host's marks no file can be marked.
    #[gpui::test]
    fn unread_marks_stay_as_they_are(cx: &mut TestAppContext) {
        let failed = HostViewed::Failed {
            message: "no".into(),
        };
        let (view, cx) = shown(cx, Some(failed));
        view.update(cx, |view, cx| {
            view.toggle_viewed(cx);
            assert_eq!(view.state_of(&view.shown[0]), ViewedState::Unviewed);
        });
    }

    /// Every way to draw the lines lays out in a window. The rows are built
    /// while the list is borrowed, so one that asks the list anything panics.
    #[gpui::test]
    fn the_lines_draw_in_every_view(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        for width in [300.0, 700.0, 1200.0] {
            cx.simulate_resize(size(px(width), px(500.0)));
            for (split, wrap) in [(true, true), (true, false), (false, true), (false, false)] {
                view.update(cx, |view, cx| {
                    view.split = split;
                    view.wrap = wrap;
                    view.redraw(cx);
                });
                cx.run_until_parked();
                view.read_with(cx, |view, _| {
                    assert_eq!(view.width.get(), width);
                    let last = view.items.len() - 1;
                    assert!(
                        view.list.bounds_for_item(last).is_some(),
                        "{width} {split} {wrap}"
                    );
                });
            }
        }
    }

    /// A view whose file has threads of every place, three of them unresolved.
    pub(in crate::app::changes_view) fn with_threads(view: &mut ChangesView) {
        use threads::tests::{on, thread};
        let mut resolved = thread("resolved", on(DiffSide::R, 5, 5));
        resolved.thread.resolved = true;
        let entries = vec![
            thread("old", ThreadPlace::Outdated { lost: false }),
            thread("line", on(DiffSide::R, 4, 4)),
            resolved,
            thread("file", ThreadPlace::File),
        ];
        view.threads.placed = Rc::new(PlacedThreads {
            entries,
            unresolved: HashMap::from([("src/greet.ts".into(), 3)]),
            ..PlacedThreads::default()
        });
        view.threads.show(4);
        view.arrange();
    }

    #[gpui::test]
    fn threads_draw_among_the_lines_and_in_their_list(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        view.update(cx, |view, _| with_threads(view));
        for width in [300.0, 700.0, 900.0, 1200.0] {
            cx.simulate_resize(size(px(width), px(900.0)));
            for (split, list) in [(true, false), (false, true)] {
                view.update(cx, |view, cx| {
                    view.split = split;
                    view.threads.list_open = list;
                    view.redraw(cx);
                });
                cx.run_until_parked();
                view.read_with(cx, |view, _| {
                    let notes = view
                        .items
                        .iter()
                        .filter(|item| matches!(item, Item::Note(..)));
                    assert_eq!(notes.count(), 5, "four threads and the outdated line");
                    let last = view.items.len() - 1;
                    assert!(view.list.bounds_for_item(last).is_some(), "{width} {split}");
                });
            }
        }
    }

    /// The count in a file's header goes through its unresolved threads in the
    /// order the file shows them.
    #[gpui::test]
    fn the_count_goes_to_one_thread_after_another(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        cx.simulate_resize(size(px(900.0), px(160.0)));
        view.update(cx, |view, _| with_threads(view));
        cx.run_until_parked();
        for id in ["file", "line", "old", "file"] {
            view.update(cx, |view, cx| view.next_thread("src/greet.ts", cx));
            cx.run_until_parked();
            view.read_with(cx, |view, _| {
                assert_eq!(view.threads.focus.as_deref(), Some(id));
                let card = view.card_item(id).expect("the thread has a card");
                let card = view.list.bounds_for_item(card).expect("it is laid out");
                let viewport = view.list.viewport_bounds();
                assert!(
                    card.top() < viewport.center().y && card.bottom() > viewport.center().y,
                    "{id} is in the middle: {card:?} {viewport:?}"
                );
            });
        }
    }

    /// Threads that arrive above the first line in view leave it in its place.
    #[gpui::test]
    fn arriving_threads_do_not_move_the_lines(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        view.update(cx, |view, _| {
            let item_ix = view.items.iter().position(|item| *item == Item::Row(0, 3));
            view.list.scroll_to(ListOffset {
                item_ix: item_ix.unwrap(),
                offset_in_item: px(5.0),
            });
            with_threads(view);
            let top = view.list.logical_scroll_top();
            assert_eq!(view.items[top.item_ix], Item::Row(0, 3));
            assert_eq!(top.offset_in_item, px(5.0));
        });
    }

    /// The lines of an outdated thread show in the changes up to its commit;
    /// leaving those shows all commits.
    #[gpui::test]
    fn an_outdated_thread_opens_at_its_commit(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        view.update(cx, |view, cx| {
            with_threads(view);
            let entry = view.threads.placed.entries[0].clone();
            view.open_thread(&entry, true, cx);
            assert_eq!(view.commits.chosen, Chosen::All, "its base is not known");
            let snapshot = json!({"state": "open", "mergeability": "mergeable", "baseSha": "b"});
            view.entry.as_mut().unwrap().snapshot = Some(serde_json::from_value(snapshot).unwrap());
            view.open_thread(&entry, true, cx);
            assert_eq!(view.commits.chosen, Chosen::UpTo("a".into()));
            assert_eq!(view.commits.chosen.wire(), json!({"upTo": "a"}));
            assert_eq!(view.commits.chosen.shown(), ShownCommits::UpTo);
            let elsewhere =
                dsh_experimental_client_ui_forge::units::u050c::thread_state::PlacedThread {
                    place: ThreadPlace::Elsewhere,
                    ..entry
                };
            view.open_thread(&elsewhere, true, cx);
            assert_eq!(view.commits.chosen, Chosen::All);
        });
    }
}
