//! Product icon artwork (`ui-primitives/src/icons/artwork.ts`) as native SVG elements.

use gpui::{
    App, Bounds, Element, GlobalElementId, Hitbox, Hsla, InspectorElementId, InteractiveElement,
    Interactivity, IntoElement, LayoutId, Pixels, RenderOnce, SharedString, StyleRefinement,
    Styled, TransformationMatrix, Window, px, svg,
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

pub fn artwork(glyph: &str) -> Option<&'static IconArtwork> {
    ICON_ARTWORK.iter().find(|a| a.glyph == glyph)
}

/// `dsw-icon-${glyph}-${weight}`, the key icon replacements (theme plugins) use.
pub fn icon_symbol_id(glyph: &str, weight: IconWeight) -> String {
    format!("dsw-icon-{glyph}-{}", weight.as_str())
}

/// Asset path served by [`crate::assets::DshAssets`].
pub fn icon_asset_path(glyph: &str, weight: IconWeight) -> SharedString {
    format!("icons/{glyph}-{}.svg", weight.as_str()).into()
}

/// Size-qualified asset path used by the native renderer.
///
/// GPUI rasterizes SVGs through usvg, which parses but does not apply
/// `vector-effect="non-scaling-stroke"`. Carrying the logical render size in
/// the asset key lets the asset source rewrite only the affected strokes for
/// that size while leaving the generated oracle artwork byte-preserved.
pub fn sized_icon_asset_path(
    glyph: &str,
    weight: IconWeight,
    width: f32,
    height: f32,
) -> SharedString {
    format!(
        "icons/{glyph}-{}@{}x{}.svg",
        weight.as_str(),
        asset_dimension(width),
        asset_dimension(height)
    )
    .into()
}

fn asset_dimension(value: f32) -> String {
    let quantized = (value * 1000.0).round() / 1000.0;
    compact_float(quantized, 3)
}

fn compact_float(value: f32, precision: usize) -> String {
    let mut text = format!("{:.*}", precision, value);
    while text.contains('.') && text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text == "-0" { "0".into() } else { text }
}

pub(crate) fn parse_sized_icon_key(rest: &str) -> Option<(&str, f32, f32)> {
    let (base, dimensions) = rest.rsplit_once('@')?;
    let (width, height) = dimensions.split_once('x')?;
    Some((base, width.parse().ok()?, height.parse().ok()?))
}

fn attr_span(fragment: &str, name: &str) -> Option<(usize, usize)> {
    let needle = format!("{name}=\"");
    let start = fragment.find(&needle)? + needle.len();
    let end = fragment[start..].find('"')? + start;
    Some((start, end))
}

fn attr_value<'a>(fragment: &'a str, name: &str) -> Option<&'a str> {
    attr_span(fragment, name).map(|(start, end)| &fragment[start..end])
}

fn svg_viewbox_size(svg: &str) -> Option<(f32, f32)> {
    let root_end = svg.find('>')?;
    let view_box = attr_value(&svg[..root_end], "viewBox")?;
    let numbers: Vec<f32> = view_box
        .split(|ch: char| ch == ' ' || ch == ',')
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    match numbers.as_slice() {
        [_, _, width, height, ..] => Some((*width, *height)),
        _ => None,
    }
}

fn rewrite_vector_tag(tag: &str, scale: f32, inherited_width: f32) -> String {
    let base_width = attr_value(tag, "stroke-width")
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(inherited_width);
    let adjusted = compact_float(base_width / scale, 6);
    if let Some((start, end)) = attr_span(tag, "stroke-width") {
        let mut rewritten = tag.to_owned();
        rewritten.replace_range(start..end, &adjusted);
        rewritten
    } else {
        let insert = if tag.ends_with("/>") {
            tag.len() - 2
        } else {
            tag.len() - 1
        };
        format!(
            "{} stroke-width=\"{}\"{}",
            &tag[..insert],
            adjusted,
            &tag[insert..]
        )
    }
}

