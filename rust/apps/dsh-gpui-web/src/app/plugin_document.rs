//! The bundle detail document: the Markdown a bundle's `meta.detail` names in
//! the active language, and the images beside it.
//!
//! The document and its images come from the Host's detail routes, so the
//! bundle directory resolution is the Host's own. Relative image destinations
//! resolve against the document the Host read, which is what makes a `zh`
//! document show `preview.zh.svg`.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use dsh_client_ui_core::layout::metrics::motion::cubic_bezier;
use dsh_client_ui_plugin_manager::units::u153a::{
    detail::{BundleDetail, DetailController, DetailFailure, DetailKey},
    view::DetailDocumentLabels,
};
use dsh_client_ui_primitives::units::u133c::{
    MarkdownCodeLabels, MarkdownDelegate, MarkdownLabels, MarkdownRenderContext, MdKind, MdNode,
    parse_markdown, render_document,
};
use dsh_ui_prelude::{ActiveTheme, Locale, metrics::radius};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Image, ImageFormat, RenderImage, div,
    http_client::Url, img, prelude::*, px, relative,
};
use serde_json::json;

use crate::transport;

const MAX_IMAGE_BYTES: u32 = 5 * 1024 * 1024;
const MAX_IMAGE_SIDE: f64 = 1280.0;

/// How GPUI paints one of the document's images.
#[derive(Clone)]
enum ImageSource {
    /// A raster image the client decoded itself.
    Raster(Arc<RenderImage>),
    /// An SVG GPUI rasterizes on a background thread and caches by content,
    /// with its declared size in logical pixels when the document states one.
    Svg(Arc<Image>, Option<f32>),
}

/// One image the document names, resolved to the thing GPUI paints.
#[derive(Clone)]
struct DocumentImage {
    /// The destination exactly as the Markdown wrote it.
    destination: String,
    source: ImageSource,
}

pub(super) struct PluginDocument {
    nodes: Vec<MdNode>,
    images: Vec<DocumentImage>,
}

impl PluginDocument {
    pub(super) fn embedded(markdown: &str) -> Self {
        Self { nodes: parse_markdown(markdown), images: Vec::new() }
    }

    pub(super) fn loading(key: &DetailKey, cx: &App) -> AnyElement {
        let bar = |width, limit| {
            div()
                .h(px(12.0))
                .w(relative(width))
                .max_w(px(limit))
                .rounded(px(radius::XS))
                .bg(cx.theme().palette.alias_bg_skeleton)
        };
        let skeleton = div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(10.0))
            .child(bar(0.9, 480.0))
            .child(bar(0.9, 480.0))
            .child(bar(0.5, 240.0));
        if super::motion::reduced() {
            return skeleton.into_any_element();
        }
        skeleton
            .with_animation(
                gpui::SharedString::from(format!(
                    "plugin-document-loading-{}-{}",
                    key.name, key.language
                )),
                Animation::new(Duration::from_secs(2)).repeat(),
                |element, phase| {
                    let travel = (1.0 - (phase / 0.4 - 1.0).abs()).max(0.0);
                    element.opacity(1.0 - 0.4 * cubic_bezier((0.36, 0.0, 0.64, 1.0), travel))
                },
            )
            .into_any_element()
    }

    /// Read one bundle's document; `Ok(None)` is a bundle without one.
    pub(super) async fn load(key: DetailKey) -> Result<Option<Self>, DetailFailure> {
        let detail = transport::unary(
            "pluginManager/readBundleDetail",
            json!({"name": key.name, "language": key.language}),
        )
        .await
        .inspect_err(|error| log::warn!("{error}"))
        .map_err(|_| DetailFailure::Other)?;
        let BundleDetail::Found { path, markdown, .. } = detail else {
            return Ok(None);
        };
        let nodes = parse_markdown(&markdown);
        let base = crate::platform::page_base_url();
        let mut images = Vec::new();
        for destination in image_destinations(&nodes) {
            if let Some(source) = load_image(&key, &path, &destination, base.as_ref()).await {
                images.push(DocumentImage {
                    destination,
                    source,
                });
            }
        }
        Ok(Some(Self { nodes, images }))
    }

    /// Whether the document is one picture and nothing else.
    pub(super) fn only_picture(&self) -> bool {
        fn bare(node: &MdNode) -> bool {
            match &node.kind {
                MdKind::Image { .. } => true,
                MdKind::Text(text) => text.trim().is_empty(),
                MdKind::Root | MdKind::Paragraph => node.children.iter().all(bare),
                _ => false,
            }
        }
        image_destinations(&self.nodes).len() == 1 && self.nodes.iter().all(bare)
    }

    /// The document in a scroll region of its own.
    pub(super) fn render(&self, locale: Locale, viewport_height: f32, cx: &App) -> AnyElement {
        let labels = DetailDocumentLabels::new(locale, cx);
        // Oracle `DetailDocument.module.css` `.document`: a scroll region capped
        // at `min(560px, 60vh)` between two hairlines, 12px of vertical padding.
        div()
            .id(labels.title)
            .w_full()
            .min_w_0()
            .max_h(px((viewport_height * 0.6).min(560.0)))
            .py(px(12.0))
            .overflow_y_scroll()
            .border_t(px(0.5))
            .border_b(px(0.5))
            .border_color(cx.theme().palette.alias_border_l1)
            .child(self.render_page(locale, cx))
            .into_any_element()
    }

    /// The whole document, scrolled by the page it is on.
    pub(super) fn render_page(&self, locale: Locale, cx: &App) -> AnyElement {
        let labels = DetailDocumentLabels::new(locale, cx);
        let images = self.images.clone();
        let delegate = MarkdownDelegate {
            render_image: Some(Rc::new(move |destination, _alt, cx| {
                let image = images
                    .iter()
                    .find(|image| image.destination == destination)?;
                Some(image_element(&image.source, cx))
            })),
            ..MarkdownDelegate::default()
        };
        let mut context = MarkdownRenderContext::new(
            false,
            MarkdownLabels {
                code: MarkdownCodeLabels {
                    copy_label: labels.markdown.copy.to_string(),
                    copied_label: labels.markdown.copied.to_string(),
                },
                footnotes: labels.markdown.footnotes.to_string(),
            },
            delegate,
        );
        context.omit_html = true;
        div()
            .w_full()
            .min_w_0()
            .child(render_document(&self.nodes, &mut context, cx))
            .into_any_element()
    }
}

