//! Formatting of a picked element's style, from gpui-agentation's inspector.
use gpui::{AbsoluteLength, DefiniteLength, Hsla, Length, Pixels, Rgba, StyleRefinement};
use std::fmt;

/// A color a box writes: its surface, or the text it sets for its children.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ColorTarget {
    Background,
    Text,
}

impl ColorTarget {

    /// The solid color written, if any. Gradients and inherited colors read as `None`.
    pub(crate) fn read(self, style: &StyleRefinement) -> Option<Hsla> {
        match self {
            Self::Background => style
                .background
                .as_ref()
                .and_then(|fill| fill.color())
                .and_then(|background| background.as_solid()),
            Self::Text => style.text.as_ref().and_then(|text| text.color),
        }
    }
}

/// `none` for an unwritten color, else its hex as the picker shows it.
pub(crate) fn describe_color(color: Option<Hsla>) -> String {
    color.map_or_else(|| "none".to_string(), |color| hex(color.to_rgb()))
}

/// One side of a box as written: pixels, `auto`, or a share of the parent's width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Side {
    Px(f32),
    Auto,
    Share(f32),
}

pub(crate) fn number(value: f32) -> String {
    ((value * 10.0).round() / 10.0).to_string()
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Side::Px(px) => write!(f, "{}", number(*px)),
            Side::Auto => write!(f, "auto"),
            Side::Share(share) => write!(f, "{}%", number(share * 100.0)),
        }
    }
}

/// A box's margin, border and padding, each top, right, bottom, left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Layers {
    pub(crate) margin: [Side; 4],
    pub(crate) border: [Side; 4],
    pub(crate) padding: [Side; 4],
}

/// The layers as the style writes them, rems at `rem`.
pub(crate) fn layers(style: &StyleRefinement, rem: Pixels) -> Layers {
    let definite = |length: DefiniteLength| match length {
        DefiniteLength::Absolute(length) => Side::Px(length.to_pixels(rem).into()),
        DefiniteLength::Fraction(share) => Side::Share(share),
    };
    let margin = |length: Option<Length>| match length {
        None => Side::Px(0.0),
        Some(Length::Auto) => Side::Auto,
        Some(Length::Definite(length)) => definite(length),
    };
    let padding = |length: Option<DefiniteLength>| length.map_or(Side::Px(0.0), definite);
    let border = |length: Option<AbsoluteLength>| {
        Side::Px(length.map_or(0.0, |length| length.to_pixels(rem).into()))
    };
    let (m, b, p) = (&style.margin, &style.border_widths, &style.padding);
    Layers {
        margin: [m.top, m.right, m.bottom, m.left].map(margin),
        border: [b.top, b.right, b.bottom, b.left].map(border),
        padding: [p.top, p.right, p.bottom, p.left].map(padding),
    }
}

fn definite_pixels(value: Option<DefiniteLength>, fallback: Pixels, rem: Pixels) -> f32 {
    match value {
        Some(DefiniteLength::Absolute(value)) => value.to_pixels(rem).into(),
        Some(DefiniteLength::Fraction(_)) | None => fallback.into(),
    }
}

pub(crate) fn length_pixels(value: Option<Length>, fallback: Pixels, rem: Pixels) -> f32 {
    match value {
        Some(Length::Definite(value)) => definite_pixels(Some(value), fallback, rem),
        Some(Length::Auto) | None => fallback.into(),
    }
}

pub(crate) fn hex(rgba: Rgba) -> String {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let base = format!(
        "#{:02x}{:02x}{:02x}",
        byte(rgba.r),
        byte(rgba.g),
        byte(rgba.b)
    );
    if byte(rgba.a) == 255 {
        base
    } else {
        format!("{base}{:02x}", byte(rgba.a))
    }
}
