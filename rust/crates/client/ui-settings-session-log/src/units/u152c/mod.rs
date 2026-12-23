//! Native General Settings preference and shell-level save notice.

pub mod locales;

use web_time::{Duration, Instant};
use std::{
    rc::Rc,
};

use dsh_prelude::futures::future::LocalBoxFuture;
use dsh_ui_prelude::{
    ActiveTheme, Catalog, FocusRing, Locale, div,
    gpui::{
        self, BoxShadow, Context, Entity, FocusHandle, IntoElement, Render, Styled, Window, point,
        prelude::*,
    },
    icon, px,
};

pub const NAMESPACE: &str = "session-log-deepseek";
pub const LOCALE_NAMESPACE: &str = "settings.sessionLog";
pub const ROW_SLOT: &str = "settings.general.item";
pub const ROW_ORDER: i32 = 90;
pub const TOAST_SLOT: &str = "shell.overlay";
pub const TOAST_ID: &str = "session-log-upload-toast";

/// Accepted Host snapshot; a missing value renders unchecked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UploadFormSnapshot {
    pub served: bool,
    pub ready: bool,
    pub writable: bool,
    pub enabled: Option<bool>,
}

/// Delegate the path-addressed write of `enabled` to the existing config form.
/// The future is the oracle promise collapsed at the notice boundary: `Ok(false)`
/// is a Host refusal and `Err(())` is a rejected or lost transport.
pub trait UploadForm {
    fn set_enabled(&self, enabled: bool) -> LocalBoxFuture<'static, Result<bool, ()>>;
}

/// Collapse the oracle promise at the mutation-notice boundary. The React
/// implementation catches every rejection and treats it like a refusal.
fn write_accepted(result: Result<bool, ()>) -> bool {
    result.unwrap_or(false)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Saved,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UploadMutation {
    pub busy: bool,
    pub notice: Option<Notice>,
    pub sequence: u64,
}

impl UploadMutation {
    fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.notice = None;
        true
    }

    fn settle(&mut self, accepted: bool) {
        self.busy = false;
        self.notice = Some(if accepted {
            Notice::Saved
        } else {
            Notice::Failed
        });
        self.sequence += 1;
    }
}

/// One shared entity, owned by the feature, not by the Settings panel.
pub struct UploadPreference {
    form: Rc<dyn UploadForm>,
    snapshot: UploadFormSnapshot,
    mutation: UploadMutation,
    shown_at: Option<Instant>,
    thumb_transition: Option<(Instant, f32)>,
    write: Option<gpui::Task<()>>,
    expiry: Option<gpui::Task<()>>,
    focus: FocusHandle,
}

