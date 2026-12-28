//! Eased hover fades: the GPUI counterpart of a CSS `transition: background-color 120ms ease`.
//!
//! GPUI's `.hover(|style| …)` switches styles in one frame. [`HoverFade`] keeps
//! the pointer state and fade start per element and blends the resting and hover
//! fills over the oracle's 120 ms `ease` curve, in both directions, so
//! leaving a control fades it back out.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use dsh_client_ui_core::layout::metrics::motion::cubic_bezier;
use gpui::{Hsla, Instant, SharedString, StatefulInteractiveElement, Styled, Window};

/// Duration of the oracle's hover transitions (`transition: … 120ms ease`).
pub const HOVER_FADE: Duration = Duration::from_millis(120);

/// CSS `ease`.
const EASE: (f32, f32, f32, f32) = (0.25, 0.1, 0.25, 1.0);

/// Pointer state of one fading element.
#[derive(Clone, Copy, Debug)]
pub struct HoverFade {
    /// Whether the pointer is over the element now.
    hovered: bool,
    /// Fade progress (0 resting, 1 hovered) when the pointer last crossed the edge.
    from: f32,
    /// When the pointer last crossed the edge.
    since: Option<Instant>,
    /// Length of one fade.
    duration: Duration,
}

impl Default for HoverFade {
    fn default() -> Self {
        Self {
            hovered: false,
            from: 0.0,
            since: None,
            duration: HOVER_FADE,
        }
    }
}

impl HoverFade {
    /// Fade progress between the resting fill (0) and the hover fill (1) at `now`.
    ///
    /// @param now - sample time.
    /// @returns the eased progress, clamped to 0..=1.
    pub fn progress(&self, now: Instant) -> f32 {
        let target = if self.hovered { 1.0 } else { 0.0 };
        let Some(since) = self.since else {
            return target;
        };
        let elapsed = now.saturating_duration_since(since).as_secs_f32();
        let t = (elapsed / self.duration.as_secs_f32()).clamp(0.0, 1.0);
        self.from + (target - self.from) * cubic_bezier(EASE, t)
    }

    /// Whether a fade is still running at `now`.
    pub fn animating(&self, now: Instant) -> bool {
        self.since
            .is_some_and(|since| now.saturating_duration_since(since) < self.duration)
    }

    /// Record a pointer enter or leave, continuing from the current progress.
    pub fn set_hovered(&mut self, hovered: bool, now: Instant) {
        if self.hovered == hovered {
            return;
        }
        self.from = self.progress(now);
        self.hovered = hovered;
        self.since = Some(now);
    }
}

/// Blend two fills linearly in premultiplied space, which keeps a fade from a
/// transparent resting fill free of a dark halo.
fn mix(rest: Hsla, hover: Hsla, t: f32) -> Hsla {
    let (a, b) = (gpui::Rgba::from(rest), gpui::Rgba::from(hover));
    let alpha = a.a + (b.a - a.a) * t;
    if alpha <= f32::EPSILON {
        return gpui::transparent_black();
    }
    let channel = |x: f32, y: f32| (x * a.a + (y * b.a - x * a.a) * t) / alpha;
    gpui::Rgba {
        r: channel(a.r, b.r),
        g: channel(a.g, b.g),
        b: channel(a.b, b.b),
        a: alpha,
    }
    .into()
}

