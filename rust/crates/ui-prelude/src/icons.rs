//! Product icon artwork (`ui-primitives/src/icons/artwork.ts`) as native SVG elements.

use std::time::Duration;

use gpui::{
    App, ElementId, Hsla, Instant, IntoElement, RenderOnce, SharedString, Styled, Transformation, Window, px, radians, svg,
};

pub use crate::generated::icons::{FISH_LOGO_SVG, FISH_LOGO_VIEWBOX, ICON_ARTWORK};
use crate::theme::ActiveTheme;

/// `ICON_REGULAR_STROKE`.
pub const ICON_REGULAR_STROKE: f32 = 1.0;
/// `ICON_MEDIUM_STROKE`.
pub const ICON_MEDIUM_STROKE: f32 = 1.3;
/// Asset path of the DeepSeek fish mark.
pub const FISH_LOGO_ASSET: &str = "brand/fish-logo.svg";

/// One glyph: default height, optional `[w, h]` box, and its two stroke weights.
#[derive(Clone, Copy, Debug)]
pub struct IconArtwork {
    pub glyph: &'static str,
    pub size: u32,
    pub aspect: Option<(u32, u32)>,
    pub regular: &'static str,
    pub medium: &'static str,
}

impl IconArtwork {
    pub fn svg(&self, weight: IconWeight) -> &'static str {
        match weight {
            IconWeight::Regular => self.regular,
            IconWeight::Medium => self.medium,
        }
    }

    /// Rendered `(width, height)` for a requested height (`IconProps.size`).
    pub fn box_size(&self, height: f32) -> (f32, f32) {
        match self.aspect {
            Some((w, h)) => (height * w as f32 / h as f32, height),
            None => (height, height),
        }
    }
}

/// Stroke weight variant (`IconWeight`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IconWeight {
    #[default]
    Regular,
    Medium,
}

impl IconWeight {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Regular => "regular",
            Self::Medium => "medium",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "regular" => Some(Self::Regular),
            "medium" => Some(Self::Medium),
            _ => None,
        }
    }
}

/// A 24 by 24 outline of the sketch board (`workspace-icons.jsx`).
macro_rules! sketch_icon {
    ($name:literal, $path:literal) => {
        IconArtwork {
            glyph: concat!("sketch-", $name),
            size: 24,
            aspect: None,
            regular: sketch_icon!(@ "1.8", $path),
            medium: sketch_icon!(@ "2.1", $path),
        }
    };
    (@ $width:literal, $path:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width=""#,
            $width,
            r#"" stroke-linecap="round" stroke-linejoin="round"><path d=""#,
            $path,
            r#""></path></svg>"#
        )
    };
}

