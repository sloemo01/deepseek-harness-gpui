//! The blinking text caret and selection color shared by every native text field.

use std::time::Duration;

use gpui::{Bounds, Context, Hsla, Pixels, Point, Task, Window, fill, point, px, rgb, size};

use crate::theme::{Appearance, Theme};

/// Chrome's caret spends half a second visible and half a second hidden.
const BLINK: Duration = Duration::from_millis(500);

/// In the native build a caret left still for 10 s stops blinking and stays
/// drawn, as GTK's default `gtk-cursor-blink-timeout` does. Each blink is a
/// GPU frame, and the macOS Metal driver keeps about 150 MiB charged to the
/// process until the GPU has been idle for 2-3 s, so an endless blink pins
/// that memory. The browser build keeps blinking, as the page's own text
/// fields do.
#[cfg(not(target_arch = "wasm32"))]
const BLINKS: Option<u128> = Some(10_000 / BLINK.as_millis());
#[cfg(target_arch = "wasm32")]
const BLINKS: Option<u128> = None;

/// Blink state of one text field's caret.
pub struct Caret {
    at: (usize, usize),
    on: bool,
    timer: Option<Task<()>>,
}

impl Default for Caret {
    fn default() -> Self {
        Self {
            at: (0, 0),
            on: true,
            timer: None,
        }
    }
}

impl Caret {
    /// Show the caret now and start a full blink period at the next paint.
    pub fn restart(&mut self) {
        self.timer = None;
    }

    /// Update the blink while painting and return whether to draw the caret.
    /// `active` is false while the field has no caret, which stops the timer.
    /// A change of `at` (caret offset and text length) restarts the blink,
    /// which ends, caret shown, after [`BLINKS`] blinks.
    /// `caret` returns this state from its owner.
    pub fn blink<V: 'static>(
        &mut self,
        active: bool,
        at: (usize, usize),
        caret: fn(&mut V) -> &mut Caret,
        cx: &mut Context<V>,
    ) -> bool {
        if !active {
            self.timer = None;
            return false;
        }
        if self.timer.is_none() || self.at != at {
            self.at = at;
            self.on = true;
            self.timer = Some(cx.spawn(async move |owner, cx| {
                let blinks = BLINKS.unwrap_or(u128::MAX);
                for blink in 1..=blinks {
                    cx.background_executor().timer(BLINK).await;
                    let alive = owner.update(cx, |owner, cx| {
                        let caret = caret(owner);
                        let on = blink == blinks || !caret.on;
                        if caret.on != on {
                            caret.on = on;
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            }));
        }
        self.on
    }
}

/// Paint a caret as tall as the current font, centered in the line that
/// starts at `origin`.
pub fn paint_caret(origin: Point<Pixels>, line_height: Pixels, color: Hsla, window: &mut Window) {
    let font_size = window.text_style().font_size.to_pixels(window.rem_size());
    let height = px((f32::from(font_size) * 1.2).round());
    let top = px((f32::from(line_height - height) / 2.).floor());
    window.paint_quad(fill(
        Bounds::new(point(origin.x, origin.y + top), size(px(1.), height)),
        color,
    ));
}

/// Chrome's selection background in editable text on macOS.
pub fn selection_color(theme: &Theme) -> Hsla {
    if theme.appearance == Appearance::Dark {
        rgb(0x3b5878).into()
    } else {
        rgb(0xb3d7fe).into()
    }
}
