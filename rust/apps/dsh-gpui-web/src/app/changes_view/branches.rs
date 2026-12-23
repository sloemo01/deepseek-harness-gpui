//! The head and base branch pickers of the local changes header.
//!
//! Port of `HeadMenu.tsx`, `BaseMenu.tsx`, `BranchPicker.tsx` and
//! `branch-search.tsx`: a trigger that names the choice, and while open a
//! searchable list whose last listing stays until the next arrives.

use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_primitives::units::u131b::controls::ongoing_spinner;
use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_client_ui_primitives::units::u146c::{
    TextInput, TextInputEvent, text_input_mouse_handlers,
};
use dsh_experimental_client_ui_forge::units::u044::types::{ForgeBaseBranch, ForgeBaseBranches};
use dsh_experimental_client_ui_forge::units::u048a::changes_store::ChangesHead;
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::menu_style::MenuStyle;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{
    AnyElement, App, Context, Entity, KeyDownEvent, MouseButton, MouseDownEvent, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use serde_json::json;

use super::toolbar::Open;
use super::{ChangesView, Chosen};
use crate::app::forge_panel::model::{self as panel, ChangesFailure};
use crate::app::forge_panel::{self, ForgeCopy, Scope, Source, unary};
use crate::app::{Hero, menu, press};

/// Milliseconds between the last keystroke of a search and its listing.
const SEARCH_DELAY: Duration = Duration::from_millis(150);

/// Which picker is open or being read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BranchKind {
    Head,
    Base,
}

impl BranchKind {
    fn open(self) -> Open {
        match self {
            Self::Head => Open::Head,
            Self::Base => Open::Base,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Head => "changes-head",
            Self::Base => "changes-base",
        }
    }
}

/// The state of one open branch picker. Its last listing stays until the next
/// read arrives.
pub(super) struct BranchMenu {
    pub(super) search: Entity<TextInput>,
    pub(super) listing: Option<Result<ForgeBaseBranches, ()>>,
    pub(super) read: u64,
    pub(super) _search: Subscription,
}

#[derive(Clone)]
enum BranchChoice {
    Own,
    Head(ChangesHead),
    Automatic,
    Base(ForgeBaseBranch),
}

struct OptionRow {
    key: String,
    name: String,
    tag: Option<String>,
    title: Option<String>,
    chosen: bool,
    choice: BranchChoice,
}

impl ChangesView {
    /// Open or close one picker, and read its branches when it opens.
    pub(super) fn toggle_branch_menu(
        &mut self,
        kind: BranchKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open == Some(kind.open()) && self.menu(kind).is_some() {
            self.open = None;
            self.head_menu = None;
            self.base_menu = None;
            cx.notify();
            return;
        }
        let placeholder = forge_panel::copy(cx).t("diff.base.search").to_string();
        let search = cx.new(|cx| {
            let mut input = TextInput::new("", 13.0, window, cx);
            input.placeholder = placeholder;
            input
        });
        window.focus(&search.read(cx).focus);
        let searched = cx.subscribe_in(&search, window, move |view, _, event, window, cx| {
            if matches!(event, TextInputEvent::Changed) {
                view.read_branches(kind, window, cx);
                cx.notify();
            }
        });
        let menu = BranchMenu {
            search,
            listing: None,
            read: 0,
            _search: searched,
        };
        match kind {
            BranchKind::Head => {
                self.head_menu = Some(menu);
                self.base_menu = None;
            }
            BranchKind::Base => {
                self.base_menu = Some(menu);
                self.head_menu = None;
            }
        }
        self.open = Some(kind.open());
        self.read_branches(kind, window, cx);
        cx.notify();
    }

    fn menu(&self, kind: BranchKind) -> Option<&BranchMenu> {
        match kind {
            BranchKind::Head => self.head_menu.as_ref(),
            BranchKind::Base => self.base_menu.as_ref(),
        }
    }

    fn menu_mut(&mut self, kind: BranchKind) -> Option<&mut BranchMenu> {
        match kind {
            BranchKind::Head => self.head_menu.as_mut(),
            BranchKind::Base => self.base_menu.as_mut(),
        }
    }

