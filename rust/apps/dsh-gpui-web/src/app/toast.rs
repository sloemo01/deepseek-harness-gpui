//! Shell toast: the oracle's top-centered dark notice with an optional tone
//! icon and inline action links (`Toast` primitive / `workspace.toast`).

use dsh_ui_prelude::{ActiveTheme, Localize, icon, locale::ns};
use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px, rgb};

use super::Hero;
use super::sidebar_view::ArchiveFilter;

/// Default oracle toast hold.
const HOLD_MS: u64 = 3_000;
/// Archive notices hold longer so their undo stays reachable.
const ARCHIVE_HOLD_MS: u64 = 6_000;
const MAX_WIDTH: f32 = 640.0;

#[derive(Clone)]
pub(super) enum ToastAction {
    Unarchive(SharedString),
    ShowArchived,
    /// Take these sessions out of the Trash again.
    RestoreTrashed(Vec<String>),
    /// Open one restored session.
    OpenSession(SharedString),
}

#[derive(Clone)]
enum Part {
    Text(SharedString),
    Link(SharedString, ToastAction),
}

#[derive(Clone, Copy)]
enum ToastTone {
    Plain,
    Success,
    Warning,
}

/// One visible toast.
#[derive(Clone)]
pub(super) struct Toast {
    tone: ToastTone,
    parts: Vec<Part>,
    /// Centred on the composer instead of the window.
    over_composer: bool,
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
        self.show_text_toast(text, ToastTone::Plain, false, window, cx);
    }

    /// A one-line toast with the success check ahead of the text.
    pub(super) fn show_success_toast(
        &mut self,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_text_toast(text, ToastTone::Success, false, window, cx);
    }

    pub(super) fn show_warning_toast(
        &mut self,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_text_toast(text, ToastTone::Warning, false, window, cx);
    }

    /// A warning centred on the composer.
    pub(super) fn show_composer_toast(
        &mut self,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_text_toast(text, ToastTone::Warning, true, window, cx);
    }

    fn show_text_toast(
        &mut self,
        text: SharedString,
        tone: ToastTone,
        over_composer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        {
            let text = text.clone();
            if self.in_host(window, cx, move |hero, window, cx| {
                hero.show_text_toast(text, tone, false, window, cx);
            }) {
                return;
            }
        }
        self.present_toast(
            Toast {
                tone,
                parts: vec![Part::Text(text)],
                over_composer,
                hold_ms: HOLD_MS,
                seq: 0,
            },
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
                tone: ToastTone::Success,
                parts,
                over_composer: false,
                hold_ms: ARCHIVE_HOLD_MS,
                seq: 0,
            },
            window,
            cx,
        );
    }

    /// A success toast with one trailing link that runs `action`.
    fn show_link_toast(
        &mut self,
        text: SharedString,
        link: SharedString,
        action: ToastAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.present_toast(
            Toast {
                tone: ToastTone::Success,
                parts: vec![Part::Text(text), Part::Link(link, action)],
                over_composer: false,
                hold_ms: ARCHIVE_HOLD_MS,
                seq: 0,
            },
            window,
            cx,
        );
    }

    /// "Moved … to Trash" with an Undo link that restores `ids`.
    pub(super) fn show_undo_toast(
        &mut self,
        text: SharedString,
        ids: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let link = super::session_menu::local_copy(super::trash::UNDO, cx);
        self.show_link_toast(text, link, ToastAction::RestoreTrashed(ids), window, cx);
    }

    /// "Session restored" with an Open link for it.
    pub(super) fn show_open_toast(
        &mut self,
        text: SharedString,
        session: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let link = super::session_menu::local_copy(super::trash::OPEN, cx);
        self.show_link_toast(text, link, ToastAction::OpenSession(session), window, cx);
    }

    fn present_toast(&mut self, mut toast: Toast, window: &mut Window, cx: &mut Context<Self>) {
        self.toast_seq += 1;
        let seq = self.toast_seq;
        let lifetime_ms = toast.hold_ms + super::motion::TOAST_FADE_MS;
        toast.seq = seq;
        self.toast = Some(toast);
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(lifetime_ms))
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
            ToastAction::RestoreTrashed(ids) => self.restore_sessions(ids, window, cx),
            ToastAction::OpenSession(id) => {
                self.close_panel(window, cx);
                self.open_session(Some(id.as_ref()), window, cx);
            }
        }
        cx.notify();
    }

    /// Top-centered toast over the whole window.
    pub(super) fn toast_overlay(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let toast = self.toast.clone()?;
        let p = cx.theme().palette;
        let glyph = match toast.tone {
            ToastTone::Plain => None,
            ToastTone::Success => Some(("check-circle-outline", p.alias_state_success_primary)),
            ToastTone::Warning => Some(("warning-outline", p.alias_state_warn_label)),
        };
        let owner = cx.weak_entity();
        let (left, width) = if toast.over_composer {
            let half = self.composer_center();
            (half - px(MAX_WIDTH), px(2.0 * MAX_WIDTH))
        } else {
            (px(0.0), window.viewport_size().width)
        };
        let max_width = px(MAX_WIDTH).min(window.viewport_size().width - px(48.0));
        let mut line = div().flex().flex_wrap().items_center().min_w_0();
        for (index, part) in toast.parts.into_iter().enumerate() {
            line = match part {
                Part::Text(text) => line.child(div().min_w_0().child(text)),
                Part::Link(label, action) => {
                    let owner = owner.clone();
                    line.child(
                        div()
                            .id(("toast-action", index))
                            .mx(px(3.0))
                            .cursor_pointer()
                            .text_color(p.alias_toast_action)
                            .hover(|style| style.opacity(0.8))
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
                    .left(left)
                    .w(width)
                    .flex()
                    .justify_center()
                    .child(super::motion::toast_motion(
                        ("toast-motion", toast.seq as usize),
                        div()
                            .max_w(max_width)
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .px(px(16.0))
                            .py(px(12.0))
                            .rounded(px(16.0))
                            .bg(p.alias_toast_bg)
                            .shadow(dsh_client_ui_primitives::units::u129a::shadow_lv3())
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(gpui::white())
                            .when_some(glyph, |row, (glyph, color)| {
                                row.child(icon(glyph).size(16.0).color(color))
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
