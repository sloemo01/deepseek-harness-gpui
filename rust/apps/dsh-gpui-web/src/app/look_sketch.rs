//! DSH's window as a small drawing, for the choice between light, dark and the
//! system's look.

use dsh_ui_prelude::{ActiveTheme, Appearance, Palette, Theme, navigation::sidebar_tint_in};
use gpui::{App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled, Window, canvas, point, px};

pub(super) const HEIGHT: f32 = 84.0;
const RADIUS: f32 = 8.0;
/// Where the cut of the system's look crosses the middle, as a part of the width.
const CUT_AT: f32 = 0.53;
/// How far the cut leans from upright, as the tangent of 18 degrees.
const CUT_LEAN: f32 = 0.325;

/// What a drawing shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Look {
    Light,
    Dark,
    /// Light on the left of a slanted cut, dark on its right.
    Both,
}

pub(super) fn sketch(look: Look, cx: &App) -> impl IntoElement {
    let platform = cx.theme().platform;
    let parts = move |appearance| move |size| window_parts(size, appearance, &Theme::palette_for(appearance, platform));
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            if look != Look::Dark {
                paint(&parts(Appearance::Light)(bounds.size.width.into()), bounds, None, window);
            }
            if look != Look::Light {
                let cut = (look == Look::Both).then(|| cut(bounds.size.width.into()));
                paint(&parts(Appearance::Dark)(bounds.size.width.into()), bounds, cut, window);
            }
        },
    )
    .w_full()
    .h(px(HEIGHT))
}

/// A rectangle with round corners in the drawing.
struct Part {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    radius: f32,
    ink: Hsla,
}

fn part(left: f32, top: f32, width: f32, height: f32, radius: f32, ink: impl Into<Hsla>) -> Part {
    Part { left, top, width, height, radius, ink: ink.into() }
}

/// The sidebar with its chats, a question with its answer, and the composer.
fn window_parts(width: f32, appearance: Appearance, p: &Palette) -> Vec<Part> {
    let ink = |strength| Hsla::from(p.alias_label_primary).alpha(strength);
    let accent = p.alias_brand_primary_new_colorprimary_new_color;
    let edge = ink(if appearance.is_dark() { 0.16 } else { 0.13 });
    let side = (width * 0.29).round();
    let (from, room) = (side + 12.0, width - side - 22.0);
    let mut parts = vec![
        part(0.0, 0.0, width, HEIGHT, RADIUS, edge),
        part(1.0, 1.0, width - 2.0, HEIGHT - 2.0, RADIUS - 1.0, p.alias_bg_base),
        part(4.0, 4.0, side, HEIGHT - 8.0, 5.0, edge),
        part(5.0, 5.0, side - 2.0, HEIGHT - 10.0, 4.0, sidebar_tint_in(appearance, p)),
        part(10.0, 11.0, 6.0, 6.0, 3.0, accent),
        part(19.0, 12.5, side * 0.34, 3.0, 1.5, ink(0.5)),
        part(9.0, 22.0, side - 10.0, 8.0, 3.0, ink(0.1)),
    ];
    for (row, share) in [0.72, 0.5, 0.64, 0.42].into_iter().enumerate() {
        parts.push(part(10.0, 37.0 + 8.0 * row as f32, (side - 12.0) * share, 3.0, 1.5, ink(0.24)));
    }
    parts.push(part(from + room * 0.62, 10.0, room * 0.38, 10.0, 5.0, ink(0.1)));
    for (line, share) in [0.82, 0.68, 0.4].into_iter().enumerate() {
        parts.push(part(from, 28.0 + 7.5 * line as f32, room * share, 3.0, 1.5, ink(0.3)));
    }
    let (top, high) = (HEIGHT - 24.0, 17.0);
    parts.extend([
        part(from, top, room, high, 6.0, edge),
        part(from + 1.0, top + 1.0, room - 2.0, high - 2.0, 5.0, p.alias_bg_layer_2),
        part(from + 6.0, top + 7.0, room * 0.3, 3.0, 1.5, ink(0.24)),
        part(from + room - 13.0, top + 4.0, 9.0, 9.0, 4.5, accent),
    ]);
    parts
}

