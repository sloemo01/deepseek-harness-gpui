//! Conversation header popovers: the session `…` menu, the session panel's
//! Environment popover and the view-tab overflow menu.

use dsh_client_ui_primitives::units::u131a::MENU_TRANSITION_MS;
use dsh_client_ui_session_panel::units::u126b::rows::{
    WorkingDirectoryProjection, abbreviate_home_path, path_parts_of, project_parent,
    resolve_project_path,
};
mod copy;
mod export;
mod liveshare;
pub(super) use liveshare::Shares;
use copy::SESSION_LOG_COPY;
pub(super) use export::Exports;
use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::{ActiveTheme, Elevation, Locale, Localize, icon, locale::Catalog};
use gpui::{
    AnyElement, App, Context, Entity, MouseButton, SharedString, Window, div,
    prelude::*, px,
};

use super::{Hero, composer::scroll_gutter};

/// The active popover or context menu.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum HeaderMenu {
    More,
    Panel,
    Views,
    Session(SharedString, gpui::Point<gpui::Pixels>),
    Workspace(SharedString, gpui::Point<gpui::Pixels>),
}

/// How long a row's menu takes no taps: it may open under the finger, and the
/// second tap of two would hit one of its rows.
const DOUBLE_TAP_MS: f64 = 300.0;
/// Press-guard id of the sidebar row menus.
const ROW_MENU: &str = "row-menu";

impl HeaderMenu {
    fn same_row(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Session(a, _), Self::Session(b, _))
            | (Self::Workspace(a, _), Self::Workspace(b, _)) => a == b,
            _ => false,
        }
    }

    fn contextual(&self) -> bool {
        matches!(self, Self::More | Self::Session(..) | Self::Workspace(..))
    }
}

fn session_log_text(cx: &App, key: &str) -> SharedString {
    let locale = cx.global::<Catalog>().locale();
    let find = |locale| {
        SESSION_LOG_COPY
            .iter()
            .find(|(l, k, _)| *l == locale && *k == key)
            .map(|(_, _, text)| *text)
    };
    SharedString::from(
        find(locale)
            .or_else(|| find(Locale::En))
            .unwrap_or(key)
            .to_owned(),
    )
}

/// Where the Session panel may grow: 12px clear of the transcript's top and of
/// the composer.
fn panel_frame(width: f32, opacity: f32) -> gpui::Div {
    div()
        .absolute()
        .top(px(12.0))
        .bottom(px(12.0))
        .right(px(scroll_gutter() + 8.0 * opacity))
        .opacity(opacity)
        .w(px(width))
        .flex()
        .flex_col()
}

impl Hero {
    fn session_panel_opacity(&self, now: f64) -> (f32, bool) {
        let target = if self.session_panel_pinned { 1.0 } else { 0.0 };
        Self::environment_opacity(now, target, self.session_panel_motion)
    }

    fn environment_opacity(now: f64, target: f32, motion: Option<(f64, f32)>) -> (f32, bool) {
        if let Some((started, from)) = motion {
            let progress = ((now - started) / 160.0) as f32;
            if progress < 1.0 && !super::motion::reduced() {
                let eased = dsh_client_ui_core::layout::metrics::motion::ease_in_out(progress);
                return (from + (target - from) * eased, true);
            }
        }
        (target, false)
    }

    pub(super) fn close_environment_overlay(&mut self, cx: &mut Context<Self>) {
        self.set_environment_overlay(false);
        cx.notify();
    }

    pub(super) fn set_environment_overlay(&mut self, open: bool) {
        let now = crate::platform::date_now();
        let previous = self.header_menu == Some(HeaderMenu::Panel);
        let (from, _) = Self::environment_opacity(
            now,
            f32::from(u8::from(previous)),
            self.session_panel_overlay_motion,
        );
        self.set_header_menu(open.then_some(HeaderMenu::Panel));
        self.session_panel_overlay_motion = (!super::motion::reduced()).then_some((now, from));
    }

    pub(super) fn toggle_header_menu(
        &mut self,
        menu: HeaderMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if menu == HeaderMenu::Panel && self.session_panel_layout(window, true).is_some() {
            let now = crate::platform::date_now();
            let (from, _) = self.session_panel_opacity(now);
            self.session_panel_pinned = !self.session_panel_pinned;
            self.session_panel_motion = (!super::motion::reduced()).then_some((now, from));
            self.set_header_menu(None);
            self.session_panel_overlay_motion = None;
            cx.notify();
            return;
        }
        if menu == HeaderMenu::Panel {
            self.set_environment_overlay(self.header_menu != Some(menu));
            cx.notify();
            return;
        }
        self.session_panel_overlay_motion = None;
        self.set_header_menu((self.header_menu.as_ref() != Some(&menu)).then_some(menu));
        self.probe_shares(cx);
        cx.notify();
    }

