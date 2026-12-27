//! Shell toast: the oracle's top-centered dark notice with an optional tone
//! icon and inline action links (`Toast` primitive / `workspace.toast`).

use std::rc::Rc;

use dsh_ui_prelude::{ActiveTheme, Localize, icon, locale::ns};
use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px, rgb};

use super::Hero;
use super::sidebar_view::ArchiveFilter;

/// Default oracle toast hold.
const HOLD_MS: u64 = 3_000;
/// Archive notices hold longer so their undo stays reachable.
const ARCHIVE_HOLD_MS: u64 = 6_000;
/// Notices about the original's interface name plugins and offer two ways on.
const PAGE_HOLD_MS: u64 = 15_000;
const MAX_WIDTH: f32 = 640.0;

/// What takes a removal back.
#[derive(Clone)]
pub(super) struct Undo(Rc<dyn Fn(&mut Window, &mut App)>);

impl Undo {
    pub(super) fn new(run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self(Rc::new(run))
    }

    pub(super) fn run(&self, window: &mut Window, cx: &mut App) {
        (self.0)(window, cx);
    }
}

impl std::fmt::Debug for Undo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Undo")
    }
}

#[derive(Clone)]
pub(super) enum ToastAction {
    Unarchive(SharedString),
    ShowArchived,
    /// Take these sessions out of the Trash again.
    RestoreTrashed(Vec<String>),
    /// Open one restored session.
    OpenSession(SharedString),
    /// Add one change request of a Session back.
    ForgeTrack { session: String, url: String },
    Undo(Undo),
    /// Show the original's interface.
    UseOriginal,
    OpenPlugins,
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

    /// A warning held for `hold_ms`, centred on the composer or on the window.
    pub(super) fn show_held_warning_toast(
        &mut self,
        text: SharedString,
        over_composer: bool,
        hold_ms: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_text_toast_for(text, ToastTone::Warning, over_composer, hold_ms, window, cx);
    }

    fn show_text_toast(
        &mut self,
        text: SharedString,
        tone: ToastTone,
        over_composer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_text_toast_for(text, tone, over_composer, HOLD_MS, window, cx);
    }

    fn show_text_toast_for(
        &mut self,
        text: SharedString,
        tone: ToastTone,
        over_composer: bool,
        hold_ms: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        {
            let text = text.clone();
            if self.in_host(window, cx, move |hero, window, cx| {
                hero.show_text_toast_for(text, tone, false, hold_ms, window, cx);
            }) {
                return;
            }
        }
        self.present_toast(
            Toast {
                tone,
                parts: vec![Part::Text(text)],
                over_composer,
                hold_ms,
                seq: 0,
            },
            window,
            cx,
        );
    }

    pub(super) fn archive_toast_for(&self, session: &str) -> bool {
        self.toast.as_ref().is_some_and(|toast| toast.parts.iter().any(|part| {
            matches!(part, Part::Link(_, ToastAction::Unarchive(id)) if id.as_ref() == session)
        }))
    }

    /// Change the still-visible archive notice in place, without resetting its
    /// timer or losing the Undo and filter links. A late failure stands alone.
    pub(super) fn archive_cleanup_notice(
        &mut self,
        session: &str,
        single: bool,
        notice: super::forge_panel::CleanupNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use super::forge_panel::CleanupNotice::*;
        let copy = super::forge_panel::copy(cx);
        let text = match notice {
            Scheduled => copy.t("toast.archiveCleanupScheduled"),
            Failed => copy.t("toast.archiveCleanupFailed"),
            Retained => cx.t(ns::WORKSPACE, "toast.archived"),
        };
        if single && self.archive_toast_for(session) {
            if let Some(toast) = &mut self.toast {
                toast.parts[0] = Part::Text(text);
                toast.tone = if notice == Failed { ToastTone::Warning } else { ToastTone::Success };
                cx.notify();
            }
        } else if notice == Failed {
            self.show_warning_toast(text, window, cx);
        }
    }

