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
use serde_json::json;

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
            let base = crate::platform::page_base_url()?;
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
            Some((destination.to_owned(), rendered))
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

async fn decode_image(bytes: Vec<u8>, media_type: &str) -> Result<Arc<RenderImage>, String> {
    let blob = crate::platform::blob_from_bytes(&bytes, media_type)
        .ok_or_else(|| "detail image could not be read".to_owned())?;
    let (mut images, _) = crate::platform::decode_image(&blob, |width, height| {
        let scale = (MAX_IMAGE_SIDE / width.max(height)).min(1.0);
        vec![((0.0, 0.0, width, height), (width * scale, height * scale))]
    })
    .await
    .ok_or_else(|| "detail image could not be decoded".to_owned())?;
    images.pop().ok_or_else(|| "detail image missing".to_owned())
}