    pub(super) fn set_header_menu(&mut self, next: Option<HeaderMenu>) {
        if self.header_menu.is_none() && next.is_none() {
            return;
        }
        if next.is_some() {
            self.header_menu_occurrence += 1;
        }
        self.header_menu_ready_at = crate::platform::date_now()
            + if next.as_ref().is_some_and(HeaderMenu::contextual) {
                MENU_TRANSITION_MS.prepare as f64
            } else {
                0.0
            };
        self.shares.close();
        self.header_menu = next;
        self.session_apps.close();
    }

    /// Open a sidebar row's menu. The click whose press just dismissed that
    /// row's menu leaves it closed.
    pub(super) fn open_row_menu(&mut self, next: HeaderMenu, window: &Window) {
        let closed = super::press::closed_at(ROW_MENU, window.mouse_position())
            && self
                .dismissed_row
                .take()
                .is_some_and(|menu| menu.same_row(&next));
        if !closed {
            self.set_header_menu(Some(next));
        }
    }

    pub(super) fn close_row_menu(&mut self) {
        if matches!(
            self.header_menu,
            Some(HeaderMenu::Session(..) | HeaderMenu::Workspace(..))
        ) {
            self.set_header_menu(None);
        }
    }

    pub(super) fn session_panel_layout(&self, window: &Window, pinned: bool) -> Option<(f32, f32)> {
        if !super::chat::SESSION_PANEL_TOGGLE
            || self.turn.session.is_none() || self.tab_change.trajectory_shows() || self.embedded() {
            return None;
        }
        let column = self.column_width(window);
        let viewport = column - scroll_gutter();
        let content = dsh_ui_prelude::metrics::conversation::chat_content_width(column);
        let gutter = (viewport - content) / 2.0;
        const RESERVE: f32 = 40.0 + 8.0 + 300.0;
        let can_reserve = viewport - content - 32.0 >= RESERVE;
        if gutter >= RESERVE || pinned && can_reserve {
            let inset = 2.0 * (RESERVE - gutter).max(0.0);
            Some((inset, (gutter - 48.0).clamp(300.0, 360.0)))
        } else {
            None
        }
    }

    pub(super) fn session_panel_frame(&mut self, window: &Window) -> Option<(f32, f32, f32)> {
        let Some((inset, width)) = self.session_panel_layout(window, true) else {
            self.session_panel_motion = None;
            return None;
        };
        if self.header_menu == Some(HeaderMenu::Panel) {
            self.header_menu = None;
        }
        self.session_panel_overlay_motion = None;
        let (opacity, moving) = self.session_panel_opacity(crate::platform::date_now());
        if moving {
            window.request_motion_frame();
        } else {
            self.session_panel_motion = None;
        }
        (self.session_panel_pinned || moving).then_some((inset * opacity, width, opacity))
    }

    pub(super) fn environment_overlay(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.turn.session.is_none()
            || self.trajectory.is_some()
            || self.session_panel_layout(window, true).is_some()
        {
            if self.header_menu == Some(HeaderMenu::Panel) {
                self.header_menu = None;
            }
            self.session_panel_overlay_motion = None;
            crate::diagnostics::set_environment_overlay_opacity(0.0);
            return None;
        }
        let open = self.header_menu == Some(HeaderMenu::Panel);
        let (opacity, moving) = Self::environment_opacity(
            crate::platform::date_now(),
            f32::from(u8::from(open)),
            self.session_panel_overlay_motion,
        );
        crate::diagnostics::set_environment_overlay_opacity(opacity);
        if moving {
            window.request_motion_frame();
        } else {
            self.session_panel_overlay_motion = None;
        }
        if !open && !moving {
            return None;
        }
        let theme = cx.theme();
        let prominent = theme.elevation_prominent(theme.palette.alias_border_l4);
        let width = (self.column_width(window) - scroll_gutter() - 16.0).clamp(0.0, 280.0);
        let mut panel = self.session_panel(width, cx).shadow(prominent);
        if open {
            panel = panel.on_mouse_down_out(cx.listener(
                |this, event: &gpui::MouseDownEvent, _, cx| {
                    if this.object_menu.is_none()
                        && !crate::diagnostics::session_panel_toggle_contains(&event.position)
                    {
                        this.close_environment_overlay(cx);
                    }
                },
            ));
        }
        Some(panel_frame(width, opacity).child(panel).into_any_element())
    }