    /// Read the branches whose names contain the search text: at once while
    /// it is empty, else after a pause. A later read replaces an earlier one.
    pub(super) fn read_branches(
        &mut self,
        kind: BranchKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.session.as_ref().map(|session| session.id.clone()) else {
            return;
        };
        let head = match kind {
            BranchKind::Head => None,
            BranchKind::Base => self.head.as_ref().map(|head| head.r#ref.clone()),
        };
        let Some(menu) = self.menu_mut(kind) else {
            return;
        };
        menu.read += 1;
        let read = menu.read;
        let picker = menu.search.entity_id();
        let query = menu.search.read(cx).value().to_owned();
        cx.spawn_in(window, async move |this, cx| {
            if !query.is_empty() {
                cx.background_executor().timer(SEARCH_DELAY).await;
            }
            let current = |view: &ChangesView| {
                view.open == Some(kind.open())
                    && view
                        .menu(kind)
                        .is_some_and(|menu| menu.search.entity_id() == picker && menu.read == read)
            };
            if !this.read_with(cx, |view, _| current(view)).unwrap_or(false) {
                return;
            }
            let result = unary::<ForgeBaseBranches>(
                "forgePanel/diffBases",
                json!({"sessionId": session, "head": head, "query": query}),
            )
            .await;
            let _ = this.update(cx, |view, cx| {
                if current(view)
                    && let Some(menu) = view.menu_mut(kind)
                {
                    menu.listing = Some(result.map_err(|failure| {
                        log::warn!("forge diff bases were not read: {}", failure.message);
                    }));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Show local changes of another branch, clearing the base and commits.
    pub(super) fn choose_head(&mut self, head: Option<ChangesHead>, cx: &mut Context<Self>) {
        self.open = None;
        self.head_menu = None;
        self.base_menu = None;
        self.failure = None;
        self.refused = None;
        self.finished = None;
        let no_worktree = head.as_ref().is_some_and(|head| head.worktree.is_none());
        self.head = head;
        self.base = None;
        self.commits.chosen = Chosen::All;
        self.commits.anchor = None;
        self.commits.rejected = false;
        if no_worktree {
            self.source = Source::Local(Scope::Branch);
        }
        cx.notify();
    }

    /// Compare the `branch` scope with another branch, clearing commits.
    pub(super) fn choose_base(&mut self, base: Option<ForgeBaseBranch>, cx: &mut Context<Self>) {
        self.open = None;
        self.base_menu = None;
        self.head_menu = None;
        self.failure = None;
        self.refused = None;
        self.finished = None;
        self.base = base;
        self.commits.chosen = Chosen::All;
        self.commits.anchor = None;
        self.commits.rejected = false;
        cx.notify();
    }

    pub(super) fn head_ref(&self) -> Option<&str> {
        self.head.as_ref().map(|head| head.r#ref.as_str())
    }

    pub(super) fn base_ref(&self) -> Option<&str> {
        self.base.as_ref().map(|base| base.r#ref.as_str())
    }

    /// Use the automatic fork point after a chosen base failed.
    pub(super) fn use_automatic_base(&mut self, cx: &mut Context<Self>) {
        self.choose_base(None, cx);
    }

    /// Return to the Session's own checkout after a chosen head went away.
    pub(super) fn back_to_own_head(&mut self, cx: &mut Context<Self>) {
        self.choose_head(None, cx);
    }

    /// Whether the header offers "Create change request": only on the
    /// Session's own checkout with a repository and no open request on its branch.
    pub(super) fn creatable(&self, cx: &App) -> bool {
        if self.head.is_some() || self.scope().is_none() {
            return false;
        }
        let Some(panel) = self.session.as_ref().map(|session| &session.panel) else {
            return false;
        };
        let panel = panel.read(cx);
        let Some(state) = panel.state.as_ref() else {
            return false;
        };
        state.repository.is_some() && panel::open_change_request_of(state).is_none()
    }

    /// The sentence a failed read shows, including the chosen base or head
    /// when the failure came from that choice.
    pub(super) fn failure_text(&self, failure: ChangesFailure, copy: ForgeCopy) -> SharedString {
        if matches!(self.source, Source::Local(Scope::Branch))
            && let Some(base) = self.base.as_ref()
        {
            match failure {
                ChangesFailure::BaseMissing => {
                    return copy.t_with("diff.baseMissing", &[("base", &base.name)]);
                }
                ChangesFailure::NoForkPoint => {
                    return copy.t_with("diff.baseUnrelated", &[("base", &base.name)]);
                }
                _ => {}
            }
        }
        if failure == ChangesFailure::HeadMissing
            && let Some(head) = self.head.as_ref()
        {
            return copy.t_with("diff.headMissing", &[("head", &head.name)]);
        }
        copy.t(failure.key())
    }

    /// Whether the current failure names the chosen base branch.
    pub(super) fn base_failed(&self) -> bool {
        matches!(
            self.failure.as_ref().map(|(_, failure)| *failure),
            Some(ChangesFailure::BaseMissing | ChangesFailure::NoForkPoint)
        ) && self.base.is_some()
            && matches!(self.source, Source::Local(Scope::Branch))
    }

    /// Whether the current failure names the chosen head branch.
    pub(super) fn head_missing(&self) -> bool {
        matches!(
            self.failure.as_ref().map(|(_, failure)| *failure),
            Some(ChangesFailure::HeadMissing)
        ) && self.head.is_some()
    }

    /// The head picker at the start of the local header.
    pub(super) fn head_picker(
        &self,
        copy: ForgeCopy,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let own = self
            .checkout(cx)
            .and_then(|checkout| checkout.branch.clone().or_else(|| checkout.commit.clone()))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "HEAD".to_owned());
        let name: SharedString = self
            .head
            .as_ref()
            .map_or(own.as_str(), |head| head.name.as_str())
            .to_owned()
            .into();
        let aria = copy.t_with("diff.head.aria", &[("head", name.as_ref())]);
        self.picker_trigger(
            BranchKind::Head,
            name,
            self.head_missing(),
            aria,
            copy,
            window,
            cx,
        )
        .flex_1()
        .min_w(px(42.0))
        .into_any_element()
    }

    /// The base branch picker for the `branch` scope.
    pub(super) fn base_picker(
        &self,
        copy: ForgeCopy,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let automatic = if self.head.is_none() {
            self.session
                .as_ref()
                .and_then(|session| session.panel.read(cx).state.as_ref())
                .and_then(|state| state.local.as_ref())
                .map(|local| local.base.clone())
        } else {
            None
        }
        .or_else(|| self.data.as_ref().and_then(|data| data.base.clone()));
        let label = self
            .base
            .as_ref()
            .map(|base| base.name.clone())
            .or(automatic)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| copy.t("diff.base.automatic").to_string());
        let missing = matches!(
            self.failure.as_ref().map(|(_, failure)| *failure),
            Some(ChangesFailure::BaseMissing)
        ) && self.base.is_some()
            && matches!(self.source, Source::Local(Scope::Branch));
        let aria = copy.t_with("diff.base.aria", &[("base", &label)]);
        // The branch pickers shorten before the header's controls do.
        let reserved =
            23.0 + 42.0 + 12.0 + 96.0 + if self.creatable(cx) { 132.0 } else { 0.0 } + 32.0;
        let upper = (width * 0.6).clamp(42.0, 320.0);
        let max = (width - reserved).clamp(42.0, upper);
        self.picker_trigger(
            BranchKind::Base,
            label.into(),
            missing,
            aria,
            copy,
            window,
            cx,
        )
        .flex_none()
        .min_w(px(42.0))
        .max_w(px(max))
        .into_any_element()
    }

    fn picker_trigger(
        &self,
        kind: BranchKind,
        name: SharedString,
        missing: bool,
        aria: SharedString,
        copy: ForgeCopy,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = cx.theme().palette;
        let code = cx.theme().typography.code_family.clone();
        let open = self.open == Some(kind.open()) && self.menu(kind).is_some();
        let id = format!("changes-{}-trigger", kind.id());
        let hint_id = format!("{id}-tip");
        let content = open.then(|| self.branch_menu_content(kind, copy, window, cx));
        let content = content.map(|content| self.dropdown(&kind.open(), false, content, cx));
        let trigger = div()
            .id(SharedString::from(id))
            .debug_selector({
                let id = kind.id().to_owned();
                move || format!("{id}-trigger")
            })
            .relative()
            .flex()
            .items_center()
            .gap(px(4.0))
            .h(px(26.0))
            .pl(px(8.0))
            .pr(px(6.0))
            .min_w(px(42.0))
            .max_w_full()
            .border(hairline())
            .border_color(p.alias_border_l2)
            .rounded(px(radius::SM))
            .font_family(code)
            .text_size(px(12.0))
            .text_color(p.alias_label_primary)
            .cursor_pointer()
            .when(open, |trigger| trigger.bg(p.alias_interactive_bg_hover))
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(move |view, event, window, cx| {
                if !press::closed_by(&kind.open().id(), event) {
                    view.toggle_branch_menu(kind, window, cx);
                }
            }))
            .children(missing.then(|| {
                div().flex_none().child(
                    icon("warning-triangle-outline")
                        .size(12.0)
                        .color(p.alias_state_warn_primary),
                )
            }))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(truncated(name).when(missing, |name| {
                        name.line_through().text_color(p.alias_label_secondary)
                    })),
            )
            .child(
                div().flex_none().child(
                    icon("chevron-down-outline")
                        .size(12.0)
                        .color(p.alias_label_secondary),
                ),
            )
            .child(hint(hint_id, aria, Side::Bottom).delay(500));
        div().relative().flex().child(trigger).children(content)
    }

    /// The open picker's menu: search, grouped rows, and the note below.
    fn branch_menu_content(
        &self,
        kind: BranchKind,
        copy: ForgeCopy,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(menu) = self.menu(kind) else {
            return div().into_any_element();
        };
        let p = cx.theme().palette;
        let line = || {
            div()
                .flex_none()
                .my(px(3.0))
                .h(hairline())
                .bg(p.alias_border_l2)
        };
        let status = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.to_owned())
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(8.0))
                .py(px(12.0))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_secondary)
        };
        let mut rows = div()
            .id("changes-branch-rows")
            .flex()
            .flex_col()
            .w_full()
            .min_w(px(0.0))
            .max_h(px(320.0))
            .overflow_y_scroll()
            .px(px(4.0))
            .pb(px(4.0));
        let note_key = match kind {
            BranchKind::Head => "diff.head.note",
            BranchKind::Base
                if self
                    .head
                    .as_ref()
                    .is_some_and(|head| head.worktree.is_none()) =>
            {
                "diff.base.noteCommitted"
            }
            BranchKind::Base => "diff.base.note",
        };
        match &menu.listing {
            None => {
                rows = rows.child(
                    status("changes-branch-loading")
                        .child(ongoing_spinner(
                            10.0,
                            p.alias_state_business_primary.into(),
                            crate::app::motion::reduced(),
                            "changes-branch-spinner",
                        ))
                        .child(copy.t("diff.base.loading")),
                );
            }
            Some(Err(())) => {
                let view = cx.weak_entity();
                rows = rows.child(
                    status("changes-branch-failed")
                        .child(copy.t("toast.branchesFailed"))
                        .child(button(
                            "changes-branch-retry",
                            copy.t("retry"),
                            ButtonVariant::Outline,
                            ButtonSize::Sm,
                            None,
                            false,
                            Some(Rc::new(move |window, cx| {
                                let _ = view.update(cx, |view, cx| {
                                    view.read_branches(kind, window, cx);
                                });
                            })),
                            cx,
                        )),
                );
            }
            Some(Ok(listing)) => {
                let query = menu.search.read(cx).value().trim().to_lowercase();
                let matches = |name: &str| name.to_lowercase().contains(&query);
                let (own, groups) = match kind {
                    BranchKind::Head => {
                        let own = self
                            .checkout(cx)
                            .and_then(|checkout| {
                                checkout.branch.clone().or_else(|| checkout.commit.clone())
                            })
                            .filter(|name| !name.is_empty())
                            .unwrap_or_else(|| "HEAD".to_owned());
                        let mut own_rows = Vec::new();
                        if matches(&own) {
                            own_rows.push(OptionRow {
                                key: String::new(),
                                name: own,
                                tag: Some(copy.t("diff.head.own").to_string()),
                                title: None,
                                chosen: self.head.is_none(),
                                choice: BranchChoice::Own,
                            });
                        }
                        let options = |branches: &[ForgeBaseBranch]| {
                            branches
                                .iter()
                                .filter(|branch| matches(&branch.name))
                                .map(|branch| OptionRow {
                                    key: branch.r#ref.clone(),
                                    name: branch.name.clone(),
                                    tag: branch
                                        .worktree
                                        .as_ref()
                                        .map(|_| copy.t("checkout.worktree").to_string()),
                                    title: branch.worktree.clone(),
                                    chosen: self
                                        .head
                                        .as_ref()
                                        .is_some_and(|head| head.r#ref == branch.r#ref),
                                    choice: BranchChoice::Head(ChangesHead {
                                        r#ref: branch.r#ref.clone(),
                                        name: branch.name.clone(),
                                        worktree: branch.worktree.clone(),
                                    }),
                                })
                                .collect::<Vec<_>>()
                        };
                        let local = options(&listing.local);
                        let remote = options(&listing.remote);
                        (
                            own_rows,
                            vec![
                                (Some(copy.t("diff.base.local")), local),
                                (Some(copy.t("diff.base.remote")), remote),
                            ],
                        )
                    }
                    BranchKind::Base => {
                        let automatic = listing.automatic.clone();
                        let mut automatic_rows = Vec::new();
                        if let Some(automatic) = automatic.as_ref()
                            && matches(&automatic.name)
                        {
                            automatic_rows.push(OptionRow {
                                key: String::new(),
                                name: automatic.name.clone(),
                                tag: Some(
                                    copy.t(if automatic.worktree {
                                        "diff.base.worktree"
                                    } else {
                                        "diff.base.automatic"
                                    })
                                    .to_string(),
                                ),
                                title: None,
                                chosen: self.base.is_none(),
                                choice: BranchChoice::Automatic,
                            });
                        }
                        let branch = |branch: &ForgeBaseBranch| OptionRow {
                            key: branch.r#ref.clone(),
                            name: branch.name.clone(),
                            tag: None,
                            title: None,
                            chosen: self
                                .base
                                .as_ref()
                                .is_some_and(|base| base.r#ref == branch.r#ref),
                            choice: BranchChoice::Base(branch.clone()),
                        };
                        let remote = listing
                            .remote
                            .iter()
                            .filter(|branch| {
                                matches(&branch.name)
                                    && automatic.as_ref().is_none_or(|automatic| {
                                        automatic.worktree || branch.name != automatic.name
                                    })
                            })
                            .map(branch)
                            .collect::<Vec<_>>();
                        let local = listing
                            .local
                            .iter()
                            .filter(|branch| matches(&branch.name))
                            .map(branch)
                            .collect::<Vec<_>>();
                        (
                            automatic_rows,
                            vec![
                                (Some(copy.t("diff.base.remote")), remote),
                                (Some(copy.t("diff.base.local")), local),
                            ],
                        )
                    }
                };
                let empty = own.is_empty() && groups.iter().all(|(_, rows)| rows.is_empty());
                if empty {
                    rows =
                        rows.child(status("changes-branch-empty").child(copy.t("diff.base.empty")));
                }
                if !own.is_empty() {
                    for row in &own {
                        rows = rows.child(self.option_row(kind, row, copy, cx));
                    }
                }
                for (label, group) in groups {
                    if group.is_empty() {
                        continue;
                    }
                    if let Some(label) = label {
                        rows = rows.child(
                            div()
                                .flex_none()
                                .pt(px(6.0))
                                .px(px(8.0))
                                .pb(px(4.0))
                                .text_size(px(11.0))
                                .line_height(px(15.0))
                                .text_color(p.alias_label_tertiary)
                                .child(label),
                        );
                    }
                    for row in &group {
                        rows = rows.child(self.option_row(kind, row, copy, cx));
                    }
                }
            }
        }
        let viewport = f32::from(window.viewport_size().width);
        let width = (viewport - 24.0).clamp(120.0, 380.0);
        menu::card(cx)
            .id("changes-branch-menu")
            .debug_selector(|| "changes-branch-menu".into())
            .w(px(width))
            .max_w(px(width))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                press::dismissed(kind.open().id(), event.position);
                view.close_menu(cx);
            }))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    view.close_menu(cx);
                }
            }))
            .child(
                text_input_mouse_handlers(div(), menu.search.clone())
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(32.0))
                    .px(px(8.0))
                    .text_size(px(13.0))
                    .child(
                        icon("search-outline")
                            .size(14.0)
                            .color(p.alias_label_tertiary),
                    )
                    .child(div().flex_1().min_w(px(0.0)).child(menu.search.clone())),
            )
            .child(line())
            .child(rows)
            .child(line())
            .child(
                div()
                    .flex_none()
                    .px(px(12.0))
                    .py(px(8.0))
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_color(p.alias_label_tertiary)
                    .child(copy.t(note_key)),
            )
            .into_any_element()
    }

    fn option_row(
        &self,
        kind: BranchKind,
        row: &OptionRow,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let code = cx.theme().typography.code_family.clone();
        let choice = row.choice.clone();
        let chosen = row.chosen;
        let id = format!(
            "{}-option-{}",
            kind.id(),
            if row.key.is_empty() {
                "default"
            } else {
                row.key.as_str()
            }
        );
        let mut item = div()
            .id(SharedString::from(id.clone()))
            .debug_selector({
                let id = id.clone();
                move || id.clone()
            })
            .menu_row()
            .min_h(px(30.0))
            .py(px(4.0))
            .gap(px(8.0))
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.close_menu(cx);
                if chosen {
                    return;
                }
                match choice.clone() {
                    BranchChoice::Own => view.choose_head(None, cx),
                    BranchChoice::Head(head) => view.choose_head(Some(head), cx),
                    BranchChoice::Automatic => view.choose_base(None, cx),
                    BranchChoice::Base(base) => view.choose_base(Some(base), cx),
                }
            }))
            .child(icon("branch-outline").size(14.0).color(p.alias_menu_icon))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .font_family(code)
                    .text_size(px(12.5))
                    .child(truncated(SharedString::from(row.name.clone()))),
            );
        if let Some(tag) = row.tag.as_ref() {
            item = item.child(
                div()
                    .flex_none()
                    .px(px(5.0))
                    .rounded(px(radius::XS))
                    .bg(p.alias_interactive_bg_hover)
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_color(p.alias_label_secondary)
                    .child(SharedString::from(tag.clone())),
            );
        }
        if chosen {
            item = item.child(
                div().flex_none().ml(px(2.0)).child(
                    icon("check-outline")
                        .size(14.0)
                        .color(p.alias_state_business_primary),
                ),
            );
        }
        if let Some(title) = row.title.as_ref() {
            item = item.child(
                hint(
                    SharedString::from(format!("{id}-title")),
                    SharedString::from(title.clone()),
                    Side::Bottom,
                )
                .delay(500),
            );
        }
        let _ = copy;
        item.into_any_element()
    }
}

impl Hero {
    /// Put the change-request prompt into the main composer after any draft,
    /// and give the composer the keyboard.
    pub(in crate::app) fn prompt_create_change_request(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let copy = crate::app::forge_panel::copy(cx);
        if self.turn.session.is_none() {
            self.show_warning_toast(copy.t("toast.promptFailed"), window, cx);
            return;
        }
        let prompt = copy.t("changes.local.prompt");
        if !self.turn.draft.is_empty() {
            self.turn.draft.push('\n');
        }
        self.turn.draft.push_str(prompt.as_ref());
        self.turn.draft_revision += 1;
        self.sync_composer(window, cx);
        self.focus_composer(window, cx);
        cx.notify();
    }
}
