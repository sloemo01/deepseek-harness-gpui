//! The Think glyph while the model thinks: an atom that turns while its rings
//! flip and its nucleus swells and shrinks.
//!
//! At the start of a cycle it is the still `think-outline` glyph. A ring opens
//! while the other closes, so neither one looks like a circle around the other.

use std::f32::consts::{FRAC_PI_4, TAU};
use std::sync::LazyLock;
use std::time::Duration;

use dsh_ui_prelude::icon;
use dsh_ui_prelude::icons::{IconWeight, artwork, icon_asset_path};
use gpui::{
    App, AssetSource, Bounds, ElementId, Hsla, Instant, IntoElement, PathBuilder, Pixels,
    RenderOnce, Styled, Window, canvas, point, px,
};

pub(super) const GLYPH: &str = "think-outline";
/// One turn of the atom, in which each ring flips [`FLIPS`] times about its long
/// side and the nucleus swells [`BEATS`] times.
const CYCLE: Duration = Duration::from_millis(2_600);
const FLIPS: f32 = 2.0;
const BEATS: f32 = 3.0;
/// Pictures in a cycle, 60 a second.
const FRAMES: f32 = 156.0;
/// The glyph's view box is 14.5 units wide around its center.
const VIEW: f32 = 14.5;
const STROKE: f32 = 1.0;
/// Half the long side of a ring.
const LONG: f32 = 6.87;
/// Half the short side of a ring that is closed, and of one that is open. Midway
/// it is 3.232, as in the still glyph.
const CLOSED: f32 = 0.6;
const OPEN: f32 = 4.531;
const NUCLEUS: f32 = 0.861;
/// How much larger the nucleus gets.
const SWELL: f32 = 0.9;

struct Pose {
    /// Angle of the long side and half the short side, for each ring.
    rings: [(f32, f32); 2],
    nucleus: f32,
}

fn pose(at: f32) -> Pose {
    let ring = |angle: f32| {
        let open = (angle + FLIPS * TAU * at).cos().powi(2);
        let short = CLOSED.powi(2) + (OPEN.powi(2) - CLOSED.powi(2)) * open;
        (angle + TAU * at, short.sqrt())
    };
    Pose {
        rings: [ring(FRAC_PI_4), ring(-FRAC_PI_4)],
        nucleus: NUCLEUS * (1.0 + SWELL * (1.0 - (BEATS * TAU * at).cos()) / 2.0),
    }
}

/// An ellipse around the center of `bounds`, in view box units.
fn ellipse(builder: &mut PathBuilder, bounds: Bounds<Pixels>, angle: f32, long: f32, short: f32) {
    /// Handle length of a cubic curve that follows a quarter circle.
    const HANDLE: f32 = 0.5523;
    let scale = f32::from(bounds.size.width) / VIEW;
    let center = bounds.center();
    let (sin, cos) = angle.sin_cos();
    let at = |x: f32, y: f32| {
        let (x, y) = (x * long, y * short);
        center
            + point(
                px((x * cos - y * sin) * scale),
                px((x * sin + y * cos) * scale),
            )
    };
    let mut from = (1.0, 0.0);
    builder.move_to(at(from.0, from.1));
    for _ in 0..4 {
        let to: (f32, f32) = (-from.1, from.0);
        builder.cubic_bezier_to(
            at(to.0, to.1),
            at(from.0 + HANDLE * to.0, from.1 + HANDLE * to.1),
            at(to.0 + HANDLE * from.0, to.1 + HANDLE * from.1),
        );
        from = to;
    }
    builder.close();
}

fn paint(bounds: Bounds<Pixels>, at: f32, color: Hsla, window: &mut Window) {
    let Pose { rings, nucleus } = pose(at);
    let scale = f32::from(bounds.size.width) / VIEW;
    let mut outline = PathBuilder::stroke(px(STROKE * scale));
    for (angle, short) in rings {
        ellipse(&mut outline, bounds, angle, LONG, short);
    }
    let mut dot = PathBuilder::fill();
    ellipse(&mut dot, bounds, 0.0, nucleus, nucleus);
    for path in [outline.build(), dot.build()].into_iter().flatten() {
        window.paint_path(path, color);
    }
}

/// See [`think_mark`].
#[derive(IntoElement)]
pub(super) struct ThinkMark {
    id: ElementId,
    size: f32,
    color: Hsla,
}

/// The moving glyph; the still one where motion is reduced or the glyph is not
/// the one drawn here.
pub(super) fn think_mark(id: impl Into<ElementId>, size: f32, color: Hsla) -> ThinkMark {
    ThinkMark {
        id: id.into(),
        size,
        color,
    }
}

/// Whether `assets` holds the app's own `glyph`, not one that a theme put in its place.
pub(super) fn is_ours(glyph: &str, assets: &dyn AssetSource) -> bool {
    let shown = assets.load(&icon_asset_path(glyph, IconWeight::Regular));
    let ours = artwork(glyph).map(|art| art.svg(IconWeight::Regular).as_bytes());
    shown.ok().flatten().as_deref() == ours
}

impl RenderOnce for ThinkMark {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        /// One clock for every mark, so a row that is replaced moves on from where it was.
        static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);
        let Self { id, size, color } = self;
        if super::motion::reduced() || !is_ours(GLYPH, cx.asset_source().as_ref()) {
            return icon(GLYPH).size(size).color(color).into_any_element();
        }
        gpui::live(id, CYCLE, move |_| {
            let at = (EPOCH.elapsed().as_secs_f32() / CYCLE.as_secs_f32()).fract();
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| paint(bounds, at, color, window),
            )
            .size(px(size))
            .flex_none()
        })
        .changing_at(|at| at + 1.0 / FRAMES)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_ui_prelude::DshAssets;
    use dsh_ui_prelude::icons::icon_symbol_id;

    #[test]
    fn it_starts_as_the_still_glyph_and_its_cycles_join() {
        let (start, end) = (pose(0.0), pose(1.0));
        assert!((start.nucleus - NUCLEUS).abs() < 1e-3);
        assert!((start.nucleus - end.nucleus).abs() < 1e-3);
        for (start, end) in start.rings.into_iter().zip(end.rings) {
            assert!((start.1 - 3.232).abs() < 1e-2);
            assert!((start.1 - end.1).abs() < 1e-3);
            assert!((end.0 - start.0 - TAU).abs() < 1e-3);
        }
    }

    #[test]
    fn it_looks_like_an_atom_all_the_way() {
        for step in 0..100 {
            let Pose {
                rings: [one, other],
                nucleus,
            } = pose(step as f32 / 100.0);
            assert!(one.1.max(other.1) > LONG * 0.45, "a ring is open");
            assert!(one.1.max(other.1) < LONG * 0.7, "and is no circle");
            assert!((NUCLEUS - 1e-3..=NUCLEUS * (1.0 + SWELL) + 1e-3).contains(&nucleus));
        }
    }

    #[test]
    fn a_theme_keeps_its_own_glyph() {
        let assets = DshAssets::new();
        assert!(is_ours(GLYPH, &assets));
        let symbol = icon_symbol_id(GLYPH, IconWeight::Regular);
        assets
            .set_icon_replacements([(symbol, "<svg/>".to_owned())].into())
            .unwrap();
        assert!(!is_ours(GLYPH, &assets));
    }
}
