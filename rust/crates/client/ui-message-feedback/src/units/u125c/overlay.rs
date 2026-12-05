//! Stateful native feedback dialog entity.
//!
//! The pure `feedback_dialog` adapter remains useful for snapshot-style hosts,
//! but the oracle dialog is a mounted component with a live textarea and timed
//! toasts. This entity owns exactly those mounted concerns while all durable
//! feedback state stays in `FeedbackDialogController`.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dsh_client_ui_primitives::units::u131b::{TOAST_FADE_MS, TOAST_HOLD_MS, toast_body};
use dsh_prelude::futures::{StreamExt, channel::mpsc};
use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    self, Context, Entity, FocusHandle, Focusable, Render, Subscription, Task, Window,
};
use dsh_ui_prelude::{ActiveTheme, Locale, div, icon, px};

use super::dialog::{FeedbackDialogController, FeedbackDialogState};
use super::locales::copy_for_locale;
use super::types::FeedbackCategory;
use super::view::{
    CategoryAction, UiAction, feedback_detail_frame_visual, feedback_dialog_with_detail,
};

const FAILURE_HOLD_MS: u64 = 6000;
const ENTER_MS: u64 = 160;

fn failure_hold() -> Duration {
    Duration::from_millis(FAILURE_HOLD_MS)
}

fn hold() -> Duration {
    Duration::from_millis(TOAST_HOLD_MS)
}

fn fade() -> Duration {
    Duration::from_millis(TOAST_FADE_MS)
}

fn cubic_progress(progress: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let sample = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let t = (low + high) / 2.0;
        if sample(t, x1, x2) < progress {
            low = t;
        } else {
            high = t;
        }
    }
    sample((low + high) / 2.0, y1, y2)
}

fn toast_motion(
    started: Instant,
    hold: Duration,
    reduced_motion: bool,
    window: &mut Window,
) -> (f32, f32) {
    let elapsed = started.elapsed();
    let enter = Duration::from_millis(ENTER_MS);
    if elapsed < enter && !reduced_motion {
        window.request_animation_frame();
        let opacity = cubic_progress(
            elapsed.as_secs_f32() / enter.as_secs_f32(),
            0.0,
            0.0,
            0.58,
            1.0,
        );
        (opacity, -6.0 * (1.0 - opacity))
    } else if elapsed >= hold {
        window.request_animation_frame();
        let fade_amount = cubic_progress(
            (elapsed - hold).as_secs_f32() / fade().as_secs_f32(),
            0.25,
            0.1,
            0.25,
            1.0,
        );
        (1.0 - fade_amount, 0.0)
    } else {
        (1.0, 0.0)
    }
}

/// Mounted dialog surface for one Session. Construct it once per
/// `FeedbackSurface`; key-equivalent target/rating changes are carried in the
/// shared controller snapshot rather than by remounting the entity.
pub struct FeedbackDialogView {
    controller: FeedbackDialogController,
    locale: Locale,
    state: FeedbackDialogState,
    detail_input: Entity<ComposerInput>,
    detail_focused: bool,
    detail_focus_events: Option<[Subscription; 2]>,
    close_focus: FocusHandle,
    return_focus: Option<FocusHandle>,
    modal_open: bool,
    reduced_motion: bool,
    success_started: Option<(u64, Instant)>,
    failure_started: Option<(String, Instant)>,
    success_timer: Option<Task<()>>,
    failure_timer: Option<Task<()>>,
    _input_subscription: Subscription,
    _controller_listener: Arc<dyn Fn() + Send + Sync>,
    _controller_task: Task<()>,
}

