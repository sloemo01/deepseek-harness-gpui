//! The Code review page: the change requests that concern the signed-in user
//! beside the one that is open.
//!
//! Port of packages/experimental/client-ui-forge/src/client/review-page. Data
//! comes from the Host's `forgePanel/review*` Remotes.

mod activity;
mod card;
pub(super) mod chat;
mod detail;
mod list;
mod model;
mod status;

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_primitives::units::u146c::{TextInput, TextInputEvent};
use dsh_experimental_client_ui_forge::units::u044::types::{
    BranchUpdateMethod, ChangeRequestDescription, ChangeRequestSnapshot, ChangeRequestStateChange,
    ForgeFailureCode, ForgeReviewerCandidate, MergeMethod, ReviewerKind,
};
use dsh_experimental_client_ui_forge::units::u048b::overview;
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::composer::Draft;
use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent};
use dsh_ui_prelude::scrollbar::Scrollbar;
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, Pixels, ScrollHandle, SharedString,
    Subscription, WeakEntity, Window, canvas, div, prelude::*, px,
};
use serde::Deserialize as _;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::changes_view::{ChangesEvent, ChangesView};
use super::forge_panel::{self, ForgeCopy, ReadFailure};
use super::toast::Undo;
use crate::transport::Mux;
use model::{Activity, Choices, Frame, ReviewFrame, Tab};
pub(super) use list::refresh_mark;
pub(super) use status::avatar;

/// Page width at which the list and the detail show side by side.
const TWO_COLUMNS: f32 = 880.0;
const LIST_WIDTH: f32 = 320.0;
/// Detail width at which the status stands beside the summary.
const DOCKED: f32 = 800.0;
/// How long the copy button shows that it copied.
const COPIED: Duration = Duration::from_millis(1500);
/// How long before they expire the images of a description are read again.
const IMAGE_RENEWAL_MS: i64 = 30_000;
/// Scroll distance after which the one-column header folds.
const FOLD_AFTER: f32 = 48.0;

/// What the page asks of the window around it.
#[derive(Clone, Debug)]
pub(super) enum ReviewEvent {
    Notice {
        text: SharedString,
        success: bool,
    },
    /// Something was removed, which `undo` takes back.
    Removed {
        text: SharedString,
        undo: Undo,
    },
    /// Open the settings of the code hosts.
    HostSettings,
    /// Turn on the parts of the bundle that are off.
    TurnOn,
}

/// The one menu that can be open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Filter,
    State,
    Primary,
    More,
    Reviewers,
    Branch,
}

impl Menu {
    fn id(self) -> &'static str {
        match self {
            Self::Filter => "review-filter",
            Self::State => "review-state",
            Self::Primary => "review-primary",
            Self::More => "review-more",
            Self::Reviewers => "review-reviewers",
            Self::Branch => "review-branch",
        }
    }
}

/// The list one row of the filter menu opens beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Submenu {
    Order,
    Repository,
    Author,
}

/// A write that runs for the open change request. Each runs once at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Action {
    State,
    Primary,
    Rerun,
    Reviewers,
    Branch,
    Refresh,
}

/// One value read for the open change request. A failed read keeps the last
/// value beside its failure.
struct Read<T> {
    value: Option<T>,
    failure: Option<String>,
    /// What the last read was for, so the same state is not read twice.
    key: Option<String>,
    run: u64,
}

impl<T> Default for Read<T> {
    fn default() -> Self {
        Self {
            value: None,
            failure: None,
            key: None,
            run: 0,
        }
    }
}

impl<T> Read<T> {
    /// Start a read for `key`; `None` while that state is already read.
    fn begin(&mut self, key: &str) -> Option<u64> {
        if self.key.as_deref() == Some(key) {
            return None;
        }
        self.key = Some(key.to_owned());
        self.run += 1;
        Some(self.run)
    }

    fn settle(&mut self, run: u64, result: Result<T, ReadFailure>) {
        if run != self.run {
            return;
        }
        match result {
            Ok(value) => {
                self.value = Some(value);
                self.failure = None;
            }
            Err(failure) => self.failure = Some(failure.message),
        }
    }
}

/// People a review can be asked of.
struct People {
    input: Entity<TextInput>,
    list: Read<Vec<ForgeReviewerCandidate>>,
    _input: Subscription,
}

/// The open change request.
struct Detail {
    url: String,
    frame: Option<ReviewFrame>,
    /// The same state as the changes view reads it.
    entry: Option<forge_panel::ChangeRequest>,
    /// The changes view, from the first time its tab shows.
    changes: Option<Entity<ChangesView>>,
    /// The commit the changes view shows alone once it draws.
    commit: Option<String>,
    chat: chat::Chat,
    stopped: Option<ReadFailure>,
    description: Read<ChangeRequestDescription>,
    /// The inner `None` is a code host that tells no activity.
    activity: Read<Option<Activity>>,
    /// The complete checks, read when the snapshot carries only some.
    checks: Read<Box<ChangeRequestSnapshot>>,
    all_checks: bool,
    all_reviewers: bool,
    /// Commit runs that show every commit, by the first one's sha.
    runs: HashSet<String>,
    /// Long comments shown whole, by their place in the activity.
    opened: HashSet<usize>,
    /// The head commit the open menu confirms, with the chosen method.
    confirmed: Option<String>,
    merge: Option<MergeMethod>,
    branch: Option<BranchUpdateMethod>,
    /// Closed was chosen and waits for its confirmation.
    closing: bool,
    people: Option<People>,
    busy: HashSet<Action>,
    comment: Entity<ComposerInput>,
    comment_busy: bool,
    comment_failure: Option<SharedString>,
    comment_scroll: ScrollHandle,
    copied: u64,
    /// The status floats over the tab where it does not stand beside it.
    floating: bool,
    /// The one-column header shows only its first row and the tabs.
    folded: bool,
    /// Where the unfolded content last rested, which the next fold counts from.
    fold_from: f32,
    /// The reader's button folded the header, not the content's scrolling.
    fold_kept: bool,
    /// Width the header leaves for labels.
    label_room: detail::LabelRoom,
    scroll: ScrollHandle,
    bar: Scrollbar,
    stream: u64,
    _mux: Option<Mux>,
    _comment: Subscription,
}

