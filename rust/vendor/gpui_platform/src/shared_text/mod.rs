//! The pure-Rust text system of the web backend, compiled for macOS so native
//! shapes and draws text with the same code and font files as the browser.
//! Only the glyphs for text no bundled face covers differ: macOS draws those
//! with CoreText where the browser uses its canvas.

#[path = "fallback_glyphs.rs"]
mod browser_glyphs;
#[path = "../web/text_system.rs"]
mod text_system;

pub(crate) use text_system::WebTextSystem as SharedTextSystem;

/// Whether the shared text system is used; `DSH_SHARED_TEXT=0` selects
/// CoreText instead, for comparing the two.
pub(crate) fn selected() -> bool {
    std::env::var_os("DSH_SHARED_TEXT").is_none_or(|value| value != "0")
}

/// The web atlas's tile limit, which caps glyph size on both targets alike.
mod atlas {
    pub(crate) const ATLAS_TEXTURE_SIZE: i32 = 1024;
}
