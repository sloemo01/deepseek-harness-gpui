use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use dsh_client_ui_core::layout::metrics::motion::cubic_bezier;
use dsh_client_ui_plugin_manager::units::u153a::{
    detail::{BundleDetail, DetailController, DetailKey},
    view::DetailDocumentLabels,
};
use dsh_client_ui_primitives::units::u133c::{
    MarkdownCodeLabels, MarkdownDelegate, MarkdownLabels, MarkdownRenderContext, MdKind, MdNode,
    parse_markdown, render_document,
};
use dsh_ui_prelude::{ActiveTheme, Locale, metrics::radius};
use gpui::{
    Animation, AnimationExt, AnyElement, App, RenderImage, div, img, prelude::*, px, relative,
};
use js_sys::{Array, Uint8Array};
use serde_json::json;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    Blob, BlobPropertyBag, HtmlImageElement, OffscreenCanvas, OffscreenCanvasRenderingContext2d,
    Url,
};

use crate::transport;

const MAX_IMAGE_BYTES: u32 = 5 * 1024 * 1024;
const MAX_IMAGE_SIDE: f64 = 1280.0;

pub(super) struct PluginDocument {
    nodes: Vec<MdNode>,
    preview: Option<(String, Arc<RenderImage>)>,
}

impl PluginDocument {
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

    pub(super) async fn load(key: DetailKey) -> Option<Self> {
        let detail = transport::unary(
            "pluginManager/readBundleDetail",
            json!({"name": key.name, "language": key.language}),
        )
        .await
        .inspect_err(|error| log::warn!("{error}"))
        .ok()?;
        let BundleDetail::Found { path, markdown, .. } = detail else {
            return None;
        };
        let nodes = parse_markdown(&markdown);
        let preview = async {
            let destination = first_image(&nodes)?;
            let base =
                gpui::http_client::Url::parse(&web_sys::window()?.location().href().ok()?).ok()?;
            let base = base.join("/").ok()?;
            let url =
                DetailController::default().image(&base, &key.name, &path, destination, false)?;
            let (status, media_type, bytes) =
                transport::http_bytes("GET", url.as_str(), MAX_IMAGE_BYTES)
                    .await
                    .inspect_err(|error| log::warn!("{error}"))
                    .ok()?;
            if status != 200 {
                log::warn!("Plugin detail image returned HTTP {status}");
                return None;
            }
            let rendered = decode_image(bytes, &media_type)
                .await
                .inspect_err(|error| {
                    log::warn!("Plugin detail image could not be decoded: {error:?}")
                })
                .ok()?;
            log::info!(
                "plugin preview raster: {} bytes",
                rendered.as_bytes(0)?.len()
            );
            Some((destination.to_owned(), Arc::new(rendered)))
        }
        .await;
        Some(Self { nodes, preview })
    }

    pub(super) fn render(&self, locale: Locale, viewport_height: f32, cx: &App) -> AnyElement {
        let labels = DetailDocumentLabels::new(locale, cx);
        let preview = self.preview.clone();
        let delegate = MarkdownDelegate {
            render_image: Some(Rc::new(move |destination, alt, cx| {
                let element = match &preview {
                    Some((source, image)) if source == destination => img(image.clone())
                        .max_w_full()
                        .rounded(px(8.0))
                        .into_any_element(),
                    _ => div()
                        .text_color(cx.theme().palette.alias_label_tertiary)
                        .child(alt.to_owned())
                        .into_any_element(),
                };
                Some(element)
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
            .id(labels.title)
            .w_full()
            .min_w_0()
            .max_h(px((viewport_height * 0.6).min(560.0)))
            .py(px(12.0))
            .overflow_y_scroll()
            .border_t(px(0.5))
            .border_b(px(0.5))
            .border_color(cx.theme().palette.alias_border_l1)
            .child(render_document(&self.nodes, &mut context, cx))
            .into_any_element()
    }
}

fn first_image(nodes: &[MdNode]) -> Option<&str> {
    nodes.iter().find_map(|node| match &node.kind {
        MdKind::Image { url, .. } => Some(url.as_str()),
        _ => first_image(&node.children),
    })
}

async fn decode_image(bytes: Vec<u8>, media_type: &str) -> Result<RenderImage, JsValue> {
    let parts = Array::new();
    parts.push(&Uint8Array::from(bytes.as_slice()));
    drop(bytes);
    let options = BlobPropertyBag::new();
    options.set_type(media_type);
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
    let image = HtmlImageElement::new()?;
    let source = Url::create_object_url_with_blob(&blob)?;
    image.set_src(&source);
    let decoded = JsFuture::from(image.decode()).await;
    let _ = Url::revoke_object_url(&source);
    decoded?;
    let width = f64::from(image.natural_width());
    let height = f64::from(image.natural_height());
    if width == 0.0 || height == 0.0 {
        return Err(JsValue::from_str("empty detail image"));
    }
    let scale = (MAX_IMAGE_SIDE / width.max(height)).min(1.0);
    let width = (width * scale).round().max(1.0) as u32;
    let height = (height * scale).round().max(1.0) as u32;
    let canvas = OffscreenCanvas::new(width, height)?;
    let context = canvas
        .get_context("2d")?
        .ok_or_else(|| JsValue::from_str("canvas unavailable"))?
        .dyn_into::<OffscreenCanvasRenderingContext2d>()?;
    context.draw_image_with_html_image_element_and_dw_and_dh(
        &image,
        0.0,
        0.0,
        width.into(),
        height.into(),
    )?;
    let mut pixels = context
        .get_image_data(0.0, 0.0, width.into(), height.into())?
        .data()
        .0;
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let image = image::RgbaImage::from_raw(width, height, pixels)
        .ok_or_else(|| JsValue::from_str("invalid detail image dimensions"))?;
    Ok(RenderImage::new([image::Frame::new(image)]))
}