impl Detail {
    fn snapshot(&self) -> Option<&ChangeRequestSnapshot> {
        self.frame.as_ref()?.snapshot.as_ref()
    }

    /// `owner/name#n`, or the address before the first read.
    fn name(&self) -> String {
        self.frame.as_ref().map_or_else(
            || self.url.clone(),
            |frame| {
                let repository = &frame.r#ref.repository;
                format!(
                    "{}/{}#{}",
                    repository.owner, repository.name, frame.r#ref.number
                )
            },
        )
    }

    fn forge_label(&self) -> Option<&str> {
        Some(self.frame.as_ref()?.forge.as_ref()?.label.as_str())
    }

    /// The snapshot whose checks are shown: the complete one once it is read
    /// for the same head.
    fn displayed<'a>(&'a self, snapshot: &'a ChangeRequestSnapshot) -> &'a ChangeRequestSnapshot {
        self.checks
            .value
            .as_deref()
            .filter(|full| snapshot.checks_truncated && full.head_sha == snapshot.head_sha)
            .unwrap_or(snapshot)
    }
}

pub(super) struct ReviewPage {
    card: Option<card::Owner>,
    choices: Choices,
    search: Entity<TextInput>,
    frame: Option<Frame>,
    stopped: bool,
    /// Parts of the bundle that are off, so there is nothing to follow.
    parts_off: Vec<super::forge_parts::Part>,
    turning_on: bool,
    /// The Host has not said yet whether the bundle is on.
    waiting: bool,
    stream: u64,
    refreshing: bool,
    menu: Option<Menu>,
    submenu: Option<Submenu>,
    detail: Option<Detail>,
    /// The Session of each change request's conversation, by its URL.
    conversations: std::collections::HashMap<String, String>,
    /// Messages being written in conversations that do not show, by Session.
    unsent: std::collections::HashMap<String, chat::Message>,
    /// Quotes added to each change request's conversation while its tab did
    /// not show, by URL.
    unseen_quotes: std::collections::HashMap<String, usize>,
    hero: WeakEntity<super::Hero>,
    /// Width the page was last laid out with.
    width: Rc<Cell<f32>>,
    list_scroll: ScrollHandle,
    list_bar: Scrollbar,
    _mux: Option<Mux>,
    _search: Subscription,
}

impl EventEmitter<ReviewEvent> for ReviewPage {}

impl ReviewPage {
    pub(super) fn new(
        hero: WeakEntity<super::Hero>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(hero, None, window, cx)
    }