/// Oracle `MarkdownText.module.css` `.image`: natural size within the document
/// column, `--dsw-radius-md` corners over the base fill. The plugin page mounts
/// no image delegate, so the document column is the only width limit.
fn image_element(source: &ImageSource, cx: &App) -> AnyElement {
    let image = match source {
        ImageSource::Raster(image) => img(image.clone()),
        ImageSource::Svg(image, Some(width)) => img(image.clone()).w(px(*width)),
        ImageSource::Svg(image, None) => img(image.clone()),
    };
    image
        .max_w_full()
        .rounded(px(radius::MD))
        .bg(cx.theme().palette.alias_bg_base)
        .into_any_element()
}

/// Every image destination the document authors, in document order.
fn image_destinations(nodes: &[MdNode]) -> Vec<String> {
    let mut destinations = Vec::new();
    collect_images(nodes, &mut destinations);
    destinations
}

fn collect_images(nodes: &[MdNode], destinations: &mut Vec<String>) {
    for node in nodes {
        if let MdKind::Image { url, .. } = &node.kind
            && !destinations.iter().any(|seen| seen == url)
        {
            destinations.push(url.clone());
        }
        collect_images(&node.children, destinations);
    }
}

/// Read and decode one image the document names beside itself.
///
/// A destination the document cannot resolve, a failed read, an unexpected
/// status, and bytes neither renderer accepts all leave the image absent: the
/// Markdown renderer then shows the alt text, as the source's failed image does.
async fn load_image(
    key: &DetailKey,
    document: &str,
    destination: &str,
    base: Option<&Url>,
) -> Option<ImageSource> {
    let base = base?;
    let url = DetailController::default().image(base, &key.name, document, destination, false)?;
    let (status, media_type, bytes) = transport::http_bytes("GET", url.as_str(), MAX_IMAGE_BYTES)
        .await
        .inspect_err(|error| log::warn!("{error}"))
        .ok()?;
    if status != 200 {
        log::warn!("Plugin detail image returned HTTP {status}");
        return None;
    }
    if bytes.is_empty() {
        return None;
    }
    decode_image(bytes, &media_type).await
}

