//! The dictation stage between the composer's cancel button and the
//! microphone: the live waveform while recording, the shimmering
//! "Transcribing…" state while the last words are converted to text, and the
//! note that says why there are none.
//!
//! Drawing is a pure function of the measured level history and the time
//! since the newest sample ([`wave_items`], [`shimmer`]); the [`VoiceStage`]
//! entity only stores samples and paints, once per display frame while
//! something moves.

use std::collections::VecDeque;
use std::time::Duration;

use dsh_client_ui_core::spring::Instant;
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::surface::{From, surface};
use gpui::{
    BoxShadow, Bounds, Context, Corners, HighlightStyle, IntoElement, ParentElement, Render, Rgba,
    SharedString, Styled, StyledText, Window, canvas, div, fill, point, px,
};

/// One level sample enters per interval (16 samples per second).
pub(crate) const SAMPLE_INTERVAL: Duration = Duration::from_millis(62);
/// How far the picture is behind the samples: more than the recording's timer
/// is ever late, so that the row scrolls evenly.
const DELAY: Duration = Duration::from_millis(40);
/// Seconds a change between recording, transcribing and a note takes.
const SETTLE: f32 = 0.28;
/// Horizontal distance between item centers.
const PITCH: f32 = 12.0;
/// Width of a speech pill; its ends are fully rounded.
const ITEM_WIDTH: f32 = 9.0;
/// Diameter of a silent sample's dot.
const DOT: f32 = 3.5;
/// Height of the quietest speech: a flat pill wider than it is tall.
const QUIET_HEIGHT: f32 = 6.0;
/// Settled height of a fully loud pill.
const MAX_HEIGHT: f32 = 22.0;
/// Height of the stage row; the composer's buttons are taller, so it does not
/// change the composer's size.
const ROW_HEIGHT: f32 = 28.0;
/// Tallest drawn pill: a loud pill's spring overshoot may reach past the row.
const DRAW_LIMIT: f32 = ROW_HEIGHT + 6.0;
/// Levels over which a pill blooms from blue to glossy lavender.
const BLOOM_FROM: f32 = 0.45;
const BLOOM_TO: f32 = 0.8;
/// Wobble of the newest loud bars: relative amplitude, angular speed in
/// radians per second, and how many samples back it fades out over.
const WOBBLE: f32 = 0.1;
const WOBBLE_SPEED: f32 = 15.0;
const WOBBLE_SPAN: f32 = 10.0;
/// Space kept between the newest item and the right edge.
const HEAD_MARGIN: f32 = 6.0;
/// The oldest items fade out over this fraction of the field at the left.
const FADE_SPAN: f32 = 0.22;
/// Spring of a new bar, in seconds: decay time and oscillation period. A bar
/// overshoots by almost half, dips under, rebounds, then settles.
const SPRING_DECAY: f32 = 0.2;
const SPRING_PERIOD: f32 = 0.3;
/// Levels kept: more than the widest composer can show.
const HISTORY: usize = 256;
/// Normalized levels below this read as silence.
const GATE: f32 = 0.08;
/// Share of a rise kept per sample (fast attack) and of a fall (slow release).
const ATTACK: f32 = 0.75;
const RELEASE: f32 = 0.4;
/// One shimmer sweep across the transcribing stage, in seconds.
const SHIMMER_PERIOD: f32 = 1.6;
/// Half width of the shimmer's bright band, in pixels.
const SHIMMER_BAND: f32 = 70.0;

/// Map one RMS measurement to a display level in `[0, 1]`: decibels from
/// -48 dBFS (silent) to -12 dBFS (loud), with a noise gate.
pub(crate) fn level_from_rms(rms: f32) -> f32 {
    if !rms.is_finite() || rms <= 0.0 {
        return 0.0;
    }
    let decibels = 20.0 * rms.max(1e-5).log10();
    let level = ((decibels + 48.0) / 36.0).clamp(0.0, 1.0);
    if level < GATE { 0.0 } else { level }
}