    fn build(hero: WeakEntity<super::Hero>, card: Option<card::Owner>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = forge_panel::copy(cx).t("reviewPage.search").to_string();
        let search = cx.new(|cx| {
            let mut input = TextInput::new("", 14.0, window, cx);
            input.placeholder = placeholder;
            input
        });
        let subscription = cx.subscribe_in(&search, window, |page, input, event, _, cx| {
            if matches!(event, TextInputEvent::Enter)
                && let Some(url) = model::pasted_url(input.read(cx).value())
            {
                page.open_pasted(url, cx);
            }
            cx.notify();
        });
        if card.is_none() {
            // The relative times on the page move on by the minute.
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_secs(60))
                        .await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            })
            .detach();
        }
        let mut page = Self {
            card,
            choices: Choices::default(),
            search,
            frame: None,
            stopped: false,
            parts_off: Vec::new(),
            turning_on: false,
            waiting: false,
            stream: 0,
            refreshing: false,
            menu: None,
            submenu: None,
            detail: None,
            conversations: std::collections::HashMap::new(),
            unsent: std::collections::HashMap::new(),
            unseen_quotes: std::collections::HashMap::new(),
            hero,
            width: Rc::new(Cell::new(0.0)),
            list_scroll: ScrollHandle::new(),
            list_bar: Scrollbar::default(),
            _mux: None,
            _search: subscription,
        };
        if page.card.is_none() { page.follow_lists(cx); }
        page
    }

    /// The page shows: open the streams that ended while it was away.
    pub(super) fn shown(&mut self, cx: &mut Context<Self>) {
        if self._mux.is_none() || self.stopped {
            self.follow_lists(cx);
        }
        self.resume_detail(cx);
    }

    /// The page went away. Nothing is read while it does not show.
    pub(super) fn hidden(&mut self) {
        self.menu = None;
        self.submenu = None;
        self.stream += 1;
        self._mux = None;
        if let Some(detail) = &mut self.detail {
            detail.stream += 1;
            detail._mux = None;
        }
    }

    /// The Host connection was replaced.
    pub(super) fn reconnected(&mut self, cx: &mut Context<Self>) {
        self._mux = None;
        if let Some(detail) = &mut self.detail {
            detail._mux = None;
        }
        self.shown(cx);
    }

    /// Close what is open above the page. Returns whether anything was.
    fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.submenu.take().is_some() {
            cx.notify();
            return true;
        }
        if self.menu.is_some() {
            self.close_menu(cx);
            return true;
        }
        let changes = self
            .detail
            .as_ref()
            .and_then(|detail| detail.changes.clone());
        if changes.is_some_and(|changes| changes.update(cx, |changes, cx| changes.escape(cx))) {
            return true;
        }
        if let Some(detail) = &mut self.detail
            && std::mem::take(&mut detail.floating)
        {
            cx.notify();
            return true;
        }
        false
    }

    // ---- lists ----

    /// The bundle's parts were turned on or off.
    pub(super) fn set_parts_off(
        &mut self,
        off: Vec<super::forge_parts::Part>,
        turning_on: bool,
        cx: &mut Context<Self>,
    ) {
        self.turning_on = turning_on;
        if self.parts_off != off {
            self.parts_off = off;
            self.frame = None;
            self.follow_lists(cx);
        }
        cx.notify();
    }

    #[cfg(test)]
    pub(super) fn waits(&self) -> bool {
        self.waiting
    }

    pub(super) fn set_waiting(&mut self, waiting: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.waiting, waiting) != waiting {
            self.follow_lists(cx);
            cx.notify();
        }
    }

    fn follow_lists(&mut self, cx: &mut Context<Self>) {
        self.stream += 1;
        self.stopped = false;
        if self.waiting || !self.parts_off.is_empty() {
            self._mux = None;
            return;
        }
        let stream = self.stream;
        let owner = cx.weak_entity();
        let failed = owner.clone();
        let items = cx.to_async();
        let errors = items.clone();
        self._mux = Mux::open(
            &[("forgePanel/reviewLists", self.choices.query())],
            move |_, value| {
                let frame = match serde_json::from_value::<Frame>(value) {
                    Ok(frame) => frame,
                    Err(error) => {
                        log::warn!(
                            "forgePanel/reviewLists sent lists this client cannot read: {error}"
                        );
                        return;
                    }
                };
                let _ = owner.update(&mut items.clone(), |page, cx| {
                    if page.stream == stream {
                        page.choices.remember(&frame);
                        page.frame = Some(frame);
                        page.stopped = false;
                        cx.notify();
                    }
                });
            },
            move |error| {
                log::warn!("forgePanel/reviewLists failed: {error}");
                let _ = failed.update(&mut errors.clone(), |page, cx| {
                    if page.stream == stream {
                        page.stopped = true;
                        cx.notify();
                    }
                });
            },
        )
        .ok();
        self.stopped = self._mux.is_none();
        cx.notify();
    }

    /// Read the lists for the changed filters. The rows of the old ones go, as
    /// they answer another question.
    fn filtered(&mut self, cx: &mut Context<Self>) {
        self.frame = None;
        self.list_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        self.follow_lists(cx);
    }

    fn refresh_lists(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.refreshing, true) {
            return;
        }
        if self.stopped {
            self.follow_lists(cx);
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = forge_panel::call("forgePanel/reviewRefresh", json!({})).await;
            let _ = this.update(cx, |page, cx| {
                page.refreshing = false;
                if result.is_err() {
                    page.notice("toast.refreshFailed", &[], false, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_pasted(&mut self, url: String, cx: &mut Context<Self>) {
        self.search.update(cx, |input, cx| input.set_value("", cx));
        self.select(url, cx);
    }

    // ---- menus ----

    /// The trigger of `menu` was pressed.
    fn toggle_menu(
        &mut self,
        menu: Menu,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if super::press::closed_by(menu.id(), event) {
            return;
        }
        if self.menu == Some(menu) {
            self.close_menu(cx);
            return;
        }
        self.close_menu(cx);
        self.menu = Some(menu);
        if let Some(detail) = &mut self.detail {
            detail.confirmed = detail.snapshot().map(|snapshot| snapshot.head_sha.clone());
            let asks_first = detail.snapshot().is_some_and(|snapshot| {
                overview::reviewers_to_ask_again(&snapshot.reviewers).is_empty()
            });
            if menu == Menu::Reviewers && asks_first {
                self.search_people(window, cx);
            }
        }
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        self.submenu = None;
        if let Some(detail) = &mut self.detail {
            detail.closing = false;
            detail.people = None;
            detail.confirmed = None;
        }
        cx.notify();
    }

    fn notice(&self, key: &str, params: &[(&str, &str)], success: bool, cx: &mut Context<Self>) {
        let text = forge_panel::copy(cx).t_with(key, params);
        if let Some(card) = &self.card {
            let _ = card.panel.update(cx, |panel, cx| panel.report(text, success, None, cx));
        } else {
            cx.emit(ReviewEvent::Notice { text, success });
        }
    }

    // ---- the open change request ----

    fn select(&mut self, url: String, cx: &mut Context<Self>) {
        self.close_menu(cx);
        if self.detail.as_ref().is_some_and(|detail| detail.url == url) {
            return;
        }
        self.keep_message(cx);
        self.choices.selected = Some(url.clone());
        self.choices.tab = Tab::Summary;
        let placeholder = forge_panel::copy(cx).t("reviewPage.activity.commentPlaceholder");
        let scroll = ScrollHandle::new();
        let caret = scroll.clone();
        let comment = cx.new(|cx| {
            let mut input = ComposerInput::new(Draft::new(""), placeholder, cx);
            input.placeholder_color(|palette| palette.alias_label_tertiary);
            input.inherit_text_size();
            input.follow_caret(caret);
            input.set_can_submit(|_| true);
            input
        });
        let subscription = cx.subscribe(&comment, |page, input, event, cx| match event {
            ComposerInputEvent::Submit { modified: true } => page.post_comment(cx),
            ComposerInputEvent::Submit { modified: false } => {
                input.update(cx, |input, cx| input.insert_text("\n", cx));
            }
            ComposerInputEvent::DraftChanged => cx.notify(),
        });
        self.detail = Some(Detail {
            url,
            frame: None,
            entry: None,
            changes: None,
            commit: None,
            chat: chat::Chat::default(),
            stopped: None,
            description: Read::default(),
            activity: Read::default(),
            checks: Read::default(),
            all_checks: false,
            all_reviewers: false,
            runs: HashSet::new(),
            opened: HashSet::new(),
            confirmed: None,
            merge: None,
            branch: None,
            closing: false,
            people: None,
            busy: HashSet::new(),
            comment,
            comment_busy: false,
            comment_failure: None,
            comment_scroll: scroll,
            copied: 0,
            floating: false,
            folded: false,
            fold_from: 0.0,
            fold_kept: false,
            label_room: Rc::new(Cell::new(0.0)),
            scroll: ScrollHandle::new(),
            bar: Scrollbar::default(),
            stream: 0,
            _mux: None,
            _comment: subscription,
        });
        if self.card.is_none() { self.follow_detail(cx); }
    }

    /// Back to the list, in the one-column layout.
    fn back(&mut self, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.choices.selected = None;
        self.detail = None;
        cx.notify();
    }

    fn resume_detail(&mut self, cx: &mut Context<Self>) {
        if self
            .detail
            .as_ref()
            .is_some_and(|detail| detail._mux.is_none())
        {
            self.follow_detail(cx);
        }
    }

    fn follow_detail(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        detail.stream += 1;
        detail.stopped = None;
        let (url, stream) = (detail.url.clone(), detail.stream);
        let owner = cx.weak_entity();
        let (remote, transport) = (owner.clone(), owner.clone());
        let items = cx.to_async();
        let (remotes, errors) = (items.clone(), items.clone());
        let (of_item, of_remote) = (url.clone(), url.clone());
        let of_error = url.clone();
        let mux = Mux::open_finite_remote(
            "forgePanel/reviewChangeRequest",
            json!({ "url": url }),
            move |value| {
                let entry = forge_panel::ChangeRequest::deserialize(&value).ok();
                let frame = match serde_json::from_value::<ReviewFrame>(value) {
                    Ok(frame) => frame,
                    Err(error) => {
                        log::warn!(
                            "forgePanel/reviewChangeRequest sent a state this client cannot read: {error}"
                        );
                        return;
                    }
                };
                let _ = owner.update(&mut items.clone(), |page, cx| {
                    page.received(&of_item, stream, frame, entry, cx);
                });
            },
            move |error| {
                let text = |name: &str| error.get(name).and_then(Value::as_str).map(str::to_owned);
                let failure = ReadFailure {
                    code: text("code"),
                    message: text("message").unwrap_or_default(),
                };
                let _ = remote.update(&mut remotes.clone(), |page, cx| {
                    page.detail_stopped(&of_remote, stream, failure, cx);
                });
            },
            move |message| {
                let failure = ReadFailure {
                    code: None,
                    message,
                };
                let _ = transport.update(&mut errors.clone(), |page, cx| {
                    page.detail_stopped(&of_error, stream, failure, cx);
                });
            },
            || {},
        );
        match mux {
            Ok(mux) => detail._mux = Some(mux),
            Err(message) => {
                detail.stopped = Some(ReadFailure {
                    code: None,
                    message,
                })
            }
        }
        self.read_description(cx);
        cx.notify();
    }

    fn detail_stopped(
        &mut self,
        url: &str,
        stream: u64,
        failure: ReadFailure,
        cx: &mut Context<Self>,
    ) {
        if let Some(detail) = self
            .detail
            .as_mut()
            .filter(|detail| detail.url == url && detail.stream == stream)
        {
            log::warn!("forgePanel/reviewChangeRequest failed: {}", failure.message);
            detail.stopped = Some(failure);
            cx.notify();
        }
    }

    fn received(
        &mut self,
        url: &str,
        stream: u64,
        frame: ReviewFrame,
        entry: Option<forge_panel::ChangeRequest>,
        cx: &mut Context<Self>,
    ) {
        let Some(detail) = self
            .detail
            .as_mut()
            .filter(|detail| detail.url == url && detail.stream == stream)
        else {
            return;
        };
        detail.stopped = None;
        let head = |frame: &ReviewFrame| {
            frame
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.head_sha.clone())
        };
        if detail.frame.as_ref().and_then(head) != head(&frame) {
            // A new head starts the checks and the reviewers afresh.
            detail.all_checks = false;
            detail.all_reviewers = false;
            // A delayed answer for the previous head cannot settle a new read.
            detail.checks = Read { run: detail.checks.run, ..Read::default() };
        }
        detail.frame = Some(frame);
        detail.entry = entry;
        if let (Some(changes), Some(entry)) = (&detail.changes, &detail.entry) {
            let entry = entry.clone();
            changes.update(cx, |changes, cx| changes.set_entry(entry, cx));
        }
        if self.card.is_none() {
            self.read_description(cx);
            self.read_activity(cx);
        }
        self.read_checks(cx);
        cx.notify();
    }

    /// Read `method` for the open change request and settle it into `slot`.
    fn read<T: DeserializeOwned + 'static>(
        &mut self,
        method: &'static str,
        args: Value,
        key: &str,
        slot: fn(&mut Detail) -> &mut Read<T>,
        settled: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        let url = detail.url.clone();
        let Some(run) = slot(detail).begin(key) else {
            return;
        };
        let (method, args) = self.card_remote(method, args);
        cx.spawn(async move |this, cx| {
            let result = forge_panel::unary_value(method, args)
                .await
                .and_then(|value| {
                    serde_json::from_value::<T>(value).map_err(|error| ReadFailure {
                        code: None,
                        message: error.to_string(),
                    })
                });
            let _ = this.update(cx, |page, cx| {
                let Some(detail) = page.detail.as_mut().filter(|detail| detail.url == url) else {
                    return;
                };
                slot(detail).settle(run, result);
                settled(page, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn read_description(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else {
            return;
        };
        let key = detail
            .snapshot()
            .map(|snapshot| snapshot.updated_at.clone())
            .unwrap_or_default();
        // The first snapshot answers for the read that went out before it.
        if detail.description.key.as_deref() == Some("")
            && detail.description.value.is_none()
            && !key.is_empty()
        {
            if let Some(detail) = &mut self.detail {
                detail.description.key = Some(key);
            }
            return;
        }
        self.read(
            "forgePanel/reviewDescription",
            json!({ "url": detail.url }),
            &key,
            |detail| &mut detail.description,
            Self::renew_images,
            cx,
        );
    }

    /// Images from signed addresses are read again shortly before they expire.
    fn renew_images(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else {
            return;
        };
        let Some(expires) = detail
            .description
            .value
            .as_ref()
            .and_then(|description| description.images_expire_at.as_deref())
            .and_then(|at| at.parse::<jiff::Timestamp>().ok())
        else {
            return;
        };
        let left = expires.as_millisecond() - crate::platform::date_now() as i64 - IMAGE_RENEWAL_MS;
        let (url, run) = (detail.url.clone(), detail.description.run);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(left.max(1_000) as u64))
                .await;
            let _ = this.update(cx, |page, cx| {
                if let Some(detail) = &mut page.detail
                    && detail.url == url
                    && detail.description.run == run
                {
                    detail.description.key = None;
                    page.read_description(cx);
                }
            });
        })
        .detach();
    }

    fn read_activity(&mut self, cx: &mut Context<Self>) {
        let Some((url, frame)) = self
            .detail
            .as_ref()
            .and_then(|detail| Some((detail.url.clone(), detail.frame.as_ref()?)))
        else {
            return;
        };
        let updated = frame
            .snapshot
            .as_ref()
            .map_or("", |snapshot| snapshot.updated_at.as_str());
        let key = format!("{updated}\n{}", frame.review_revision);
        self.read(
            "forgePanel/reviewActivity",
            json!({ "url": url }),
            &key,
            |detail| &mut detail.activity,
            |_, _| {},
            cx,
        );
    }

    /// Complete a cut list of checks.
    fn read_checks(&mut self, cx: &mut Context<Self>) {
        let Some((url, head, updated)) = self.detail.as_ref().and_then(|detail| {
            let snapshot = detail
                .snapshot()
                .filter(|snapshot| snapshot.checks_truncated)?;
            Some((
                detail.url.clone(),
                snapshot.head_sha.clone(),
                snapshot.updated_at.clone(),
            ))
        }) else {
            return;
        };
        self.read(
            "forgePanel/reviewChecks",
            json!({ "url": url, "headSha": head }),
            &format!("{head}\n{updated}"),
            |detail| &mut detail.checks,
            |_, _| {},
            cx,
        );
    }

    /// Read again what failed, or everything on the reader's request.
    fn reread(&mut self, what: fn(&mut Detail), cx: &mut Context<Self>) {
        if let Some(detail) = &mut self.detail {
            what(detail);
        }
        if self.card.is_none() {
            self.read_description(cx);
            self.read_activity(cx);
        }
        self.read_checks(cx);
        cx.notify();
    }

    /// Ask the Host to read the status again.
    fn refresh_detail(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else {
            return;
        };
        if detail.stopped.is_some() {
            self.follow_detail(cx);
            return;
        }
        if let Some(changes) = detail.changes.clone() {
            changes.update(cx, |changes, cx| changes.refresh(cx));
        }
        let args = json!({ "url": detail.url });
        self.act(
            Action::Refresh,
            "forgePanel/reviewPoll",
            args,
            Outcome::quiet("toast.refreshFailed"),
            cx,
        );
    }

    // ---- writes ----

    /// Run one write for the open change request and say how it ended.
    fn act(
        &mut self,
        action: Action,
        method: &'static str,
        args: Value,
        outcome: Outcome,
        cx: &mut Context<Self>,
    ) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        if !detail.busy.insert(action) {
            return;
        }
        let (url, name) = (detail.url.clone(), detail.name());
        let (method, args) = self.card_remote(method, args);
        self.close_menu(cx);
        cx.spawn(async move |this, cx| {
            let result = forge_panel::call(method, args).await;
            let _ = this.update(cx, |page, cx| {
                if let Some(detail) = page.detail.as_mut().filter(|detail| detail.url == url) {
                    detail.busy.remove(&action);
                }
                let login = outcome.login.as_deref().unwrap_or_default();
                match result {
                    Ok(()) => {
                        if let Some(done) = outcome.done {
                            page.notice(done, &[("name", &name), ("login", login)], true, cx);
                        }
                    }
                    Err(failure) => {
                        let key = match failure.code.as_deref() {
                            Some("forgePanel/stale-head") => {
                                outcome.stale.unwrap_or(outcome.failed)
                            }
                            Some("forgePanel/action-unknown") => "toast.actionUnknown",
                            _ => outcome.failed,
                        };
                        let params = [
                            ("name", name.as_str()),
                            ("message", failure.message.as_str()),
                        ];
                        page.notice(key, &params, false, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn change_state(&mut self, change: ChangeRequestStateChange, cx: &mut Context<Self>) {
        let Some(url) = self.detail.as_ref().map(|detail| detail.url.clone()) else {
            return;
        };
        let (done, failed) = match change {
            ChangeRequestStateChange::Ready => ("toast.markedReady", "toast.markReadyFailed"),
            ChangeRequestStateChange::Draft => {
                ("toast.convertedToDraft", "toast.stateChangeFailed")
            }
            ChangeRequestStateChange::Close => ("toast.closed", "toast.stateChangeFailed"),
            ChangeRequestStateChange::Reopen => ("toast.reopened", "toast.stateChangeFailed"),
        };
        self.act(
            Action::State,
            "forgePanel/reviewChangeState",
            json!({ "url": url, "change": change }),
            Outcome::new(done, failed),
            cx,
        );
    }

    fn mark_ready(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.detail.as_ref().map(|detail| detail.url.clone()) {
            self.act(
                Action::State,
                "forgePanel/reviewMarkReady",
                json!({ "url": url }),
                Outcome::new("toast.markedReady", "toast.markReadyFailed"),
                cx,
            );
        }
    }

    /// Merge now, or once the requirements are met when `auto`.
    fn merge(&mut self, method: MergeMethod, auto: bool, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else {
            return;
        };
        let (Some(head), url) = (detail.confirmed.clone(), detail.url.clone()) else {
            return;
        };
        if auto {
            self.act(
                Action::Primary,
                "forgePanel/reviewSetAutoMerge",
                json!({ "url": url, "request": model::auto_merge_request(method, &head) }),
                Outcome::new("toast.autoMergeEnabled", "toast.autoMergeFailed")
                    .stale("toast.autoMergeStale"),
                cx,
            );
        } else {
            self.act(
                Action::Primary,
                "forgePanel/reviewMerge",
                json!({ "url": url, "method": method, "headSha": head }),
                Outcome::new("toast.merged", "toast.mergeFailed").stale("toast.mergeStale"),
                cx,
            );
        }
    }

    fn cancel_auto_merge(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.detail.as_ref().map(|detail| detail.url.clone()) {
            self.act(
                Action::Primary,
                "forgePanel/reviewSetAutoMerge",
                json!({ "url": url, "request": { "enabled": false } }),
                Outcome::new("toast.autoMergeCancelled", "toast.autoMergeFailed"),
                cx,
            );
        }
    }

    fn rerun_checks(&mut self, cx: &mut Context<Self>) {
        let Some((url, head)) = self
            .detail
            .as_ref()
            .and_then(|detail| Some((detail.url.clone(), detail.snapshot()?.head_sha.clone())))
        else {
            return;
        };
        self.act(
            Action::Rerun,
            "forgePanel/reviewRerunChecks",
            json!({ "url": url, "request": { "headSha": head } }),
            Outcome::new("toast.rerunRequested", "toast.rerunFailed").stale("toast.rerunStale"),
            cx,
        );
    }

    fn update_branch(&mut self, method: BranchUpdateMethod, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else {
            return;
        };
        if let Some(head) = detail.confirmed.clone() {
            let args = json!({ "url": detail.url, "method": method, "headSha": head });
            self.act(
                Action::Branch,
                "forgePanel/reviewUpdateBranch",
                args,
                Outcome::new("toast.branchUpdated", "toast.branchUpdateFailed")
                    .stale("toast.branchUpdateStale"),
                cx,
            );
        }
    }

    fn request_review(&mut self, kind: ReviewerKind, login: &str, cx: &mut Context<Self>) {
        if let Some(url) = self.detail.as_ref().map(|detail| detail.url.clone()) {
            let outcome = Outcome {
                login: Some(login.to_owned()),
                ..Outcome::new("toast.reviewRequested", "toast.reviewRequestFailed")
            };
            self.act(
                Action::Reviewers,
                "forgePanel/reviewRequestReviews",
                json!({ "url": url, "reviewers": [{ "kind": kind, "login": login }] }),
                outcome,
                cx,
            );
        }
    }

    /// Show the search for people to ask in the open reviewer menu.
    fn search_people(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = forge_panel::copy(cx).t("reviewers.search").to_string();
        let input = cx.new(|cx| {
            let mut input = TextInput::new("", 14.0, window, cx);
            input.placeholder = placeholder;
            input
        });
        window.focus(&input.read(cx).focus);
        let subscription =
            cx.subscribe_in(&input, window, |page, input, event, _, cx| match event {
                TextInputEvent::Changed => page.list_people(cx),
                TextInputEvent::Enter => {
                    let query = input.read(cx).value().to_owned();
                    let first = page
                        .detail
                        .as_ref()
                        .and_then(|detail| detail.people.as_ref())
                        // A listing of an earlier query is never chosen from.
                        .filter(|people| people.list.key.as_deref() == Some(query.as_str()))
                        .and_then(|people| people.list.value.as_ref()?.first())
                        .map(|first| first.login.clone());
                    if let Some(login) = first {
                        page.request_review(ReviewerKind::User, &login, cx);
                    }
                }
                _ => {}
            });
        if let Some(detail) = &mut self.detail {
            detail.people = Some(People {
                input,
                list: Read::default(),
                _input: subscription,
            });
        }
        self.list_people(cx);
    }

    fn list_people(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        let url = detail.url.clone();
        let Some(people) = &mut detail.people else {
            return;
        };
        let query = people.input.read(cx).value().to_owned();
        let Some(run) = people.list.begin(&query) else {
            return;
        };
        // Only the answer to the current text may show.
        people.list.value = None;
        people.list.failure = None;
        let (method, args) = self.card_remote("forgePanel/reviewReviewerCandidates", json!({"url":url,"query":query}));
        let delay = if query.is_empty() {
            0
        } else {
            overview::SEARCH_DELAY_MS
        };
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay))
                .await;
            let current = this.update(cx, |page, _| {
                page.people().is_some_and(|people| people.list.run == run)
            });
            if !matches!(current, Ok(true)) {
                return;
            }
            let result = forge_panel::unary::<Vec<ForgeReviewerCandidate>>(
                method, args,
            )
            .await;
            let _ = this.update(cx, |page, cx| {
                if let Some(people) = page.people() {
                    people.list.settle(run, result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn people(&mut self) -> Option<&mut People> {
        self.detail.as_mut()?.people.as_mut()
    }

    fn post_comment(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        let body = detail.comment.read(cx).draft().text().to_owned();
        if detail.comment_busy || body.trim().is_empty() {
            return;
        }
        detail.comment_busy = true;
        detail.comment_failure = None;
        let url = detail.url.clone();
        cx.spawn(async move |this, cx| {
            let result = forge_panel::call(
                "forgePanel/reviewComment",
                json!({ "url": url, "body": body }),
            )
            .await;
            let _ = this.update(cx, |page, cx| {
                let copy = forge_panel::copy(cx);
                let Some(detail) = page.detail.as_mut().filter(|detail| detail.url == url) else {
                    return;
                };
                detail.comment_busy = false;
                match result {
                    Ok(()) => {
                        detail
                            .comment
                            .update(cx, |input, cx| input.set_draft(Draft::new(""), cx));
                        detail.activity.key = None;
                        page.read_activity(cx);
                    }
                    Err(failure) => {
                        let unknown = failure.code.as_deref() == Some("forgePanel/action-unknown");
                        detail.comment_failure =
                            Some(match detail.forge_label().filter(|_| unknown) {
                                Some(forge) => copy.t_with("review.unknown", &[("forge", forge)]),
                                None => copy.t_with(
                                    "reviewPage.activity.commentFailed",
                                    &[("message", &failure.message)],
                                ),
                            });
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Copy the address; the button shows a check for a moment.
    fn copy_link(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(detail.url.clone()));
        detail.copied += 1;
        let (url, copied) = (detail.url.clone(), detail.copied);
        self.notice("toast.copied", &[], true, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = this.update(cx, |page, cx| {
                if let Some(detail) = page.detail.as_mut()
                    && detail.url == url
                    && detail.copied == copied
                {
                    detail.copied = 0;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if let Some(card) = &self.card && let Some(detail) = &self.detail {
            let _ = card.panel.update(cx, |panel, cx| panel.show(detail.url.clone(), cx));
            return;
        }
        self.choices.tab = tab;
        if let Some(detail) = &mut self.detail {
            detail.floating = false;
            detail.folded = tab == Tab::Chat;
            if tab == Tab::Chat {
                self.unseen_quotes.remove(&detail.url);
            }
        }
        cx.notify();
    }

    /// The changes view of the open change request, from the first time its tab
    /// shows. It is kept, so what the reader folded and chose in it stays while
    /// other tabs show.
    fn open_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        if detail.changes.is_none()
            && let Some(entry) = detail.entry.clone()
        {
            let url = detail.url.clone();
            let hero = self.hero.clone();
            let changes = cx.new(|cx| ChangesView::review(url, entry, hero, window, cx));
            cx.subscribe_in(&changes, window, |page, _, event, window, cx| match event {
                ChangesEvent::Notice { text, success } => cx.emit(ReviewEvent::Notice {
                    text: text.clone(),
                    success: *success,
                }),
                ChangesEvent::Removed { text, undo } => cx.emit(ReviewEvent::Removed {
                    text: text.clone(),
                    undo: undo.clone(),
                }),
                ChangesEvent::Quote(quote) => page.quote(quote.clone(), window, cx),
                // Only the files of a checkout open whole.
                ChangesEvent::OpenFile(_) | ChangesEvent::CreateChangeRequest => {}
            })
            .detach();
            detail.changes = Some(changes);
        }
        if let Some(changes) = &detail.changes
            && let Some(sha) = detail.commit.take()
        {
            changes.update(cx, |changes, cx| changes.show_commit(&sha, cx));
        }
    }

    /// Show the changes of one commit.
    fn show_commit(&mut self, sha: &str, cx: &mut Context<Self>) {
        if let Some(detail) = &mut self.detail {
            detail.commit = Some(sha.to_owned());
        }
        self.set_tab(Tab::Changes, cx);
    }
}

/// The notices of one write.
struct Outcome {
    done: Option<&'static str>,
    failed: &'static str,
    /// The change request moved on after the reader saw it.
    stale: Option<&'static str>,
    login: Option<String>,
}

impl Outcome {
    fn new(done: &'static str, failed: &'static str) -> Self {
        Self {
            done: Some(done),
            failed,
            stale: None,
            login: None,
        }
    }

    fn quiet(failed: &'static str) -> Self {
        Self {
            done: None,
            ..Self::new("", failed)
        }
    }

    fn stale(self, key: &'static str) -> Self {
        Self {
            stale: Some(key),
            ..self
        }
    }
}

/// The text of a failed status read.
fn failure_key(code: ForgeFailureCode) -> &'static str {
    match code {
        ForgeFailureCode::NotFound => "reviewPage.notFound",
        ForgeFailureCode::Unauthenticated => "change.failure.unauthenticated",
        ForgeFailureCode::RateLimited => "change.failure.rateLimited",
        _ => "change.failure.unavailable",
    }
}

/// What a missing command-line tool asks of the reader.
fn tool_missing(copy: ForgeCopy, forge: &str, fallback: SharedString) -> SharedString {
    let (command, tool) = match forge {
        "github" => ("gh", "GitHub CLI"),
        "gitlab" => ("glab", "GitLab CLI"),
        _ => return fallback,
    };
    copy.t_with(
        "signin.toolMissing",
        &[("command", command), ("tool", tool)],
    )
}

fn now() -> i64 {
    crate::platform::date_now() as i64
}

/// A menu at its trigger: `menu` drawn below the positioned parent.
fn below(
    menu: Menu,
    height: Pixels,
    end: bool,
    content: impl IntoElement,
    cx: &mut Context<ReviewPage>,
) -> AnyElement {
    use gpui::{Corner, anchored, deferred, point};
    let corner = if end {
        Corner::TopRight
    } else {
        Corner::TopLeft
    };
    let seat = div().absolute().top_0();
    let seat = if end { seat.right_0() } else { seat.left_0() };
    let content = div().child(content).on_mouse_down_out(cx.listener(
        move |page, event: &gpui::MouseDownEvent, _, cx| {
            // A submenu stands outside its menu and dismisses nothing.
            if page.submenu.is_some()
                && page.menu == Some(Menu::Filter)
                && list::in_submenu(event.position)
            {
                return;
            }
            super::press::dismissed(menu.id(), event.position);
            page.close_menu(cx);
        },
    ));
    seat.child(
        deferred(
            anchored()
                .anchor(corner)
                .offset(point(px(0.0), height + px(4.0)))
                .snap_to_window_with_margin(px(12.0))
                .child(super::motion::menu(menu.id(), content)),
        )
        .with_priority(2),
    )
    .into_any_element()
}

/// A grey bar in the place of text that is still read.
fn bar(width: gpui::DefiniteLength, height: f32, cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .w(width)
        .h(px(height))
        .rounded(px(4.0))
        .bg(cx.theme().palette.alias_bg_skeleton)
}

impl Render for ReviewPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.card.is_some() {
            return self.card_body(window, cx);
        }
        if self.choices.tab == Tab::Changes {
            self.open_changes(window, cx);
        }
        let p = cx.theme().palette;
        if self.width.get() == 0.0 {
            self.width
                .set(f32::from(window.viewport_size().width) - 280.0);
        }
        let two = self.width.get() >= TWO_COLUMNS;
        let with_list = if two {
            !(self.choices.list_hidden && self.detail.is_some())
        } else {
            self.detail.is_none()
        };
        let with_detail = two || self.detail.is_some();
        let list_width = if two { LIST_WIDTH } else { self.width.get() };
        let detail_width = self.width.get() - if two && with_list { list_width } else { 0.0 };
        let list = with_list.then(|| {
            div()
                .flex_none()
                .w(px(list_width))
                .h_full()
                .when(two, |list| {
                    list.border_r(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l3)
                })
                .child(self.render_list(window, cx))
        });
        let detail = with_detail.then(|| {
            div().flex_1().min_w_0().h_full().child(self.render_detail(
                detail_width,
                two,
                with_list,
                window,
                cx,
            ))
        });
        let (width, page) = (self.width.clone(), cx.weak_entity());
        div()
            .relative()
            .flex()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .on_key_down(cx.listener(|page, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && page.escape(cx) {
                    cx.stop_propagation();
                }
            }))
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            .child(
                canvas(
                    move |bounds, window, _| {
                        let now = f32::from(bounds.size.width);
                        if (width.replace(now) - now).abs() > 0.5 {
                            window.on_next_frame(move |_, cx| {
                                let _ = page.update(cx, |_, cx| cx.notify());
                            });
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .children(list)
            .children(detail)
    }
}