/// Decode one image the document names.
async fn decode_image(bytes: Vec<u8>, media_type: &str) -> Option<ImageSource> {
    if is_svg(media_type, &bytes) {
        // GPUI's own SVG path: the asset loader rasterizes on a background
        // thread and caches the decoded image by content.
        // GPUI rasterizes an SVG at its declared size; scale that size so
        // the pixels stay sharp on high-density displays, and draw the image
        // at its declared logical width.
        let (bytes, width) = match scale_svg_size(&bytes, SVG_RASTER_SCALE) {
            Some((scaled, width)) => (scaled, Some(width)),
            None => (bytes, None),
        };
        return Some(ImageSource::Svg(
            Arc::new(Image::from_bytes(ImageFormat::Svg, bytes)),
            width,
        ));
    }
    let blob = crate::platform::blob_from_bytes(&bytes, media_type)?;
    let (mut images, _) = crate::platform::decode_image(&blob, |width, height| {
        let scale = (MAX_IMAGE_SIDE / width.max(height)).min(1.0);
        vec![((0.0, 0.0, width, height), (width * scale, height * scale))]
    })
    .await?;
    Some(ImageSource::Raster(images.pop()?))
}

/// Whether these bytes are an SVG: the route's media type, or the document
/// signature when the Host serves a generic type.
fn is_svg(media_type: &str, bytes: &[u8]) -> bool {
    let media_type = media_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if media_type == "image/svg+xml" {
        return true;
    }
    let Some(start) = svg_start(bytes) else {
        return false;
    };
    let head = String::from_utf8_lossy(&bytes[start..bytes.len().min(start + 512)]).to_lowercase();
    head.contains("<svg")
}

/// Byte offset of the first character that is not XML leading whitespace.
fn svg_start(bytes: &[u8]) -> Option<usize> {
    let text = std::str::from_utf8(bytes.get(..bytes.len().min(1024))?).ok()?;
    let trimmed = text.trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n']);
    Some(text.len() - trimmed.len())
}

#[cfg(test)]
mod tests {
    use super::{decode_image, image_destinations, is_svg};
    use dsh_client_ui_primitives::units::u133c::parse_markdown;

    /// Repository asset of the terminal bundle, read relative to this crate.
    const BUNDLE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/experimental/terminal-bundle"
    );

    fn destinations(markdown: &str) -> Vec<String> {
        image_destinations(&parse_markdown(markdown))
    }

    #[test]
    fn document_images_follow_document_order_without_repeats() {
        assert_eq!(
            destinations("![a](preview.svg)\n\n![a again](preview.svg)\n\n> ![b](/other.png)\n"),
            vec!["preview.svg".to_owned(), "/other.png".to_owned()],
        );
        assert!(destinations("# No images\n\nOnly text.\n").is_empty());
    }

    #[test]
    fn svg_media_type_and_signature_select_the_svg_path() {
        assert!(is_svg("image/svg+xml", b""));
        assert!(is_svg("IMAGE/SVG+XML; charset=utf-8", b""));
        assert!(is_svg(
            "application/octet-stream",
            b"<?xml version=\"1.0\"?><svg/>"
        ));
        assert!(!is_svg("image/png", b"\x89PNG\r\n\x1a\n"));
        assert!(!is_svg("image/jpeg", b"\xff\xd8\xff"));
    }

    #[test]
    fn unreadable_image_bytes_leave_the_image_absent_without_error() {
        assert!(futures::executor::block_on(decode_image(Vec::new(), "image/png")).is_none());
        assert!(
            futures::executor::block_on(decode_image(b"not an image".to_vec(), "image/png"))
                .is_none()
        );
        assert!(
            futures::executor::block_on(decode_image(b"<svg".to_vec(), "image/svg+xml")).is_some(),
            "SVG bytes go to GPUI, which reports a bad document itself"
        );
    }

    /// The locale files name the locale document, and each document names its own
    /// preview: a `zh` page shows the `zh` asset and an English page the
    /// English one.
    #[test]
    fn locale_documents_name_their_locale_preview() {
        for (language, document, preview) in [
            ("en", "docs/DETAIL.md", "preview.svg"),
            ("zh", "docs/DETAIL.zh.md", "preview.zh.svg"),
        ] {
            let locale = std::fs::read_to_string(format!("{BUNDLE}/locale/{language}.json"))
                .expect("bundle locale file");
            let locale: serde_json::Value =
                serde_json::from_str(&locale).expect("locale JSON");
            assert_eq!(
                locale["meta"]["detail"].as_str(),
                Some(document),
                "{language} meta.detail",
            );
            let markdown =
                std::fs::read_to_string(format!("{BUNDLE}/{document}")).expect("document");
            assert_eq!(
                destinations(&markdown).first().map(String::as_str),
                Some(preview),
                "{language} document preview",
            );
        }
    }

    /// The previews are outlined shapes: lettering is drawn as paths, never as
    /// text, and nothing needs an embedded image or a stylesheet. GPUI renders
    /// every shape it is given, so the whole preview shows.
    #[test]
    fn bundle_previews_are_outlined_shapes() {
        for asset in ["docs/preview.svg", "docs/preview.zh.svg"] {
            let svg = std::fs::read_to_string(format!("{BUNDLE}/{asset}")).expect("preview asset");
            assert!(
                svg.starts_with("<svg ") && svg.contains("width=\"640\" height=\"300\""),
                "{asset} natural size",
            );
            assert!(
                svg.matches("<path").count() >= 16 && svg.contains("<rect"),
                "{asset} outlined lettering over a filled ground",
            );
            assert!(
                svg.len() > 20_000,
                "{asset} keeps the outlines rather than a placeholder",
            );
            for unsupported in ["<text", "<tspan", "<image", "<style", "<foreignObject"] {
                assert!(!svg.contains(unsupported), "{asset} has {unsupported}");
            }
        }
    }
}