impl FeedbackDialogView {
    pub fn new(
        controller: FeedbackDialogController,
        locale: Locale,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = controller.snapshot();
        let detail_input = cx.new(|cx| {
            let mut input = ComposerInput::new(
                Draft::new(&state.text),
                copy_for_locale(locale).dialog_hint,
                cx,
            );
            input.set_can_submit(|_| false);
            input
        });
        let close_focus = cx.focus_handle().tab_stop(true);
        let input_subscription = cx.subscribe(&detail_input, |this, input, event, cx| {
            if matches!(event, ComposerInputEvent::DraftChanged) {
                let text = input.read(cx).draft().text().to_owned();
                this.controller.edit(None, Some(text));
            }
        });

        let (tx, mut rx) = mpsc::unbounded::<()>();
        let listener: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = tx.unbounded_send(());
        });
        drop(controller.subscribe(Arc::clone(&listener)));
        let controller_task = cx.spawn(async move |entity, cx| {
            while rx.next().await.is_some() {
                while rx.try_recv().is_ok() {}
                if entity
                    .update(cx, |this, cx| this.controller_published(cx))
                    .is_err()
                {
                    break;
                }
            }
        });

        let mut view = Self {
            controller,
            locale,
            state,
            detail_input,
            detail_focused: false,
            detail_focus_events: None,
            close_focus,
            return_focus: None,
            modal_open: false,
            reduced_motion: false,
            success_started: None,
            failure_started: None,
            success_timer: None,
            failure_timer: None,
            _input_subscription: input_subscription,
            _controller_listener: listener,
            _controller_task: controller_task,
        };
        view.reconcile_toasts(cx);
        view
    }

    /// Match `prefers-reduced-motion`: the opacity fade still runs, while the
    /// 6px slide-in is suppressed.
    pub fn set_reduced_motion(&mut self, value: bool, cx: &mut Context<Self>) {
        self.reduced_motion = value;
        cx.notify();
    }

    fn controller_published(&mut self, cx: &mut Context<Self>) {
        let next = self.controller.snapshot();
        if next.text != self.detail_input.read(cx).draft().text() {
            let text = next.text.clone();
            self.detail_input.update(cx, |input, cx| {
                input.set_draft(Draft::new(&text), cx);
            });
        }
        self.state = next;
        self.reconcile_toasts(cx);
        cx.notify();
    }

    fn reconcile_toasts(&mut self, cx: &mut Context<Self>) {
        let success = (self.state.toast != 0).then_some(self.state.toast);
        if success != self.success_started.map(|(sequence, _)| sequence) {
            self.success_timer = None;
            self.success_started = success.map(|sequence| (sequence, Instant::now()));
            if let Some(sequence) = success {
                let fade_start = cx.background_executor().timer(hold());
                let finish = cx.background_executor().timer(hold() + fade());
                self.success_timer = Some(cx.spawn(async move |entity, cx| {
                    fade_start.await;
                    let _ = entity.update(cx, |_, cx| cx.notify());
                    finish.await;
                    let _ = entity.update(cx, |this, cx| {
                        if this
                            .success_started
                            .is_some_and(|(active, _)| active == sequence)
                        {
                            this.success_started = None;
                            this.success_timer = None;
                            this.controller.dismiss_toast(sequence);
                            cx.notify();
                        }
                    });
                }));
            }
        }

        let failure = self.state.failure.clone();
        if failure != self.failure_started.as_ref().map(|(code, _)| code.clone()) {
            self.failure_timer = None;
            self.failure_started = failure.clone().map(|code| (code, Instant::now()));
            if failure.is_some() {
                let fade_start = cx.background_executor().timer(failure_hold());
                let finish = cx.background_executor().timer(failure_hold() + fade());
                self.failure_timer = Some(cx.spawn(async move |entity, cx| {
                    fade_start.await;
                    let _ = entity.update(cx, |_, cx| cx.notify());
                    finish.await;
                    let _ = entity.update(cx, |this, cx| {
                        this.failure_started = None;
                        this.failure_timer = None;
                        this.controller.dismiss_failure();
                        cx.notify();
                    });
                }));
            }
        }
    }

    fn render_toast(
        &self,
        text: String,
        success: bool,
        started: Instant,
        hold: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let (opacity, offset) = toast_motion(started, hold, self.reduced_motion, window);
        let viewport_width: f32 = window.viewport_size().width.into();
        let max_width = (viewport_width - 48.0).max(0.0).min(640.0);
        let leading = (!success).then(|| {
            icon("warning-outline")
                .size(16.0)
                .color(cx.theme().palette.alias_state_warn_label)
                .into_any_element()
        });
        div()
            .absolute()
            .top(px(40.0 + offset))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                gpui::deferred(
                    toast_body(text, success, leading, Vec::new(), opacity, cx)
                        .max_w(px(max_width)),
                )
                .with_priority(1100),
            )
            .into_any_element()
    }
}

impl Drop for FeedbackDialogView {
    fn drop(&mut self) {
        let toast = self.controller.snapshot().toast;
        if toast != 0 {
            self.controller.dismiss_toast(toast);
        }
    }
}

impl Render for FeedbackDialogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.detail_focus_events.is_none() {
            let focus = self.detail_input.read(cx).focus_handle(cx);
            self.detail_focus_events = Some([
                cx.on_focus(&focus, window, |this, _, cx| {
                    this.detail_focused = true;
                    cx.notify();
                }),
                cx.on_blur(&focus, window, |this, _, cx| {
                    this.detail_focused = false;
                    cx.notify();
                }),
            ]);
        }
        let open = self.state.target.is_some();
        if open && !self.modal_open {
            self.return_focus = window.focused(cx);
            window.focus(&self.close_focus);
            self.modal_open = true;
        } else if !open && self.modal_open {
            self.modal_open = false;
            if let Some(focus) = self.return_focus.take() {
                window.focus(&focus);
            }
        }
        let copy = copy_for_locale(self.locale);
        let mut root = div().size_full();
        if open {
            let controller = self.controller.clone();
            let edit_category: CategoryAction =
                Rc::new(move |category: Option<FeedbackCategory>, _, _| {
                    controller.edit(Some(category), None);
                });
            let controller = self.controller.clone();
            let submit: UiAction = Rc::new(move |_, _| {
                let controller = controller.clone();
                dsh_prelude::tokio::spawn(async move {
                    controller.submit_draft().await;
                });
            });
            let controller = self.controller.clone();
            let dismiss: UiAction = Rc::new(move |_, _| controller.dismiss());

            let detail = if self.state.submitting {
                let text = self.state.text.clone();
                feedback_detail_frame_visual(div().child(text).into_any_element(), true, false, cx)
                    .into_any_element()
            } else {
                let input = self.detail_input.clone();
                feedback_detail_frame_visual(
                    self.detail_input.clone().into_any_element(),
                    !self.state.text.is_empty(),
                    self.detail_focused,
                    cx,
                )
                .cursor_text()
                .on_click(move |_, window, cx| {
                    window.focus(&input.read(cx).focus_handle(cx));
                })
                .into_any_element()
            };
            let mut dialog_state = self.state.clone();
            dialog_state.toast = 0;
            dialog_state.failure = None;
            root = root.child(feedback_dialog_with_detail(
                &dialog_state,
                copy,
                edit_category,
                submit,
                dismiss,
                None,
                Some(self.close_focus.clone()),
                detail,
                Some(window),
                cx,
            ));
        }

        if let Some((_, started)) = self.success_started {
            root = root.child(self.render_toast(
                copy.toast_recorded.to_owned(),
                true,
                started,
                hold(),
                window,
                cx,
            ));
        }
        if let Some((code, started)) = &self.failure_started {
            let text = copy.failure(code).to_owned();
            root = root.child(self.render_toast(text, false, *started, failure_hold(), window, cx));
        }
        root
    }
}