/// Rewrite the controlled product-icon SVG form so usvg matches the browser's
/// `non-scaling-stroke` rendering at one logical output size.
///
/// Every generated oracle glyph that uses `vector-effect` inherits its stroke
/// width from the root or carries it directly on the vector-effect element.
/// Dividing that width by the viewport scale gives the rasterizer the same
/// final CSS-pixel stroke width the browser preserves. Elements without the
/// vector effect are untouched, so fill geometry and ordinary strokes still
/// scale with the icon.
pub(crate) fn adjust_non_scaling_strokes(svg: &str, width: f32, height: f32) -> String {
    if !svg.contains("vector-effect=\"non-scaling-stroke\"") || width <= 0.0 || height <= 0.0 {
        return svg.to_owned();
    }
    let Some((view_width, view_height)) = svg_viewbox_size(svg) else {
        return svg.to_owned();
    };
    let scale = (width / view_width).min(height / view_height);
    if !scale.is_finite() || scale <= 0.0 || (scale - 1.0).abs() < 0.000_001 {
        return svg.to_owned();
    }
    let root_end = svg.find('>').unwrap_or(svg.len());
    let inherited_width = attr_value(&svg[..root_end], "stroke-width")
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(1.0);

    let mut rewritten = String::with_capacity(svg.len() + 256);
    let mut cursor = 0;
    while let Some(relative_start) = svg[cursor..].find('<') {
        let start = cursor + relative_start;
        let Some(relative_end) = svg[start..].find('>') else {
            break;
        };
        let end = start + relative_end + 1;
        rewritten.push_str(&svg[cursor..start]);
        let tag = &svg[start..end];
        let opening = tag
            .as_bytes()
            .get(1)
            .is_some_and(|byte| byte.is_ascii_alphabetic());
        if opening && tag.contains("vector-effect=\"non-scaling-stroke\"") {
            rewritten.push_str(&rewrite_vector_tag(tag, scale, inherited_width));
        } else {
            rewritten.push_str(tag);
        }
        cursor = end;
    }
    rewritten.push_str(&svg[cursor..]);
    rewritten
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

/// SVG element with browser-compatible product-icon color inheritance.
///
/// GPUI's stock `svg` reads only the element-local `text_color`; unlike CSS
/// `currentColor`, it does not observe the text color inherited from ancestor
/// elements. This element keeps the same layout and painting behavior but reads
/// the paint-phase inherited text style, while still allowing an explicit local
/// `.text_color()` refinement to win through GPUI's ordinary style cascade.
struct ProductIconElement {
    interactivity: Interactivity,
    glyph: &'static str,
    weight: IconWeight,
}

impl ProductIconElement {
    fn new(glyph: &'static str, weight: IconWeight) -> Self {
        Self {
            interactivity: Interactivity::new(),
            glyph,
            weight,
        }
    }
}

impl Element for ProductIconElement {
    type RequestLayoutState = ();
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<gpui::ElementId> {
        self.interactivity.element_id.clone()
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.interactivity.source_location()
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let layout_id = self.interactivity.request_layout(
            global_id,
            inspector_id,
            window,
            cx,
            |style, window, cx| window.request_layout(style, None, cx),
        );
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.interactivity.prepaint(
            global_id,
            inspector_id,
            bounds,
            bounds.size,
            window,
            cx,
            |_, _, hitbox, _, _| hitbox,
        )
    }

    fn paint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let glyph = self.glyph;
        let weight = self.weight;
        self.interactivity.paint(
            global_id,
            inspector_id,
            bounds,
            hitbox.as_ref(),
            window,
            cx,
            |_style, window, cx| {
                let width = f32::from(bounds.size.width);
                let height = f32::from(bounds.size.height);
                if width <= 0.0 || height <= 0.0 {
                    return;
                }
                let path = sized_icon_asset_path(glyph, weight, width, height);
                if let Err(error) = window.paint_svg(
                    bounds,
                    path,
                    TransformationMatrix::default(),
                    window.text_style().color,
                    cx,
                ) {
                    eprintln!("failed to paint product icon {glyph}: {error}");
                }
            },
        );
    }
}

impl IntoElement for ProductIconElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Styled for ProductIconElement {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.interactivity.base_style
    }
}

impl InteractiveElement for ProductIconElement {
    fn interactivity(&mut self) -> &mut Interactivity {
        &mut self.interactivity
    }
}

impl RenderOnce for Icon {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let art = artwork(self.glyph);
        let height = self.size.or(art.map(|a| a.size as f32)).unwrap_or(16.0);
        let (w, h) = art.map_or((height, height), |a| a.box_size(height));
        let element = ProductIconElement::new(self.glyph, self.weight)
            .flex_none()
            .w(px(w))
            .h(px(h));
        if let Some(color) = self.color {
            element.text_color(color)
        } else {
            element
        }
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

    #[test]
    fn aspect_box_matches_react_size_formula() {
        let tree = artwork("tree-corner").unwrap();
        let (width, height) = tree.box_size(10.0);
        assert!((width - 8.0).abs() < f32::EPSILON);
        assert!((height - 10.0).abs() < f32::EPSILON);
        let (width, height) = tree.box_size(5.0);
        assert!((width - 4.0).abs() < f32::EPSILON);
        assert!((height - 5.0).abs() < f32::EPSILON);
    }

    #[test]
    fn sized_keys_round_trip_and_quantize_dimensions() {
        assert_eq!(
            sized_icon_asset_path("plus-outline", IconWeight::Medium, 14.0, 14.0),
            "icons/plus-outline-medium@14x14.svg"
        );
        assert_eq!(
            parse_sized_icon_key("plus-outline-medium@13.5x14"),
            Some(("plus-outline-medium", 13.5, 14.0))
        );
        assert_eq!(parse_sized_icon_key("plus-outline-medium"), None);
    }

    #[test]
    fn non_scaling_stroke_rewrite_preserves_css_pixel_width() {
        let plus = artwork("plus-outline").unwrap();
        assert_eq!(
            adjust_non_scaling_strokes(plus.regular, 16.0, 16.0),
            plus.regular
        );

        let smaller = adjust_non_scaling_strokes(plus.regular, 8.0, 8.0);
        assert_eq!(smaller.matches("stroke-width=\"2\"").count(), 2);
        assert!(smaller.contains("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\" fill=\"none\" stroke-width=\"1\">"));

        let larger = adjust_non_scaling_strokes(plus.medium, 32.0, 32.0);
        assert_eq!(larger.matches("stroke-width=\"0.65\"").count(), 2);
        assert!(larger.contains("stroke-width=\"1.3\"><path"));
    }

    #[test]
    fn non_vector_artwork_is_byte_unchanged_by_size_rewrite() {
        let stop = artwork("stop-fill").unwrap();
        for weight in [stop.regular, stop.medium] {
            assert_eq!(adjust_non_scaling_strokes(weight, 8.0, 8.0), weight);
            assert_eq!(adjust_non_scaling_strokes(weight, 32.0, 32.0), weight);
        }
    }
}
