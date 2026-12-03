//! HTML files in the sidebar preview, shown by the browser in a sandboxed frame.

use dsh_client_ui_sidebar_documentpreview::units::u166a::html::{
    HtmlAssetKind, html_asset_references,
};
use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use serde::Serialize;

use super::Hero;
use super::browser::Page;
use crate::transport;

const MAX_ASSET_BYTES: usize = 4 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const MAX_ASSETS: usize = 64;

/// One open HTML file.
pub(super) struct HtmlFile {
    pub(super) path: String,
    content: Content,
    /// Absolute paths of the files packed with the page.
    related: Vec<String>,
}

enum Content {
    Loading,
    Failed,
    Ready(Page),
}

/// A local script or stylesheet the page names.
#[derive(Serialize)]
struct Asset {
    script: bool,
    /// The attribute as written in the page.
    reference: String,
    text: String,
}

/// What the frame's document receives.
#[derive(Serialize)]
struct Bundle {
    html: String,
    assets: Vec<Asset>,
    interactive: bool,
}

/// The file a relative reference names, without its query and fragment.
fn related_path(reference: &str, script: bool) -> Option<String> {
    let path = reference.split(['?', '#']).next()?;
    let suffix = if script { ".js" } else { ".css" };
    let scheme = path
        .split('/')
        .next()
        .is_some_and(|first| first.contains(':'));
    if scheme
        || path.starts_with(['/', '\\'])
        || !path.to_ascii_lowercase().ends_with(suffix)
        || path.contains('\0')
    {
        return None;
    }
    let decoded = js_sys::decode_uri_component(path).ok()?;
    Some(decoded.into())
}

/// Read the page and, when its scripts will run, the files it names. Returns
/// the absolute paths of those files too.
async fn pack(
    session: &str,
    path: &str,
    interactive: bool,
) -> Result<(Bundle, Vec<String>), String> {
    let data = transport::read_file_bytes(session, path).await?;
    let mut total = data.len();
    if total > MAX_TOTAL_BYTES {
        return Err("HTML package exceeds its total byte limit".into());
    }
    let text = |data: Vec<u8>| String::from_utf8(data).map_err(|error| error.to_string());
    let html = text(data)?;
    let mut assets: Vec<Asset> = Vec::new();
    let mut related = Vec::new();
    let (has_base, references) = html_asset_references(&html);
    if interactive && !has_base {
        for found in references {
            let script = found.kind == HtmlAssetKind::Script;
            let Some(file) = related_path(&found.reference, script) else {
                continue;
            };
            if assets
                .iter()
                .any(|asset| asset.script == script && asset.reference == found.reference)
            {
                continue;
            }
            if assets.len() >= MAX_ASSETS {
                return Err("HTML package exceeds its asset count limit".into());
            }
            let (file, data) = transport::read_related_bytes(session, &file, Some(path)).await?;
            total += data.len();
            if data.len() > MAX_ASSET_BYTES || total > MAX_TOTAL_BYTES {
                return Err("HTML package exceeds its byte limit".into());
            }
            related.push(file);
            assets.push(Asset {
                script,
                reference: found.reference,
                text: text(data)?,
            });
        }
    }
    let bundle = Bundle {
        html,
        assets,
        interactive,
    };
    Ok((bundle, related))
}

impl HtmlFile {
    pub(super) fn related(&self) -> &[String] {
        &self.related
    }
}

impl Hero {
    /// Load an HTML file into a new frame. An open one stays until then.
    pub(super) fn load_html_file(&mut self, path: String, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let pages = &mut self.panels.pages;
        if !pages.iter().any(|page| page.path == path) {
            pages.push(HtmlFile {
                path: path.clone(),
                content: Content::Loading,
                related: Vec::new(),
            });
        }
        cx.notify();
        let interactive = self.settings.general.developer_tools;
        let title: SharedString = cx.t("documentHtml", "frame");
        cx.spawn_in(window, async move |hero, cx| {
            let url = if interactive {
                "/preview/html/interactive"
            } else {
                "/preview/html/static"
            };
            let content = pack(&session, &path, interactive)
                .await
                .and_then(|(bundle, related)| {
                    let bundle = serde_json::to_string(&bundle).map_err(|e| e.to_string())?;
                    Ok((bundle, related))
                })
                .inspect_err(|error| log::warn!("{error}"))
                .ok()
                .and_then(|(bundle, related)| {
                    Some((Page::with_content(url, &title, bundle)?, related))
                });
            let _ = hero.update_in(cx, |hero, window, cx| {
                if let Some(page) = hero.panels.pages.iter_mut().find(|page| page.path == path) {
                    // A failed load keeps watching the files of the last one.
                    page.content = match content {
                        Some((frame, related)) => {
                            page.related = related;
                            Content::Ready(frame)
                        }
                        None => Content::Failed,
                    };
                    hero.watch_files(window, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn html_file_body(&self, path: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let body = div().relative().flex().flex_col().flex_1().min_h_0();
        let status = |key| {
            div()
                .p(px(10.0))
                .text_size(px(13.0))
                .line_height(px(21.0))
                .text_color(p.alias_label_secondary)
                .child(cx.t("documentHtml", key))
        };
        match self
            .panels
            .pages
            .iter()
            .find(|page| page.path == path)
            .map(|page| &page.content)
        {
            Some(Content::Ready(page)) => body.bg(p.alias_bg_base).child(page.clone().viewport()),
            Some(Content::Failed) => body.child(status("failed")),
            _ => body
                .items_center()
                .justify_center()
                .child(status("loading")),
        }
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::related_path;

    #[test]
    fn only_relative_styles_and_scripts_are_read() {
        assert_eq!(
            related_path("css/a.css?v=1", false).as_deref(),
            Some("css/a.css")
        );
        assert_eq!(
            related_path("../app.js", true).as_deref(),
            Some("../app.js")
        );
        for reference in [
            "https://example.com/a.css",
            "//host/a.css",
            "/a.css",
            "a.css.map",
        ] {
            assert_eq!(related_path(reference, false), None, "{reference}");
        }
    }
}