/// rc.3 product glyphs that the generated table, built from 0.2.3, lacks:
/// the Session island's activity icons and the computer-use action glyphs
/// (`dsh-client-ui-primitives` `artwork.ts`)
/// and the seven-state activity status glyphs (`ActivityStatusIcon.tsx`; `running`
/// draws the ongoing state dot instead).
const RC3_ARTWORK: &[IconArtwork] = &[
    IconArtwork {
        glyph: "list-panel-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1" stroke-linecap="round"><path vector-effect="non-scaling-stroke" d="M13.5 1.5H2.5C1.94772 1.5 1.5 1.94772 1.5 2.5V13.5C1.5 14.0523 1.94772 14.5 2.5 14.5H13.5C14.0523 14.5 14.5 14.0523 14.5 13.5V2.5C14.5 1.94772 14.0523 1.5 13.5 1.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 1.5V14.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M3.8 5H5.7M3.8 8H5.7M3.8 11H5.7" stroke="currentColor"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3" stroke-linecap="round"><path vector-effect="non-scaling-stroke" d="M13.5 1.5H2.5C1.94772 1.5 1.5 1.94772 1.5 2.5V13.5C1.5 14.0523 1.94772 14.5 2.5 14.5H13.5C14.0523 14.5 14.5 14.0523 14.5 13.5V2.5C14.5 1.94772 14.0523 1.5 13.5 1.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 1.5V14.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M3.8 5H5.7M3.8 8H5.7M3.8 11H5.7" stroke="currentColor"></path></svg>"##,
    },
    IconArtwork {
        glyph: "commit-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.25" stroke-linecap="round"><circle cx="8" cy="8" r="2.75" stroke="currentColor"></circle><path d="M1.5 8h3.75M10.75 8h3.75" stroke="currentColor"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.5" stroke-linecap="round"><circle cx="8" cy="8" r="2.75" stroke="currentColor"></circle><path d="M1.5 8h3.75M10.75 8h3.75" stroke="currentColor"></path></svg>"##,
    },
    IconArtwork {
        glyph: "hub-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1" stroke-linecap="round"><circle vector-effect="non-scaling-stroke" cx="8" cy="9.35" r="2" stroke="currentColor"></circle><path vector-effect="non-scaling-stroke" d="M8 7.35V5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M9.73 10.35L11.7 11.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M6.27 10.35L4.3 11.5" stroke="currentColor"></path><circle vector-effect="non-scaling-stroke" cx="8" cy="3.5" r="1.5" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="13" cy="12.25" r="1.5" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="3" cy="12.25" r="1.5" stroke="currentColor"></circle></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3" stroke-linecap="round"><circle vector-effect="non-scaling-stroke" cx="8" cy="9.35" r="2" stroke="currentColor"></circle><path vector-effect="non-scaling-stroke" d="M8 7.35V5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M9.73 10.35L11.7 11.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M6.27 10.35L4.3 11.5" stroke="currentColor"></path><circle vector-effect="non-scaling-stroke" cx="8" cy="3.5" r="1.5" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="13" cy="12.25" r="1.5" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="3" cy="12.25" r="1.5" stroke="currentColor"></circle></svg>"##,
    },
    IconArtwork {
        glyph: "quote-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1" stroke-linecap="round"><path vector-effect="non-scaling-stroke" d="M2.5 5.4C2.5 4.1 3.05 3.25 3.8 2.8" stroke="currentColor"></path><path d="M2 4.9H3.5C3.94183 4.9 4.3 5.25817 4.3 5.7V6.2C4.3 6.64183 3.94183 7 3.5 7H2.5C2.22386 7 2 6.77614 2 6.5V4.9Z" fill="currentColor"></path><path vector-effect="non-scaling-stroke" d="M5.9 5.4C5.9 4.1 6.45 3.25 7.2 2.8" stroke="currentColor"></path><path d="M5.4 4.9H6.9C7.34183 4.9 7.7 5.25817 7.7 5.7V6.2C7.7 6.64183 7.34183 7 6.9 7H5.9C5.62386 7 5.4 6.77614 5.4 6.5V4.9Z" fill="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.5 3H14" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.5 6.5H14" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.5 10H14" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.5 13.5H14" stroke="currentColor"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3" stroke-linecap="round"><path vector-effect="non-scaling-stroke" d="M2.5 5.4C2.5 4.1 3.05 3.25 3.8 2.8" stroke="currentColor"></path><path d="M2 4.9H3.5C3.94183 4.9 4.3 5.25817 4.3 5.7V6.2C4.3 6.64183 3.94183 7 3.5 7H2.5C2.22386 7 2 6.77614 2 6.5V4.9Z" fill="currentColor"></path><path vector-effect="non-scaling-stroke" d="M5.9 5.4C5.9 4.1 6.45 3.25 7.2 2.8" stroke="currentColor"></path><path d="M5.4 4.9H6.9C7.34183 4.9 7.7 5.25817 7.7 5.7V6.2C7.7 6.64183 7.34183 7 6.9 7H5.9C5.62386 7 5.4 6.77614 5.4 6.5V4.9Z" fill="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.5 3H14" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.5 6.5H14" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.5 10H14" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M2.5 13.5H14" stroke="currentColor"></path></svg>"##,
    },
    IconArtwork {
        glyph: "wifi-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1"><path d="M1.636 6.236A9 9 0 0 1 14.364 6.236"></path><path d="M3.757 8.357A6 6 0 0 1 12.243 8.357"></path><path d="M5.879 10.479A3 3 0 0 1 10.121 10.479"></path><circle cx="8" cy="12.6" r="0.85" fill="currentColor" stroke="none"></circle></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1.3"><path d="M1.636 6.236A9 9 0 0 1 14.364 6.236"></path><path d="M3.757 8.357A6 6 0 0 1 12.243 8.357"></path><path d="M5.879 10.479A3 3 0 0 1 10.121 10.479"></path><circle cx="8" cy="12.6" r="0.85" fill="currentColor" stroke="none"></circle></svg>"##,
    },
    IconArtwork {
        glyph: "wifi-off-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1"><mask id="dsw-icon-wifi-off-outline-regular-mask" maskUnits="userSpaceOnUse" x="0" y="0" width="16" height="16"><rect x="0" y="0" width="16" height="16" fill="white" stroke="none"></rect><path d="m2.4 2.4 11.2 11.2" stroke="black" stroke-width="4"></path></mask><g mask="url(#dsw-icon-wifi-off-outline-regular-mask)"><path d="M1.636 6.236A9 9 0 0 1 14.364 6.236"></path><path d="M3.757 8.357A6 6 0 0 1 12.243 8.357"></path><path d="M5.879 10.479A3 3 0 0 1 10.121 10.479"></path><circle cx="8" cy="12.6" r="0.85" fill="currentColor" stroke="none"></circle></g><path d="m2.4 2.4 11.2 11.2"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1.3"><mask id="dsw-icon-wifi-off-outline-medium-mask" maskUnits="userSpaceOnUse" x="0" y="0" width="16" height="16"><rect x="0" y="0" width="16" height="16" fill="white" stroke="none"></rect><path d="m2.4 2.4 11.2 11.2" stroke="black" stroke-width="4.3"></path></mask><g mask="url(#dsw-icon-wifi-off-outline-medium-mask)"><path d="M1.636 6.236A9 9 0 0 1 14.364 6.236"></path><path d="M3.757 8.357A6 6 0 0 1 12.243 8.357"></path><path d="M5.879 10.479A3 3 0 0 1 10.121 10.479"></path><circle cx="8" cy="12.6" r="0.85" fill="currentColor" stroke="none"></circle></g><path d="m2.4 2.4 11.2 11.2"></path></svg>"##,
    },
    IconArtwork {
        glyph: "agents-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1" stroke-linecap="round" stroke-linejoin="round"><rect vector-effect="non-scaling-stroke" x="2.6" y="3.35" width="7.6" height="5.4" rx="1.8" stroke="currentColor"></rect><path vector-effect="non-scaling-stroke" d="M6.4 3.35V1.85" stroke="currentColor"></path><circle cx="5.05" cy="6.05" r="0.65" fill="currentColor"></circle><circle cx="7.75" cy="6.05" r="0.65" fill="currentColor"></circle><path vector-effect="non-scaling-stroke" d="M2.15 13.85C2.15 11.45 4 10.45 6.4 10.45C8.8 10.45 10.65 11.45 10.65 13.85" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11.95 4.45H12.15C12.9 4.45 13.4 4.95 13.4 5.7V7.5C13.4 8.25 12.9 8.75 12.15 8.75H11.95" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11.9 10.95C13.05 11.3 13.8 12.2 13.85 13.85" stroke="currentColor"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><rect vector-effect="non-scaling-stroke" x="2.6" y="3.35" width="7.6" height="5.4" rx="1.8" stroke="currentColor"></rect><path vector-effect="non-scaling-stroke" d="M6.4 3.35V1.85" stroke="currentColor"></path><circle cx="5.05" cy="6.05" r="0.65" fill="currentColor"></circle><circle cx="7.75" cy="6.05" r="0.65" fill="currentColor"></circle><path vector-effect="non-scaling-stroke" d="M2.15 13.85C2.15 11.45 4 10.45 6.4 10.45C8.8 10.45 10.65 11.45 10.65 13.85" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11.95 4.45H12.15C12.9 4.45 13.4 4.95 13.4 5.7V7.5C13.4 8.25 12.9 8.75 12.15 8.75H11.95" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11.9 10.95C13.05 11.3 13.8 12.2 13.85 13.85" stroke="currentColor"></path></svg>"##,
    },
    IconArtwork {
        glyph: "cursor-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1"><path vector-effect="non-scaling-stroke" d="M3.385 3.66A0.6 0.6 0 0 1 4.16 2.885L13.344 6.417A0.5 0.5 0 0 1 13.333 7.354L9.7 8.657A0.9 0.9 0 0 0 9.157 9.2L7.854 12.833A0.5 0.5 0 0 1 6.917 12.844Z" stroke="currentColor"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3"><path vector-effect="non-scaling-stroke" d="M3.385 3.66A0.6 0.6 0 0 1 4.16 2.885L13.344 6.417A0.5 0.5 0 0 1 13.333 7.354L9.7 8.657A0.9 0.9 0 0 0 9.157 9.2L7.854 12.833A0.5 0.5 0 0 1 6.917 12.844Z" stroke="currentColor"></path></svg>"##,
    },
    IconArtwork {
        glyph: "keyboard-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1"><path vector-effect="non-scaling-stroke" d="M3 3.5H13C13.8284 3.5 14.5 4.17157 14.5 5V11C14.5 11.8284 13.8284 12.5 13 12.5H3C2.17157 12.5 1.5 11.8284 1.5 11V5C1.5 4.17157 2.17157 3.5 3 3.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M4.25 6.5H4.26M6.75 6.5H6.76M9.25 6.5H9.26M11.75 6.5H11.76" stroke="currentColor" stroke-linecap="round"></path><path vector-effect="non-scaling-stroke" d="M5.5 9.5H10.5" stroke="currentColor" stroke-linecap="round"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3"><path vector-effect="non-scaling-stroke" d="M3 3.5H13C13.8284 3.5 14.5 4.17157 14.5 5V11C14.5 11.8284 13.8284 12.5 13 12.5H3C2.17157 12.5 1.5 11.8284 1.5 11V5C1.5 4.17157 2.17157 3.5 3 3.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M4.25 6.5H4.26M6.75 6.5H6.76M9.25 6.5H9.26M11.75 6.5H11.76" stroke="currentColor" stroke-linecap="round"></path><path vector-effect="non-scaling-stroke" d="M5.5 9.5H10.5" stroke="currentColor" stroke-linecap="round"></path></svg>"##,
    },
    IconArtwork {
        glyph: "screenshot-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1"><path vector-effect="non-scaling-stroke" d="M1.5 5V3.5C1.5 2.39543 2.39543 1.5 3.5 1.5H5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11 1.5H12.5C13.6046 1.5 14.5 2.39543 14.5 3.5V5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M14.5 11V12.5C14.5 13.6046 13.6046 14.5 12.5 14.5H11" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M5 14.5H3.5C2.39543 14.5 1.5 13.6046 1.5 12.5V11" stroke="currentColor"></path><circle vector-effect="non-scaling-stroke" cx="8" cy="8" r="3" stroke="currentColor"></circle></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3"><path vector-effect="non-scaling-stroke" d="M1.5 5V3.5C1.5 2.39543 2.39543 1.5 3.5 1.5H5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11 1.5H12.5C13.6046 1.5 14.5 2.39543 14.5 3.5V5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M14.5 11V12.5C14.5 13.6046 13.6046 14.5 12.5 14.5H11" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M5 14.5H3.5C2.39543 14.5 1.5 13.6046 1.5 12.5V11" stroke="currentColor"></path><circle vector-effect="non-scaling-stroke" cx="8" cy="8" r="3" stroke="currentColor"></circle></svg>"##,
    },
    IconArtwork {
        glyph: "window-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1"><path vector-effect="non-scaling-stroke" d="M3 2.5H13C13.8284 2.5 14.5 3.17157 14.5 4V12C14.5 12.8284 13.8284 13.5 13 13.5H3C2.17157 13.5 1.5 12.8284 1.5 12V4C1.5 3.17157 2.17157 2.5 3 2.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M1.5 6.5H14.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M3.5 4.5H6.5" stroke="currentColor"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3"><path vector-effect="non-scaling-stroke" d="M3 2.5H13C13.8284 2.5 14.5 3.17157 14.5 4V12C14.5 12.8284 13.8284 13.5 13 13.5H3C2.17157 13.5 1.5 12.8284 1.5 12V4C1.5 3.17157 2.17157 2.5 3 2.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M1.5 6.5H14.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M3.5 4.5H6.5" stroke="currentColor"></path></svg>"##,
    },
    IconArtwork {
        glyph: "terminal-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1" stroke-linecap="round" stroke-linejoin="round"><rect vector-effect="non-scaling-stroke" x="1.5" y="2.5" width="13" height="11" rx="2" stroke="currentColor"></rect><path vector-effect="non-scaling-stroke" d="M4.5 6L6.75 8L4.5 10" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 10H11.25" stroke="currentColor"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><rect vector-effect="non-scaling-stroke" x="1.5" y="2.5" width="13" height="11" rx="2" stroke="currentColor"></rect><path vector-effect="non-scaling-stroke" d="M4.5 6L6.75 8L4.5 10" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 10H11.25" stroke="currentColor"></path></svg>"##,
    },
    IconArtwork {
        glyph: "activity-attention",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path fill-rule="evenodd" clip-rule="evenodd" fill="currentColor" d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1ZM8 4.05a.75.75 0 0 1 .75.75v3.6a.75.75 0 0 1-1.5 0V4.8a.75.75 0 0 1 .75-.75ZM8 10.32a.88.88 0 1 1 0 1.76.88.88 0 0 1 0-1.76Z"/></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path fill-rule="evenodd" clip-rule="evenodd" fill="currentColor" d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1ZM8 4.05a.75.75 0 0 1 .75.75v3.6a.75.75 0 0 1-1.5 0V4.8a.75.75 0 0 1 .75-.75ZM8 10.32a.88.88 0 1 1 0 1.76.88.88 0 0 1 0-1.76Z"/></svg>"##,
    },
    IconArtwork {
        glyph: "activity-waiting",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.333" stroke="currentColor" stroke-width="1.333"/><path d="M8 4.75V8.15L10.35 9.55" stroke="currentColor" stroke-width="1.333" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.333" stroke="currentColor" stroke-width="1.333"/><path d="M8 4.75V8.15L10.35 9.55" stroke="currentColor" stroke-width="1.333" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
    },
    IconArtwork {
        glyph: "activity-done",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.333" stroke="currentColor" stroke-width="1.333"/><path d="M5.25 8.15L7.1 10L10.95 6.15" stroke="currentColor" stroke-width="1.333" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.333" stroke="currentColor" stroke-width="1.333"/><path d="M5.25 8.15L7.1 10L10.95 6.15" stroke="currentColor" stroke-width="1.333" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
    },
    IconArtwork {
        glyph: "activity-failed",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.333" stroke="currentColor" stroke-width="1.333"/><path d="M5.75 5.75L10.25 10.25M10.25 5.75L5.75 10.25" stroke="currentColor" stroke-width="1.333" stroke-linecap="round"/></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.333" stroke="currentColor" stroke-width="1.333"/><path d="M5.75 5.75L10.25 10.25M10.25 5.75L5.75 10.25" stroke="currentColor" stroke-width="1.333" stroke-linecap="round"/></svg>"##,
    },
    IconArtwork {
        glyph: "activity-canceled",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.333" stroke="currentColor" stroke-width="1.333"/><path d="M5.4 5.4L10.6 10.6" stroke="currentColor" stroke-width="1.333" stroke-linecap="round"/></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.333" stroke="currentColor" stroke-width="1.333"/><path d="M5.4 5.4L10.6 10.6" stroke="currentColor" stroke-width="1.333" stroke-linecap="round"/></svg>"##,
    },
    IconArtwork {
        glyph: "activity-inactive",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.333" stroke="currentColor" stroke-width="1.333"/><path d="M5.35 8H10.65" stroke="currentColor" stroke-width="1.333" stroke-linecap="round"/></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.333" stroke="currentColor" stroke-width="1.333"/><path d="M5.35 8H10.65" stroke="currentColor" stroke-width="1.333" stroke-linecap="round"/></svg>"##,
    },
];

/// Glyphs added in 0.4.
const ARTWORK_0_4: &[IconArtwork] = &[
    IconArtwork {
        glyph: "arrow-big-up-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="1.5 1.5 13 13" fill="none" stroke="currentColor" stroke-width="1"><path vector-effect="non-scaling-stroke" d="M5.707 10.5V8.5H2.65L8 2.5L13.35 8.5H10.293V10.5H5.707Z"></path><path vector-effect="non-scaling-stroke" d="M5.8 13.5H10.2"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="1.5 1.5 13 13" fill="none" stroke="currentColor" stroke-width="1.3"><path vector-effect="non-scaling-stroke" d="M5.707 10.5V8.5H2.65L8 2.5L13.35 8.5H10.293V10.5H5.707Z"></path><path vector-effect="non-scaling-stroke" d="M5.8 13.5H10.2"></path></svg>"##,
    },
    IconArtwork {
        glyph: "disable-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0.5 0.5 15 15" fill="none" stroke="currentColor" stroke-width="1"><circle vector-effect="non-scaling-stroke" cx="8" cy="8" r="6"></circle><path vector-effect="non-scaling-stroke" d="M5.667 8H10.333"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0.5 0.5 15 15" fill="none" stroke="currentColor" stroke-width="1.3"><circle vector-effect="non-scaling-stroke" cx="8" cy="8" r="6"></circle><path vector-effect="non-scaling-stroke" d="M5.667 8H10.333"></path></svg>"##,
    },
    IconArtwork {
        glyph: "enable-fill",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="1.5 1.5 21 21" fill="none" stroke="currentColor" stroke-width="0.8" stroke-linejoin="round"><path fill="currentColor" d="M7.5293 6.6753C7.4768 6.1289 7.93 5.5686 8.2591 5.1793C9.4352 3.7881 11.4391 3.4072 13.1357 3.8975C14.8636 4.3969 15.6263 6.1291 16.3908 7.5952C16.7531 8.2899 17.1769 9.046 17.192 9.8503C17.2016 10.3559 17.0174 10.8474 16.8836 11.3278C16.7224 11.9066 16.5861 12.492 16.4251 13.0709C16.2667 13.6401 16.123 14.2132 15.9905 14.789C15.9285 15.0588 15.9047 15.4386 15.6935 15.6439C15.513 15.8194 15.0838 15.8597 14.9405 15.612C14.8754 15.4993 14.8944 15.3457 14.9104 15.2233C14.9609 14.836 15.1134 14.4683 15.2129 14.0925C15.3641 13.5216 15.468 12.9393 15.6165 12.3677C15.8183 11.5913 16.1325 10.8153 16.1226 10.0009C16.1145 9.3273 15.8148 8.735 15.5423 8.1362C15.1976 7.3788 14.8793 6.5984 14.3688 5.9332C13.346 4.6009 11.4366 4.2748 9.9722 5.0491C9.5702 5.2617 9.2086 5.5486 8.9369 5.915C8.7018 6.2322 8.5339 6.6242 8.2368 6.8912C7.9879 7.1149 7.5664 7.0613 7.5293 6.6753Z"></path><path fill="currentColor" d="M2.5 16.0045C2.4975 15.4986 2.6118 14.9976 2.796 14.5281C2.9561 14.1201 3.1332 13.7071 3.3889 13.3487C3.9708 12.5335 4.7991 11.8852 5.6966 11.4508C6.7026 10.9639 7.7951 10.6875 8.8342 10.2833C9.7088 9.9431 10.583 9.5924 11.4633 9.2689C11.8194 9.138 12.3539 9.087 12.3671 9.6097C12.3746 9.9082 12.0883 10.0737 11.8499 10.1857C11.2716 10.4574 10.6251 10.5751 10.0281 10.8025C7.9055 11.6114 5.1916 12.1834 3.9687 14.3068C3.0821 15.846 3.6354 17.914 5.1517 18.8293C5.5891 19.0933 6.0771 19.2449 6.5878 19.2658C7.0444 19.2845 7.5142 19.1994 7.9669 19.2808C8.2967 19.34 8.573 19.6646 8.3172 19.9862C8.1705 20.1707 7.9162 20.2465 7.6939 20.2851C7.214 20.3682 6.6927 20.3249 6.2137 20.2523C4.143 19.9385 2.5102 18.1106 2.5 16.0045Z"></path><path fill="currentColor" d="M7.7521 15.2566C7.7348 14.9058 8.0608 14.7424 8.3758 14.8098C8.6525 14.869 8.9063 15.0919 9.1296 15.2537C9.2262 15.3236 9.3219 15.3947 9.4178 15.4655C9.5373 15.5537 9.6571 15.6416 9.779 15.7264C10.7317 16.3896 11.6998 17.0316 12.6629 17.6796C13.3414 18.1363 13.9912 18.6894 14.7556 18.9983C15.3469 19.2371 15.9933 19.3101 16.6266 19.3141C18.2883 19.3247 20.1093 18.4754 20.4423 16.6913C20.4971 16.3975 20.5055 16.096 20.4738 15.799C20.4187 15.2827 20.1432 14.8767 19.8932 14.438C19.7731 14.2272 19.6168 13.9335 19.7602 13.6945C20.0411 13.2263 20.6304 13.6868 20.8304 13.9591C21.3432 14.6572 21.5604 15.6291 21.48 16.4825C21.4402 16.9044 21.3379 17.3211 21.1768 17.713C20.2112 20.0617 17.1905 20.7486 14.9423 20.0677C13.4591 19.6184 12.2632 18.5629 10.9966 17.7177C10.1888 17.1787 9.3946 16.6198 8.5861 16.0819C8.304 15.8942 7.7718 15.6544 7.7521 15.2566Z"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="1.5 1.5 21 21" fill="none" stroke="currentColor" stroke-width="0.8" stroke-linejoin="round"><path fill="currentColor" d="M7.5293 6.6753C7.4768 6.1289 7.93 5.5686 8.2591 5.1793C9.4352 3.7881 11.4391 3.4072 13.1357 3.8975C14.8636 4.3969 15.6263 6.1291 16.3908 7.5952C16.7531 8.2899 17.1769 9.046 17.192 9.8503C17.2016 10.3559 17.0174 10.8474 16.8836 11.3278C16.7224 11.9066 16.5861 12.492 16.4251 13.0709C16.2667 13.6401 16.123 14.2132 15.9905 14.789C15.9285 15.0588 15.9047 15.4386 15.6935 15.6439C15.513 15.8194 15.0838 15.8597 14.9405 15.612C14.8754 15.4993 14.8944 15.3457 14.9104 15.2233C14.9609 14.836 15.1134 14.4683 15.2129 14.0925C15.3641 13.5216 15.468 12.9393 15.6165 12.3677C15.8183 11.5913 16.1325 10.8153 16.1226 10.0009C16.1145 9.3273 15.8148 8.735 15.5423 8.1362C15.1976 7.3788 14.8793 6.5984 14.3688 5.9332C13.346 4.6009 11.4366 4.2748 9.9722 5.0491C9.5702 5.2617 9.2086 5.5486 8.9369 5.915C8.7018 6.2322 8.5339 6.6242 8.2368 6.8912C7.9879 7.1149 7.5664 7.0613 7.5293 6.6753Z"></path><path fill="currentColor" d="M2.5 16.0045C2.4975 15.4986 2.6118 14.9976 2.796 14.5281C2.9561 14.1201 3.1332 13.7071 3.3889 13.3487C3.9708 12.5335 4.7991 11.8852 5.6966 11.4508C6.7026 10.9639 7.7951 10.6875 8.8342 10.2833C9.7088 9.9431 10.583 9.5924 11.4633 9.2689C11.8194 9.138 12.3539 9.087 12.3671 9.6097C12.3746 9.9082 12.0883 10.0737 11.8499 10.1857C11.2716 10.4574 10.6251 10.5751 10.0281 10.8025C7.9055 11.6114 5.1916 12.1834 3.9687 14.3068C3.0821 15.846 3.6354 17.914 5.1517 18.8293C5.5891 19.0933 6.0771 19.2449 6.5878 19.2658C7.0444 19.2845 7.5142 19.1994 7.9669 19.2808C8.2967 19.34 8.573 19.6646 8.3172 19.9862C8.1705 20.1707 7.9162 20.2465 7.6939 20.2851C7.214 20.3682 6.6927 20.3249 6.2137 20.2523C4.143 19.9385 2.5102 18.1106 2.5 16.0045Z"></path><path fill="currentColor" d="M7.7521 15.2566C7.7348 14.9058 8.0608 14.7424 8.3758 14.8098C8.6525 14.869 8.9063 15.0919 9.1296 15.2537C9.2262 15.3236 9.3219 15.3947 9.4178 15.4655C9.5373 15.5537 9.6571 15.6416 9.779 15.7264C10.7317 16.3896 11.6998 17.0316 12.6629 17.6796C13.3414 18.1363 13.9912 18.6894 14.7556 18.9983C15.3469 19.2371 15.9933 19.3101 16.6266 19.3141C18.2883 19.3247 20.1093 18.4754 20.4423 16.6913C20.4971 16.3975 20.5055 16.096 20.4738 15.799C20.4187 15.2827 20.1432 14.8767 19.8932 14.438C19.7731 14.2272 19.6168 13.9335 19.7602 13.6945C20.0411 13.2263 20.6304 13.6868 20.8304 13.9591C21.3432 14.6572 21.5604 15.6291 21.48 16.4825C21.4402 16.9044 21.3379 17.3211 21.1768 17.713C20.2112 20.0617 17.1905 20.7486 14.9423 20.0677C13.4591 19.6184 12.2632 18.5629 10.9966 17.7177C10.1888 17.1787 9.3946 16.6198 8.5861 16.0819C8.304 15.8942 7.7718 15.6544 7.7521 15.2566Z"></path></svg>"##,
    },
    IconArtwork {
        glyph: "git-branch-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1"><path vector-effect="non-scaling-stroke" d="M4.5 5.1V10.9" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11.5 5.1C11.5 7.7 8.7 8.6 4.5 9.6" stroke="currentColor"></path><circle vector-effect="non-scaling-stroke" cx="4.5" cy="3.5" r="1.6" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="11.5" cy="3.5" r="1.6" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="4.5" cy="12.5" r="1.6" stroke="currentColor"></circle></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3"><path vector-effect="non-scaling-stroke" d="M4.5 5.1V10.9" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M11.5 5.1C11.5 7.7 8.7 8.6 4.5 9.6" stroke="currentColor"></path><circle vector-effect="non-scaling-stroke" cx="4.5" cy="3.5" r="1.6" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="11.5" cy="3.5" r="1.6" stroke="currentColor"></circle><circle vector-effect="non-scaling-stroke" cx="4.5" cy="12.5" r="1.6" stroke="currentColor"></circle></svg>"##,
    },
    IconArtwork {
        glyph: "package-add-outline",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1 -1 26 26" fill="none" stroke="currentColor" stroke-width="1" stroke-linecap="round" stroke-linejoin="round"><path vector-effect="non-scaling-stroke" d="M12 22V12"></path><path vector-effect="non-scaling-stroke" d="M16 17h6"></path><path vector-effect="non-scaling-stroke" d="M19 14v6"></path><path vector-effect="non-scaling-stroke" d="M21 10.535V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.729l7 4a2 2 0 0 0 2 .001l1.675-.955"></path><path vector-effect="non-scaling-stroke" d="M3.29 7 12 12l8.71-5"></path><path vector-effect="non-scaling-stroke" d="m7.5 4.27 8.997 5.148"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1 -1 26 26" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path vector-effect="non-scaling-stroke" d="M12 22V12"></path><path vector-effect="non-scaling-stroke" d="M16 17h6"></path><path vector-effect="non-scaling-stroke" d="M19 14v6"></path><path vector-effect="non-scaling-stroke" d="M21 10.535V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.729l7 4a2 2 0 0 0 2 .001l1.675-.955"></path><path vector-effect="non-scaling-stroke" d="M3.29 7 12 12l8.71-5"></path><path vector-effect="non-scaling-stroke" d="m7.5 4.27 8.997 5.148"></path></svg>"##,
    },
];

/// Marks of plugins that draw their own icon rather than a product glyph.
const PLUGIN_ARTWORK: &[IconArtwork] = &[
    // `subscription-settings-entry.js` SubscriptionSettingsIcon.
    IconArtwork {
        glyph: "codex-subscription",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="5.5" width="20" height="13" rx="2.1" stroke="currentColor"></rect><path d="M2 9.5h20M5 13.5h4.5m5.75-1.1-1.5 1.5 1.5 1.5m2.25-3 1.5 1.5-1.5 1.5" stroke="currentColor"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="5.5" width="20" height="13" rx="2.1" stroke="currentColor"></rect><path d="M2 9.5h20M5 13.5h4.5m5.75-1.1-1.5 1.5 1.5 1.5m2.25-3 1.5 1.5-1.5 1.5" stroke="currentColor"></path></svg>"##,
    },
    // The marks of a voice call (client-voice-call.jsx).
    IconArtwork {
        glyph: "voice-bars",
        size: 20,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="none"><path d="M4 8.5v3M7 5.5v9M10 3v14M13 6v8M16 8.5v3" stroke="currentColor" stroke-linecap="round" stroke-width="2.2"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="none"><path d="M4 8.5v3M7 5.5v9M10 3v14M13 6v8M16 8.5v3" stroke="currentColor" stroke-linecap="round" stroke-width="2.2"></path></svg>"##,
    },
    IconArtwork {
        glyph: "voice-end",
        size: 14,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14" fill="none"><path d="M3 3l8 8M11 3l-8 8" stroke="currentColor" stroke-linecap="round" stroke-width="2"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14" fill="none"><path d="M3 3l8 8M11 3l-8 8" stroke="currentColor" stroke-linecap="round" stroke-width="2"></path></svg>"##,
    },
    IconArtwork {
        glyph: "voice-mic",
        size: 18,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none"><rect x="6.2" y="1.8" width="5.6" height="9" rx="2.8" stroke="currentColor" stroke-width="1.5"></rect><path d="M3.5 8.4a5.5 5.5 0 0 0 11 0M9 13.9v2.3" stroke="currentColor" stroke-linecap="round" stroke-width="1.5"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none"><rect x="6.2" y="1.8" width="5.6" height="9" rx="2.8" stroke="currentColor" stroke-width="1.5"></rect><path d="M3.5 8.4a5.5 5.5 0 0 0 11 0M9 13.9v2.3" stroke="currentColor" stroke-linecap="round" stroke-width="1.5"></path></svg>"##,
    },
    IconArtwork {
        glyph: "voice-mic-off",
        size: 18,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none"><rect x="6.2" y="1.8" width="5.6" height="9" rx="2.8" stroke="currentColor" stroke-width="1.5"></rect><path d="M3.5 8.4a5.5 5.5 0 0 0 11 0M9 13.9v2.3" stroke="currentColor" stroke-linecap="round" stroke-width="1.5"></path><path d="M2.8 15.2 15.2 2.8" stroke="currentColor" stroke-linecap="round" stroke-width="1.7"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none"><rect x="6.2" y="1.8" width="5.6" height="9" rx="2.8" stroke="currentColor" stroke-width="1.5"></rect><path d="M3.5 8.4a5.5 5.5 0 0 0 11 0M9 13.9v2.3" stroke="currentColor" stroke-linecap="round" stroke-width="1.5"></path><path d="M2.8 15.2 15.2 2.8" stroke="currentColor" stroke-linecap="round" stroke-width="1.7"></path></svg>"##,
    },
    IconArtwork {
        glyph: "voice-speaker",
        size: 18,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none"><path d="M3 7h2.6L9.5 3.8v10.4L5.6 11H3z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"></path><path d="M12.3 6.5a3.6 3.6 0 0 1 0 5M14.4 4.6a6.4 6.4 0 0 1 0 8.8" stroke="currentColor" stroke-linecap="round" stroke-width="1.5"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none"><path d="M3 7h2.6L9.5 3.8v10.4L5.6 11H3z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"></path><path d="M12.3 6.5a3.6 3.6 0 0 1 0 5M14.4 4.6a6.4 6.4 0 0 1 0 8.8" stroke="currentColor" stroke-linecap="round" stroke-width="1.5"></path></svg>"##,
    },
    IconArtwork {
        glyph: "voice-speaker-off",
        size: 18,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none"><path d="M3 7h2.6L9.5 3.8v10.4L5.6 11H3z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"></path><path d="M12.6 6.6l3.2 4.8M15.8 6.6l-3.2 4.8" stroke="currentColor" stroke-linecap="round" stroke-width="1.5"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none"><path d="M3 7h2.6L9.5 3.8v10.4L5.6 11H3z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"></path><path d="M12.6 6.6l3.2 4.8M15.8 6.6l-3.2 4.8" stroke="currentColor" stroke-linecap="round" stroke-width="1.5"></path></svg>"##,
    },
    sketch_icon!("select", "M5 3l14 9-7 2-3 7-4-18z"),
    sketch_icon!("text", "M4 5h16M12 5v15M8 20h8M4 5v3M20 5v3"),
    sketch_icon!("arrow", "M4 20L20 4M10 4h10v10"),
    sketch_icon!("line", "M4 20L20 4"),
    sketch_icon!("layers", "M12 3L2 8l10 5 10-5-10-5zM2 12l10 5 10-5M2 16l10 5 10-5"),
    sketch_icon!("eye", "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM15 12a3 3 0 11-6 0 3 3 0 016 0"),
    sketch_icon!("eye-off", "M3 3l18 18M9 5a10 10 0 013 0c6 0 10 7 10 7l-3 4M6 6C3 8 2 12 2 12s4 7 10 7c2 0 4-1 5-2"),
    sketch_icon!("duplicate", "M8 8h13v13H8zM16 8V3H3v13h5"),
    sketch_icon!("up", "M12 20V4M5 11l7-7 7 7"),
    sketch_icon!("down", "M12 4v16M5 13l7 7 7-7"),
    sketch_icon!("pencil", "M4 20l2-6L17 3l4 4L10 18l-6 2zM14 6l4 4"),
    sketch_icon!("marker", "M5 16l9-12 7 5-9 12-7-5zM5 16l-3 4 6 1M12 7l7 5"),
    sketch_icon!("image", "M4 4h16v16H4zM4 16l5-5 4 4 3-3 4 4M15 8h.01"),
    sketch_icon!("close", "M6 6l12 12M18 6L6 18"),
    sketch_icon!("play", "M8 5l11 7-11 7z"),
    sketch_icon!("pause", "M9 5v14m6-14v14"),
    sketch_icon!("stop", "M6 6h12v12H6z"),
    sketch_icon!("pen", "M4 17c3-7 12-15 12-11S4 19 8 19s10-10 10-6-6 8-2 7l4-3"),
    sketch_icon!("eraser", "M4 14l9-10 7 7-9 10H9l-5-5zM8 10l7 7M11 21h10"),
    sketch_icon!("undo", "M9 5L4 10l5 5M5 10h9a6 6 0 010 12"),
    sketch_icon!("redo", "M15 5l5 5-5 5M19 10h-9a6 6 0 000 12"),
    sketch_icon!("check", "M5 12l5 5 9-11"),
    sketch_icon!("clear", "M4 7h16M9 7V4h6v3M7 7l1 13h8l1-13"),
    sketch_icon!("rectangle", "M5 5h14v14H5z"),
    sketch_icon!("circle", "M20 12a8 8 0 11-16 0 8 8 0 0116 0"),
];

pub fn artwork(glyph: &str) -> Option<&'static IconArtwork> {
    ICON_ARTWORK
        .iter()
        .chain(RC3_ARTWORK)
        .chain(ARTWORK_0_4)
        .chain(PLUGIN_ARTWORK)
        .find(|a| a.glyph == glyph)
}

