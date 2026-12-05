//! Idiomatic browser-shell presentation seam used by the migration units.
//!
//! The module keeps localization, semantic accessibility, theme class tokens,
//! and stylesheet security platform-neutral. Toolkit-specific adapters consume
//! these projections rather than embedding copy, inline style, or hardcoded
//! color values in renderers.

pub mod boot;
pub mod settings;
pub mod transport;

#[cfg(target_arch = "wasm32")]
#[path = "platform/settings_leptos.rs"]
pub mod settings_leptos;

#[cfg(not(target_arch = "wasm32"))]
pub mod accessibility;
#[cfg(not(target_arch = "wasm32"))]
pub mod app;
#[cfg(not(target_arch = "wasm32"))]
pub mod composition;
#[cfg(not(target_arch = "wasm32"))]
pub mod locale;
#[cfg(not(target_arch = "wasm32"))]
pub mod memory;
#[cfg(not(target_arch = "wasm32"))]
pub mod styling;
#[cfg(not(target_arch = "wasm32"))]
pub mod theme;

#[cfg(not(target_arch = "wasm32"))]
pub use accessibility::{AccessibilityAdapter, AccessibilityNode, LiveRegion, SemanticRole};
#[cfg(not(target_arch = "wasm32"))]
pub use app::*;
pub use boot::*;
#[cfg(not(target_arch = "wasm32"))]
pub use locale::{BrowserCopyKey, BrowserLocalizer};
#[cfg(not(target_arch = "wasm32"))]
pub use memory::{BrowserShellMemoryProfile, MemoryBudgetViolation, validate_memory_budget};
#[cfg(not(target_arch = "wasm32"))]
pub use styling::{
    BASE_STYLESHEET, BRAND_FONT_STYLESHEET, InlineStyleViolation, REQUIRED_STYLESHEETS,
    StylesheetAsset, native_stylesheet_inputs, validate_no_inline_styles,
    validate_stylesheet_inputs,
};
#[cfg(not(target_arch = "wasm32"))]
pub use theme::{BrowserThemeClasses, ThemeClass};

#[cfg(not(target_arch = "wasm32"))]
pub use composition::*;
