//! Starting a Session in a new Git worktree: the New Session option with its
//! base branch menu, the dialog that names the branch, and the card above the
//! composer that follows the creation.
//!
//! Port of `WorktreeToggle`, `WorktreeNameDialog` and `WorktreeProgress` of
//! packages/experimental/client-ui-forge/src/client. What they say and allow is
//! decided in `dsh-experimental-client-ui-forge`; this draws it.

use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_primitives::units::u131a::render::{ModalProps, modal};
use dsh_client_ui_primitives::units::u131b::controls::ongoing_spinner;
use dsh_client_ui_primitives::units::u146c::{
    TextInput, TextInputEvent,
    atoms::{ButtonSize, ButtonVariant, button, checkbox},
    text_input_mouse_handlers,
};
use dsh_experimental_client_ui_forge::units::u044::branch_name::branch_label;
use dsh_experimental_client_ui_forge::units::u044::types::{
    ForgePanelState, ForgeWorktreeBases, ForgeWorktreeWaiting, WorktreeRestorationPhase,
};
use dsh_experimental_client_ui_forge::units::u056b::worktree_progress::{
    CreationState, CreationView, Phase, Step, StepState, creation_of, creation_steps,
    creation_title, restoration_steps, step_state, waiting_actions,
};
use dsh_experimental_client_ui_forge::units::u056b::worktree_toggle::{
    BaseRow, base_text_of, menu_pick_request, name_parts, named_tip_of, option_of, presentation_of,
    ref_of, worktree_menu_model,
};
use dsh_experimental_client_ui_forge::units::u067b::worktree_name::{
    WorktreeNameDialogState, WorktreeNameMode, WorktreeRequestResult,
};
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::menu_style::MenuStyle;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Catalog, icon};
use gpui::{
    AnyElement, App, Context, Corner, Entity, FontWeight, KeyDownEvent, MouseButton, SharedString,
    Subscription, Window, anchored, deferred, div, point, prelude::*, px,
};
use serde_json::json;

use super::Hero;
use super::forge_panel::{self, ForgeCopy, worktree_ui};

const MENU: &str = "forge-worktree-menu";
/// Whether a new name starts with the prefix; the original client's key.
const PREFIX_CHOICE: &str = "dsh.forge.worktreeNamePrefixed";
/// Time between the last keystroke of a branch search and its listing.
const SEARCH_DELAY: Duration = Duration::from_millis(150);

/// What the shown Session's worktree controls hold beyond the Host's state.
#[derive(Default)]
pub(super) struct WorktreeUi {
    /// The checkbox as pressed, until the Host answered.
    pending: Option<bool>,
    menu: Option<BaseMenu>,
    naming: Option<Naming>,
    /// Whether the running creation shows its branch and base.
    details: bool,
    restoring: bool,
    restore_error: Option<SharedString>,
    /// Workspace and preset an empty Session was already asked for.
    prepared: Option<(Option<String>, String)>,
}

impl WorktreeUi {
    pub(super) fn overlay_open(&self) -> bool {
        self.menu.is_some() || self.naming.is_some()
    }
}

/// The open base branch menu. Its last listing stays until the next arrives.
struct BaseMenu {
    search: Entity<TextInput>,
    listing: Option<Result<ForgeWorktreeBases, ()>>,
    read: u64,
    _search: Subscription,
}

struct Naming {
    dialog: WorktreeNameDialogState,
    input: Entity<TextInput>,
    _input: Subscription,
}

fn prefix_choice() -> bool {
    crate::platform::local_storage()
        .and_then(|storage| storage.get_item(PREFIX_CHOICE).ok().flatten())
        .as_deref()
        != Some("false")
}

fn keep_prefix_choice(prefixed: bool) {
    if let Some(storage) = crate::platform::local_storage()
        && let Err(error) = storage.set_item(PREFIX_CHOICE, if prefixed { "true" } else { "false" })
    {
        log::warn!("the branch prefix choice was not saved: {error:?}");
    }
}

fn locale(cx: &App) -> &'static str {
    cx.global::<Catalog>().locale().code()
}

fn result_of(code: Option<&str>) -> WorktreeRequestResult {
    match worktree_ui::refusal(code) {
        Some("branch-exists") => WorktreeRequestResult::BranchExists,
        Some("invalid-name") => WorktreeRequestResult::InvalidName,
        _ => WorktreeRequestResult::Failed,
    }
}