thread_local! {
    /// `prefers-reduced-motion: reduce`, published by the host app.
    static REDUCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Publish the platform's reduced-motion preference for [`fade_bg`].
///
/// @param reduced - `true` under `prefers-reduced-motion: reduce`.
pub fn set_reduced_motion(reduced: bool) {
    REDUCED.set(reduced);
}

/// [`hover_fade_bg_over`] using the reduced-motion preference published with
/// [`set_reduced_motion`].
///
/// @param element - the control; it needs an element id so it receives hover events.
/// @param id - stable id of this control's fade state; unique per control.
/// @param rest - fill while the pointer is away.
/// @param hover - fill while the pointer is over the element.
/// @param millis - the oracle control's `transition` length in milliseconds.
/// @param window - the window being rendered.
/// @returns the element with the animated background and its hover listener.
pub fn fade_bg<E>(element: E, id: impl Into<SharedString>, rest: Hsla, hover: Hsla, millis: u64, window: &Window) -> E
where
    E: StatefulInteractiveElement + Styled,
{
    hover_fade_bg_over(element, id, rest, hover, Duration::from_millis(millis), REDUCED.get(), window)
}

thread_local! {
    /// Whether a fade drawn by [`fade_bg_detached`] still runs; read by [`pump`].
    static PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [`fade_bg`] for render code without a window. A running fade marks itself
/// pending, and the host app's root render calls [`pump`] to request the next frame.
///
/// @param element - the control; it needs an element id so it receives hover events.
/// @param id - stable id of this control's fade state; unique per control.
/// @param rest - fill while the pointer is away.
/// @param hover - fill while the pointer is over the element.
/// @param millis - the oracle control's `transition` length in milliseconds.
/// @returns the element with the animated background and its hover listener.
pub fn fade_bg_detached<E>(element: E, id: impl Into<SharedString>, rest: Hsla, hover: Hsla, millis: u64) -> E
where
    E: StatefulInteractiveElement + Styled,
{
    let id: SharedString = id.into();
    let duration = Duration::from_millis(millis);
    let now = gpui::frame_now();
    let reduced = REDUCED.get();
    let mut fade = FADES.with_borrow(|fades| fades.get(&id).copied().unwrap_or_default());
    fade.duration = duration;
    let progress = if reduced {
        if fade.hovered { 1.0 } else { 0.0 }
    } else {
        fade.progress(now)
    };
    if !reduced && fade.animating(now) {
        PENDING.set(true);
    }
    element.bg(mix(rest, hover, progress)).on_hover(move |hovered, window, _| {
        FADES.with_borrow_mut(|fades| {
            fades
                .entry(id.clone())
                .or_insert(HoverFade { duration, ..HoverFade::default() })
                .set_hovered(*hovered, Instant::now());
        });
        window.refresh();
    })
}

/// Request another frame when a [`fade_bg_detached`] fade drew last frame mid-way.
///
/// @param window - the window being rendered.
pub fn pump(window: &Window) {
    if PENDING.replace(false) {
        window.request_animation_frame();
    }
}

thread_local! {
    /// Fade state of every element drawn through [`hover_fade_bg`], by id. Ids are
    /// static per control, so the map is bounded by the number of distinct controls.
    static FADES: RefCell<HashMap<SharedString, HoverFade>> = RefCell::default();
}

/// Apply a background that fades between `rest` and `hover` as the pointer
/// enters and leaves `element`.
///
/// The fade state is kept by `id` on the UI thread, so the helper works from
/// render code that holds only shared borrows of the window and app.
///
/// @param element - the control; it needs an element id so it receives hover events.
/// @param id - stable id of this control's fade state; unique per control.
/// @param rest - fill while the pointer is away.
/// @param hover - fill while the pointer is over the element.
/// @param reduced - `true` under `prefers-reduced-motion: reduce`; switches without easing.
/// @param window - the window being rendered, asked for another frame while a fade runs.
/// @returns the element with the animated background and its hover listener.
pub fn hover_fade_bg<E>(
    element: E,
    id: impl Into<SharedString>,
    rest: Hsla,
    hover: Hsla,
    reduced: bool,
    window: &Window,
) -> E
where
    E: StatefulInteractiveElement + Styled,
{
    hover_fade_bg_over(element, id, rest, hover, HOVER_FADE, reduced, window)
}

/// [`hover_fade_bg`] with the fade length of the oracle control's own
/// `transition` (for example 100 ms or 160 ms) instead of 120 ms.
///
/// @param element - the control; it needs an element id so it receives hover events.
/// @param id - stable id of this control's fade state; unique per control.
/// @param rest - fill while the pointer is away.
/// @param hover - fill while the pointer is over the element.
/// @param duration - length of one fade.
/// @param reduced - `true` under `prefers-reduced-motion: reduce`; switches without easing.
/// @param window - the window being rendered, asked for another frame while a fade runs.
/// @returns the element with the animated background and its hover listener.
pub fn hover_fade_bg_over<E>(
    element: E,
    id: impl Into<SharedString>,
    rest: Hsla,
    hover: Hsla,
    duration: Duration,
    reduced: bool,
    window: &Window,
) -> E
where
    E: StatefulInteractiveElement + Styled,
{
    let id: SharedString = id.into();
    let now = gpui::frame_now();
    let mut fade = FADES.with_borrow(|fades| fades.get(&id).copied().unwrap_or_default());
    fade.duration = duration;
    let progress = if reduced {
        if fade.hovered { 1.0 } else { 0.0 }
    } else {
        fade.progress(now)
    };
    if !reduced && fade.animating(now) {
        window.request_frame_here();
    }
    element.bg(mix(rest, hover, progress)).on_hover(move |hovered, window, _| {
        FADES.with_borrow_mut(|fades| {
            fades
                .entry(id.clone())
                .or_insert(HoverFade { duration, ..HoverFade::default() })
                .set_hovered(*hovered, Instant::now());
        });
        window.refresh();
    })
}

/// One eased transition between two values of up to four channels.
#[derive(Clone, Copy, Debug)]
struct Tween {
    from: [f32; 4],
    to: [f32; 4],
    since: Instant,
    duration: Duration,
}

impl Tween {
    fn value(&self, now: Instant) -> [f32; 4] {
        let elapsed = now.saturating_duration_since(self.since).as_secs_f32();
        let t = cubic_bezier(EASE, (elapsed / self.duration.as_secs_f32()).clamp(0.0, 1.0));
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * t)
    }
}

thread_local! {
    /// Running and settled tweens by id; ids are static per control.
    static TWEENS: RefCell<HashMap<SharedString, Tween>> = RefCell::default();
}

/// Ease a value toward `target` over `millis`, like a CSS `transition` on a
/// state-driven property. A changed target starts a new transition from the
/// current value; a running transition marks itself pending for [`pump`].
fn tween(id: SharedString, target: [f32; 4], millis: u64) -> [f32; 4] {
    if REDUCED.get() {
        return target;
    }
    let now = gpui::frame_now();
    let duration = Duration::from_millis(millis);
    TWEENS.with_borrow_mut(|tweens| {
        let entry = tweens.entry(id).or_insert(Tween { from: target, to: target, since: now, duration });
        if entry.to != target {
            *entry = Tween { from: entry.value(now), to: target, since: now, duration };
        }
        if entry.from != entry.to && now.saturating_duration_since(entry.since) < entry.duration {
            PENDING.set(true);
        }
        entry.value(now)
    })
}

/// Ease a length toward `target` over `millis` (CSS `transition: <length> <millis>ms ease`).
///
/// @param id - stable id of this property's transition state.
/// @param target - the value the current state asks for.
/// @param millis - transition length in milliseconds.
/// @returns the value to draw this frame.
pub fn tween_f32(id: impl Into<SharedString>, target: f32, millis: u64) -> f32 {
    tween(id.into(), [target, 0.0, 0.0, 0.0], millis)[0]
}

/// Ease a color toward `target` over `millis` (CSS `transition: background-color <millis>ms ease`).
///
/// @param id - stable id of this property's transition state.
/// @param target - the color the current state asks for.
/// @param millis - transition length in milliseconds.
/// @returns the color to draw this frame.
pub fn tween_color(id: impl Into<SharedString>, target: Hsla, millis: u64) -> Hsla {
    let c = gpui::Rgba::from(target);
    let [r, g, b, a] = tween(id.into(), [c.r, c.g, c.b, c.a], millis);
    gpui::Rgba { r, g, b, a }.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_runs_over_120ms_in_both_directions() {
        let start = Instant::now();
        let mut fade = HoverFade::default();
        assert_eq!(fade.progress(start), 0.0);
        fade.set_hovered(true, start);
        assert!(fade.progress(start + HOVER_FADE / 2) > 0.0);
        assert!(fade.progress(start + HOVER_FADE / 2) < 1.0);
        assert_eq!(fade.progress(start + HOVER_FADE), 1.0);
        let mid = start + HOVER_FADE;
        fade.set_hovered(false, mid);
        assert!(fade.progress(mid + HOVER_FADE / 2) < 1.0);
        assert_eq!(fade.progress(mid + HOVER_FADE), 0.0);
    }

    #[test]
    fn custom_duration_sets_the_fade_length() {
        let start = Instant::now();
        let long = Duration::from_millis(160);
        let mut fade = HoverFade { duration: long, ..HoverFade::default() };
        fade.set_hovered(true, start);
        assert!(fade.progress(start + HOVER_FADE) < 1.0);
        assert_eq!(fade.progress(start + long), 1.0);
    }

    #[test]
    fn tween_eases_toward_a_changed_target() {
        assert_eq!(tween_f32("t", 12.0, 140), 12.0);
        let mid = tween_f32("t", 20.0, 140);
        assert!((12.0..20.0).contains(&mid));
    }

    #[test]
    fn reversing_mid_fade_continues_from_the_current_progress() {
        let start = Instant::now();
        let mut fade = HoverFade::default();
        fade.set_hovered(true, start);
        let half = start + HOVER_FADE / 2;
        let reached = fade.progress(half);
        fade.set_hovered(false, half);
        assert!((fade.progress(half) - reached).abs() < 1e-6);
    }

    #[test]
    fn transparent_rest_fill_keeps_the_hover_color() {
        let hover = gpui::rgba(0x336699ff);
        let mid = mix(gpui::transparent_black(), hover.into(), 0.5);
        let end = gpui::Rgba::from(mid);
        let target = gpui::Rgba::from(hover);
        assert!((end.r - target.r).abs() < 1e-5 && (end.b - target.b).abs() < 1e-5);
        assert!((end.a - 0.5).abs() < 1e-5);
    }
}