/// `dsw-icon-${glyph}-${weight}`, the key icon replacements (theme plugins) use.
pub fn icon_symbol_id(glyph: &str, weight: IconWeight) -> String {
    format!("dsw-icon-{glyph}-{}", weight.as_str())
}

/// Asset path served by [`crate::assets::DshAssets`].
pub fn icon_asset_path(glyph: &str, weight: IconWeight) -> SharedString {
    format!("icons/{glyph}-{}.svg", weight.as_str()).into()
}

/// A product icon painted in the surrounding text colour unless overridden, as
/// `currentColor` is in the web client.
#[derive(IntoElement)]
pub struct Icon {
    glyph: &'static str,
    weight: IconWeight,
    size: Option<f32>,
    color: Option<Hsla>,
    /// Clockwise turn in degrees.
    degrees: f32,
}

pub fn icon(glyph: &'static str) -> Icon {
    debug_assert!(artwork(glyph).is_some(), "unknown icon glyph {glyph}");
    Icon {
        glyph,
        weight: IconWeight::Regular,
        size: None,
        color: None,
        degrees: 0.0,
    }
}

impl Icon {
    /// Turn the glyph clockwise by `degrees`, as CSS `transform: rotate()`.
    pub fn rotate(mut self, degrees: f32) -> Self {
        self.degrees = degrees;
        self
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }
    pub fn weight(mut self, weight: IconWeight) -> Self {
        self.weight = weight;
        self
    }
    pub fn medium(self) -> Self {
        self.weight(IconWeight::Medium)
    }
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let art = artwork(self.glyph);
        let height = self.size.or(art.map(|a| a.size as f32)).unwrap_or(16.0);
        let (w, h) = art.map_or((height, height), |a| a.box_size(height));
        svg()
            .path(icon_asset_path(self.glyph, self.weight))
            .flex_none()
            .w(px(w))
            .h(px(h))
            .text_color(self.color.unwrap_or_else(|| window.text_style().color))
            .with_transformation(Transformation::rotate(radians(self.degrees.to_radians())))
    }
}