/// Target raster density for detail-document SVGs (2x and 3x displays).
const SVG_RASTER_SCALE: f32 = 3.0;
/// Longest side the renderer's sprite atlas accepts for one image tile.
const SVG_RASTER_MAX_SIDE: f32 = 1024.0;

/// Multiply the root `<svg>` element's `width` and `height` by `scale`,
/// adding a `viewBox` from the original size when none is present so the
/// drawing scales rather than crops. Returns the rewritten bytes and the
/// original width, or `None` when the root element states no numeric size.
fn scale_svg_size(bytes: &[u8], scale: f32) -> Option<(Vec<u8>, f32)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let start = text.find("<svg")?;
    let end = start + text[start..].find('>')?;
    let tag = &text[start..end];
    let attribute = |name: &str| -> Option<(usize, usize, f32)> {
        let needle = format!(" {name}=\"");
        let at = tag.find(&needle)? + needle.len();
        let close = at + tag[at..].find('"')?;
        let value = tag[at..close].trim_end_matches("px").parse::<f32>().ok()?;
        Some((at, close, value))
    };
    let (w_at, w_close, width) = attribute("width")?;
    let (h_at, h_close, height) = attribute("height")?;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let scale = scale.min(SVG_RASTER_MAX_SIDE / width.max(height)).max(1.0);
    let mut replacements = vec![
        (w_at, w_close, format!("{}", width * scale)),
        (h_at, h_close, format!("{}", height * scale)),
    ];
    replacements.sort_by_key(|(at, _, _)| std::cmp::Reverse(*at));
    let mut new_tag = tag.to_owned();
    for (at, close, value) in replacements {
        new_tag.replace_range(at..close, &value);
    }
    if !tag.contains(" viewBox=") {
        let insert_at = new_tag.trim_end_matches('/').len();
        new_tag.insert_str(insert_at, &format!(" viewBox=\"0 0 {width} {height}\""));
    }
    let mut out = String::with_capacity(text.len() + 32);
    out.push_str(&text[..start]);
    out.push_str(&new_tag);
    out.push_str(&text[end..]);
    Some((out.into_bytes(), width))
}

#[cfg(test)]
mod svg_scale_tests {
    use super::scale_svg_size;

    #[test]
    fn scales_declared_size_and_keeps_view_box() {
        let (bytes, width) =
            scale_svg_size(br#"<svg xmlns="x" width="320" height="150" viewBox="0 0 320 150"><g/></svg>"#, 3.0)
                .unwrap();
        assert_eq!(width, 320.0);
        assert_eq!(
            std::str::from_utf8(&bytes).unwrap(),
            r#"<svg xmlns="x" width="960" height="450" viewBox="0 0 320 150"><g/></svg>"#
        );
        let (capped, _) = scale_svg_size(br#"<svg width="640" height="300"/>"#, 3.0).unwrap();
        assert!(std::str::from_utf8(&capped).unwrap().starts_with(r#"<svg width="1024" height="480""#));
    }

    #[test]
    fn adds_a_view_box_when_missing_and_skips_unsized_svgs() {
        let (bytes, _) = scale_svg_size(br#"<svg width="10" height="20"/>"#, 2.0).unwrap();
        assert_eq!(std::str::from_utf8(&bytes).unwrap(), r#"<svg width="20" height="40" viewBox="0 0 10 20"/>"#);
        assert!(scale_svg_size(br#"<svg viewBox="0 0 1 1"/>"#, 2.0).is_none());
    }
}
