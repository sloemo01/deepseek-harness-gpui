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

#[cfg_attr(target_os = "macos", allow(dead_code))]
const MAX_ASSET_BYTES: usize = 4 * 1024 * 1024;
#[cfg_attr(target_os = "macos", allow(dead_code))]
const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
#[cfg_attr(target_os = "macos", allow(dead_code))]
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
    /// The file shown by a WebKit view of the Mac app.
    #[cfg(target_os = "macos")]
    Native(NativeHtml),
}

/// An HTML file in a WebKit view limited to the file's folder. The app has
/// no sandboxed frames, so the view loads the file itself; its scripts run
/// only where the web app's interactive preview would run them.
#[cfg(target_os = "macos")]
struct NativeHtml {
    page: std::rc::Rc<std::cell::RefCell<dsh_client_ui_sidebar_browser::units::u169b::webkit::WebKit>>,
    placed: std::rc::Rc<std::cell::Cell<bool>>,
    file: String,
}

#[cfg(target_os = "macos")]
impl NativeHtml {
    fn open(file: &str, scripts: bool, cx: &mut gpui::App) -> Option<Self> {
        use dsh_client_ui_sidebar_browser::units::u169b::webkit::WebKit;
        use dsh_client_ui_sidebar_browser::units::u169b::webkit::Event;
        let root = std::path::Path::new(file).parent()?.to_str()?.to_owned();
        let host = url::Url::parse(crate::transport::host_origin()?).ok()?;
        let (events, receiver) = async_channel::unbounded();
        let page = std::rc::Rc::new(std::cell::RefCell::new(WebKit::local_file(host, &root, scripts, events, cx)));
        let placed = super::browser::track_native_page(&page);
        let weak = std::rc::Rc::downgrade(&page);
        cx.spawn(async move |_| {
            while let Ok(event) = receiver.recv().await {
                let Some(page) = weak.upgrade() else { break };
                match event {
                    Event::PolicyInstalled(installed) => page.borrow_mut().install_policy(installed),
                    Event::Changed { error: Some(error), .. } => log::warn!(
                        "HTML preview failed to load: {}",
                        error.description.as_deref().unwrap_or("unknown error")
                    ),
                    _ => {}
                }
            }
        })
        .detach();
        Some(Self { page, placed, file: file.to_owned() })
    }

    fn viewport(&self) -> impl IntoElement + use<> {
        let page = self.page.clone();
        let placed = self.placed.clone();
        let file = self.file.clone();
        gpui::canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                let visible = bounds.intersect(&hitbox.content_mask.bounds);
                if visible.is_empty() || cx.has_active_drag() {
                    return;
                }
                let covers: Vec<(gpui::Bounds<gpui::Pixels>, f32)> = window
                    .occlusions_above(&hitbox)
                    .into_iter()
                    .chain(window.tooltip_bounds())
                    .map(|cover| (cover, 0.0))
                    .collect();
                placed.set(true);
                let mut page = page.borrow_mut();
                if page.ensure() {
                    page.load_file(&file);
                }
                page.present(visible, window);
                page.cut_out(visible, &covers);
            },
        )
        .absolute()
        .inset_0()
    }
}

/// A local script or stylesheet the page names.
#[derive(Serialize)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
struct Asset {
    script: bool,
    /// The attribute as written in the page.
    reference: String,
    text: String,
}

/// What the frame's document receives.
#[derive(Serialize)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
struct Bundle {
    html: String,
    assets: Vec<Asset>,
    interactive: bool,
}

/// The file a relative reference names, without its query and fragment.
#[cfg_attr(target_os = "macos", allow(dead_code))]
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
    crate::platform::decode_uri_component(path).map(Into::into)
}

/// Read the page and, when its scripts will run, the files it names. Returns
/// the absolute paths of those files too.
#[cfg_attr(target_os = "macos", allow(dead_code))]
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
        let Some(session) = self.file_scope() else {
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
        #[cfg(target_os = "macos")]
        {
            let _ = session;
            self.open_native_html(path, interactive, window, cx);
        }
        #[cfg(not(target_os = "macos"))]
        self.load_html_frame(session, path, interactive, window, cx);
    }

    /// Show the file in a WebKit view of its own folder.
    #[cfg(target_os = "macos")]
    fn open_native_html(&mut self, path: String, interactive: bool, window: &Window, cx: &mut Context<Self>) {
        let file = self.host_path(&path);
        let content = NativeHtml::open(&file, interactive, cx).map_or(Content::Failed, Content::Native);
        if let Some(page) = self.panels.pages.iter_mut().find(|page| page.path == path) {
            page.content = content;
            page.related = Vec::new();
        }
        self.watch_files(window, cx);
        cx.notify();
    }

    /// Pack the file and its scripts into a sandboxed frame of the web app.
    #[cfg(not(target_os = "macos"))]
    fn load_html_frame(
        &mut self,
        session: String,
        path: String,
        interactive: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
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
            #[cfg(target_os = "macos")]
            Some(Content::Native(page)) => body.bg(p.alias_bg_base).child(page.viewport()),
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
