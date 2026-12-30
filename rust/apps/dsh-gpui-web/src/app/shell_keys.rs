//! Window-level fixed shortcuts the oracle web client binds: Escape twice to
//! stop the running turn (`response.stop`). The approval card answers its own
//! Enter and Escape (`approval.allow` / `approval.reject`).
//!
//! Keys are intercepted before the composer's own bindings. Any open menu,
//! dialog or trigger menu keeps its own Escape and Enter handling.

use gpui::{App, Context, KeystrokeEvent, Subscription, Window};

use super::{Hero, chat::ComposerStat};

/// `shortcuts.stopSequenceMs` default: the second Escape must follow within
/// this window.
const STOP_SEQUENCE_MS: f64 = 500.0;

/// Pending first Escape of a stop sequence.
#[derive(Clone)]
pub(super) struct StopPress {
    session: String,
    deadline: f64,
}

impl Hero {
    /// Install the window keystroke interceptor; the returned subscription
    /// lives as long as the hero.
    pub(super) fn shell_keys(window: &mut Window, cx: &mut Context<Self>) -> Subscription {
        let owner = cx.weak_entity();
        let _ = window;
        cx.intercept_keystrokes(
            move |event: &KeystrokeEvent, window: &mut Window, cx: &mut App| {
                let keystroke = &event.keystroke;
                // Before every other owner of Escape, so it can't stop a turn.
                let asked = owner.update(cx, |hero, cx| hero.quit_question_key(keystroke, window, cx));
                if asked.unwrap_or(false) {
                    cx.stop_propagation();
                    return;
                }
                if super::codex::sketch::has_keys(window) {
                    return;
                }
                // The chat behind the original's page gets none of its keys.
                if super::plugin_bridge::full_client_active() {
                    return;
                }
                let _ = owner.update(cx, |hero, cx| {
                    // A side chat takes the plain keys typed into it; the
                    // window's shortcuts stay with the main chat.
                    let modified = keystroke.modifiers.modified();
                    if hero.embedded() {
                        if modified || !hero.composer_focused(window, cx) {
                            return;
                        }
                    } else if !modified && hero.focused_side_chat(window, cx).is_some() {
                        return;
                    }
                    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
                    if hero.live_view_key(keystroke, window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if hero.quick_search_key(keystroke, window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if hero.model_menu_key(keystroke, window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.modifiers.modified() {
                        if hero.dispatch_shortcut(keystroke, window, cx) {
                            cx.stop_propagation();
                        }
                        return;
                    }
                    if keystroke.key == "escape"
                        && (hero.close_object_menu(cx) || hero.close_present_menu(cx))
                    {
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape" && hero.dismiss_activity(cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape" && hero.close_guide_menu(cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape" && hero.dismiss_timeline(window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape" && hero.cancel_queue_edit(window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    // Plain keys typed into a terminal belong to its program.
                    if hero.terminal_focused(window, cx) && !hero.overlay_open() {
                        hero.stop_press = None;
                        return;
                    }
                    if keystroke.key == "escape"
                        && hero.header_menu.is_some()
                        && !hero.settings.open
                        && !hero.shortcuts.view.read(cx).is_open()
                    {
                        if hero.header_menu == Some(super::header_menus::HeaderMenu::Panel) {
                            hero.close_environment_overlay(cx);
                        } else {
                            hero.set_header_menu(None);
                            cx.notify();
                        }
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape" && (hero.show_quota(false, false, window, cx)
                        || super::codex::quota::ChipSource::Claude.show(hero, false, false, window, cx))
                    {
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape" && hero.permission.is_open() {
                        hero.dismiss_permission(window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape"
                        && let Some(search) = &hero.sessions.search
                        && search.focused(window, cx)
                    {
                        hero.close_search(window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape"
                        && !hero.settings.open
                        && hero.pages.active == Some(super::pages::Panel::Schedules)
                        && let Some(page) = hero.pages.automation.clone()
                        && page.update(cx, |page, cx| page.escape(cx))
                    {
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape" && hero.sessions.view_menu {
                        hero.toggle_view_menu(cx);
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape"
                        && hero.sessions.selection.is_some()
                        && hero.sessions.rename.is_none()
                    {
                        hero.exit_selection(window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if keystroke.key == "escape"
                        && !hero.settings.open
                        && (hero.dismiss_launcher_menu(cx) || hero.dismiss_turn_usage(cx))
                    {
                        cx.stop_propagation();
                        return;
                    }
                    if hero.overlay_open() || hero.shortcuts.view.read(cx).is_open() {
                        return;
                    }
                    match keystroke.key.as_str() {
                        "escape" if hero.turn.composer_stat.is_some() => {
                            hero.stop_press = None;
                            let sizes = hero.turn.composer_stat == Some(ComposerStat::ContextSizes);
                            hero.set_composer_stat(sizes.then_some(ComposerStat::Context), window, cx);
                            cx.stop_propagation();
                        }
                        "escape" if hero.voice_escape(window, cx) => {
                            hero.stop_press = None;
                            cx.stop_propagation();
                        }
                        "escape" => hero.press_stop(window, cx),
                        _ => hero.stop_press = None,
                    }
                });
            },
        )
    }

    /// Whether a menu, popover or dialog owns Escape and Enter.
    pub(super) fn overlay_open(&self) -> bool {
        self.trigger.open()
            || self.permission.is_open()
            || self.settings.open
            || self.model_menu.open()
            || self.header_menu.is_some()
            || self.activity_open()
            || self.sessions.view_menu
            || self.sessions.rename.is_some()
            || self.sessions.search.as_ref().is_some_and(|search| search.expanded())
            || self.adding_workspace
            || self.quit_question_open()
            || self.folder_error.is_some()
            || self.workspace_dialog.is_some()
            || self.phone.is_some()
            || self.workspace_open
            || self.worktree.overlay_open()
            || self.timeline.dialog_open()
            || self.lightbox.as_ref().is_some_and(|open| open.is_open())
    }

    fn press_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            self.stop_press = None;
            return;
        };
        if !self.turn_running() {
            self.stop_press = None;
            return;
        }
        let now = crate::platform::date_now();
        match self.stop_press.take() {
            Some(first) if first.session == session && now <= first.deadline => {
                cx.stop_propagation();
                self.cancel_turn(window, cx);
            }
            _ => {
                cx.stop_propagation();
                self.stop_press = Some(StopPress {
                    session,
                    deadline: now + STOP_SEQUENCE_MS,
                });
            }
        }
    }
}