/// Follow `target` from `previous`: rises land quickly, falls decay, so
/// neighbouring bars form a smooth envelope instead of flickering.
pub(crate) fn smooth_level(previous: f32, target: f32) -> f32 {
    let rate = if target > previous { ATTACK } else { RELEASE };
    let next = previous + (target - previous) * rate;
    if next < GATE / 2.0 { 0.0 } else { next }
}

/// Growth of a bar `seconds` after it entered: 0 at entry, a damped spring
/// that overshoots past 1, dips back under it, and settles at 1.
pub(crate) fn spring(seconds: f32) -> f32 {
    if seconds <= 0.0 {
        return 0.0;
    }
    let omega = std::f32::consts::TAU / SPRING_PERIOD;
    1.0 - (-seconds / SPRING_DECAY).exp() * (omega * seconds).cos()
}

/// One capsule of the waveform, in the field's local coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WaveItem {
    /// Horizontal center.
    pub center_x: f32,
    /// Full height, symmetric around the vertical center.
    pub height: f32,
    /// Opacity in `[0, 1]`, including the left-edge fade.
    pub alpha: f32,
    /// Width; equal to the height for a silent sample's dot.
    pub width: f32,
    /// Bloom in `[0, 1]`: blue (0) → glossy lavender (1), by level.
    pub tint: f32,
    /// Age in sample intervals (0 is the newest sample entering).
    pub age: f32,
    /// The sample's level in `[0, 1]`.
    pub level: f32,
}

/// Lay the level history (oldest first, each in `[0, 1]`) out across a field
/// `width` wide. The newest sample enters at the head near the right edge;
/// `phase` is the time since that sample in sample intervals, which slides the
/// row left smoothly until the next one enters and springs the newest bars up.
/// A sample whose time has not come, at a negative phase, is left out. Silent samples are dots; the head dot's opacity
/// follows `pulse` in `[0, 1]`. Nothing is drawn where no sample exists yet.
pub(crate) fn wave_items(levels: &[f32], width: f32, phase: f32, pulse: f32) -> Vec<WaveItem> {
    if !(width >= ITEM_WIDTH + PITCH) || levels.is_empty() {
        return Vec::new();
    }
    let phase = phase.clamp(-1.0, 4.0);
    let left = ITEM_WIDTH / 2.0;
    let head = width - ITEM_WIDTH / 2.0 - HEAD_MARGIN;
    let fade_width = (width * FADE_SPAN).max(PITCH);
    let interval = SAMPLE_INTERVAL.as_secs_f32();
    let mut items = Vec::new();
    // k = 0 is the newest sample: at the head at phase 0, one pitch left of
    // it at phase 1, where the next sample takes its place.
    for (k, level) in levels.iter().rev().enumerate() {
        let center_x = head - PITCH * (phase + k as f32);
        if center_x < left {
            break;
        }
        if center_x > head + 0.01 {
            continue;
        }
        let level = level.clamp(0.0, 1.0);
        let edge = ((center_x - left) / fade_width).clamp(0.0, 1.0);
        let age = k as f32 + phase;
        if level <= 0.0 {
            // Pauses between words read as a row of dots; the head dot
            // pulses so a quiet stage still reads as listening.
            let alpha = if k == 0 { 0.35 + 0.45 * pulse.clamp(0.0, 1.0) } else { 0.45 };
            items.push(WaveItem {
                center_x,
                height: DOT,
                width: DOT,
                alpha: alpha * edge * edge.sqrt(),
                tint: 0.0,
                age,
                level: 0.0,
            });
            continue;
        }
        let grow = spring(age * interval);
        let target = QUIET_HEIGHT + (MAX_HEIGHT - QUIET_HEIGHT) * level.powf(1.8);
        let height = (DOT + (target - DOT) * grow).max(DOT);
        items.push(WaveItem {
            center_x,
            height,
            width: ITEM_WIDTH,
            alpha: edge * edge.sqrt(),
            tint: bloom(level),
            age,
            level,
        });
    }
    items.reverse();
    items
}