    /// A workspace has no bulk undo. Offer the filter only while rows are hidden.
    pub(super) fn show_workspace_archive_toast(
        &mut self,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let message = if count == 1 {
            "toast.workspaceSessionsArchived.one"
        } else {
            "toast.workspaceSessionsArchived.other"
        };
        let mut parts = vec![Part::Text(cx.t_with(ns::WORKSPACE, message, &[("n", &count.to_string())]))];
        if self.sessions.view.archived_filter == ArchiveFilter::Hide {
            parts.push(Part::Text(cx.t(ns::WORKSPACE, "toast.workspaceSessionsArchivedFilter")));
            parts.push(Part::Link(cx.t(ns::WORKSPACE, "toast.archivedFilter"), ToastAction::ShowArchived));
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

    /// `Session archived. You can undo or filter archived sessions`; the
    /// filter link is omitted while archived sessions are already visible.
    pub(super) fn show_archive_toast(
        &mut self,
        session: SharedString,
        stopped: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = if stopped { "toast.stoppedAndArchived" } else { "toast.archived" };
        let mut parts = vec![
            Part::Text(cx.t(ns::WORKSPACE, text)),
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

    /// A notice about the original's interface, held long enough to read, with `links`.
    pub(super) fn show_page_toast(
        &mut self,
        failed: bool,
        text: SharedString,
        links: Vec<(SharedString, ToastAction)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut parts = vec![Part::Text(text)];
        parts.extend(links.into_iter().map(|(label, action)| Part::Link(label, action)));
        self.present_toast(
            Toast {
                tone: if failed { ToastTone::Warning } else { ToastTone::Plain },
                parts,
                over_composer: false,
                hold_ms: PAGE_HOLD_MS,
                seq: 0,
            },
            window,
            cx,
        );
    }

    /// The original's page is on screen: no notice has to offer it.
    pub(super) fn drop_page_toast(&mut self) {
        let offers = |part: &Part| matches!(part, Part::Link(_, ToastAction::UseOriginal));
        self.toast.take_if(|toast| toast.parts.iter().any(offers));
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

    /// "Removed #7 from this Session" with an Undo link that binds it again.
    pub(super) fn show_forge_undo_toast(
        &mut self,
        text: SharedString,
        session: String,
        url: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let link = super::forge_panel::copy(cx).t("toast.undo");
        self.show_link_toast(text, link, ToastAction::ForgeTrack { session, url }, window, cx);
    }

    /// "Removed" with an Undo link.
    pub(super) fn show_removed_toast(
        &mut self,
        text: SharedString,
        undo: Undo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let link = super::forge_panel::copy(cx).t("toast.undo");
        self.show_link_toast(text, link, ToastAction::Undo(undo), window, cx);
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
            ToastAction::UseOriginal => super::plugin_bridge::use_original_interface(cx),
            ToastAction::OpenPlugins => self.open_panel(super::pages::Panel::Plugins, window, cx),
            ToastAction::ShowArchived => self.set_archive_filter(ArchiveFilter::All, window, cx),
            ToastAction::RestoreTrashed(ids) => self.restore_sessions(ids, window, cx),
            ToastAction::OpenSession(id) => {
                self.close_panel(window, cx);
                self.open_session(Some(id.as_ref()), window, cx);
            }
            ToastAction::Undo(undo) => cx.defer_in(window, move |_, window, cx| {
                undo.run(window, cx);
            }),
            ToastAction::ForgeTrack { session, url } => {
                if !crate::transport::spawn_background(async move {
                    let _ = crate::transport::call(
                        "forgePanel/track",
                        serde_json::json!({"sessionId": session, "url": url}),
                    )
                    .await;
                }) {
                    log::warn!("forgePanel/track was not delivered: no Host runtime");
                }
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
                            .cover_platform_views()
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
