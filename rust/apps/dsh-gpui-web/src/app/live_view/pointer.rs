//! The agent's pointer over the viewed window: the one its cursor has on the
//! screen (`computer-use/vendor/cua-driver/crates/cursor-overlay/src/pointer_art.rs`).
use crate::app::fish;
use gpui::{
    Background, Hsla, PathBuilder, Pixels, Point, Window, linear_color_stop, linear_gradient,
    point, px, rgb,
};

/// Points per unit of the drawing: 20 points high.
const UNIT: f32 = 20. / 720.;
/// How far the glow reaches past the pointer, in points, and its opacity where
/// it starts.
const GLOW_REACH: f32 = 6.;
const GLOW: f32 = 0.4;
const GLOW_LAYERS: u8 = 6;
const BODY: &str = "M53.1874 141.401C43.6735 115.131 68.1463 89.2362 94.9106 97.2524L597.414 247.757C627.725 256.836 633.395 297.305 606.746 314.364L419.962 433.929C414.863 437.193 410.643 441.659 407.672 446.934L298.838 640.167C283.31 667.737 242.586 664.36 231.811 634.609L53.1874 141.401Z";
/// The outermost point of the rounded tip.
const TIP: (f32, f32) = (60., 107.);

/// Paint the pointer with its tip at `at`, `scale` times its usual size.
pub(super) fn paint(at: Point<Pixels>, scale: f32, window: &mut Window) {
    let unit = UNIT * scale;
    let map = |x: f32, y: f32| at + point(px((x - TIP.0) * unit), px((y - TIP.1) * unit));
    let outline = fish::parse(BODY);
    let mut layer = |mut path: PathBuilder, color: Background| {
        for (command, values) in &outline {
            match (command, values.as_slice()) {
                ('M', &[x, y]) => path.move_to(map(x, y)),
                ('L', &[x, y]) => path.line_to(map(x, y)),
                ('C', &[a, b, c, d, x, y]) => path.cubic_bezier_to(map(x, y), map(a, b), map(c, d)),
                _ => path.close(),
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };
    let each = 1. - (1. - GLOW).powf(1. / f32::from(GLOW_LAYERS));
    for step in 1..=GLOW_LAYERS {
        let reach = GLOW_REACH * scale * f32::from(step) / f32::from(GLOW_LAYERS);
        layer(
            PathBuilder::round_stroke(px(102. * unit + 2. * reach)),
            Hsla::from(rgb(0x4d6bfe)).alpha(each).into(),
        );
    }
    layer(
        PathBuilder::round_stroke(px(102. * unit)),
        rgb(0x000000).into(),
    );
    layer(
        PathBuilder::round_stroke(px(82. * unit)),
        rgb(0xffffff).into(),
    );
    let shade = linear_gradient(
        167.,
        linear_color_stop(rgb(0x4d6bfe), 0.13),
        linear_color_stop(rgb(0x1935ba), 0.98),
    );
    layer(PathBuilder::fill(), shade);
}
