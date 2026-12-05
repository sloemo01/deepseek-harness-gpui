//! Conversation header popovers: the session `…` menu, the session panel's
//! Environment popover and the view-tab overflow menu.

use dsh_client_ui_primitives::units::u131a::MENU_TRANSITION_MS;
use dsh_client_ui_session_panel::units::u126b::rows::{
    WorkingDirectoryProjection, abbreviate_home_path, path_parts_of, project_parent,
    resolve_project_path,
};
use dsh_session_query_session_log_export::units::u030b::{
    format_session_markdown, serialize_session_log, session_log_zip_entries,
    session_log_zip_filename, write_zip,
};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::{ActiveTheme, Elevation, Locale, Localize, icon, locale::Catalog};
use gpui::{
    AnyElement, App, ClipboardItem, Context, MouseButton, SharedString, Window, div, prelude::*, px,
};
use wasm_bindgen::JsCast;

use super::{Hero, composer::SCROLL_GUTTER};

/// The active popover or context menu.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum HeaderMenu {
    More,
    Panel,
    Views,
    Session(SharedString, gpui::Point<gpui::Pixels>),
    Workspace(SharedString, gpui::Point<gpui::Pixels>),
}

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

/// `session-log-download` copy, generated from the oracle dictionary in
/// `packages/session-query/session-log-export/src/client/locales.ts`; this
/// namespace is not part of the shared client catalog.
const SESSION_LOG_COPY: &[(Locale, &str, &str)] = &[
    (Locale::Zh, "menu.copyMarkdown", "复制会话为 Markdown"),
    (Locale::Zh, "menu.download", "下载 Session 日志"),
    (Locale::Zh, "menu.feedback", "反馈"),
    (Locale::Zh, "toast.copied", "Session 已复制为 Markdown"),
    (Locale::Zh, "dialog.errorTitle", "Session 导出失败"),
    (Locale::En, "menu.copyMarkdown", "Copy Session as Markdown"),
    (Locale::En, "menu.download", "Download session log"),
    (Locale::En, "menu.feedback", "Feedback"),
    (Locale::En, "toast.copied", "Session copied as Markdown."),
    (Locale::En, "dialog.errorTitle", "Session export failed"),
    (
        Locale::Ja,
        "menu.copyMarkdown",
        "セッションを Markdown としてコピー",
    ),
    (Locale::Ja, "menu.download", "セッションログをダウンロード"),
    (Locale::Ja, "menu.feedback", "フィードバック"),
    (
        Locale::Ja,
        "toast.copied",
        "セッションを Markdown としてコピーしました",
    ),
    (
        Locale::Ja,
        "dialog.errorTitle",
        "セッションのエクスポートに失敗しました",
    ),
    (
        Locale::Es,
        "menu.copyMarkdown",
        "Copiar sesión como Markdown",
    ),
    (Locale::Es, "menu.download", "Descargar registro de sesión"),
    (Locale::Es, "menu.feedback", "Comentarios"),
    (Locale::Es, "toast.copied", "Sesión copiada como Markdown."),
    (
        Locale::Es,
        "dialog.errorTitle",
        "Error al exportar la sesión",
    ),
    (
        Locale::Fr,
        "menu.copyMarkdown",
        "Copier la session sous Markdown",
    ),
    (
        Locale::Fr,
        "menu.download",
        "Télécharger le journal de session",
    ),
    (Locale::Fr, "menu.feedback", "Commentaires"),
    (
        Locale::Fr,
        "toast.copied",
        "Session copiée sous le nom Markdown.",
    ),
    (
        Locale::De,
        "menu.copyMarkdown",
        "Kopieren Sie die Sitzung als Markdown",
    ),
    (
        Locale::De,
        "menu.download",
        "Sitzungsprotokoll herunterladen",
    ),
    (Locale::De, "menu.feedback", "Rückmeldung"),
    (Locale::De, "toast.copied", "Sitzung als Markdown kopiert."),
    (
        Locale::De,
        "dialog.errorTitle",
        "Der Sitzungsexport ist fehlgeschlagen",
    ),
    (
        Locale::Ru,
        "menu.copyMarkdown",
        "Скопировать сеанс как Markdown",
    ),
    (Locale::Ru, "menu.download", "Скачать журнал сеанса"),
    (Locale::Ru, "menu.feedback", "Обратная связь"),
    (
        Locale::Ru,
        "toast.copied",
        "Сессия скопирована как Markdown.",
    ),
    (Locale::Ru, "dialog.errorTitle", "Экспорт сеанса не удался"),
    (
        Locale::Pt,
        "menu.copyMarkdown",
        "Copiar sessão como Markdown",
    ),
    (Locale::Pt, "menu.download", "Baixar registro da sessão"),
    (Locale::Pt, "menu.feedback", "Comentários"),
    (Locale::Pt, "toast.copied", "Sessão copiada como Markdown."),
    (
        Locale::Pt,
        "dialog.errorTitle",
        "Falha na exportação da sessão",
    ),
];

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
        .right(px(SCROLL_GUTTER + 8.0 * opacity))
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
        cx.notify();
    }

    pub(super) fn set_header_menu(&mut self, next: Option<HeaderMenu>) {
        if self.header_menu.is_none() && next.is_none() {
            return;
        }
        let now = crate::platform::date_now();
        let previous = self
            .header_menu
            .take()
            .filter(|_| now >= self.header_menu_ready_at)
            .or_else(|| {
                self.header_menu_exit
                    .take()
                    .and_then(|(menu, start, duration)| (now < start + duration).then_some(menu))
            });
        self.header_menu_exit = previous
            .filter(|menu| *menu != HeaderMenu::Panel)
            .filter(|_| !super::motion::reduced())
            .map(|menu| {
                (
                    menu,
                    now,
                    if next.is_some() {
                        MENU_TRANSITION_MS.replace
                    } else {
                        MENU_TRANSITION_MS.dismiss
                    } as f64,
                )
            });
        if next.is_some() {
            self.header_menu_occurrence += 1;
        }
        self.header_menu_ready_at = now
            + if next.as_ref().is_some_and(HeaderMenu::contextual) {
                MENU_TRANSITION_MS.prepare as f64
            } else {
                0.0
            };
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
        if self.turn.session.is_none() || self.trajectory.is_some() || self.embedded() {
            return None;
        }
        let column = self.column_width(window);
        let viewport = column - SCROLL_GUTTER;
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
            window.request_animation_frame();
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
            window.request_animation_frame();
        } else {
            self.session_panel_overlay_motion = None;
        }
        if !open && !moving {
            return None;
        }
        let theme = cx.theme();
        let prominent = theme.elevation_prominent(theme.palette.alias_border_l4);
        let width = (self.column_width(window) - SCROLL_GUTTER - 16.0).clamp(0.0, 280.0);
        let mut panel = self.session_panel(cx).shadow(prominent);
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
        panel_frame(width, opacity).child(self.session_panel(cx).shadow(shadow))
    }

    /// The panel's surface and sections. It scrolls where its sections are
    /// taller than its frame.
    fn session_panel(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        const SCROLLER: &str = "session-panel";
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
                    .child(
                        div()
                            .flex_none()
                            .px(px(8.0))
                            .py(px(6.0))
                            .child(self.environment_section(cx))
                            .children(self.subagents_section(cx))
                            .children(self.team_section(cx))
                            .children(self.jobs_section())
                            .children(plugin_panel_sections()),
                    ),
            )
            .child(bar)
    }

    fn environment_section(&self, cx: &App) -> impl IntoElement {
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
        div().flex().flex_col().pt(px(4.0)).pb(px(6.0)).when_some(
            folder,
            |section, (name, parent, shown, path)| {
                let label = format!("{}\n{shown}", cx.t("sessionPanel", "project.label"));
                let target = super::object_menu::Object::Directory(path);
                let hover = p.alias_interactive_bg_hover;
                section
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(24.0))
                            .px(px(6.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(p.alias_label_secondary)
                            .child(cx.t("sessionPanel", "section.environment")),
                    )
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
                                div()
                                    .id("session-project-more")
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .size(px(16.0))
                                    .cursor_pointer()
                                    .opacity(0.0)
                                    .group_hover("session-project", |more| more.opacity(1.0))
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
            },
        )
    }

    /// Copy the oracle Session Markdown of the stored log.
    fn copy_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let copied = session_log_text(cx, "toast.copied");
        let failed = session_log_text(cx, "dialog.errorTitle");
        cx.spawn_in(window, async move |owner, cx| {
            let result = export_log(&session).await;
            let _ = owner.update_in(cx, |hero, window, cx| match result {
                Ok(log) => {
                    let markdown = format_session_markdown(&log.events, None);
                    cx.write_to_clipboard(ClipboardItem::new_string(markdown));
                    hero.show_success_toast(copied, window, cx);
                }
                Err(error) => {
                    log::warn!("session/exportLog: {error}");
                    hero.show_warning_toast(failed, window, cx);
                }
            });
        })
        .detach();
    }

    /// Download the `session.v2.jsonl` ZIP built from the stored log.
    pub(super) fn download_session_log(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let failed = session_log_text(cx, "dialog.errorTitle");
        cx.spawn_in(window, async move |owner, cx| {
            let result = match export_log(&session).await {
                Ok(log) => download(&session, &log),
                Err(error) => Err(error),
            };
            if let Err(error) = result {
                log::warn!("session export: {error}");
                let _ = owner.update_in(cx, |hero, window, cx| hero.show_toast(failed, window, cx));
            }
        })
        .detach();
    }

    fn run_header_item(&mut self, item: &'static str, window: &mut Window, cx: &mut Context<Self>) {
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
        let exiting = self
            .header_menu_exit
            .as_ref()
            .and_then(|(menu, start, duration)| {
                let t = ((crate::platform::date_now() - start) / duration).clamp(0.0, 1.0) as f32;
                (t < 1.0 && !super::motion::reduced())
                    .then(|| (menu.clone(), super::motion::menu_exit_opacity(t)))
            });
        if let Some((menu, opacity)) = exiting {
            window.request_animation_frame();
            crate::diagnostics::set_header_menu_frame("exit", opacity);
            return self.header_popover_surface(menu, Some(opacity), window, cx);
        }
        self.header_menu_exit = None;
        if self.header_menu.is_some() && crate::platform::date_now() < self.header_menu_ready_at {
            window.request_animation_frame();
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
        self.header_popover_surface(menu?.clone(), None, window, cx)
    }

    fn header_popover_surface(
        &self,
        menu: HeaderMenu,
        exiting: Option<f32>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let owner = cx.weak_entity();
        let apps = match (&menu, &self.turn.session) {
            (HeaderMenu::More, Some(session)) => {
                self.session_apps_row(session, exiting.is_none(), window, cx)
            }
            _ => None,
        };
        let item = |id: &'static str, glyph: &'static str, label: SharedString| {
            let owner = owner.clone();
            let tone = Some(super::menu::Tone::Normal);
            super::menu::row(id, glyph, label, Vec::new(), tone, cx).when(
                exiting.is_none(),
                |row| {
                    row.on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |hero, cx| hero.run_header_item(id, window, cx));
                    })
                },
            )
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
            .when(exiting.is_none(), |row| {
                row.on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |hero, cx| hero.run_header_item("delete", window, cx));
                })
            })
        });
        let surface = || {
            super::menu::surface(cx).when(exiting.is_none(), |surface| {
                surface.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            })
        };
        let separator = || super::menu::separator(cx);
        let apps = apps.map(|row| div().child(separator()).child(row));
        let width = f32::from(window.viewport_size().width) - super::RIGHT_WIDTH.get();
        let (body, position, corner, id) = match menu {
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
                    .children(delete.map(|row| div().child(separator()).child(row))),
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
                self.session_menu_content(session, exiting.is_none(), window, cx),
                position,
                gpui::Corner::TopLeft,
                "session-menu-motion",
            ),
            HeaderMenu::Workspace(workspace, position) => (
                self.workspace_menu_content(workspace, exiting.is_none(), cx)?,
                position,
                gpui::Corner::TopLeft,
                "workspace-menu-motion",
            ),
        };
        let dismiss = cx.weak_entity();
        Some(
            gpui::deferred(
                gpui::anchored()
                    .anchor(corner)
                    .position(position)
                    .snap_to_window_with_margin(px(8.0))
                    .child(if let Some(opacity) = exiting {
                        body.opacity(opacity).into_any_element()
                    } else {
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
                        super::motion::menu_enter((id, self.header_menu_occurrence), body)
                    }),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

/// Stored header and events from `session/exportLog`.
#[derive(serde::Deserialize)]
struct ExportedLog {
    header: serde_json::Value,
    events: Vec<serde_json::Value>,
}

async fn export_log(session: &str) -> Result<ExportedLog, String> {
    crate::transport::unary::<ExportedLog>(
        "session/exportLog",
        serde_json::json!({ "sessionId": session }),
    )
    .await
}

/// Zip the log and hand it to the browser as a download.
fn download(session: &str, log: &ExportedLog) -> Result<(), String> {
    let error = |value: wasm_bindgen::JsValue| format!("{value:?}");
    let content = serialize_session_log(&log.header, &log.events);
    let zip = write_zip(&session_log_zip_entries(content, Vec::new()))?;
    let window = web_sys::window().ok_or("no window")?;
    let bytes = js_sys::Uint8Array::from(zip.as_slice());
    let parts = js_sys::Array::of1(&bytes);
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/zip");
    let blob =
        web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(error)?;
    let href =
        web_sys::Url::create_object_url_with_blob(&blob).map_err(|value| format!("{value:?}"))?;
    let document = window.document().ok_or("no document")?;
    let anchor: web_sys::HtmlAnchorElement = document
        .create_element("a")
        .map_err(error)?
        .dyn_into()
        .map_err(|_| "created element is not an anchor".to_owned())?;
    anchor.set_href(&href);
    anchor.set_download(&session_log_zip_filename(session));
    anchor.click();
    web_sys::Url::revoke_object_url(&href).map_err(|value| format!("{value:?}"))?;
    Ok(())
}

/// Third-party `conversation.session.panel.section` entries, in one surface
/// frame sized to their content.
fn plugin_panel_sections() -> Option<AnyElement> {
    const SLOT: &str = "conversation.session.panel.section";
    const SURFACE: &str = "session-panel-sections";
    if !super::plugin_bridge::has_slot(SLOT) {
        return None;
    }
    let height = super::plugin_bridge::measure(SURFACE).map_or(40.0, |(_, height)| height.max(1.0));
    Some(
        div()
            .w_full()
            .h(px(height))
            .child(super::plugin_bridge::surface(
                SURFACE.to_owned(),
                serde_json::json!({ "kind": "slot", "slot": SLOT }).to_string(),
            ))
            .into_any_element(),
    )
}
