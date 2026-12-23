//! Progress formatting and native progress-bar presentation.

use std::collections::HashMap;
use std::time::Duration;

use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{self, App, div, px, relative};
use dsh_ui_prelude::spring::Spring;
use dsh_ui_prelude::surface::reduced_motion;
use dsh_ui_prelude::theme::{ActiveTheme, Appearance};

use crate::units::u053b::records::TaskStatus;
use crate::units::u053b::tasks::{PROGRESS_STATES, ProgressParts};
use crate::units::u057c::copy;
use crate::units::u057c::style;

/// Keep incomplete work below 100 at the chosen display precision.
pub fn format_progress(value: f64, decimals: u32) -> String {
    let percent = value.clamp(0.0, 1.0) * 100.0;
    let cap = if value < 1.0 {
        100.0 - 10f64.powi(-(decimals as i32))
    } else {
        100.0
    };
    format!("{:.*}", decimals as usize, percent.min(cap))
}

/// Show a stored sibling weight rounded to at most two decimal places, without trailing zeros.
pub fn format_weight(weight: f64) -> String {
    let rounded = (weight * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

pub fn progress_part_key(state: &str) -> &'static str {
    match state {
        "done" => "completedWork",
        "active" => "activeWork",
        "blocked" => "blockedWork",
        _ => "pendingWork",
    }
}

/// Accessible value text and tooltip breakdown for segmented progress.
pub fn progress_breakdown(parts: &ProgressParts, decimals: u32, language: &str) -> String {
    PROGRESS_STATES
        .iter()
        .map(|state| {
            let part = parts.get(state);
            let percent = if *state == "done" {
                format_progress(part.fraction, decimals)
            } else {
                format!("{:.*}", decimals as usize, part.fraction * 100.0)
            };
            let count = part.leaves.to_string();
            copy::translate(
                language,
                progress_part_key(state),
                &[("count", count.as_str()), ("percent", percent.as_str())],
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn visible_progress_states(parts: &ProgressParts) -> Vec<&'static str> {
    PROGRESS_STATES
        .iter()
        .copied()
        .filter(|state| parts.get(state).fraction > 0.0)
        .collect()
}

/// Keyboard cycling order of segmented progress (`ArrowLeft`/`ArrowRight`).
pub fn cycle_progress_state(
    parts: &ProgressParts,
    current: Option<&str>,
    direction: i32,
) -> Option<&'static str> {
    let visible = visible_progress_states(parts);
    if visible.is_empty() {
        return None;
    }
    let index = current.and_then(|item| visible.iter().position(|state| *state == item));
    let next = match index {
        None if direction >= 0 => 0,
        None => visible.len() - 1,
        Some(index) => {
            let len = visible.len() as i32;
            ((index as i32 + direction + len) % len) as usize
        }
    };
    Some(visible[next])
}

/// How much of a bar each color takes, from 0 to 1. The rest is open work.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fill {
    pub done: f32,
    pub active: f32,
    pub blocked: f32,
    /// The progress itself, which a bar without parts shows.
    pub value: f32,
    /// Whether the bar shows its parts.
    pub parted: bool,
}

impl Fill {
    pub fn new(value: f64, parts: Option<&ProgressParts>) -> Self {
        let share = |state| {
            parts.map_or(0.0, |parts| {
                parts.get(state).fraction.clamp(0.0, 1.0) as f32
            })
        };
        Self {
            done: share("done"),
            active: share("active"),
            blocked: share("blocked"),
            value: value.clamp(0.0, 1.0) as f32,
            parted: parts.is_some(),
        }
    }

    /// The share of finished and current work, which the sweep runs over.
    fn flow(&self) -> f32 {
        if self.parted {
            (self.done + self.active).min(1.0)
        } else {
            self.value
        }
    }
}

/// Seconds that a bar takes to reach a new value, and a group's arrow to turn.
const BAR_SECONDS: f32 = 0.6;
const ARROW_SECONDS: f32 = 0.24;
/// Springs settle within 0.005, so they run in percent.
const SCALE: f32 = 100.0;

/// The bars and arrows of a plan on their way to new values.
#[derive(Debug, Default)]
pub struct Moves(HashMap<String, [Spring; 5]>);

impl Moves {
    /// Move every row towards its bar and whether it is unfolded. A row that is new
    /// starts where it belongs, and one that is missing is forgotten. Returns whether
    /// anything still moves.
    pub fn follow(&mut self, rows: impl IntoIterator<Item = (String, Fill, bool)>) -> bool {
        let still = reduced_motion();
        let mut moving = false;
        let mut next = HashMap::new();
        for (key, fill, open) in rows {
            let open = if open { 1.0 } else { 0.0 };
            let targets = [fill.done, fill.active, fill.blocked, fill.value, open]
                .map(|target| target * SCALE);
            let springs = match self.0.remove(&key) {
                Some(mut springs) if !still => {
                    for (spring, target) in springs.iter_mut().zip(targets) {
                        spring.set_target(target);
                        moving |= spring.tick();
                    }
                    springs
                }
                _ => std::array::from_fn(|index| {
                    let seconds = if index == 4 {
                        ARROW_SECONDS
                    } else {
                        BAR_SECONDS
                    };
                    Spring::from_duration(targets[index], seconds, 0.0)
                }),
            };
            next.insert(key, springs);
        }
        self.0 = next;
        moving
    }

    /// What `fill` shows now in the row `key`.
    pub fn fill(&self, key: &str, fill: Fill) -> Fill {
        let Some(springs) = self.0.get(key) else {
            return fill;
        };
        let [done, active, blocked, value, _] =
            springs.map(|spring| (spring.value() / SCALE).clamp(0.0, 1.0));
        Fill {
            done,
            active,
            blocked,
            value,
            parted: fill.parted,
        }
    }

    /// How far the arrow of the row `key` is turned, from 0 to 1.
    pub fn open(&self, key: &str, open: bool) -> f32 {
        let end = if open { 1.0 } else { 0.0 };
        self.0
            .get(key)
            .map_or(end, |springs| springs[4].value() / SCALE)
    }
}

/// One sweep of light, and the share of the colored work that the light covers.
const SWEEP: Duration = Duration::from_millis(2400);
const BAND: f32 = 0.5;
/// Looks that a sweep has: 30 a second.
const SWEEP_STEPS: f32 = 72.0;

/// The light at `at` of a sweep: where its left edge is and how strong it is. It is gone at
/// both ends, where the bar is round.
fn sweep(at: f32) -> (f32, f32) {
    let left = -BAND + (1.0 + BAND) * at;
    (left, (std::f32::consts::PI * at).sin())
}

fn shimmer(id: gpui::SharedString, strength: f32) -> gpui::Live {
    gpui::live(id, SWEEP, move |at| {
        let (left, glow) = sweep(at);
        let clear = gpui::hsla(0.0, 0.0, 1.0, 0.0);
        let light = gpui::hsla(0.0, 0.0, 1.0, strength * glow);
        gpui::canvas(
            |_, _, _| {},
            move |bar, (), window, _| {
                // Both halves share an edge on a whole pixel, or a gap shows between them.
                let scale = window.scale_factor();
                let edge = |share: f32| {
                    let x = f32::from(bar.left()) + f32::from(bar.size.width) * share;
                    px((x * scale).round() / scale)
                };
                let (start, middle, end) = (edge(left), edge(left + BAND / 2.0), edge(left + BAND));
                let half = |from: gpui::Pixels, to: gpui::Pixels, one, other| {
                    let place = gpui::Bounds::from_corners(
                        gpui::point(from, bar.top()),
                        gpui::point(to, bar.bottom()),
                    );
                    let colors = gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(one, 0.0),
                        gpui::linear_color_stop(other, 1.0),
                    );
                    gpui::fill(place, colors)
                };
                window.with_content_mask(Some(gpui::ContentMask { bounds: bar }), |window| {
                    window.paint_quad(half(start, middle, clear, light));
                    window.paint_quad(half(middle, end, light, clear));
                });
            },
        )
        .size_full()
    })
    .changing_at(|at| ((at * SWEEP_STEPS).floor() + 1.0) / SWEEP_STEPS)
}

/// The determinate `.timeline-progress` bar, `height` high. With a `flow` id, light sweeps
/// over the finished and current work (`timeline-flow`).
pub fn progress_bar(
    fill: Fill,
    status: TaskStatus,
    height: f32,
    flow: Option<gpui::SharedString>,
    cx: &App,
) -> gpui::Div {
    let theme = cx.theme();
    let p = theme.palette;
    let end = px(height / 2.0);
    let bar = div()
        .relative()
        .flex()
        .h(px(height))
        .w_full()
        .min_w_0()
        .rounded_full()
        .border(px(0.5))
        .border_color(p.alias_border_l1)
        .bg(p.alias_bg_layer_1)
        .overflow_hidden();
    let bar = if fill.parted {
        let open = (1.0 - fill.done - fill.active - fill.blocked).max(0.0);
        let parts = [
            (fill.done, p.alias_state_success_primary),
            (fill.active, p.alias_state_business_primary),
            (open, p.alias_bg_base),
            (
                fill.blocked,
                style::mixed(p.alias_label_secondary, p.alias_bg_base, 0.22),
            ),
        ];
        let shown: Vec<_> = (0..parts.len())
            .filter(|part| parts[*part].0 > 0.0)
            .collect();
        // The colored work ends in a round tip.
        let tip = usize::from(fill.active > 0.0);
        bar.children(shown.iter().map(|part| {
            let (share, color) = parts[*part];
            div()
                .flex_none()
                .h_full()
                .w(relative(share))
                .when(shown.first() == Some(part), |part| part.rounded_l(end))
                .when(*part == tip || shown.last() == Some(part), |part| {
                    part.rounded_r(end)
                })
                .bg(color)
        }))
    } else {
        bar.child(
            div()
                .h_full()
                .w(relative(fill.value))
                .rounded_full()
                .bg(style::status_color(theme, status.as_str())),
        )
    };
    let flow = flow.filter(|_| fill.flow() > 0.0 && !reduced_motion());
    bar.when_some(flow, |bar, id| {
        // Pale colors need more light to show it.
        let strength = if theme.appearance == Appearance::Dark {
            0.55
        } else {
            0.65
        };
        bar.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .w(relative(fill.flow()))
                .child(shimmer(id, strength)),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_bar_moves_and_a_new_one_stands() {
        let fill = |value: f32| Fill {
            done: value,
            value,
            parted: true,
            ..Fill::default()
        };
        let mut moves = Moves::default();
        assert!(!moves.follow([("a".to_owned(), fill(0.2), true)]));
        assert_eq!(moves.fill("a", fill(0.9)).done, 0.2);
        assert!(moves.follow([("a".to_owned(), fill(0.8), false)]));
        let shown = moves.fill("a", fill(0.8));
        assert!(shown.done > 0.2 && shown.done < 0.8, "{shown:?}");
        assert!(moves.open("a", false) < 1.0);
        for _ in 0..400 {
            for spring in moves.0.get_mut("a").unwrap() {
                spring.step(0.01);
            }
        }
        assert!(!moves.follow([("a".to_owned(), fill(0.8), false)]));
        assert_eq!(moves.fill("a", fill(0.8)), fill(0.8));
        moves.follow([("b".to_owned(), fill(0.5), true)]);
        assert_eq!(moves.0.len(), 1, "a missing row is forgotten");
    }

    #[test]
    fn the_light_crosses_the_bar_and_fades_at_both_ends() {
        assert_eq!(sweep(0.0), (-BAND, 0.0));
        let (left, glow) = sweep(0.5);
        assert!((left + BAND / 2.0 - 0.5).abs() < 1e-6 && (glow - 1.0).abs() < 1e-6);
        let (left, glow) = sweep(1.0);
        assert!((left - 1.0).abs() < 1e-6 && glow.abs() < 1e-6);
    }

    #[test]
    fn progress_caps_incomplete_values() {
        assert_eq!(format_progress(1.0, 2), "100.00");
        assert_eq!(format_progress(0.99999, 2), "99.99");
        assert_eq!(format_progress(0.5, 0), "50");
    }

    #[test]
    fn weight_uses_two_decimal_display() {
        assert_eq!(format_weight(1.0), "1");
        assert_eq!(format_weight(1.234), "1.23");
    }
}
