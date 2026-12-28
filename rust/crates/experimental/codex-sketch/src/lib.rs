//! The sketch board: its document, the commands that change it, SVG import,
//! painting, and the numbers and pictures a drawing agent works with
//! (codex-subscription `sketch-*.js`). Nothing here reaches the network.
//! DSH's browser page has only the window's half; its boards are the Host's.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[cfg(not(target_arch = "wasm32"))]
mod board;
mod commands;
mod document;
mod effects;
mod formats;
mod gesture;
#[cfg(not(target_arch = "wasm32"))]
mod measure;
mod paint;
#[cfg(not(target_arch = "wasm32"))]
mod preview;
mod remote;
mod replay;
mod state;
#[cfg(not(target_arch = "wasm32"))]
mod store;
mod svg;
mod text;

#[cfg(not(target_arch = "wasm32"))]
pub use board::{Board, Boards, IDLE, Reply, boards, start};
pub use commands::{Report, apply};
pub use document::{
    Brush, Document, Image, Layer, LayerAction, MAX_LAYERS, MAX_STROKES, Point, RATIOS, SIZE, Shape, Stroke, bounds,
    stroke_hit, transform,
};
pub use effects::{Blend, Clip, Gradient};
pub use formats::{decode, encode, import_picture};
pub use gesture::{Gesture, Handle, new_text_bounds, smooth, snap_line};
pub use paint::Painter;
pub use remote::{Act, Feed, Mirror, unpack_all};
pub use replay::{Plan, frame, plan};
pub use state::{CHECKPOINT, Draft, Error, Kind, RunState, Saved, View};
#[cfg(not(target_arch = "wasm32"))]
pub use store::Store;
#[cfg(target_arch = "wasm32")]
pub use text::{learn, wanted};
pub use tiny_skia::Pixmap;

/// Round to `digits` decimals, as `Math.round` does.
fn round(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale + 0.5).floor() / scale
}