/// Relative height change of a bar `age` samples old at `level`, `seconds`
/// into the recording: a small oscillation on the newest loud bars, out of
/// phase between neighbours, that fades out as they age.
pub(crate) fn wobble(age: f32, level: f32, seconds: f32) -> f32 {
    let fade = (1.0 - age / WOBBLE_SPAN).clamp(0.0, 1.0);
    WOBBLE * level * fade * (seconds * WOBBLE_SPEED + age * 0.9).sin()
}

/// Bloom in `[0, 1]` of a pill at `level`: none for ordinary speech, easing
/// in over the loud range.
pub(crate) fn bloom(level: f32) -> f32 {
    let t = ((level - BLOOM_FROM) / (BLOOM_TO - BLOOM_FROM)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Brightness in `[0, 1]` of the shimmer band at `x`, `seconds` into the
/// transcribing state, across a stage `width` wide. The band enters from the
/// left, crosses the stage, and leaves before the next sweep starts.
pub(crate) fn shimmer(x: f32, width: f32, seconds: f32) -> f32 {
    let travel = width + 2.0 * SHIMMER_BAND;
    let progress = (seconds / SHIMMER_PERIOD).fract();
    let center = progress * travel - SHIMMER_BAND;
    let distance = (x - center) / SHIMMER_BAND;
    (-(distance * distance) * 2.5).exp()
}

/// How far a change that began `seconds` ago is: it starts fast and ends softly.
pub(crate) fn settled(seconds: f32) -> f32 {
    1.0 - (1.0 - (seconds / SETTLE).clamp(0.0, 1.0)).powi(3)
}

fn mix(from: Rgba, to: Rgba, amount: f32) -> Rgba {
    let t = amount.clamp(0.0, 1.0);
    Rgba {
        r: from.r + (to.r - from.r) * t,
        g: from.g + (to.g - from.g) * t,
        b: from.b + (to.b - from.b) * t,
        a: from.a + (to.a - from.a) * t,
    }
}

/// Level history for the composer's dictation seat. The voice ticker feeds it
/// while recording; it repaints every display frame while visible.
pub(crate) struct VoiceStage {
    levels: VecDeque<f32>,
    sampled_at: Option<Instant>,
    started_at: Instant,
    live: bool,
    caption: Option<(Caption, SharedString, Instant)>,
    /// Phase at which the row stopped scrolling.
    stopped: f32,
}

/// What the words beside a row that no longer scrolls say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Caption {
    /// The recording is being transcribed.
    Working,
    /// Why there is no text.
    Note,
}

impl Default for VoiceStage {
    fn default() -> Self {
        Self {
            levels: VecDeque::new(),
            sampled_at: None,
            started_at: Instant::now(),
            live: false,
            caption: None,
            stopped: 0.0,
        }
    }
}

impl VoiceStage {
    /// The microphone was asked for: show a row of quiet dots, which the
    /// recording scrolls on.
    pub(crate) fn prepare(&mut self) {
        self.levels.clear();
        self.levels.resize(HISTORY, 0.0);
        self.sampled_at = None;
        self.started_at = Instant::now();
        self.stopped = 0.0;
        self.caption = None;
    }

    /// A recording started.
    pub(crate) fn begin(&mut self) {
        self.prepare();
        self.live = true;
    }

    pub(crate) fn end(&mut self) {
        self.stopped = self.phase(Instant::now());
        self.live = false;
    }

    /// Time since the newest sample was due on screen, in sample intervals.
    fn phase(&self, now: Instant) -> f32 {
        let Some(at) = self.sampled_at.filter(|_| self.live) else {
            return self.stopped;
        };
        let due = at + DELAY;
        let seconds = now.saturating_duration_since(due).as_secs_f32()
            - due.saturating_duration_since(now).as_secs_f32();
        seconds / SAMPLE_INTERVAL.as_secs_f32()
    }

    pub(crate) fn live(&self) -> bool {
        self.live
    }

    /// Whether the row moves: a note is still once it has settled.
    fn moving(&self) -> bool {
        self.live
            || self.caption.as_ref().is_some_and(|(caption, _, at)| {
                *caption == Caption::Working || at.elapsed().as_secs_f32() < SETTLE
            })
    }

    /// Show or clear the words beside the row. Returns whether they changed.
    pub(crate) fn set_caption(&mut self, next: Option<(Caption, String)>) -> bool {
        match (&self.caption, next) {
            (None, None) => false,
            (Some((caption, text, _)), Some(next)) if *caption == next.0 && text.as_ref() == next.1 => false,
            (_, next) => {
                self.caption = next.map(|(caption, text)| (caption, text.into(), Instant::now()));
                true
            }
        }
    }

    /// Whether a new level sample is due at `now`.
    pub(crate) fn sample_due(&self, now: Instant) -> bool {
        self.sampled_at.is_none_or(|at| now >= at + SAMPLE_INTERVAL)
    }

    /// Record one measured RMS level, smoothed against the previous sample.
    pub(crate) fn push(&mut self, rms: f32, now: Instant) {
        if self.levels.len() == HISTORY {
            self.levels.pop_front();
        }
        let previous = self.levels.back().copied().unwrap_or(0.0);
        self.levels
            .push_back(smooth_level(previous, level_from_rms(rms)));
        // Samples are an interval apart whenever they arrive, and the first one
        // enters where the quiet row ends.
        self.sampled_at = Some(match self.sampled_at {
            None => now + SAMPLE_INTERVAL - DELAY,
            Some(at) if now.saturating_duration_since(at) > SAMPLE_INTERVAL * 4 => now,
            Some(at) => at + SAMPLE_INTERVAL,
        });
    }
}

impl Render for VoiceStage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.moving() {
            // Scrolling, springs and the shimmer are functions of time.
            window.request_animation_frame();
        }
        let theme = cx.theme();
        let palette = theme.palette;
        let blue = palette.alias_brand_primary_new_colorprimary_new_color;
        let violet = if theme.appearance.is_dark() {
            palette.static_violet_400
        } else {
            palette.static_violet_600
        };
        let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let lavender = mix(violet, white, 0.35);
        let dim = Rgba { a: 0.32, ..mix(blue, palette.alias_label_tertiary, 0.5) };
        let levels: Vec<f32> = self.levels.iter().copied().collect();
        let caption = self
            .caption
            .as_ref()
            .map(|(caption, label, at)| (*caption, label.clone(), at.elapsed().as_secs_f32()));
        let phase = self.phase(Instant::now());
        let elapsed = self.started_at.elapsed().as_secs_f32();
        let pulse = 0.5 + 0.5 * (elapsed * 4.0).sin();
        let said = caption.as_ref().map(|(caption, _, seconds)| (*caption, *seconds));
        let bars = canvas(
            |_, _, _| (),
            move |bounds: Bounds<gpui::Pixels>, (), window, _| {
                let width = f32::from(bounds.size.width);
                let height = f32::from(bounds.size.height);
                let middle = bounds.origin.y + bounds.size.height / 2.0;
                for item in wave_items(&levels, width, phase, pulse) {
                    let dot = item.level <= 0.0;
                    let low = item.width.min(DOT + (item.height - DOT) * 0.45);
                    let to = |from: f32, to: f32, t: f32| from + (to - from) * t;
                    let (wide, tall, alpha) = match said {
                        // Transcribing: the last waveform settles low and a
                        // bright band sweeps across it.
                        Some((Caption::Working, seconds)) => {
                            let t = settled(seconds);
                            let glow = shimmer(item.center_x, width, seconds);
                            (
                                item.width,
                                to(item.height, low, t),
                                item.alpha * to(1.0, 0.22 + 0.78 * glow, t),
                            )
                        }
                        // A note: what is left of the waveform becomes dots.
                        Some((Caption::Note, seconds)) => {
                            let t = settled(seconds);
                            (to(item.width, DOT, t), to(low, DOT, t), item.alpha * to(0.22, 0.45 * dim.a, t))
                        }
                        None => (
                            item.width,
                            item.height * (1.0 + wobble(item.age, item.level, elapsed)),
                            item.alpha,
                        ),
                    };
                    let tall = tall.clamp(DOT, DRAW_LIMIT.min(height + 6.0));
                    let x = bounds.origin.x + px(item.center_x - wide / 2.0);
                    let top = middle - px(tall / 2.0);
                    let pill = Bounds::from_corners(point(x, top), point(x + px(wide), top + px(tall)));
                    let radius = Corners::all(px(wide.min(tall) / 2.0));
                    if dot {
                        window.paint_quad(
                            fill(pill, Rgba { a: dim.a * alpha, ..dim }).corner_radii(radius),
                        );
                        continue;
                    }
                    let bloom = match said {
                        Some((Caption::Working, seconds)) => item.tint * (1.0 - settled(seconds)),
                        Some(_) => 0.0,
                        None => item.tint,
                    };
                    let color = match said {
                        Some((Caption::Note, seconds)) => mix(blue, Rgba { a: blue.a, ..dim }, settled(seconds)),
                        _ => mix(blue, lavender, bloom),
                    };
                    if bloom > 0.05 {
                        window.paint_shadows(
                            pill,
                            radius,
                            &[BoxShadow {
                                color: Rgba { a: 0.45 * bloom * alpha, ..lavender }.into(),
                                offset: point(px(0.0), px(0.0)),
                                blur_radius: px(8.0),
                                spread_radius: px(0.0),
                            }],
                        );
                    }
                    window.paint_quad(
                        fill(pill, Rgba { a: color.a * alpha, ..color }).corner_radii(radius),
                    );
                    if bloom > 0.05 {
                        // Gloss: a lighter core inset from the pill's edges.
                        let inset_x = (wide * 0.22).max(1.5);
                        let inset_y = (tall * 0.18).max(2.0);
                        let core = Bounds::from_corners(
                            point(x + px(inset_x), top + px(inset_y)),
                            point(x + px(wide - inset_x), top + px(tall - inset_y)),
                        );
                        let core_radius = Corners::all(px((wide - 2.0 * inset_x).min(tall - 2.0 * inset_y).max(0.0) / 2.0));
                        window.paint_quad(
                            fill(core, Rgba { a: 0.45 * bloom * alpha, ..white })
                                .corner_radii(core_radius),
                        );
                    }
                }
            },
        )
        .flex_1()
        .min_w_0()
        .h(px(ROW_HEIGHT));
        let mut row = div()
            .w_full()
            .h(px(ROW_HEIGHT))
            .flex()
            .items_center()
            .gap(px(12.0));
        let words = |text: StyledText| {
            div()
                .text_size(px(14.0))
                .line_height(px(20.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(text)
        };
        if let Some((Caption::Note, label, seconds)) = &caption {
            row = row.child(
                words(StyledText::new(label.clone()))
                    .min_w_0()
                    .truncate()
                    .text_color(palette.alias_label_secondary)
                    .opacity(settled(*seconds)),
            );
        } else if let Some((_, label, seconds)) = caption {
            // Per-character colours: the same band that sweeps the bars
            // brightens the label, so the two read as one motion.
            let base = palette.alias_label_tertiary;
            let bright = palette.alias_label_primary;
            let advance = 7.5_f32;
            let label_width = label.chars().count() as f32 * advance;
            let highlights = label
                .char_indices()
                .enumerate()
                .map(|(index, (start, ch))| {
                    let glow = shimmer(index as f32 * advance, label_width.max(1.0), seconds);
                    let color: gpui::Hsla = mix(base, bright, glow).into();
                    (
                        start..start + ch.len_utf8(),
                        HighlightStyle {
                            color: Some(color),
                            ..HighlightStyle::default()
                        },
                    )
                })
                .collect::<Vec<_>>();
            row = row.child(
                words(StyledText::new(label).with_highlights(highlights))
                    .flex_none()
                    .opacity(settled(seconds)),
            );
        }
        // It comes out of the microphone and goes back into it.
        surface("voice-waveform", From::Offset(32.0, 0.0), row.child(bars))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_and_noise_read_as_zero_and_speech_rises() {
        assert_eq!(level_from_rms(0.0), 0.0);
        assert_eq!(level_from_rms(f32::NAN), 0.0);
        assert_eq!(level_from_rms(0.002), 0.0);
        let speech = level_from_rms(0.05);
        assert!(speech > 0.3 && speech < 1.0, "{speech}");
        assert!(level_from_rms(0.2) > speech);
        assert_eq!(level_from_rms(1.0), 1.0);
    }

    #[test]
    fn smoothing_rises_fast_and_falls_slowly() {
        assert!(smooth_level(0.0, 1.0) >= 0.7);
        assert!(smooth_level(1.0, 0.0) >= 0.5);
        assert_eq!(smooth_level(0.02, 0.0), 0.0);
    }

    #[test]
    fn spring_overshoots_dips_and_settles() {
        assert_eq!(spring(0.0), 0.0);
        let peak = spring(SPRING_PERIOD / 2.0);
        assert!(peak > 1.15, "{peak}");
        let dip = spring(SPRING_PERIOD);
        assert!(dip < 1.0, "{dip}");
        assert!((spring(2.0) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn pauses_are_dots_and_unrecorded_space_is_empty() {
        assert!(wave_items(&[], 700.0, 0.5, 1.0).is_empty());
        let quiet = wave_items(&[0.0; 40], 700.0, 0.5, 1.0);
        // One dot per recorded sample, none beyond the history.
        assert_eq!(quiet.len(), 40);
        assert!(quiet.iter().all(|item| item.height == DOT));
        let speech = wave_items(&[0.9, 0.0, 0.0, 0.9], 700.0, 1.0, 0.0);
        assert_eq!(speech.len(), 4);
        assert_eq!(speech[1].height, DOT);
    }

    #[test]
    fn newest_sample_is_rightmost_and_speech_is_a_pill() {
        let items = wave_items(&[0.3; 60], 400.0, 1.0, 0.0);
        let n = items.len();
        assert!(items[n - 1].center_x > items[n - 2].center_x);
        assert_eq!(items[n - 1].width, ITEM_WIDTH);
        // Quiet speech settles flat: wider than tall.
        assert!(items[n - 20].height < ITEM_WIDTH, "{}", items[n - 20].height);
        assert!(items[n - 1].center_x <= 400.0 - HEAD_MARGIN);
        assert!(items[0].alpha < items[n / 2].alpha);
    }

    #[test]
    fn bars_spring_up_as_they_arrive() {
        let full = MAX_HEIGHT;
        let fresh = wave_items(&[1.0], 300.0, 0.05, 0.0)[0].height;
        assert!(fresh < full * 0.6, "{fresh}");
        let interval = SAMPLE_INTERVAL.as_secs_f32();
        let peak_phase = (SPRING_PERIOD / 2.0) / interval;
        let k = peak_phase.floor() as usize;
        let mut levels = vec![1.0];
        levels.extend(std::iter::repeat_n(0.0, k));
        let items = wave_items(&levels, 300.0, peak_phase - k as f32, 0.0);
        let springing = items.iter().map(|item| item.height).fold(0.0, f32::max);
        assert!(springing > full, "{springing}");
    }

    #[test]
    fn rows_scroll_left_continuously_between_samples() {
        let levels = [0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let at = |phase| {
            wave_items(&levels, 300.0, phase, 0.0)
                .iter()
                .find(|item| item.height > DOT)
                .unwrap()
                .center_x
        };
        assert!((at(0.5) - at(1.0) - PITCH / 2.0).abs() < 1e-3);
    }

    #[test]
    fn only_loud_pills_bloom() {
        assert_eq!(bloom(0.0), 0.0);
        assert_eq!(bloom(BLOOM_FROM), 0.0);
        assert!((bloom(1.0) - 1.0).abs() < 1e-6);
        assert!(bloom(0.6) > 0.0 && bloom(0.6) < bloom(0.75));
    }

    #[test]
    fn overshoot_fits_the_row() {
        let peak = DOT + (MAX_HEIGHT - DOT) * spring(SPRING_PERIOD / 2.0);
        assert!(peak * (1.0 + WOBBLE) <= DRAW_LIMIT, "{peak}");
    }

    #[test]
    fn wobble_moves_only_the_newest_loud_bars() {
        assert_eq!(wobble(3.0, 0.0, 1.0), 0.0);
        assert_eq!(wobble(WOBBLE_SPAN, 1.0, 1.0), 0.0);
        let swing = (0..40)
            .map(|step| wobble(1.0, 1.0, step as f32 * 0.02))
            .fold(0.0_f32, |max, value| max.max(value.abs()));
        assert!(swing > 0.05 && swing <= WOBBLE, "{swing}");
    }

    #[test]
    fn shimmer_band_sweeps_left_to_right() {
        let width = 400.0;
        let early = SHIMMER_PERIOD * 0.3;
        let late = SHIMMER_PERIOD * 0.7;
        assert!(shimmer(100.0, width, early) > shimmer(300.0, width, early));
        assert!(shimmer(300.0, width, late) > shimmer(100.0, width, late));
        assert!(shimmer(200.0, width, early).clamp(0.0, 1.0) == shimmer(200.0, width, early));
    }

    #[test]
    fn caption_changes_are_reported_once() {
        let mut stage = VoiceStage::default();
        let working = || Some((Caption::Working, "Transcribing…".to_owned()));
        assert!(!stage.set_caption(None));
        assert!(stage.set_caption(working()));
        assert!(!stage.set_caption(working()));
        assert!(stage.moving());
        assert!(stage.set_caption(None));
        assert!(!stage.moving());
    }

    #[test]
    fn a_new_recording_does_not_show_the_last_one() {
        let mut stage = VoiceStage::default();
        stage.begin();
        stage.push(0.2, Instant::now());
        stage.end();
        assert!(stage.levels.iter().any(|level| *level > 0.0));
        stage.prepare();
        assert!(stage.levels.iter().all(|level| *level == 0.0));
        assert!(!stage.moving());
    }

    #[test]
    fn the_row_scrolls_evenly_however_late_the_samples_are() {
        let start = Instant::now();
        let mut stage = VoiceStage::default();
        stage.begin();
        // A timer of 25 ms that is up to 9 ms late, and a frame every 8 ms.
        let late = |tick: u64| tick * 25 + (tick * 7) % 10;
        let mut tick = 0;
        let mut last = None;
        for ms in (0..2000).step_by(8) {
            while late(tick) <= ms {
                let now = start + Duration::from_millis(late(tick));
                if stage.sample_due(now) {
                    stage.push(0.0, now);
                }
                tick += 1;
            }
            let pushed = stage.sampled_at.unwrap();
            // Where the sample that was first on screen is by now.
            let travelled = stage.phase(start + Duration::from_millis(ms))
                + pushed.saturating_duration_since(start).as_secs_f32() / SAMPLE_INTERVAL.as_secs_f32();
            if let Some(last) = last {
                let step: f32 = travelled - last;
                assert!((step - 8.0 / 62.0).abs() < 1e-3, "{step} at {ms}");
            }
            last = Some(travelled);
            assert!(stage.phase(start + Duration::from_millis(ms)) < 1.0);
        }
    }

    #[test]
    fn narrow_fields_draw_nothing() {
        assert!(wave_items(&[1.0], 0.0, 1.0, 0.0).is_empty());
        assert!(wave_items(&[1.0], f32::NAN, 1.0, 0.0).is_empty());
    }
}
