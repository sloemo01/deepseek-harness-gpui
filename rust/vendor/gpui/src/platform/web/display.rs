use crate::{Bounds, DisplayId, Pixels, PlatformDisplay, point, px, size};
use anyhow::Result;
use uuid::Uuid;

/// The browser viewport, exposed as gpui's only display.
#[derive(Debug)]
pub(crate) struct WebDisplay;

impl WebDisplay {
    pub(crate) fn new() -> Self {
        Self
    }
}

impl PlatformDisplay for WebDisplay {
    fn id(&self) -> DisplayId {
        DisplayId(1)
    }

    fn uuid(&self) -> Result<Uuid> {
        Ok(Uuid::from_u128(1))
    }

    fn bounds(&self) -> Bounds<Pixels> {
        let (width, height) = web_sys::window()
            .map(|window| {
                let dimension = |value: Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue>| {
                    value.ok().and_then(|value| value.as_f64()).unwrap_or(0.0) as f32
                };
                (
                    dimension(window.inner_width()),
                    dimension(window.inner_height()),
                )
            })
            .unwrap_or((0.0, 0.0));
        Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(width), px(height)),
        }
    }
}