    pub(super) fn docked_environment(
        &self,
        width: f32,
        opacity: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let shadow = theme.elevation_panel(theme.palette.alias_border_l4);
        panel_frame(width, opacity).child(self.session_panel(width, cx).shadow(shadow))
    }

    /// The panel's surface and sections. It scrolls where its sections are
    /// taller than its frame.
    fn session_panel(&self, width: f32, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        use super::session_sections::SCROLLER;
        let theme = cx.theme();
        let p = theme.palette;
        let (handle, bar) = super::tool_cards::scroller(SCROLLER);
        let bar = bar
            .always(
                &handle,
                theme.scrollbar_thumb(Elevation::L2, false),
                theme.scrollbar_thumb(Elevation::L2, true),
            )
            .top(px(12.0))
            .bottom(px(12.0))
            .right(px(2.0));
        let scrolled = handle.clone();
        div()
            .id("session-panel")
            .occlude()
            .flex()
            .flex_col()
            .min_h_0()
            .rounded(px(dsh_ui_prelude::metrics::radius::LG))
            .bg(p.alias_bg_layer_1)
            .child(
                div()
                    .id(SCROLLER)
                    .min_h_0()
                    .overflow_hidden()
                    .track_scroll(&handle)
                    .on_scroll_wheel(move |event, window, cx| {
                        super::wheel::scroll(SCROLLER, &scrolled, event, window, cx);
                    })
                    .child(self.session_sections(width, cx)),
            )
            .child(bar)
    }

    /// The change requests of the open chat, and how many there are.
    pub(super) fn change_requests_section(&self, cx: &App) -> Option<(String, AnyElement)> {
        let panel = self.session_forge.as_ref()?;
        let known = panel.read(cx);
        let state = known.state.as_ref().filter(|_| self.turn.session.as_ref() == Some(&known.session))?;
        if !super::forge_panel::model::section_visible(state) {
            return None;
        }
        let count = state.change_requests.len();
        let count = if count > 0 { count.to_string() } else { String::new() };
        Some((count, panel.clone().into_any_element()))
    }