/// Down chevron of a fold, in the color of the text around it. It turns half a
/// circle when the fold opens, and back when it closes.
#[derive(IntoElement)]
pub struct Disclosure {
    key: ElementId,
    open: bool,
    size: f32,
    color: Option<Hsla>,
}

/// The chevron `key`, which no other one under the same parents has.
pub fn disclosure(key: impl Into<ElementId>, open: bool, size: f32) -> Disclosure {
    Disclosure { key: key.into(), open, size, color: None }
}

impl Disclosure {
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }
}

/// Where a chevron turned from, and when; `turn` runs from 0, closed, to 1.
struct Turn {
    open: bool,
    from: f32,
    started: Option<Instant>,
}

impl Turn {
    const TIME: Duration = Duration::from_millis(180);

    fn at(&self, now: Instant) -> f32 {
        let rest = if self.open { 1.0 } else { 0.0 };
        let Some(started) = self.started else { return rest };
        let t = (now.saturating_duration_since(started).as_secs_f32() / Self::TIME.as_secs_f32()).min(1.0);
        self.from + (rest - self.from) * (1.0 - (1.0 - t).powi(3))
    }

    /// Turn toward `open` from wherever it is.
    fn toward(&mut self, open: bool, now: Instant) {
        if self.open != open {
            self.from = self.at(now);
            self.open = open;
            self.started = Some(now);
        }
        if self.started.is_some_and(|started| now.saturating_duration_since(started) >= Self::TIME) {
            self.started = None;
        }
    }
}