impl Hero {
    /// State of the shown Session's checkout and worktree.
    fn forge_state<'a>(&self, cx: &'a App) -> Option<&'a ForgePanelState> {
        self.session_forge.as_ref()?.read(cx).wire.as_deref()
    }

    /// Whether the shown Session's worktree calls go to `worktreeUi`.
    fn worktrees_apart(&self, cx: &App) -> bool {
        self.session_forge
            .as_ref()
            .is_some_and(|panel| panel.read(cx).worktrees_apart())
    }

    /// Whether the start page shows the worktree option.
    pub(super) fn worktree_option_shown(&self, cx: &App) -> bool {
        !self.conversing()
            && self.pages.active.is_none()
            && option_of(self.forge_state(cx)).is_some()
    }

    /// Forget the controls of the Session that was shown before.
    pub(super) fn reset_worktree(&mut self) {
        let prepared = self.worktree.prepared.take();
        self.worktree = WorktreeUi {
            prepared,
            ..WorktreeUi::default()
        };
    }

    /// Let a start page opened again ask for its empty Session again. Without
    /// one it hides a worktree that Session already has a request for.
    pub(super) fn forget_prepared_session(&mut self) {
        self.worktree.prepared = None;
    }

    /// New Session works on an empty Session from the start while the option
    /// can show, as the original does; the Host keeps the request there.
    pub(super) fn prepare_worktree_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.session.is_some() || self.conversing() || self.pages.active.is_some() {
            return;
        }
        let destination = (
            self.selected_workspace.clone(),
            self.presets.current.clone(),
        );
        if !self.can_prepare_session() || self.worktree.prepared.as_ref() == Some(&destination) {
            return;
        }
        self.worktree.prepared = Some(destination);
        let hero = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = hero.update(cx, |hero, cx| hero.ensure_composer_session(window, cx));
        });
    }

    fn worktree_call(
        &mut self,
        method: &'static str,
        fields: serde_json::Value,
        done: impl FnOnce(
            &mut Self,
            Result<(), forge_panel::ReadFailure>,
            &mut Window,
            &mut Context<Self>,
        ) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let mut args = fields;
        args["sessionId"] = json!(session);
        let method = worktree_ui::endpoint(self.worktrees_apart(cx), method);
        cx.spawn_in(window, async move |this, cx| {
            let result = forge_panel::call(method, args).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                if hero.turn.session.as_ref() == Some(&session) {
                    done(hero, result, window, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Report a refused worktree call.
    fn worktree_settled(
        &mut self,
        result: Result<(), forge_panel::ReadFailure>,
        failure: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Err(error) = result else { return };
        log::warn!("worktree request failed: {}", error.message);
        let key = match worktree_ui::refusal(error.code.as_deref()) {
            Some("session-started") => "toast.worktreeStarted",
            _ => failure,
        };
        self.show_warning_toast(forge_panel::copy(cx).t(key), window, cx);
    }

    fn request_worktree(
        &mut self,
        from: Option<String>,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.worktree_call(
            "forgePanel/requestWorktree",
            json!({ "from": from, "name": name }),
            |hero, result, window, cx| {
                hero.worktree.pending = None;
                hero.worktree_settled(result, "toast.worktreeFailed", window, cx);
            },
            window,
            cx,
        );
    }

    /// Ask for a worktree from the branch the Workspace has checked out.
    pub(super) fn ask_for_worktree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let args = json!({ "sessionId": session, "from": null, "name": null });
        // This can run before the first panel state says which service there is.
        cx.spawn_in(window, async move |this, cx| {
            let mut result = forge_panel::call("worktreeUi/requestWorktree", args.clone()).await;
            if result.as_ref().is_err_and(worktree_ui::not_served) {
                result = forge_panel::call("forgePanel/requestWorktree", args).await;
            }
            let _ = this.update_in(cx, |hero, window, cx| {
                if hero.turn.session.as_ref() == Some(&session) {
                    hero.worktree_settled(result, "toast.worktreeFailed", window, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn toggle_worktree(&mut self, checked: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.worktree.pending = Some(checked);
        self.worktree.menu = None;
        if checked {
            let current = self
                .forge_state(cx)
                .and_then(|state| option_of(Some(state)))
                .and_then(|option| ref_of(option.current.as_deref()));
            self.request_worktree(current, None, window, cx);
        } else {
            self.worktree_call(
                "forgePanel/cancelWorktree",
                json!({}),
                |hero, result, window, cx| {
                    hero.worktree.pending = None;
                    hero.worktree_settled(result, "toast.worktreeFailed", window, cx);
                },
                window,
                cx,
            );
        }
        cx.notify();
    }

    fn open_base_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = forge_panel::copy(cx).t("diff.base.search").to_string();
        let search = cx.new(|cx| {
            let mut input = TextInput::new("", 13.0, window, cx);
            input.placeholder = placeholder;
            input
        });
        window.focus(&search.read(cx).focus);
        let subscription = cx.subscribe_in(&search, window, |hero, _, event, window, cx| {
            if matches!(event, TextInputEvent::Changed) {
                hero.read_bases(window, cx);
            }
            cx.notify();
        });
        self.worktree.menu = Some(BaseMenu {
            search,
            listing: None,
            read: 0,
            _search: subscription,
        });
        self.read_bases(window, cx);
        cx.notify();
    }

    fn close_base_menu(&mut self, cx: &mut Context<Self>) {
        self.worktree.menu = None;
        cx.notify();
    }

    /// Read the branches whose names contain the search text: at once while it
    /// is empty, else after a pause.
    fn read_bases(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(menu), Some(session)) = (self.worktree.menu.as_mut(), self.turn.session.clone())
        else {
            return;
        };
        menu.read += 1;
        let read = menu.read;
        let query = menu.search.read(cx).value().to_owned();
        let method = worktree_ui::endpoint(self.worktrees_apart(cx), "forgePanel/worktreeBases");
        cx.spawn_in(window, async move |this, cx| {
            if !query.is_empty() {
                cx.background_executor().timer(SEARCH_DELAY).await;
            }
            let current = |hero: &Hero| {
                hero.worktree
                    .menu
                    .as_ref()
                    .is_some_and(|menu| menu.read == read)
            };
            if !this.read_with(cx, |hero, _| current(hero)).unwrap_or(false) {
                return;
            }
            let listing = forge_panel::unary::<ForgeWorktreeBases>(
                method,
                json!({ "sessionId": session, "query": query }),
            )
            .await;
            let _ = this.update(cx, |hero, cx| {
                if current(hero)
                    && let Some(menu) = hero.worktree.menu.as_mut()
                {
                    menu.listing = Some(listing.map_err(|failure| {
                        log::warn!("worktree branches were not read: {}", failure.message);
                    }));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Open the dialog that names the branch, or renames it to try again.
    fn name_worktree(
        &mut self,
        mode: WorktreeNameMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(worktree) = self.forge_state(cx).map(|state| &state.worktree) else {
            return;
        };
        let request = worktree.request.clone();
        let prefix = worktree.name_prefix.clone();
        let current = self
            .forge_state(cx)
            .and_then(|state| option_of(Some(state)))
            .and_then(|option| ref_of(option.current.as_deref()));
        let name = request.as_ref().and_then(|request| request.name.clone());
        let from = request.map_or(current, |request| request.from);
        let named = name.is_some();
        let value = name.unwrap_or_else(|| {
            if prefix_choice() {
                prefix.clone()
            } else {
                String::new()
            }
        });
        self.worktree.menu = None;
        let input = cx.new(|cx| TextInput::new(&value, 13.0, window, cx));
        window.focus(&input.read(cx).focus);
        let subscription = cx.subscribe_in(&input, window, |hero, input, event, window, cx| {
            let Some(naming) = hero.worktree.naming.as_mut() else {
                return;
            };
            match event {
                TextInputEvent::Changed => naming.dialog.edit(input.read(cx).value()),
                TextInputEvent::Enter if naming.dialog.confirmable() => {
                    let name = naming.dialog.value.clone();
                    hero.submit_worktree_name(Some(name), window, cx);
                }
                _ => {}
            }
            cx.notify();
        });
        self.worktree.naming = Some(Naming {
            dialog: WorktreeNameDialogState::new(mode, value, prefix, from, named),
            input,
            _input: subscription,
        });
        cx.notify();
    }

    /// Request the worktree on `name`, or on a generated one. A refused name
    /// keeps the dialog open with the reason.
    fn submit_worktree_name(
        &mut self,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(naming) = self.worktree.naming.as_mut() else {
            return;
        };
        if let Some(name) = &name
            && !naming.dialog.prefix.is_empty()
        {
            keep_prefix_choice(name.starts_with(&naming.dialog.prefix));
        }
        naming.dialog.begin_submit();
        let from = naming.dialog.from.clone();
        self.worktree_call(
            "forgePanel/requestWorktree",
            json!({ "from": from, "name": name }),
            move |hero, result, window, cx| {
                let outcome = match &result {
                    Ok(()) => WorktreeRequestResult::Accepted,
                    Err(error) => result_of(error.code.as_deref()),
                };
                if outcome == WorktreeRequestResult::Failed {
                    hero.worktree_settled(result, "toast.worktreeFailed", window, cx);
                }
                let copy = forge_panel::copy(cx);
                let Some(naming) = hero.worktree.naming.as_mut() else {
                    return;
                };
                let retry = naming.dialog.mode == WorktreeNameMode::Retry;
                let closes =
                    naming
                        .dialog
                        .finish_submit(name.as_deref(), outcome, |key, values| {
                            copy.t_with(key, values).to_string()
                        });
                if closes {
                    hero.worktree.naming = None;
                    hero.focus_composer(window, cx);
                    if retry {
                        hero.retry_worktree(true, window, cx);
                    }
                }
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn close_worktree_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.worktree.naming = None;
        self.focus_composer(window, cx);
        cx.notify();
    }

    fn retry_worktree(&mut self, fetch: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.worktree_action(
            "forgePanel/retryWorktree",
            json!({ "fetch": fetch }),
            "toast.worktreeFailed",
            window,
            cx,
        );
    }

    fn worktree_action(
        &mut self,
        method: &'static str,
        fields: serde_json::Value,
        failure: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.worktree_call(
            method,
            fields,
            move |hero, result, window, cx| hero.worktree_settled(result, failure, window, cx),
            window,
            cx,
        );
    }

    fn restore_worktree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.worktree.restoring = true;
        self.worktree.restore_error = None;
        self.worktree_call(
            "forgePanel/restoreWorktree",
            json!({}),
            |hero, result, window, cx| {
                hero.worktree.restoring = false;
                match result {
                    Ok(()) => hero.show_success_toast(
                        forge_panel::copy(cx).t("toast.restored"),
                        window,
                        cx,
                    ),
                    Err(error) => hero.worktree.restore_error = Some(error.message.into()),
                }
            },
            window,
            cx,
        );
        cx.notify();
    }

    /// The New Session option: the current branch, or the base and name menu
    /// once a worktree is requested, then the checkbox.
    pub(super) fn worktree_option(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.forge_state(cx)?;
        let option = option_of(Some(state))?;
        let locale = locale(cx);
        let view = presentation_of(state, &option, self.worktree.pending, locale);
        let copy = forge_panel::copy(cx);
        let p = cx.theme().palette;
        let narrow = window.viewport_size().width <= px(600.0);
        let chip = |id: &'static str| {
            div()
                .id(id)
                .relative()
                .flex()
                .items_center()
                .min_w_0()
                .h(px(28.0))
                .px(px(8.0))
                .rounded(px(radius::SM))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .text_color(p.alias_label_secondary)
        };
        let branch = if view.requested && view.usable {
            let open = self.worktree.menu.is_some();
            let base = base_text_of(view.from.as_deref(), locale);
            let tip = match &view.name {
                Some(name) => named_tip_of(name, view.from.as_deref(), locale),
                None => base.clone(),
            };
            let held = view.held;
            let trigger = chip("forge-base-branch")
                .gap(px(4.0))
                .pr(px(4.0))
                .max_w(px(match (narrow, view.name.is_some()) {
                    (true, _) => 120.0,
                    (false, true) => 280.0,
                    (false, false) => 200.0,
                }))
                .map(|chip| {
                    if held {
                        return chip.cursor_default();
                    }
                    chip.cursor_pointer()
                        .when(open, |chip| chip.bg(p.alias_interactive_bg_hover))
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(move |hero, event, window, cx| {
                            if super::press::closed_by(MENU, event) {
                                return;
                            }
                            if hero.worktree.menu.is_some() {
                                hero.close_base_menu(cx);
                            } else {
                                hero.open_base_menu(window, cx);
                            }
                        }))
                })
                .map(|chip| match view.name.clone() {
                    None => chip.child(truncated(base)),
                    Some(name) => {
                        // The chosen name leads; the base after it gives way first.
                        let mut from =
                            truncated(format!("\u{a0}· {base}")).text_color(p.alias_label_tertiary);
                        from.style().flex_shrink = Some(100.0);
                        chip.gap_0()
                            .child(
                                truncated(name)
                                    .min_w(px(52.0))
                                    .text_color(p.alias_label_primary),
                            )
                            .when(!narrow, |chip| chip.child(from))
                            .child(div().flex_none().w(px(4.0)))
                    }
                })
                .child(
                    dsh_ui_prelude::icons::disclosure("chevron", open, 12.0)
                        .color(p.alias_label_tertiary),
                )
                .when(!open, |chip| {
                    chip.child(hint("forge-base-tip", tip, Side::Bottom).delay(500))
                });
            div()
                .relative()
                .min_w_0()
                .child(trigger)
                .when(open, |seat| {
                    let menu = self.base_menu(view.from.as_deref(), view.name.as_deref(), copy, cx);
                    seat.children(menu.map(|menu| {
                        div().absolute().top_0().right_0().child(
                            deferred(
                                anchored()
                                    .anchor(Corner::TopRight)
                                    .offset(point(px(0.0), px(32.0)))
                                    .snap_to_window_with_margin(px(12.0))
                                    .child(super::motion::menu(MENU, menu)),
                            )
                            .with_priority(2),
                        )
                    }))
                })
                .into_any_element()
        } else {
            chip("forge-current-branch")
                .gap(px(6.0))
                .max_w(px(if narrow { 136.0 } else { 216.0 }))
                .child(
                    icon("branch-outline")
                        .size(14.0)
                        .color(p.alias_label_secondary),
                )
                .child(truncated(view.branch_text.clone()))
                .child(hint("forge-branch-tip", view.branch_tip.clone(), Side::Bottom).live())
                .into_any_element()
        };
        let (requested, disabled) = (view.requested, view.disabled);
        let mark = if requested {
            p.alias_brand_primary
        } else {
            p.alias_label_tertiary
        };
        let toggle = chip("forge-worktree")
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(14.0))
                    .rounded(px(2.5))
                    .border_1()
                    .border_color(mark)
                    .when(requested, |mark| {
                        mark.bg(p.alias_brand_primary).child(
                            icon("check-outline")
                                .size(11.0)
                                .color(p.alias_label_primary_inverted),
                        )
                    })
                    .when(disabled, |mark| mark.opacity(0.4)),
            )
            .child(copy.t("worktree.label"))
            .child(hint("forge-worktree-tip", view.blocker_tip.clone(), Side::Bottom).delay(500))
            .map(|toggle| {
                if disabled {
                    toggle.text_color(p.alias_label_dimmed).cursor_default()
                } else {
                    toggle
                        .cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(move |hero, _, window, cx| {
                            hero.toggle_worktree(!requested, window, cx);
                        }))
                }
            });
        Some(
            div()
                .flex()
                .flex_none()
                .min_w_0()
                .gap(px(if narrow { 0.0 } else { 2.0 }))
                .map(|row| {
                    if narrow {
                        row.flex_col().items_end()
                    } else {
                        row.items_center()
                    }
                })
                .child(branch)
                .child(toggle)
                .into_any_element(),
        )
    }

    fn base_menu(
        &self,
        from: Option<&str>,
        name: Option<&str>,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.worktree.menu.as_ref()?;
        let p = cx.theme().palette;
        let code = cx.theme().typography.code_family.clone();
        let locale = locale(cx);
        let chosen = ref_of(from);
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
            .id("forge-worktree-bases")
            .flex()
            .flex_col()
            .max_h(px(300.0))
            .overflow_y_scroll()
            .pb(px(2.0));
        match &open.listing {
            None => {
                let color = p.alias_state_business_primary;
                rows = rows.child(
                    status("forge-bases-loading")
                        .child(ongoing_spinner(
                            10.0,
                            color.into(),
                            super::motion::reduced(),
                            "forge-bases-spinner",
                        ))
                        .child(copy.t("diff.base.loading")),
                );
            }
            Some(Err(())) => {
                let hero = cx.weak_entity();
                rows = rows.child(
                    status("forge-bases-failed")
                        .child(copy.t("toast.branchesFailed"))
                        .child(button(
                            "forge-bases-retry",
                            copy.t("retry"),
                            ButtonVariant::Outline,
                            ButtonSize::Sm,
                            None,
                            false,
                            Some(Rc::new(move |window, cx| {
                                let _ = hero.update(cx, |hero, cx| hero.read_bases(window, cx));
                            })),
                            cx,
                        )),
                );
            }
            Some(Ok(bases)) => {
                let model = worktree_menu_model(Some(bases), open.search.read(cx).value(), locale);
                let group = |title: SharedString, repository: Option<String>| {
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(8.0))
                        .pt(px(6.0))
                        .px(px(8.0))
                        .pb(px(4.0))
                        .text_size(px(11.0))
                        .line_height(px(15.0))
                        .text_color(p.alias_label_tertiary)
                        .child(div().flex_none().child(title))
                        .children(repository.map(|repository| {
                            // An automatic margin would drop the row's gap.
                            div()
                                .flex()
                                .flex_1()
                                .justify_end()
                                .min_w_0()
                                .child(truncated(repository).font_family(code.clone()))
                        }))
                };
                let branches = |list: &[BaseRow], cx: &mut Context<Self>| {
                    list.iter()
                        .map(|row| self.base_row(row, chosen.as_deref(), name, code.clone(), cx))
                        .collect::<Vec<_>>()
                };
                if model.empty {
                    rows = rows.child(status("forge-bases-empty").child(copy.t("diff.base.empty")));
                }
                rows = rows.children(branches(&model.pinned, cx));
                if !model.local.is_empty() {
                    rows = rows
                        .child(group(copy.t("diff.base.local"), None))
                        .children(branches(&model.local, cx));
                }
                for remote in &model.remotes {
                    rows = rows
                        .child(group(
                            copy.t_with("worktree.remoteGroup", &[("remote", &remote.name)]),
                            remote.repository.clone(),
                        ))
                        .children(branches(&remote.rows, cx));
                }
            }
        }
        let named = name.is_some();
        let value = name.map_or_else(
            || copy.t("worktree.name.auto"),
            |name| name.to_owned().into(),
        );
        let footer = div()
            .id("forge-worktree-name-entry")
            .menu_row()
            .min_h(px(30.0))
            .py(px(4.0))
            .gap(px(6.0))
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(|hero, _, window, cx| {
                hero.name_worktree(WorktreeNameMode::Name, window, cx);
            }))
            .child(
                icon(if named {
                    "edit-outline"
                } else {
                    "plus-outline"
                })
                .size(14.0)
                .color(p.alias_menu_icon),
            )
            .child(div().flex_none().child(copy.t(if named {
                "worktree.name.label"
            } else {
                "worktree.name.add"
            })))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .justify_end()
                    .min_w_0()
                    .pl(px(2.0))
                    .child(
                        truncated(value)
                            .text_color(p.alias_label_tertiary)
                            .when(named, |value| value.font_family(code)),
                    ),
            );
        Some(
            super::menu::card(cx)
                .id(MENU)
                .w(px(360.0))
                .max_w(px(360.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|hero, event: &gpui::MouseDownEvent, _, cx| {
                    super::press::dismissed(MENU, event.position);
                    hero.close_base_menu(cx);
                }))
                .on_key_down(cx.listener(|hero, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        hero.close_base_menu(cx);
                        hero.focus_composer(window, cx);
                    }
                }))
                .child(
                    text_input_mouse_handlers(div(), open.search.clone())
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.0))
                        .h(px(30.0))
                        .px(px(8.0))
                        .text_size(px(13.0))
                        .child(
                            icon("search-outline")
                                .size(14.0)
                                .color(p.alias_label_tertiary),
                        )
                        .child(div().flex_1().min_w_0().child(open.search.clone())),
                )
                .child(line())
                .child(rows)
                .child(line())
                .child(footer)
                .into_any_element(),
        )
    }

    fn base_row(
        &self,
        row: &BaseRow,
        chosen: Option<&str>,
        name: Option<&str>,
        code: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let selected = chosen == Some(row.branch.r#ref.as_str());
        let parts = name_parts(&row.branch, row.remote.as_deref());
        let request = menu_pick_request(&row.branch.r#ref, chosen, name.map(str::to_owned));
        let text = format!("{}{}", parts.prefix, parts.rest);
        let prefix = gpui::HighlightStyle {
            color: Some(p.alias_label_tertiary.into()),
            ..Default::default()
        };
        let text = gpui::StyledText::new(text)
            .with_highlights((!parts.prefix.is_empty()).then_some((0..parts.prefix.len(), prefix)));
        div()
            // A pinned branch also appears in its own group.
            .id(SharedString::from(format!(
                "{}:{}",
                row.tag.as_deref().unwrap_or(""),
                row.branch.r#ref
            )))
            .menu_row()
            .min_h(px(30.0))
            .py(px(4.0))
            .gap(px(6.0))
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(move |hero, _, window, cx| {
                hero.close_base_menu(cx);
                hero.focus_composer(window, cx);
                if let Some((from, name)) = request.clone() {
                    hero.request_worktree(from, name, window, cx);
                }
            }))
            .child(icon("branch-outline").size(14.0).color(p.alias_menu_icon))
            .child(truncated(text).font_family(code))
            .children(row.tag.clone().map(|tag| {
                div()
                    .flex_none()
                    .ml(px(2.0))
                    .px(px(5.0))
                    .rounded(px(radius::XS))
                    .bg(p.alias_interactive_bg_hover)
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_color(p.alias_label_secondary)
                    .child(tag)
            }))
            .when(selected, |row| {
                row.child(div().flex_1()).child(
                    icon("check-outline")
                        .size(14.0)
                        .color(p.alias_state_business_primary),
                )
            })
            .into_any_element()
    }

    /// The dialog that names the requested worktree's branch.
    pub(super) fn worktree_name_dialog(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let naming = self.worktree.naming.as_ref()?;
        let dialog = &naming.dialog;
        let p = cx.theme().palette;
        let copy = forge_panel::copy(cx);
        let retry = dialog.mode == WorktreeNameMode::Retry;
        let focused = naming.input.read(cx).focus.is_focused(window);
        // A refusal carries its finished text; a broken rule carries its key.
        let error = match dialog.problem() {
            Some(problem) => Some(copy.t(&format!("branchName.{}", problem.as_str()))),
            None => dialog.error_key().map(SharedString::from),
        };
        let failed = error.is_some();
        let (hint, branch) = dialog.hint();
        let message = error.unwrap_or_else(|| match &branch {
            Some(branch) => copy.t_with(hint, &[("branch", branch)]),
            None => copy.t(hint),
        });
        let hero = cx.weak_entity();
        let close: Rc<dyn Fn(&mut Window, &mut App)> = {
            let hero = hero.clone();
            Rc::new(move |window, cx| {
                let _ = hero.update(cx, |hero, cx| hero.close_worktree_name(window, cx));
            })
        };
        let submit = |name: Option<String>| -> Rc<dyn Fn(&mut Window, &mut App)> {
            let hero = hero.clone();
            Rc::new(move |window, cx| {
                let name = name.clone();
                let _ = hero.update(cx, |hero, cx| hero.submit_worktree_name(name, window, cx));
            })
        };
        let border = if failed {
            p.alias_state_error_primary
        } else if focused {
            p.alias_state_business_primary
        } else {
            p.alias_border_l4
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(p.alias_label_secondary)
                    .child(copy.t("nameDialog.field")),
            )
            .child(
                text_input_mouse_handlers(div(), naming.input.clone())
                    .flex()
                    .items_center()
                    .h(px(32.0))
                    .px(px(8.0))
                    .rounded(px(radius::MD))
                    .border(hairline())
                    .border_color(border)
                    .bg(p.alias_bg_layer_1)
                    .font_family(cx.theme().typography.code_family.clone())
                    .child(div().flex_1().min_w_0().child(naming.input.clone())),
            )
            .child(
                // Two lines are reserved, so a longer reason does not move the footer.
                div()
                    .min_h(px(36.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(if failed {
                        p.alias_state_error_primary
                    } else {
                        p.alias_label_tertiary
                    })
                    .child(message),
            )
            .when(!dialog.prefix.is_empty(), |body| {
                let hero = hero.clone();
                body.child(checkbox(
                    "forge-name-prefix",
                    dialog.prefixed(),
                    copy.t_with("nameDialog.prefix", &[("prefix", &dialog.prefix)]),
                    dialog.busy,
                    false,
                    Rc::new(move |next, _, cx| {
                        let _ = hero.update(cx, |hero, cx| {
                            if let Some(naming) = hero.worktree.naming.as_mut() {
                                let value = naming.dialog.with_prefix(next);
                                naming.dialog.edit(value.clone());
                                naming
                                    .input
                                    .update(cx, |input, cx| input.set_value(&value, cx));
                            }
                            keep_prefix_choice(next);
                            cx.notify();
                        });
                    }),
                    cx,
                ))
            });
        let footer = div()
            .flex()
            .flex_1()
            .justify_end()
            .gap(px(8.0))
            .when(dialog.named && !retry, |footer| {
                footer
                    .child(button(
                        "forge-name-auto",
                        copy.t("nameDialog.auto"),
                        ButtonVariant::Outline,
                        ButtonSize::Md,
                        None,
                        dialog.busy,
                        Some(submit(None)),
                        cx,
                    ))
                    .child(div().flex_1())
            })
            .child(button(
                "forge-name-cancel",
                copy.t("nameDialog.cancel"),
                ButtonVariant::Outline,
                ButtonSize::Md,
                None,
                false,
                Some(close.clone()),
                cx,
            ))
            .child(button(
                "forge-name-confirm",
                copy.t(if retry {
                    "nameDialog.retry"
                } else {
                    "nameDialog.confirm"
                }),
                ButtonVariant::Primary,
                ButtonSize::Md,
                None,
                !dialog.confirmable(),
                Some(submit(Some(dialog.value.clone()))),
                cx,
            ));
        let view = modal(
            &ModalProps {
                title: copy
                    .t(if retry {
                        "nameDialog.retryTitle"
                    } else {
                        "nameDialog.title"
                    })
                    .to_string(),
                close_label: Some(copy.t("nameDialog.close").to_string()),
                ..ModalProps::default()
            },
            Some(body.into_any_element()),
            Some(footer.into_any_element()),
            close,
            cx,
        );
        let viewport = window.viewport_size();
        Some(
            deferred(
                anchored().position(point(px(0.0), px(0.0))).child(
                    div()
                        .relative()
                        .w(viewport.width)
                        .h(viewport.height)
                        .child(view),
                ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    /// The card above the composer: the running, failed or stopped creation, or
    /// the removal of the worktree the Session works in.
    pub(super) fn worktree_card(&self, width: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let worktree = self.forge_state(cx)?.worktree.clone();
        if let Some(creation) = creation_of(&worktree) {
            let named = worktree
                .request
                .as_ref()
                .is_some_and(|request| request.name.is_some());
            return Some(self.creation_card(&creation, named, width, cx));
        }
        worktree.missing.as_ref()?;
        let branch = worktree.created.as_ref()?.branch.clone();
        let copy = forge_panel::copy(cx);
        let p = cx.theme().palette;
        let phase = match worktree
            .restoration
            .as_ref()
            .map(|restoration| restoration.phase)
        {
            Some(WorktreeRestorationPhase::Prepare) => Some(Phase::Prepare),
            Some(WorktreeRestorationPhase::Checkout) => Some(Phase::Checkout),
            // This card's own restore runs before the Host names its first step.
            None => self.worktree.restoring.then_some(Phase::Prepare),
        };
        if let Some(phase) = phase {
            return Some(
                card(width, cx)
                    .child(header(
                        copy.t("restoration.title"),
                        Some(branch),
                        p.alias_label_tertiary,
                        cx,
                    ))
                    .child(steps(&restoration_steps(locale(cx)), phase, false, cx))
                    .into_any_element(),
            );
        }
        let kept = match worktree.missing.as_ref()?.branch_exists {
            None => "missing.unknown",
            Some(true) => "missing.kept",
            Some(false) => "missing.recreated",
        };
        let note = copy.t_with(kept, &[("branch", &branch)]);
        Some(
            card(width, cx)
                .child(header(
                    copy.t("missing.title"),
                    Some(branch),
                    p.alias_state_warn_primary,
                    cx,
                ))
                .child(self::note(note, p.alias_label_secondary))
                .when(
                    worktree.waiting == Some(ForgeWorktreeWaiting::Restoration),
                    |card| {
                        card.child(self::note(
                            copy.t("missing.waiting"),
                            p.alias_label_secondary,
                        ))
                    },
                )
                .children(
                    self.worktree
                        .restore_error
                        .clone()
                        .map(|error| self::note(error, p.alias_state_error_primary)),
                )
                .child(
                    footer_row().justify_end().child(
                        actions()
                            .child(self.card_button(
                                "missing-restore",
                                copy.t("missing.restore"),
                                true,
                                None,
                                cx,
                                |hero, window, cx| hero.restore_worktree(window, cx),
                            ))
                            .child(self.card_button(
                                "missing-leave",
                                copy.t("missing.leave"),
                                false,
                                None,
                                cx,
                                |hero, window, cx| {
                                    hero.worktree_action(
                                        "forgePanel/continueInProject",
                                        json!({}),
                                        "toast.leaveFailed",
                                        window,
                                        cx,
                                    )
                                },
                            )),
                    ),
                )
                .into_any_element(),
        )
    }

    fn card_button(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        primary: bool,
        glyph: Option<&'static str>,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Hero, &mut Window, &mut Context<Hero>) + 'static,
    ) -> AnyElement {
        let hero = cx.weak_entity();
        button(
            id,
            label.into(),
            if primary {
                ButtonVariant::Primary
            } else {
                ButtonVariant::Ghost
            },
            ButtonSize::Sm,
            glyph.map(|glyph| icon(glyph).size(14.0).into_any_element()),
            false,
            Some(Rc::new(move |window, cx| {
                let _ = hero.update(cx, |hero, cx| act(hero, window, cx));
            })),
            cx,
        )
        .into_any_element()
    }

    fn creation_card(
        &self,
        creation: &CreationView,
        named: bool,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let copy = forge_panel::copy(cx);
        let locale = locale(cx);
        let running = creation.state == CreationState::Running;
        let failed = creation.state == CreationState::Failed;
        let open = self.worktree.details;
        let buttons = (!running).then(|| {
            let mut row = actions();
            for (index, action) in waiting_actions(creation, named, locale)
                .into_iter()
                .enumerate()
            {
                let (fetch, rename) = (action.fetch, action.rename);
                row = row.child(self.card_button(
                    action.key,
                    action.label,
                    index == 0,
                    None,
                    cx,
                    move |hero, window, cx| {
                        if rename {
                            hero.name_worktree(WorktreeNameMode::Retry, window, cx);
                        } else {
                            hero.retry_worktree(fetch.unwrap_or(true), window, cx);
                        }
                    },
                ));
            }
            row.child(self.card_button(
                "skip",
                copy.t("creation.skip"),
                false,
                None,
                cx,
                |hero, window, cx| {
                    hero.worktree_action(
                        "forgePanel/cancelWorktree",
                        json!({}),
                        "toast.worktreeFailed",
                        window,
                        cx,
                    )
                },
            ))
        });
        let stop = creation.held.then(|| {
            actions().child(self.card_button(
                "stop",
                copy.t("creation.cancel"),
                false,
                Some("close-outline"),
                cx,
                |hero, window, cx| {
                    hero.worktree_action(
                        "forgePanel/stopCreation",
                        json!({}),
                        "toast.worktreeFailed",
                        window,
                        cx,
                    )
                },
            ))
        });
        card(width, cx)
            .child(header(
                creation_title(creation.state, locale),
                creation.branch.clone(),
                p.alias_label_tertiary,
                cx,
            ))
            .when(creation.state != CreationState::Stopped, |card| {
                card.child(steps(
                    &creation_steps(creation, locale),
                    creation.phase,
                    failed,
                    cx,
                ))
            })
            .when(open || failed, |card| {
                card.child(details(creation, copy, cx))
            })
            .when(!running, |card| {
                card.child(note(copy.t("creation.waiting"), p.alias_label_secondary))
            })
            .child(
                footer_row()
                    .when(running, |row| {
                        row.child(
                            div()
                                .id("forge-creation-details")
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .h(px(28.0))
                                .px(px(6.0))
                                .rounded(px(radius::SM))
                                .text_size(px(12.0))
                                .text_color(p.alias_label_tertiary)
                                .cursor_pointer()
                                .hover(move |style| {
                                    style
                                        .bg(p.alias_interactive_bg_hover)
                                        .text_color(p.alias_label_secondary)
                                })
                                .on_click(cx.listener(|hero, _, _, cx| {
                                    hero.worktree.details = !hero.worktree.details;
                                    cx.notify();
                                }))
                                .child(
                                    icon(if open {
                                        "chevron-down-outline"
                                    } else {
                                        "chevron-right-outline"
                                    })
                                    .size(12.0)
                                    .color(p.alias_label_tertiary),
                                )
                                .child(copy.t("creation.details")),
                        )
                    })
                    .when(!running, |row| row.justify_end())
                    .children(buttons)
                    .children(stop),
            )
            .into_any_element()
    }
}

/// `.card`: the panel surface of the goal, todo and queue cards.
fn card(width: f32, cx: &App) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let p = theme.palette;
    div()
        .id("forge-worktree-card")
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(6.0))
        .w(px(width))
        .pt(px(10.0))
        .pr(px(8.0))
        .pb(px(6.0))
        .pl(px(12.0))
        .rounded(px(radius::MD))
        .backdrop_filter(px(40.0), 1.5)
        .bg(p.specific_menu)
        .shadow(theme.elevation_panel(p.alias_border_l1))
        .text_color(p.alias_label_primary)
        .text_size(px(13.0))
        .line_height(px(20.0))
}

fn header(
    title: impl Into<SharedString>,
    branch: Option<String>,
    glyph: gpui::Rgba,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_w_0()
        .pr(px(4.0))
        .child(icon("branch-outline").size(14.0).color(glyph))
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .child(title.into()),
        )
        .children(branch.map(|branch| {
            truncated(branch)
                .font_family(theme.typography.code_family.clone())
                .text_size(px(12.0))
                .text_color(theme.palette.alias_label_tertiary)
        }))
}

fn note(text: impl Into<SharedString>, color: gpui::Rgba) -> impl IntoElement {
    div()
        .ml(px(22.0))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(color)
        .child(text.into())
}

fn footer_row() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .min_h(px(28.0))
}

fn actions() -> gpui::Div {
    div().flex().flex_wrap().justify_end().gap(px(4.0))
}

fn steps(list: &[Step], phase: Phase, failed: bool, cx: &App) -> impl IntoElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .pl(px(22.0))
        .children(list.iter().map(|step| {
            let state = step_state(list, phase, failed, step.phase);
            let glyph = match state {
                StepState::Done => icon("check-outline")
                    .size(14.0)
                    .color(p.alias_state_success_primary)
                    .into_any_element(),
                StepState::Failed => icon("close-outline")
                    .size(14.0)
                    .color(p.alias_state_error_primary)
                    .into_any_element(),
                StepState::Running => ongoing_spinner(
                    14.0,
                    p.alias_state_business_primary.into(),
                    super::motion::reduced(),
                    "forge-step-spinner",
                ),
                StepState::Waiting => div()
                    .flex_none()
                    .size(px(14.0))
                    .rounded_full()
                    .border(px(1.5))
                    .border_color(p.alias_label_dimmed)
                    .into_any_element(),
            };
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .min_h(px(24.0))
                .text_color(match state {
                    StepState::Running => p.alias_label_primary,
                    StepState::Failed => p.alias_state_error_primary,
                    _ => p.alias_label_secondary,
                })
                .child(glyph)
                .child(step.label.clone())
        }))
}

fn details(creation: &CreationView, copy: ForgeCopy, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let p = theme.palette;
    let code = theme.typography.code_family.clone();
    let base = creation.from.as_deref().map_or_else(
        || copy.t("creation.head"),
        |from| branch_label(from).to_owned().into(),
    );
    let mut names = vec![copy.t("creation.base")];
    let mut values = vec![
        truncated(base)
            .font_family(code.clone())
            .text_color(p.alias_label_tertiary)
            .into_any_element(),
    ];
    if let Some(branch) = creation.branch.clone() {
        names.insert(0, copy.t("creation.branch"));
        values.insert(
            0,
            truncated(branch)
                .font_family(code)
                .text_color(p.alias_label_tertiary)
                .into_any_element(),
        );
    }
    if let Some(message) = creation.message.clone() {
        names.push(copy.t("creation.error"));
        values.push(
            div()
                .id("forge-creation-message")
                .max_h(px(120.0))
                .overflow_y_scroll()
                .child(message)
                .into_any_element(),
        );
    }
    div()
        .flex()
        .gap(px(12.0))
        .mt(px(2.0))
        .ml(px(22.0))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_secondary)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(2.0))
                .text_color(p.alias_label_tertiary)
                .children(names),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .children(values),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The empty Session keeps its worktree request across a restart. A start
    /// page that is opened again has to open it, or the request stays hidden.
    #[gpui::test]
    fn a_start_page_opened_again_asks_for_its_session_again(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            let asked = Some((Some("workspace".to_owned()), "standard".to_owned()));
            chat.worktree.prepared = asked.clone();
            chat.reset_worktree();
            assert_eq!(chat.worktree.prepared, asked, "a failed creation is not repeated by itself");
            chat.open_session(None, window, cx);
            assert_eq!(chat.worktree.prepared, None);
        });
    }

    #[test]
    fn a_refused_name_goes_back_to_the_dialog() {
        assert_eq!(
            result_of(Some("forgePanel/branch-exists")),
            WorktreeRequestResult::BranchExists
        );
        assert_eq!(
            result_of(Some("forgePanel/invalid-name")),
            WorktreeRequestResult::InvalidName
        );
        assert_eq!(
            result_of(Some("forgePanel/session-started")),
            WorktreeRequestResult::Failed
        );
        assert_eq!(
            result_of(Some("worktreeUi/branch-exists")),
            WorktreeRequestResult::BranchExists
        );
        assert_eq!(
            result_of(Some("worktreeUi/invalid-name")),
            WorktreeRequestResult::InvalidName
        );
        assert_eq!(result_of(None), WorktreeRequestResult::Failed);
    }
}