impl UploadPreference {
    pub fn new(form: Rc<dyn UploadForm>, cx: &mut Context<Self>) -> Self {
        Self {
            form,
            snapshot: UploadFormSnapshot::default(),
            mutation: UploadMutation::default(),
            shown_at: None,
            thumb_transition: None,
            write: None,
            expiry: None,
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// Feed every accepted form snapshot, including loss of namespace access.
    pub fn update_form(&mut self, snapshot: UploadFormSnapshot, cx: &mut Context<Self>) {
        if self.snapshot == snapshot {
            return;
        }
        if snapshot.served
            && self.snapshot.served
            && (self.snapshot.enabled == Some(true)) != (snapshot.enabled == Some(true))
        {
            self.thumb_transition = Some((Instant::now(), self.thumb_offset()));
        } else if !snapshot.served {
            self.thumb_transition = None;
        }
        self.snapshot = snapshot;
        cx.notify();
    }

    pub fn mutation(&self) -> UploadMutation {
        self.mutation
    }

    fn interactive(&self) -> bool {
        switch_interactive(self.snapshot, self.mutation)
    }

    fn thumb_offset(&self) -> f32 {
        let target = if self.snapshot.enabled == Some(true) {
            16.
        } else {
            0.
        };
        match self.thumb_transition {
            Some((start, prior)) => {
                prior
                    + (target - prior) * ease(start.elapsed().as_secs_f32() / 0.12, 0.25, 0.1, 0.25)
            }
            None => target,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if !self.interactive() || !self.mutation.begin() {
            return;
        }
        self.expiry = None;
        self.shown_at = None;
        cx.notify();
        let write = self.form.set_enabled(enabled);
        self.write = Some(cx.spawn(async move |entity, cx| {
            let accepted = write_accepted(write.await);
            let _ = entity.update(cx, |this, cx| {
                this.mutation.settle(accepted);
                this.shown_at = Some(Instant::now());
                cx.notify();
                let sequence = this.mutation.sequence;
                let executor = cx.background_executor().clone();
                let hold = executor.timer(Duration::from_secs(3));
                this.expiry = Some(cx.spawn(async move |entity, cx| {
                    hold.await;
                    let _ = entity.update(cx, |_, cx| cx.notify());
                    executor.timer(Duration::from_secs(1)).await;
                    let _ = entity.update(cx, |this, cx| {
                        if this.mutation.sequence == sequence {
                            this.dismiss(cx);
                        }
                    });
                }));
            });
        }));
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.mutation.notice = None;
        self.shown_at = None;
        cx.notify();
    }
}

/// The controlled switch accepts input exactly when the React expression
/// `!(busy || upload.status !== 'ready' || !upload.writable)` does; `served` is
/// the native row-registration lifetime guard around that expression.
pub fn switch_interactive(snapshot: UploadFormSnapshot, mutation: UploadMutation) -> bool {
    snapshot.served && snapshot.ready && snapshot.writable && !mutation.busy
}

fn space_key(key: &str) -> bool {
    matches!(key, "space" | "Space" | " ")
}

/// Enter activates a native HTML button on every keydown, including the
/// browser's key-repeat events. GPUI names the key `enter`; the other spelling
/// covers adapters preserving DOM key values.
pub fn activation_key_down(key: &str) -> bool {
    matches!(key, "enter" | "Enter")
}

/// Space activates a native HTML button on keyup, after the keydown has
/// prevented scroll default.
pub fn activation_key_up(key: &str) -> bool {
    space_key(key)
}

impl Render for UploadPreference {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self
            .thumb_transition
            .is_some_and(|(start, _)| start.elapsed() < Duration::from_millis(120))
        {
            window.request_animation_frame();
        }
        let text = |key| localized(cx.global::<Catalog>().locale(), key);
        let palette = &cx.theme().palette;
        let checked = self.snapshot.enabled == Some(true);
        let interactive = self.interactive();
        let mut switch = div()
            .id("session-log-upload-switch")
            .w(px(36.))
            .h(px(20.))
            .p(px(2.))
            .flex_shrink_0()
            .rounded_full()
            .bg(if checked {
                palette.alias_brand_primary
            } else {
                palette.alias_border_l3
            })
            .child(
                div()
                    .size(px(16.))
                    .rounded_full()
                    .ml(px(self.thumb_offset()))
                    .bg(if checked {
                        palette.alias_label_primary_foreground
                    } else {
                        palette.alias_switch_thumb
                    }),
            );
        if interactive {
            switch = switch
                .track_focus(&self.focus)
                .focus_ring(cx)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.set_enabled(!checked, cx)))
                .on_key_down(
                    cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                        if space_key(&event.keystroke.key) {
                            window.prevent_default();
                        }
                        if activation_key_down(&event.keystroke.key) {
                            this.set_enabled(!checked, cx);
                        }
                    }),
                )
                .on_key_up(cx.listener(move |this, event: &gpui::KeyUpEvent, _, cx| {
                    if activation_key_up(&event.keystroke.key) {
                        this.set_enabled(!checked, cx);
                    }
                }));
        } else {
            switch = switch.opacity(0.5);
        }
        div()
            .when(!self.snapshot.served, |row| row.hidden())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24.))
            .py(px(16.))
            .border_b(px(0.5))
            .border_color(palette.alias_border_l2)
            .child(
                div()
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .child(text("title")),
                    )
                    .child(
                        div()
                            .mt(px(4.))
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(palette.alias_label_secondary)
                            .child(text("description")),
                    ),
            )
            .child(switch)
    }
}

