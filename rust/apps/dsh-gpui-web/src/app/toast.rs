//! Shell toast: the oracle's top-centered dark notice with an optional tone
//! icon and inline action links (`Toast` primitive / `workspace.toast`).

use dsh_ui_prelude::{ActiveTheme, Localize, icon, locale::ns};
use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px, rgb};

use super::Hero;
use super::sidebar_view::ArchiveFilter;

/// Default oracle toast hold.
const HOLD_MS: u64 = 2_400;
/// Archive notices hold longer so their undo stays reachable.
const ARCHIVE_HOLD_MS: u64 = 6_000;
/// Oracle toast link color.
const LINK: u32 = 0x7aaaff;

#[derive(Clone)]
pub(super) enum ToastAction {
    Unarchive(SharedString),
    ShowArchived,
}

#[derive(Clone)]
enum Part {
    Text(SharedString),
    Link(SharedString, ToastAction),
}

/// One visible toast.
#[derive(Clone)]
pub(super) struct Toast {
    success: bool,
    parts: Vec<Part>,
    hold_ms: u64,
    seq: u64,
}

impl Hero {
    /// Plain confirmation toast.
    pub(super) fn show_toast(
        &mut self,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_text_toast(text, false, window, cx);
    }

    /// A one-line toast with the success check ahead of the text.
    pub(super) fn show_success_toast(
        &mut self,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_text_toast(text, true, window, cx);
    }

    fn show_text_toast(
        &mut self,
        text: SharedString,
        success: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.present_toast(
            Toast {
                success,
                parts: vec![Part::Text(text)],
                hold_ms: HOLD_MS,
                seq: 0,
            },
            HOLD_MS,
            window,
            cx,
        );
    }

    /// `Session archived. You can undo or filter archived sessions`; the
    /// filter link is omitted while archived sessions are already visible.
    pub(super) fn show_archive_toast(
        &mut self,
        session: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut parts = vec![
            Part::Text(cx.t(ns::WORKSPACE, "toast.archived")),
            Part::Link(
                cx.t(ns::WORKSPACE, "toast.archivedUndo"),
                ToastAction::Unarchive(session),
            ),
        ];
        if self.sessions.view.archived_filter == ArchiveFilter::Hide {
            parts.push(Part::Text(cx.t(ns::WORKSPACE, "toast.archivedOr")));
            parts.push(Part::Link(
                cx.t(ns::WORKSPACE, "toast.archivedFilter"),
                ToastAction::ShowArchived,
            ));
        }
        self.present_toast(
            Toast {
                success: true,
                parts,
                hold_ms: ARCHIVE_HOLD_MS,
                seq: 0,
            },
            ARCHIVE_HOLD_MS,
            window,
            cx,
        );
    }

    fn present_toast(
        &mut self,
        mut toast: Toast,
        hold_ms: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toast_seq += 1;
        let seq = self.toast_seq;
        toast.seq = seq;
        self.toast = Some(toast);
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(hold_ms))
                .await;
            let _ = owner.update(cx, |hero, cx| {
                if hero.toast_seq == seq {
                    hero.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn run_toast_action(
        &mut self,
        action: ToastAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toast = None;
        match action {
            ToastAction::Unarchive(session) => {
                self.unarchive_session(session.to_string(), window, cx)
            }
            ToastAction::ShowArchived => self.set_archive_filter(ArchiveFilter::All, window, cx),
        }
        cx.notify();
    }

    /// Top-centered toast over the whole window.
    pub(super) fn toast_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.toast.clone()?;
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let mut line = div().flex().flex_wrap().items_center();
        for (index, part) in toast.parts.into_iter().enumerate() {
            line = match part {
                Part::Text(text) => line.child(div().whitespace_nowrap().child(text)),
                Part::Link(label, action) => {
                    let owner = owner.clone();
                    line.child(
                        div()
                            .id(("toast-action", index))
                            .px(px(2.0))
                            .cursor_pointer()
                            .text_color(rgb(LINK))
                            .hover(|style| style.underline())
                            .on_click(move |_, window, cx| {
                                let action = action.clone();
                                let _ = owner.update(cx, |hero, cx| {
                                    hero.run_toast_action(action, window, cx)
                                });
                            })
                            .child(label),
                    )
                }
            };
        }
        Some(
            gpui::deferred(
                div()
                    .absolute()
                    .top(px(40.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(super::motion::toast_motion(
                        ("toast-motion", toast.seq as usize),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .px(px(16.0))
                            .py(px(12.0))
                            .rounded(px(16.0))
                            .bg(p.alias_tooltip_bg)
                            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(gpui::white())
                            .when(toast.success, |row| {
                                row.child(
                                    icon("check-circle-outline")
                                        .size(16.0)
                                        .color(p.alias_state_success_primary),
                                )
                            })
                            .child(line),
                        toast.hold_ms,
                    )),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }
}
