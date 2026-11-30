//! Sidebar session row actions: pin, archive, and the row `…` menu.
//!
//! Pin and archive go through the Host workspace RPCs; the workspace feed
//! then republishes `pinnedSessionIds` / `archivedSessionIds`, which the
//! sidebar tree reads. The menu mirrors the oracle order: Pin, Fork, Copy
//! Session ID, then Archive.

use dsh_ui_prelude::{ActiveTheme, Localize, icon, locale::ns};
use gpui::{
    AnyElement, ClipboardItem, Context, MouseButton, SharedString, Window, div, prelude::*, px,
};
use serde_json::json;

use super::Hero;
use crate::transport;

/// Oracle session menu width.
const MENU_WIDTH: f32 = 147.0;

#[derive(Clone, Copy)]
enum MenuAction {
    Pin(bool),
    Fork,
    CopyId,
    Archive,
}

impl Hero {
    pub(super) fn set_pinned(
        &mut self,
        session: String,
        pinned: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let method = if pinned {
            "workspace/pinSession"
        } else {
            "workspace/unpinSession"
        };
        self.workspace_session_call(method, session, window, cx);
    }

    pub(super) fn archive_session(
        &mut self,
        session: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.session.as_deref() == Some(session.as_str()) {
            self.open_session(None, window, cx);
        }
        self.workspace_session_call("workspace/archiveSession", session, window, cx);
    }

    /// The workspace feed publishes the resulting pinned/archived sets.
    fn workspace_session_call(
        &mut self,
        method: &'static str,
        session: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |_, _| {
            if let Err(error) = transport::unary::<serde_json::Value>(
                method,
                json!({ "request": { "sessionId": session } }),
            )
            .await
            {
                log::warn!("{method}: {error}");
            }
        })
        .detach();
    }

    fn run_menu_action(
        &mut self,
        session: SharedString,
        action: MenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sessions.menu = None;
        let session = session.to_string();
        match action {
            MenuAction::Pin(pinned) => self.set_pinned(session, pinned, window, cx),
            MenuAction::Fork => self.fork_session_id(session, None, window, cx),
            MenuAction::CopyId => cx.write_to_clipboard(ClipboardItem::new_string(session)),
            MenuAction::Archive => self.archive_session(session, window, cx),
        }
        cx.notify();
    }

    /// The open row menu, anchored below its `…` button.
    pub(super) fn session_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (session, position) = self.sessions.menu.clone()?;
        let p = cx.theme().palette;
        let pinned = self.sessions.pinned.contains(session.as_ref());
        let owner = cx.weak_entity();
        let item =
            |key: &'static str, glyph: &'static str, label: SharedString, action: MenuAction| {
                let owner = owner.clone();
                let session = session.clone();
                div()
                    .id(key)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(34.0))
                    .px(px(8.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .text_color(p.alias_label_primary)
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(move |_, window, cx| {
                        let session = session.clone();
                        let _ = owner.update(cx, |hero, cx| {
                            hero.run_menu_action(session, action, window, cx)
                        });
                    })
                    .child(icon(glyph).size(14.0).color(p.alias_label_secondary))
                    .child(label)
            };
        let separator = || {
            div()
                .my(px(2.0))
                .mx(px(8.0))
                .h(px(1.0))
                .bg(p.alias_border_l2)
        };
        let menu = div()
            .flex()
            .flex_col()
            .w(px(MENU_WIDTH))
            .p(px(4.0))
            .rounded(px(12.0))
            .bg(p.alias_bg_base)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(item(
                "session-menu-pin",
                if pinned { "pin-fill" } else { "pin-outline" },
                cx.t(
                    ns::WORKSPACE,
                    if pinned {
                        "menu.unpinSession"
                    } else {
                        "menu.pinSession"
                    },
                ),
                MenuAction::Pin(!pinned),
            ))
            .child(item(
                "session-menu-fork",
                "branch-outline",
                cx.t(ns::WORKSPACE, "menu.fork"),
                MenuAction::Fork,
            ))
            .child(separator())
            .child(item(
                "session-menu-copy",
                "copy-outline",
                cx.t(ns::WORKSPACE, "menu.sessionId"),
                MenuAction::CopyId,
            ))
            .child(separator())
            .child(item(
                "session-menu-archive",
                "archive-outline",
                cx.t(ns::WORKSPACE, "menu.archiveSession"),
                MenuAction::Archive,
            ));
        let dismiss = cx.weak_entity();
        Some(
            gpui::deferred(
                div()
                    .id("session-menu-scrim")
                    .absolute()
                    .inset_0()
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        let _ = dismiss.update(cx, |hero, cx| {
                            hero.sessions.menu = None;
                            cx.notify();
                        });
                    })
                    .child(
                        gpui::anchored()
                            .position(gpui::point(position.x - px(12.0), position.y + px(16.0)))
                            .snap_to_window_with_margin(px(8.0))
                            .child(menu),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