fn ease(progress: f32, x1: f32, y1: f32, x2: f32) -> f32 {
    if progress <= 0. {
        return 0.;
    }
    if progress >= 1. {
        return 1.;
    }
    let bezier = |t: f32, p1: f32, p2: f32| {
        let inv = 1. - t;
        3. * inv * inv * t * p1 + 3. * inv * t * t * p2 + t * t * t
    };
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..14 {
        let mid = (lo + hi) / 2.;
        if bezier(mid, x1, x2) < progress {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier((lo + hi) / 2., y1, 1.)
}

const TOAST_TOP: f32 = 40.;
const TOAST_SLIDE_UP: f32 = 6.;
const TOAST_ENTRY_SECS: f32 = 0.16;
const TOAST_HOLD_SECS: f32 = 3.;
const TOAST_FADE_SECS: f32 = 1.;

/// `dsh-toast-in`: 160ms ease-out, omitted by reduced motion.
fn toast_entry(elapsed: f32, reduced_motion: bool) -> f32 {
    if reduced_motion {
        1.
    } else {
        ease(elapsed / TOAST_ENTRY_SECS, 0., 0., 0.58)
    }
}

/// `dsh-toast-fade`: 1000ms ease after the 3000ms full-opacity hold.
fn toast_exit(elapsed: f32) -> f32 {
    ease(
        (elapsed - TOAST_HOLD_SECS) / TOAST_FADE_SECS,
        0.25,
        0.1,
        0.25,
    )
}

fn toast_visible(elapsed: f32) -> bool {
    elapsed < TOAST_HOLD_SECS + TOAST_FADE_SECS
}

fn toast_shadow() -> Vec<BoxShadow> {
    [(0., 1., 0.2), (0., 4., 0.02), (12., 32., 0.08)]
        .into_iter()
        .map(|(offset, blur, alpha)| BoxShadow {
            color: gpui::black().opacity(alpha),
            offset: point(px(0.), px(offset)),
            blur_radius: px(blur),
            spread_radius: px(0.),
        })
        .collect()
}

fn localized(locale: Locale, key: &'static str) -> &'static str {
    locales::copy(locale, key).expect("known session-log message")
}

/// Mount once in the root overlay, observing the same preference as the row.
pub struct UploadToast {
    preference: Entity<UploadPreference>,
    reduced_motion: bool,
    _subscription: gpui::Subscription,
}

impl UploadToast {
    pub fn new(
        preference: Entity<UploadPreference>,
        reduced_motion: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.observe(&preference, |_, _, cx| cx.notify());
        Self {
            preference,
            reduced_motion,
            _subscription: subscription,
        }
    }
}

impl Render for UploadToast {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.preference.read(cx);
        let mut overlay = div()
            .absolute()
            .top(px(40.))
            .left_0()
            .right_0()
            .flex()
            .justify_center();
        if let (Some(notice), Some(shown_at)) = (state.mutation.notice, state.shown_at) {
            let elapsed = shown_at.elapsed().as_secs_f32();
            let entry = toast_entry(elapsed, self.reduced_motion);
            let exit = toast_exit(elapsed);
            if entry < 1. || elapsed >= TOAST_HOLD_SECS && exit < 1. {
                window.request_animation_frame();
            }
            if toast_visible(elapsed) {
                let theme = cx.theme();
                let p = &theme.palette;
                let success = notice == Notice::Saved;
                let text = localized(
                    cx.global::<Catalog>().locale(),
                    if success { "saved" } else { "failed" },
                );
                overlay = overlay
                    .top(px(TOAST_TOP - TOAST_SLIDE_UP * (1. - entry)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .px(px(16.))
                            .py(px(12.))
                            .max_w((window.viewport_size().width - px(48.)).clamp(px(0.), px(640.)))
                            .rounded(px(16.))
                            .bg(p.alias_toast_bg)
                            .text_color(p.alias_toast_label)
                            .shadow(toast_shadow())
                            .text_size(px(14.))
                            .line_height(px(22.))
                            .opacity(entry * (1. - exit))
                            .when(success, |row| {
                                row.child(
                                    icon("check-circle-outline")
                                        .color(p.alias_state_success_primary),
                                )
                            })
                            .child(div().min_w_0().child(text)),
                    );
            }
        }
        overlay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_and_replaces_notices_even_if_outcome_is_unchanged() {
        let mut mutation = UploadMutation::default();
        assert!(mutation.begin());
        assert!(!mutation.begin());
        mutation.settle(false);
        assert_eq!(mutation.notice, Some(Notice::Failed));
        assert!(mutation.begin());
        assert_eq!(mutation.notice, None);
        mutation.settle(false);
        assert_eq!(mutation.sequence, 2);
        assert!(!mutation.busy);
    }

    #[test]
    fn refusal_and_transport_failure_both_settle_as_failed_writes() {
        assert!(write_accepted(Ok(true)));
        assert!(!write_accepted(Ok(false)));
        assert!(!write_accepted(Err(())));
    }

    #[test]
    fn switch_input_matches_the_controlled_react_disable_expression() {
        let ready = UploadFormSnapshot {
            served: true,
            ready: true,
            writable: true,
            enabled: Some(true),
        };
        assert!(switch_interactive(ready, UploadMutation::default()));
        assert!(switch_interactive(
            ready,
            UploadMutation {
                busy: false,
                notice: Some(Notice::Failed),
                sequence: 1,
            }
        ));
        assert!(!switch_interactive(
            ready,
            UploadMutation {
                busy: true,
                notice: None,
                sequence: 1,
            }
        ));
        for snapshot in [
            UploadFormSnapshot {
                served: false,
                ..ready
            },
            UploadFormSnapshot {
                ready: false,
                ..ready
            },
            UploadFormSnapshot {
                writable: false,
                ..ready
            },
        ] {
            assert!(!switch_interactive(snapshot, UploadMutation::default()));
        }
    }

    #[test]
    fn enter_activates_on_keydown_and_space_on_keyup() {
        for key in ["enter", "Enter"] {
            assert!(activation_key_down(key), "{key}");
            assert!(!activation_key_up(key), "{key}");
        }
        for key in ["space", "Space", " "] {
            assert!(!activation_key_down(key), "{key}");
            assert!(activation_key_up(key), "{key}");
        }
        for key in ["escape", "tab", "a", ""] {
            assert!(!activation_key_down(key), "{key}");
            assert!(!activation_key_up(key), "{key}");
        }
    }

    #[test]
    fn toast_timeline_matches_the_css_animation_contract() {
        assert_eq!(TOAST_ENTRY_SECS, 0.16);
        assert_eq!(TOAST_HOLD_SECS, 3.);
        assert_eq!(TOAST_FADE_SECS, 1.);
        assert_eq!(toast_entry(0., false), 0.);
        assert_eq!(toast_entry(TOAST_ENTRY_SECS, false), 1.);
        assert_eq!(toast_entry(0., true), 1.);
        assert_eq!(toast_exit(TOAST_HOLD_SECS), 0.);
        let halfway = toast_exit(TOAST_HOLD_SECS + 0.5);
        assert!(halfway > 0. && halfway < 1.);
        assert_eq!(toast_exit(TOAST_HOLD_SECS + TOAST_FADE_SECS), 1.);
        assert!(toast_visible(3.999));
        assert!(!toast_visible(4.));
    }

    #[test]
    fn toast_shadow_is_shadow_lv3_not_a_menu_elevation_substitute() {
        let shadow = toast_shadow();
        assert_eq!(shadow.len(), 3);
        let expected = [(0., 1., 0.2), (0., 4., 0.02), (12., 32., 0.08)];
        for (layer, (offset_y, blur, alpha)) in shadow.iter().zip(expected) {
            assert_eq!(layer.offset, point(px(0.), px(offset_y)));
            assert_eq!(layer.blur_radius, px(blur));
            assert_eq!(layer.spread_radius, px(0.));
            assert_eq!(layer.color, gpui::black().opacity(alpha));
        }
    }

    #[test]
    fn chinese_row_text_matches_the_oracle_snapshot_exactly() {
        let title = locales::copy(Locale::Zh, "title").unwrap();
        let description = locales::copy(Locale::Zh, "description").unwrap();
        assert_eq!(
            format!("{title}{description}\n"),
            "在使用官方模型 API 时上传 Session Log帮助改进 DeepSeek 模型与产品\n"
        );
    }

    #[test]
    fn every_locale_has_exactly_the_four_oracle_messages() {
        for locale in Locale::ALL {
            for key in ["title", "description", "saved", "failed"] {
                assert!(locales::copy(locale, key).is_some(), "{locale:?}.{key}");
            }
            assert!(locales::copy(locale, "unknown").is_none());
        }
    }
}