    /// Folders of the open chat and its branch, or `None` without either.
    pub(super) fn environment_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(folders) = self.workspace_environment_rows(cx) {
            return Some(div().flex().flex_col().child(folders)
                .children(self.forge_environment_rows(cx)).into_any_element());
        }
        let p = cx.theme().palette;
        let folder = self.turn.session.as_deref().and_then(|id| {
            let projections = self.turn.projections.borrow();
            let created_in = self.sessions.cwd_of(id);
            let workspace_path = self
                .workspaces
                .iter()
                .find(|workspace| workspace.session_ids.iter().any(|session| session == id))
                .map(|workspace| workspace.path.as_str());
            let path = resolve_project_path(
                WorkingDirectoryProjection::Known(projections.working_directory.as_deref()),
                created_in.as_deref(),
                workspace_path,
            )?;
            let shown = abbreviate_home_path(path, self.host_home.as_deref());
            let (directory, name) = path_parts_of(&shown);
            Some((
                name,
                project_parent(&directory),
                shown.clone(),
                path.to_owned(),
            ))
        });
        let rows = self.forge_environment_rows(cx);
        if folder.is_none() && rows.is_empty() {
            return None;
        }
        let section = div().flex().flex_col()
            .when_some(folder, |section, (name, parent, shown, path)| {
                let label = format!("{}\n{shown}", cx.t("sessionPanel", "project.label"));
                let target = super::object_menu::Object::Directory(path);
                let hover = p.alias_interactive_bg_hover;
                section
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .min_w_0()
                            .gap(px(8.0))
                            .h(px(28.0))
                            .px(px(6.0))
                            .rounded(px(dsh_ui_prelude::metrics::radius::SM))
                            .relative()
                            .group("session-project")
                            .hover(move |row| row.bg(hover))
                            .child(hint("session-project", label, Side::Left).delay(500))
                            .on_mouse_down(
                                gpui::MouseButton::Right,
                                super::object_menu::trigger(target.clone()),
                            )
                            .text_size(px(13.0))
                            .child(icon("folder-close").size(16.0).color(p.alias_label_primary))
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .flex_wrap()
                                    .items_baseline()
                                    .min_w_0()
                                    .h(px(20.0))
                                    .overflow_hidden()
                                    .line_height(px(20.0))
                                    .child(
                                        div()
                                            .max_w_full()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(p.alias_label_primary)
                                            .child(name),
                                    )
                                    .when(!parent.is_empty(), |folder| {
                                        folder.child(
                                            div()
                                                .flex_1()
                                                .min_w(px(65.0))
                                                .truncate()
                                                .text_color(p.alias_label_tertiary)
                                                .child(format!(" · {parent}")),
                                        )
                                    }),
                            )
                            .child(
                                dsh_ui_prelude::touch::reveal(
                                    div()
                                        .id("session-project-more")
                                        .flex()
                                        .flex_none()
                                        .items_center()
                                        .justify_center()
                                        .size(px(16.0))
                                        .hit_slop(dsh_ui_prelude::touch::slop(16.0), dsh_ui_prelude::touch::slop(16.0))
                                        .cursor_pointer(),
                                    "session-project",
                                )
                                    .on_click(move |event, _, cx| {
                                        super::object_menu::open_at(
                                            target.clone(),
                                            // Below the 24px button.
                                            event.position() + gpui::point(px(0.0), px(12.0)),
                                            cx,
                                        );
                                    })
                                    .child(
                                        icon("ellipsis-outline")
                                            .size(16.0)
                                            .color(p.alias_label_tertiary),
                                    ),
                            ),
                    )
            })
            .children(rows);
        Some(section.into_any_element())
    }

    /// The forge rows of `conversation.session.panel.environment.row`: the
    /// checkout, the local changes and the stopped connection, after the
    /// project row exactly as the oracle orders them (0, 20, 30, 40).
    fn forge_environment_rows(&self, cx: &App) -> Vec<AnyElement> {
        let Some(entity) = self.session_forge.clone() else {
            return Vec::new();
        };
        let locale = cx.global::<Catalog>().locale();
        let copy = super::forge_panel::ForgeCopy::new(locale);
        let mut rows = {
            let panel = entity.read(cx);
            super::forge_panel::session_environment_rows(
                panel.state.as_ref(),
                copy,
                panel.disconnected,
                self.host_home.as_deref(),
            )
        };
        // A connection that parts of the bundle keep from opening is no fault.
        if !self.forge_off.is_empty()
            && let Some(row) = rows.iter_mut().find(|row| row.retry)
        {
            row.text = super::forge_parts::copy(locale).title.into();
            row.note = Some(super::forge_parts::names(&self.forge_off, locale).to_string());
            row.warning = false;
        }
        rows.into_iter()
            .map(|row| self.forge_environment_row(entity.clone(), row, copy, cx))
            .collect()
    }

    /// One forge environment row in the Session panel's row frame.
    fn forge_environment_row(
        &self,
        entity: Entity<super::forge_panel::ForgePanel>,
        row: super::forge_panel::EnvironmentRow,
        copy: super::forge_panel::ForgeCopy,
        cx: &App,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let (additions, deletions) = (row.additions, row.deletions);
        let count = |text: String, color: gpui::Rgba| {
            div()
                .flex_none()
                .text_size(px(11.0))
                .line_height(px(18.0))
                .text_color(color)
                .child(text)
        };
        let action = if row.restore {
            use dsh_client_ui_primitives::units::u131b::controls::{StateDotState, StateDotAppearance, state_dot};
            let restore = entity.downgrade();
            let busy = entity.read(cx).restoring();
            Some(
                button(
                    "forge-restore",
                    copy.t("checkout.restore"),
                    ButtonVariant::Outline,
                    ButtonSize::Sm,
                    busy.then(|| state_dot(StateDotState::Ongoing, Some(14.0), StateDotAppearance::Dot,
                        super::motion::reduced(), "forge-restoring", cx)),
                    busy,
                    Some(std::rc::Rc::new(
                        move |_: &mut Window, cx: &mut App| {
                            let _ = restore.update(cx, |panel, cx| panel.restore_worktree(cx));
                        },
                    ) as std::rc::Rc<dyn Fn(&mut Window, &mut App)>),
                    cx,
                )
                .flex_none(),
            )
        } else if row.retry {
            let retry = entity.downgrade();
            let off = !self.forge_off.is_empty();
            Some(
                button(
                    "forge-retry",
                    if off {
                        super::forge_parts::copy(cx.global::<Catalog>().locale()).turn_on.into()
                    } else {
                        copy.t("retry")
                    },
                    ButtonVariant::Outline,
                    ButtonSize::Sm,
                    None,
                    off && self.forge_turning_on,
                    Some(std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                        let _ = retry.update(cx, |panel, cx| {
                            if off {
                                cx.emit(super::forge_panel::ForgeEvent::TurnOn);
                            } else {
                                panel.reconnect(cx);
                            }
                        });
                    }) as std::rc::Rc<dyn Fn(&mut Window, &mut App)>),
                    cx,
                )
                .flex_none(),
            )
        } else {
            None
        };
        use super::object_menu::{self, Object};
        let local = row.key == "forge-local";
        let ink = if row.warning { p.alias_state_warn_primary } else { p.alias_label_primary };
        let local_key = format!("forge-local:{}", entity.read(cx).session);
        let mark = if local {
            let moves = entity.read(cx).local_mark.with_press(&local_key);
            super::live_mark::live_mark(&local_key, row.glyph, moves, 16.0, ink.into()).into_any_element()
        } else {
            icon(row.glyph).size(16.0).color(ink).into_any_element()
        };
        let mut row_frame = div()
            .id(row.key).group(row.key).relative()
            .flex().items_center().min_w_0()
            .gap(px(8.0)).min_h(px(28.0)).px(px(6.0))
            .rounded(px(dsh_ui_prelude::metrics::radius::SM))
            .text_size(px(13.0)).line_height(px(20.0))
            .child(mark);
        let mut lines = div().flex_1().min_w_0().text_color(ink)
            .child(div().when(!row.retry, |title| title.truncate()).child(row.text));
        if row.retry {
            lines = lines.child(div().text_size(px(12.0)).line_height(px(18.0))
                .text_color(p.alias_label_tertiary).children(row.note.clone()));
        }
        row_frame = row_frame.child(lines);
        if !row.retry && let Some(note) = row.note {
            row_frame = row_frame.child(div().max_w(px(120.0)).truncate()
                .text_size(px(12.0)).line_height(px(18.0))
                .text_color(if row.warning { ink } else { p.alias_label_tertiary }).child(note));
        }
        let mut more = None;
        if let Some((path, label)) = row.directory {
            let target = Object::Directory(path);
            row_frame = row_frame.on_mouse_down(MouseButton::Right, object_menu::trigger(target.clone()));
            if let Some(tooltip) = row.tooltip {
                row_frame = row_frame.child(hint("forge-checkout-path", tooltip, Side::Left).delay(500));
            }
            if !row.restore { more = Some(("forge-checkout-more", label, target)); }
        } else if let Some(reason) = row.tooltip {
            let owner = entity.downgrade();
            let message = reason.clone();
            row_frame = row_frame.child(div().id("forge-reason").relative().flex().flex_none()
                .items_center().justify_center().size(px(24.0)).cursor_pointer()
                .child(icon("info-outline").size(16.0).color(p.alias_label_secondary))
                .child(hint("forge-reason", reason, Side::Bottom).title(copy.t("reason.show"))
                    .delay(500).align_end().max_width(320.0))
                .on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |panel, cx| panel.report(message.clone(), false, None, cx));
                }));
        } else if local {
            let owner = entity.downgrade();
            if let Some(diff) = entity.read(cx).state.as_ref().and_then(|s| s.local.as_ref()) {
                let summary = copy.t_with("changes.local.viewAria", &[
                    ("count", &diff.files.len().to_string()),
                    ("added", &additions.unwrap_or_default().to_string()),
                    ("deleted", &deletions.unwrap_or_default().to_string()),
                ]);
                row_frame = row_frame.child(hint("forge-local-summary", summary, Side::Left).delay(500));
            }
            row_frame = row_frame.cursor_pointer().debug_selector(|| "forge-local".to_string())
                .on_click(move |_, _, cx| {
                    super::live_mark::press(&local_key);
                    let _ = owner.update(cx, |panel, cx| {
                        panel.local_action(false, cx);
                        cx.notify();
                    });
                });
            more = Some(("forge-local-more", copy.t("changes.local.actions"),
                Object::LocalChanges(entity.read(cx).session.clone())));
        }
        if let Some(added) = additions {
            row_frame = row_frame.child(count(
                format!("+{added}"),
                p.alias_state_success_primary,
            ));
        }
        if let Some(removed) = deletions {
            row_frame = row_frame.child(count(
                format!("\u{2212}{removed}"),
                p.alias_state_error_primary,
            ));
        }
        if let Some(action) = action {
            row_frame = row_frame.child(action);
        }
        if let Some((id, label, target)) = more {
            row_frame = row_frame.hover(move |s| s.bg(p.alias_interactive_bg_hover))
                .child(dsh_ui_prelude::touch::reveal(div().id(id), row.key).debug_selector(move || id.to_string())
                    .relative().flex().flex_none().items_center().justify_center()
                    .size(px(16.0)).cursor_pointer()
                    .hit_slop(dsh_ui_prelude::touch::slop(16.0), dsh_ui_prelude::touch::slop(16.0))
                    .child(icon("ellipsis-outline").size(16.0).color(p.alias_label_tertiary))
                    .child(hint(id, label, Side::Left).delay(500))
                    .on_click(move |event, _, cx| {
                        cx.stop_propagation();
                        if !super::press::closed_by(id, event) {
                            object_menu::open_at(target.clone(), event.position() + gpui::point(px(0.0), px(12.0)), cx);
                        }
                    }));
        }
        row_frame.into_any_element()
    }

    /// Keep one forge follow stream for the shown Session.
    pub(super) fn sync_session_forge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.forge_enabled != Some(true) {
            // Until the bundles are listed, a restored changes tab may follow.
            let of = self.session_forge.as_ref().map(|panel| &panel.read(cx).session);
            if self.forge_enabled.is_some() || of != self.turn.session.as_ref() {
                self.session_forge = None;
            }
            return;
        }
        self.prepare_worktree_session(window, cx);
        match self.turn.session.clone() {
            Some(session) => {
                self.forge_follower(session, window, cx);
            }
            None => self.session_forge = None,
        }
    }

    /// The follower of one Session's forge state. The shown Session has one,
    /// which its header and its changes tabs share.
    pub(super) fn forge_follower(
        &mut self,
        session: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<super::forge_panel::ForgePanel> {
        if let Some(panel) = &self.session_forge
            && panel.read(cx).session == session
        {
            return panel.clone();
        }
        let shown = self.turn.session.as_ref() == Some(&session);
        let panel = cx.new(|cx| super::forge_panel::ForgePanel::watch(session, cx));
        self.follow_changes(&panel, window, cx);
        if shown {
            cx.observe(&panel, |_, _, cx| cx.notify()).detach();
            self.session_forge = Some(panel.clone());
            self.reset_worktree();
        }
        panel
    }

    fn run_header_item(&mut self, item: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if item == "manage-shares" {
            self.load_shares(cx);
            return;
        }
        self.set_header_menu(None);
        match item {
            "copy" => self.copy_markdown(window, cx),
            "download" => self.download_session_log(window, cx),
            "feedback" => self.open_feedback(window, cx),
            "plugins" => self.open_panel(super::pages::Panel::Plugins, window, cx),
            "create-plugin" => self.create_plugin("createPrompt.conversation", window, cx),
            "delete" => {
                if let Some(session) = self.turn.session.clone() {
                    let name = self
                        .sessions
                        .title_of(&session)
                        .unwrap_or_else(|| cx.t(dsh_ui_prelude::locale::ns::WORKSPACE, "session.untitled"));
                    self.open_dialog(
                        super::session_menu::DialogTarget::DeleteSession {
                            id: session.into(),
                            name,
                        },
                        None,
                        window,
                        cx,
                    );
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// The open header popover anchored under its button.
    pub(super) fn header_popover(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.header_menu.is_some() && crate::platform::date_now() < self.header_menu_ready_at {
            window.request_motion_frame();
            crate::diagnostics::set_header_menu_frame("prepare", 0.0);
            return None;
        }
        let menu = self
            .header_menu
            .as_ref()
            .filter(|menu| **menu != HeaderMenu::Panel);
        let phase = match menu {
            Some(HeaderMenu::More) => "open",
            Some(HeaderMenu::Views) => "views",
            Some(HeaderMenu::Session(..)) => "session",
            Some(HeaderMenu::Workspace(..)) => "workspace",
            _ => "closed",
        };
        crate::diagnostics::set_header_menu_frame(phase, f32::from(u8::from(menu.is_some())));
        self.header_popover_surface(menu?.clone(), window, cx)
    }

    fn header_popover_surface(
        &self,
        menu: HeaderMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let owner = cx.weak_entity();
        let apps = match (&menu, &self.turn.session) {
            (HeaderMenu::More, Some(session)) => {
                self.session_apps_row(session, window, cx)
            }
            _ => None,
        };
        let item = |id: &'static str, glyph: &'static str, label: SharedString| {
            let owner = owner.clone();
            let enabled = !self.exports.busy(id, self.turn.session.as_deref());
            let tone = enabled.then_some(super::menu::Tone::Normal);
            super::menu::row(id, glyph, label, Vec::new(), tone, cx).when(enabled, |row| {
                row.on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |hero, cx| hero.run_header_item(id, window, cx));
                })
            })
        };
        let delete = self.turn.session.as_ref().map(|_| {
            let owner = owner.clone();
            super::menu::row(
                "delete-session",
                "trash-outline",
                super::session_menu::local_copy(super::session_menu::DELETE_SESSION, cx),
                Vec::new(),
                Some(super::menu::Tone::Danger),
                cx,
            )
            .on_click(move |_, window, cx| {
                let _ = owner.update(cx, |hero, cx| hero.run_header_item("delete", window, cx));
            })
        });
        let surface = || {
            super::menu::surface(cx)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let separator = || super::menu::separator(cx);
        let apps = apps.map(|row| div().child(separator()).child(row));
        let width = f32::from(window.viewport_size().width) - super::RIGHT_WIDTH.get();
        let of_row = matches!(menu, HeaderMenu::Session(..) | HeaderMenu::Workspace(..));
        let (body, position, corner, id) = match menu {
            HeaderMenu::More if self.shares.open => (
                surface()
                    .w(px((f32::from(window.viewport_size().width) - 24.0).clamp(144.0, 360.0)))
                    .child(self.share_manager((f32::from(window.viewport_size().height) - 72.0).max(100.0), cx)),
                gpui::point(px(width - 12.0), px(43.0)),
                gpui::Corner::TopRight,
                "header-shares-motion",
            ),
            HeaderMenu::More => (
                surface()
                    .child(item(
                        "copy",
                        "copy-outline",
                        session_log_text(cx, "menu.copyMarkdown"),
                    ))
                    .child(item(
                        "download",
                        "download-outline",
                        session_log_text(cx, "menu.download"),
                    ))
                    .children(apps)
                    .child(separator())
                    .child(item(
                        "feedback",
                        "paper-plane-outline",
                        session_log_text(cx, "menu.feedback"),
                    ))
                    .children(delete.map(|row| div().child(separator()).child(row)))
                    .when(self.shares.offered, |menu| {
                        menu.child(separator()).child(item(
                            "manage-shares",
                            "share-outline",
                            liveshare::title(cx),
                        ))
                    }),
                gpui::point(px(width - 12.0), px(43.0)),
                gpui::Corner::TopRight,
                "header-more-motion",
            ),
            HeaderMenu::Panel => return None,
            HeaderMenu::Views => (
                surface()
                    .child(item(
                        "plugins",
                        "plugin-pinwheel-outline",
                        cx.t("entryCustomization", "install"),
                    ))
                    .child(item(
                        "create-plugin",
                        "plus-outline",
                        cx.t("entryCustomization", "create"),
                    )),
                gpui::point(px(super::SIDEBAR_WIDTH.get() + 172.0), px(72.0)),
                gpui::Corner::TopLeft,
                "header-views-motion",
            ),
            HeaderMenu::Session(session, position) => (
                self.session_menu_content(session, window, cx),
                position,
                gpui::Corner::TopLeft,
                "session-menu-motion",
            ),
            HeaderMenu::Workspace(workspace, position) => (
                self.workspace_menu_content(workspace, cx)?,
                position,
                gpui::Corner::TopLeft,
                "workspace-menu-motion",
            ),
        };
        let dismiss = cx.weak_entity();
        if of_row && dsh_ui_prelude::touch::is() {
            let key = format!("{id}-{}", self.header_menu_occurrence);
            let body = body.capture_any_mouse_down({
                let hero = dismiss.clone();
                move |_, _, cx| {
                    let ready = hero.read_with(cx, |hero, _| hero.header_menu_ready_at);
                    if ready.is_ok_and(|ready| crate::platform::date_now() < ready + DOUBLE_TAP_MS) {
                        cx.stop_propagation();
                    }
                }
            });
            return Some(finger_menu(key, body, position, dismiss, window));
        }
        Some(
            gpui::deferred(
                gpui::anchored()
                    .anchor(corner)
                    .position(position)
                    .snap_to_window_with_margin(px(8.0))
                    .child({
                        let body = body.occlude().on_mouse_down_out(move |event, _, cx| {
                            if crate::diagnostics::header_menu_trigger_contains(&event.position)
                                || crate::diagnostics::session_panel_toggle_contains(
                                    &event.position,
                                )
                            {
                                return;
                            }
                            // A right press goes on to open the menu under it.
                            if event.button != MouseButton::Right {
                                super::press::dismissed(ROW_MENU, event.position);
                            }
                            let _ = dismiss.update(cx, |hero, cx| {
                                if hero.session_apps.contains(&event.position) {
                                    return;
                                }
                                hero.dismissed_row = hero.header_menu.clone();
                                hero.set_header_menu(None);
                                cx.notify();
                            });
                        });
                        super::motion::menu(format!("{id}-{}", self.header_menu_occurrence), body)
                    }),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

/// The menu of a sidebar row for a finger. It scrolls where the window is too
/// low for it, and a tap beside it only closes it.
fn finger_menu(
    key: String,
    card: gpui::Div,
    position: gpui::Point<gpui::Pixels>,
    hero: gpui::WeakEntity<Hero>,
    window: &Window,
) -> AnyElement {
    const MARGIN: f32 = 8.0;
    let room = window.viewport_size();
    // On the side of the row with more room, so that the row stays in view.
    let (corner, position) = if position.y > room.height / 2.0 {
        let row = px(dsh_ui_prelude::touch::ROW + 2.0 * 4.0);
        (gpui::Corner::BottomLeft, position - gpui::point(px(0.0), row))
    } else {
        (gpui::Corner::TopLeft, position)
    };
    let close = move |_: &gpui::MouseDownEvent, _: &mut Window, cx: &mut App| {
        cx.stop_propagation();
        let _ = hero.update(cx, |hero, cx| {
            hero.close_row_menu();
            cx.notify();
        });
    };
    gpui::deferred(
        div()
            .child(
                gpui::anchored().position(gpui::Point::default()).child(
                    div()
                        .id("row-menu-cover")
                        .w(room.width)
                        .h(room.height)
                        .occlude()
                        .on_mouse_down(MouseButton::Left, close.clone())
                        .on_mouse_down(MouseButton::Right, close),
                ),
            )
            .child(
                gpui::anchored().anchor(corner).position(position).snap_to_window_with_margin(px(MARGIN)).child(
                    super::motion::menu(
                        key,
                        card.id("row-menu")
                            .debug_selector(|| "row-menu".into())
                            .occlude()
                            .max_w((room.width - px(2.0 * MARGIN)).min(px(360.0)))
                            .max_h(room.height - px(2.0 * MARGIN))
                            .overflow_y_scroll(),
                    ),
                ),
            ),
    )
    .with_priority(2)
    .into_any_element()
}

#[cfg(test)]
mod finger_tests {
    use super::*;

    #[gpui::test]
    fn a_rows_menu_stays_in_a_small_window_and_a_tap_beside_it_closes_it(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        // The page itself says at its start what points at it.
        dsh_ui_prelude::touch::set(true);
        // Upright, and lying on its side with less room than the rows need.
        for (width, height) in [(320.0, 568.0), (568.0, 260.0)] {
            cx.simulate_resize(gpui::size(px(width), px(height)));
            cx.update(|window, cx| {
                hero.update(cx, |hero, cx| {
                    let at = gpui::point(px(280.0), px(height - 40.0));
                    hero.open_row_menu(HeaderMenu::Session("a".into(), at), window);
                    // Without the moment it takes to get ready.
                    hero.header_menu_ready_at = 0.0;
                    cx.notify();
                })
            });
            cx.run_until_parked();
            let menu = cx.debug_bounds("row-menu").expect("the menu is open");
            assert!(menu.left() >= px(8.0) && menu.right() <= px(width - 8.0), "{menu:?}");
            assert!(menu.top() >= px(8.0) && menu.bottom() <= px(height - 8.0), "{menu:?}");
            // Seven rows of 40.
            assert!(menu.size.height > px(280.0) || height < 300.0, "{menu:?}");
            cx.simulate_click(gpui::point(px(4.0), px(4.0)), gpui::Modifiers::default());
            cx.run_until_parked();
            assert!(hero.read_with(cx, |hero, _| hero.header_menu.is_none()), "a tap beside it closes it");
        }
        dsh_ui_prelude::touch::set(false);
    }

    #[gpui::test]
    fn the_second_of_two_taps_does_not_choose_from_a_rows_menu(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        dsh_ui_prelude::touch::set(true);
        cx.simulate_resize(gpui::size(px(402.0), px(714.0)));
        cx.update(|window, cx| {
            hero.update(cx, |hero, cx| {
                let at = gpui::point(px(280.0), px(100.0));
                hero.open_row_menu(HeaderMenu::Session("a".into(), at), window);
                hero.header_menu_ready_at = 0.0;
                cx.notify();
            })
        });
        cx.run_until_parked();
        // Its second row, "Rename".
        let menu = cx.debug_bounds("row-menu").expect("the menu is open");
        let rename = menu.origin + gpui::point(px(60.0), px(68.0));
        // As if it had come up just now.
        hero.update(cx, |hero, _| hero.header_menu_ready_at = crate::platform::date_now());
        cx.simulate_click(rename, gpui::Modifiers::default());
        assert!(hero.read_with(cx, |hero, _| hero.header_menu.is_some()), "too early to be meant");
        hero.update(cx, |hero, _| hero.header_menu_ready_at = 0.0);
        cx.simulate_click(rename, gpui::Modifiers::default());
        assert!(hero.read_with(cx, |hero, _| hero.header_menu.is_none()), "the row works after that");
        dsh_ui_prelude::touch::set(false);
    }
}