impl RenderOnce for Disclosure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = self.open;
        let turn = window.use_keyed_state(self.key, cx, |_, _| Turn { open, from: 0.0, started: None });
        let now = gpui::frame_now();
        let turn = turn.update(cx, |turn, _| {
            turn.toward(open, now);
            if crate::surface::reduced_motion() {
                turn.started = None;
            }
            if turn.started.is_some() {
                window.request_frame_here();
            }
            turn.at(now)
        });
        svg()
            .path(icon_asset_path("chevron-down-outline", IconWeight::Regular))
            .flex_none()
            .size(px(self.size))
            .text_color(self.color.unwrap_or_else(|| window.text_style().color))
            .with_transformation(Transformation::rotate(radians(turn * std::f32::consts::PI)))
    }
}

/// `FishLogo`: `size` is the width; the height keeps the 23.16:17.04 ratio.
#[derive(IntoElement)]
pub struct FishLogo {
    size: f32,
    color: Option<Hsla>,
}

impl FishLogo {
    pub fn new(size: f32) -> Self {
        Self { size, color: None }
    }
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl RenderOnce for FishLogo {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (vw, vh) = FISH_LOGO_VIEWBOX;
        svg()
            .path(FISH_LOGO_ASSET)
            .flex_none()
            .w(px(self.size))
            .h(px(self.size * vh / vw))
            .text_color(
                self.color
                    .unwrap_or_else(|| cx.theme().palette.alias_brand_primary.into()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_dots_preserve_the_narrow_box_in_both_weights() {
        let grip = artwork("drag-dots-fill").unwrap();
        assert_eq!(grip.size, 14);
        assert_eq!(grip.box_size(grip.size as f32), (8., 14.));
        assert_eq!(grip.box_size(21.), (12., 21.));
        assert_eq!(grip.regular, grip.medium);
        assert_eq!(grip.regular.matches("<circle ").count(), 6);
        assert!(grip.regular.contains(r#"viewBox="0 0 8 14" fill="currentColor""#));
    }

    #[test]
    fn every_glyph_has_both_weights() {
        assert!(ICON_ARTWORK.len() > 100);
        for art in ICON_ARTWORK {
            assert!(art.regular.starts_with("<svg"), "{}", art.glyph);
            assert!(art.medium.starts_with("<svg"), "{}", art.glyph);
            assert!(!art.regular.contains("${"), "{}", art.glyph);
        }
        let plus = artwork("plus-outline").unwrap();
        assert!(plus.medium.contains("1.3"));
        assert_eq!(
            icon_symbol_id("plus-outline", IconWeight::Medium),
            "dsw-icon-plus-outline-medium"
        );
    }
}

#[cfg(test)]
#[test]
fn a_fold_turned_around_halfway_goes_back_from_there() {
    let start = Instant::now();
    let after = |ms| start + Duration::from_millis(ms);
    let mut turn = Turn { open: false, from: 0.0, started: None };
    turn.toward(true, start);
    let half = turn.at(after(60));
    assert!(half > 0.0 && half < 1.0);
    turn.toward(false, after(60));
    assert_eq!(turn.at(after(60)), half);
    assert!(turn.at(after(100)) < half);
    turn.toward(false, after(240));
    assert!(turn.started.is_none());
    assert_eq!(turn.at(after(240)), 0.0);
}