/// A line through the drawing from its top edge to its bottom edge.
type Cut = (Point<f32>, Point<f32>);

fn cut(width: f32) -> Cut {
    let (middle, lean) = (width * CUT_AT, HEIGHT / 2.0 * CUT_LEAN);
    (point(middle + lean, 0.0), point(middle - lean, HEIGHT))
}

/// How far `at` is on the right of `cut`.
fn beyond(at: Point<f32>, (top, bottom): Cut) -> f32 {
    (at.x - top.x) * (bottom.y - top.y) - (at.y - top.y) * (bottom.x - top.x)
}

/// What of the outline `corners` lies on the right of `cut`.
fn right_of(corners: &[Point<f32>], cut: Cut) -> Vec<Point<f32>> {
    let mut kept = Vec::with_capacity(corners.len() + 2);
    for (index, &to) in corners.iter().enumerate() {
        let from = corners[(index + corners.len() - 1) % corners.len()];
        let (before, after) = (beyond(from, cut), beyond(to, cut));
        if (before < 0.0) != (after < 0.0) {
            let t = before / (before - after);
            kept.push(point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t));
        }
        if after >= 0.0 {
            kept.push(to);
        }
    }
    kept
}

fn outline(part: &Part) -> Vec<Point<f32>> {
    const STEPS: usize = 6;
    let radius = part.radius.min(part.width / 2.0).min(part.height / 2.0);
    let (right, bottom) = (part.left + part.width, part.top + part.height);
    let centers = [
        (right - radius, part.top + radius),
        (right - radius, bottom - radius),
        (part.left + radius, bottom - radius),
        (part.left + radius, part.top + radius),
    ];
    let corner = |(quarter, (x, y)): (usize, (f32, f32))| {
        (0..=STEPS).map(move |step| {
            let turn = (quarter as f32 - 1.0 + step as f32 / STEPS as f32) * std::f32::consts::FRAC_PI_2;
            point(x + radius * turn.cos(), y + radius * turn.sin())
        })
    };
    centers.into_iter().enumerate().flat_map(corner).collect()
}

fn paint(parts: &[Part], bounds: Bounds<Pixels>, cut: Option<Cut>, window: &mut Window) {
    for part in parts {
        let corners = outline(part);
        let corners = cut.map_or(corners.clone(), |cut| right_of(&corners, cut));
        if corners.len() < 3 {
            continue;
        }
        let place = |at: Point<f32>| bounds.origin + at.map(px);
        let mut path = PathBuilder::fill();
        path.move_to(place(corners[0]));
        for &corner in &corners[1..] {
            path.line_to(place(corner));
        }
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, part.ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cut_leans_and_only_its_right_side_turns_dark() {
        let (top, bottom) = cut(160.0);
        let lean = ((top.x - bottom.x) / HEIGHT).atan().to_degrees();
        assert!((15.0..=30.0).contains(&lean), "{lean}");
        let whole = outline(&part(0.0, 0.0, 160.0, HEIGHT, RADIUS, gpui::black()));
        let kept = right_of(&whole, (top, bottom));
        assert!(kept.iter().all(|&at| beyond(at, (top, bottom)) >= -0.1), "{kept:?}");
        assert!(kept.iter().any(|at| at.y < 0.1 && (at.x - top.x).abs() < 0.1));
        assert!(kept.iter().any(|at| at.y > HEIGHT - 0.1 && (at.x - bottom.x).abs() < 0.1));
        let left = outline(&part(4.0, 4.0, 40.0, 70.0, 5.0, gpui::black()));
        assert!(right_of(&left, (top, bottom)).is_empty(), "the sidebar stays light");
    }

    #[test]
    fn every_part_stays_inside_the_drawing() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let palette = Theme::palette_for(appearance, dsh_ui_prelude::Platform::current());
            for width in [90.0, 150.0, 240.0] {
                for part in window_parts(width, appearance, &palette) {
                    let inside = part.left >= 0.0 && part.top >= 0.0 && part.width > 0.0
                        && part.left + part.width <= width && part.top + part.height <= HEIGHT;
                    assert!(inside, "{} {} {} {} in {width}", part.left, part.top, part.width, part.height);
                }
            }
        }
    }
}
