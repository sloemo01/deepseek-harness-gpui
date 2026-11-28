//! Product icon artwork (`ui-primitives/src/icons/artwork.ts`) as native SVG elements.

use gpui::{App, Hsla, IntoElement, RenderOnce, SharedString, Styled, Window, px, svg};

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

/// Permission-mode artwork lives in `ui-primitives/src/PermissionIcon.tsx`, not
/// the generic artwork table consumed by the generated icon list. Keep the
/// same SVG path data here so session permission chips use the oracle glyphs.
pub const PERMISSION_ICON_ARTWORK: &[IconArtwork] = &[
    IconArtwork {
        glyph: "permission-read-only",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1"><path vector-effect="non-scaling-stroke" d="M5.08545 8.13775L7.18455 10.2368C7.26636 10.3187 7.4003 10.3142 7.47649 10.2271L11.5148 5.61194" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3"><path vector-effect="non-scaling-stroke" d="M5.08545 8.13775L7.18455 10.2368C7.26636 10.3187 7.4003 10.3142 7.47649 10.2271L11.5148 5.61194" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"></path></svg>"##,
    },
    IconArtwork {
        glyph: "permission-workspace-write",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1"><path vector-effect="non-scaling-stroke" d="M14 6.68994V4L9.40444 2.14859C8.49914 1.80919 7.50155 1.80917 6.59624 2.14853L2 4V7.11961C2 11.6089 5.44423 13.5975 8.00035 14.5779C8.404 14.4231 8.8303 14.2432 9.264 14.035" stroke="currentColor" stroke-linejoin="round"></path><path vector-effect="non-scaling-stroke" d="M5.5 6.5H10.5M5.5 10H8.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.37865 13.47795L14.23015 8.23882M12.5 13H15.5" stroke="currentColor"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3"><path vector-effect="non-scaling-stroke" d="M14 6.68994V4L9.40444 2.14859C8.49914 1.80919 7.50155 1.80917 6.59624 2.14853L2 4V7.11961C2 11.6089 5.44423 13.5975 8.00035 14.5779C8.404 14.4231 8.8303 14.2432 9.264 14.035" stroke="currentColor" stroke-linejoin="round"></path><path vector-effect="non-scaling-stroke" d="M5.5 6.5H10.5M5.5 10H8.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.37865 13.47795L14.23015 8.23882M12.5 13H15.5" stroke="currentColor"></path></svg>"##,
    },
    IconArtwork {
        glyph: "permission-full-access",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1"><path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"></path><path vector-effect="non-scaling-stroke" d="M8 4.5V10" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 11V12" stroke="currentColor"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3"><path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"></path><path vector-effect="non-scaling-stroke" d="M8 4.5V10" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 11V12" stroke="currentColor"></path></svg>"##,
    },
    IconArtwork {
        glyph: "permission-auto-review",
        size: 16,
        aspect: None,
        regular: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1"><path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"></path><path vector-effect="non-scaling-stroke" d="M5.75 10.15L8 4.95L10.25 10.15M6.5 8.5H9.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"></path></svg>"##,
        medium: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke-width="1.3"><path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"></path><path vector-effect="non-scaling-stroke" d="M5.75 10.15L8 4.95L10.25 10.15M6.5 8.5H9.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"></path></svg>"##,
    },
];

pub fn artwork(glyph: &str) -> Option<&'static IconArtwork> {
    ICON_ARTWORK
        .iter()
        .chain(PERMISSION_ICON_ARTWORK.iter())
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

/// A product icon painted in `currentColor` (the text colour unless overridden).
#[derive(IntoElement)]
pub struct Icon {
    glyph: &'static str,
    weight: IconWeight,
    size: Option<f32>,
    color: Option<Hsla>,
}

pub fn icon(glyph: &'static str) -> Icon {
    debug_assert!(artwork(glyph).is_some(), "unknown icon glyph {glyph}");
    Icon {
        glyph,
        weight: IconWeight::Regular,
        size: None,
        color: None,
    }
}

impl Icon {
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
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let art = artwork(self.glyph);
        let height = self.size.or(art.map(|a| a.size as f32)).unwrap_or(16.0);
        let (w, h) = art.map_or((height, height), |a| a.box_size(height));
        svg()
            .path(icon_asset_path(self.glyph, self.weight))
            .flex_none()
            .w(px(w))
            .h(px(h))
            .text_color(
                self.color
                    .unwrap_or_else(|| cx.theme().palette.alias_label_secondary.into()),
            )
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
