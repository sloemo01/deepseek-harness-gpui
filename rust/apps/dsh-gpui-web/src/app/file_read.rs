//! Reading the files of the sidebar preview: pages of text, failures, and
//! reloading a file that changed on the Host.

use std::rc::Rc;
use std::time::Duration;

use dsh_ui_prelude::{ActiveTheme, Localize, icon, metrics::radius};
use gpui::{AnyElement, App, Context, Pixels, Point, SharedString, Window, div, prelude::*, px};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Hero;
use super::file_view::Viewer;
use super::panels::{LineMark, PREVIEW_LINES, Preview};
use crate::transport::{self, Mux, UnaryFailure};

/// Wait before a reload that found another file request running.
const RELOAD_RETRY: Duration = Duration::from_millis(100);

/// The bordered Retry button of a side panel that could not read its content.
pub(super) fn retry_button(id: &'static str, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let hover = p.alias_interactive_bg_hover;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px(32.0))
        .pl(px(12.0))
        .pr(px(14.0))
        .rounded(px(radius::MD))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l2)
        .text_color(p.alias_label_primary)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(icon("refresh-outline").size(14.0).color(p.alias_label_primary))
        .child(cx.t("sidebarDocumentPreview", "retry"))
}

#[derive(Deserialize)]
struct FilePage {
    text: String,
    eof: bool,
    lines: u64,
}

/// Where the reader was in a file whose tab is behind another. The text and
/// the pictures themselves are let go.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kept {
    Text { first: u64, next: u64, offset: Point<Pixels> },
    Picture { scale: Option<f32>, offset: Point<Pixels> },
    Pages { scale: Option<f32>, place: super::file_pdf::Place },
    Sheet(super::file_sheet::Kept),
}

/// Why a file could not be read.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ReadFailure {
    code: String,
    message: String,
    limit: u64,
}

/// What an empty preview offers beside its failure line.
#[derive(Debug, PartialEq)]
enum Recourse {
    Open,
    Retry,
    Nothing,
}

impl ReadFailure {
    fn absent() -> Self {
        Self {
            code: "workspace-file/not-found".into(),
            message: String::new(),
            limit: 0,
        }
    }

    fn line(&self, cx: &App) -> SharedString {
        let key = match self.code.as_str() {
            "workspace-file/not-found" => "error.notFound",
            "workspace-file/too-large" => "error.tooLarge",
            "workspace-file/not-text" => "error.notText",
            "workspace-file/not-regular-file" => "error.notRegularFile",
            _ => "error.unavailable",
        };
        cx.t_with(
            "sidebarDocumentPreview",
            key,
            &[
                ("limit", &human_bytes(self.limit)),
                ("message", &self.message),
            ],
        )
    }

    fn recourse(&self) -> Recourse {
        match self.code.as_str() {
            "workspace-file/not-text" | "workspace-file/too-large" => Recourse::Open,
            "workspace-file/not-found" | "workspace-file/not-regular-file" => Recourse::Nothing,
            _ => Recourse::Retry,
        }
    }
}

impl From<UnaryFailure> for ReadFailure {
    fn from(failure: UnaryFailure) -> Self {
        let text = |value: &Value, key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        match failure {
            UnaryFailure::Transport(message) => Self {
                code: String::new(),
                message,
                limit: 0,
            },
            UnaryFailure::Remote(error) => Self {
                code: text(&error, "code"),
                message: text(&error, "message"),
                limit: error["details"]["limit"].as_u64().unwrap_or_default(),
            },
        }
    }
}

fn human_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    match bytes {
        bytes if bytes >= KB * KB => format!("{} MB", (bytes + KB * KB / 2) / (KB * KB)),
        bytes if bytes >= KB => format!("{} KB", (bytes + KB / 2) / KB),
        bytes => format!("{bytes} B"),
    }
}

async fn read_page(session: &str, path: &str, offset: u64) -> Result<FilePage, ReadFailure> {
    transport::unary_result(
        "workspaceFiles/read",
        json!({
            "workspaceFileScopeId": session,
            "path": path,
            "range": {"offset": offset, "limit": PREVIEW_LINES},
        }),
    )
    .await?
    .ok_or_else(|| ReadFailure::from(UnaryFailure::from("empty response")))
}

/// Append a page to the text before it.
fn join(text: &str, page: &FilePage) -> SharedString {
    if page.lines == 0 {
        text.to_owned().into()
    } else {
        format!("{text}\n{}", page.text).into()
    }
}

impl Hero {
    pub(super) fn preview_file(&mut self, path: String, window: &Window, cx: &mut Context<Self>) {
        self.preview_file_at(path, None, window, cx);
    }

    /// Read a file from its start, or from the page holding `line`. A file that
    /// is already shown keeps its place and as many lines as it had.
    pub(super) fn preview_file_at(
        &mut self,
        path: String,
        line: Option<u64>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.watch_files(window, cx);
        self.office_reload(&path, cx);
        match self.file_viewer(&path) {
            Viewer::Image => return self.load_image_file(path, cx),
            Viewer::Pdf => return self.load_pdf_file(path, cx),
            Viewer::Sheet => return self.load_sheet_file(path, cx),
            Viewer::Html => return self.load_html_file(path, window, cx),
            Viewer::Unsupported => return,
            Viewer::Markdown | Viewer::Code | Viewer::Text => {}
        }
        let Some(session) = self.file_scope() else {
            return;
        };
        let generation = self.panels.generation;
        if self.panels.pending {
            // One read runs at a time; this file follows it while still shown.
            cx.spawn_in(window, async move |hero, cx| {
                cx.background_executor().timer(RELOAD_RETRY).await;
                let _ = hero.update_in(cx, |hero, window, cx| {
                    if hero.panels.generation == generation && hero.panels.shows_file(&path) {
                        hero.preview_file_at(path, line, window, cx);
                    }
                });
            })
            .detach();
            return;
        }
        self.panels.pending = true;
        let first = line.map_or(1, |line| {
            (line - 1) / PREVIEW_LINES as u64 * PREVIEW_LINES as u64 + 1
        });
        let shown = self
            .panels
            .previews
            .iter()
            .find(|preview| preview.path == path && line.is_none());
        // A tab that comes back reads as far as before; a jump to a line wins.
        let kept = match self.panels.places.get(&path) {
            Some(&Kept::Text { first, next, offset }) if line.is_none() && shown.is_none() => {
                Some((first, next, offset))
            }
            _ => None,
        };
        let (first, through) = match (shown, kept) {
            (Some(shown), _) => (shown.first, shown.next),
            (None, Some((first, next, _))) => (first, next),
            (None, None) => (first, 0),
        };
        let offset = kept.map(|(_, _, offset)| offset);
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let mut first = first;
            let result = async {
                let mut page = read_page(&session, &path, first).await;
                // The file got shorter than the place kept in it.
                if offset.is_some() && first > 1 && !matches!(&page, Ok(page) if page.lines > 0) {
                    first = 1;
                    page = read_page(&session, &path, first).await;
                }
                let mut page = page?;
                let mut text = std::mem::take(&mut page.text);
                let mut next = first + page.lines;
                while !page.eof && page.lines > 0 && next < through {
                    page = read_page(&session, &path, next).await?;
                    if page.lines > 0 {
                        text.push('\n');
                        text.push_str(&page.text);
                    }
                    next += page.lines;
                }
                Ok::<_, ReadFailure>((SharedString::from(text), next, page.eof))
            }
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if !hero.finish_file_request(generation, window, cx)
                    || !hero.panels.shows_file(&path)
                {
                    return;
                }
                hero.panels.stale.remove(&path);
                let old = hero
                    .panels
                    .previews
                    .iter()
                    .position(|preview| preview.path == path)
                    .map(|ix| hero.panels.previews.remove(ix));
                match result {
                    Ok((text, next, eof)) => {
                        hero.panels.failures.remove(&path);
                        let mark = line
                            .filter(|line| (first..next).contains(line))
                            .map(|line| Rc::new(LineMark::at((line - first) as usize)));
                        let (scroll, bar, source) = old
                            .map(|preview| (preview.scroll, preview.bar, preview.source))
                            .unwrap_or_default();
                        hero.panels.places.remove(&path);
                        if let Some(offset) = offset {
                            // Layout keeps it inside what the file holds now.
                            scroll.set_offset(offset);
                        }
                        hero.panels.previews.push(Preview {
                            source,
                            path,
                            text,
                            first,
                            next,
                            eof,
                            mark,
                            scroll,
                            bar,
                            selection: Default::default(),
                            text_bounds: Default::default(),
                        });
                    }
                    Err(failure) => {
                        log::warn!("{failure:?}");
                        hero.panels.failures.insert(path, failure);
                    }
                }
                hero.panels.publish();
                cx.notify();
            });
        })
        .detach();
    }

    /// Append the next page of a previewed file.
    pub(super) fn preview_more(&mut self, path: String, window: &Window, cx: &mut Context<Self>) {
        let held = self
            .panels
            .previews
            .iter()
            .find(|preview| preview.path == path && !preview.eof)
            .map(|preview| (preview.next, preview.text.clone()));
        let (Some(session), Some((offset, before))) = (self.file_scope(), held) else {
            return;
        };
        if self.panels.pending {
            return;
        }
        self.panels.pending = true;
        self.panels.failures.remove(&path);
        let generation = self.panels.generation;
        let shown = before.clone();
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            // Joining copies the whole text, so it happens beside the drawing.
            let result = match read_page(&session, &path, offset).await {
                Ok(page) => Ok(cx
                    .background_executor()
                    .spawn(async move { (join(&before, &page), page.lines, page.eof) })
                    .await),
                Err(failure) => Err(failure),
            };
            let _ = owner.update_in(cx, |hero, window, cx| {
                if !hero.finish_file_request(generation, window, cx) {
                    return;
                }
                let preview = hero
                    .panels
                    .previews
                    .iter_mut()
                    .find(|preview| {
                        // A file read again meanwhile has another text.
                        preview.path == path && preview.next == offset && preview.text.as_ptr() == shown.as_ptr()
                    });
                match (result, preview) {
                    (Ok((text, lines, eof)), Some(preview)) => {
                        preview.text = text;
                        preview.next = offset + lines;
                        preview.eof = eof || lines == 0;
                    }
                    (Err(failure), Some(_)) => {
                        log::warn!("{failure:?}");
                        hero.panels.failures.insert(path, failure);
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Follow the files on screen on the Host.
    pub(super) fn watch_files(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.file_scope() else {
            return;
        };
        let watched = self.panels.watched_files();
        self.panels
            .watches
            .retain(|(path, _)| watched.contains(path));
        for path in watched {
            if self.panels.watches.iter().any(|(open, _)| *open == path) {
                continue;
            }
            let generation = self.panels.generation;
            let owner = cx.weak_entity();
            let target = window.to_async(cx);
            let watched = path.clone();
            let watch = Mux::open(
                &[(
                    "workspaceFiles/changes",
                    json!({"workspaceFileScopeId": session, "path": path}),
                )],
                move |_, frame| {
                    let Some(change) = frame.get("change") else {
                        return;
                    };
                    let absent = change.get("absent").and_then(Value::as_bool) == Some(true);
                    let _ = target.clone().update(|window, cx| {
                        let _ = owner.update(cx, |hero, cx| {
                            if hero.panels.generation != generation {
                                return;
                            }
                            if absent && hero.panels.shows_file(&watched) {
                                hero.panels
                                    .stale
                                    .insert(watched.clone(), ReadFailure::absent());
                                cx.notify();
                            } else {
                                hero.reload_changed(watched.clone(), window, cx);
                            }
                        });
                    });
                },
                // Without a watch the file still reloads by hand.
                |error| log::warn!("{error}"),
            );
            if let Ok(watch) = watch {
                self.panels.watches.push((path, watch));
            }
        }
    }

    /// Read a changed file again once no other file request is running.
    fn reload_changed(&mut self, path: String, window: &Window, cx: &mut Context<Self>) {
        for page in self.panels.pages_using(&path) {
            self.load_html_file(page, window, cx);
        }
        if !self.panels.shows_file(&path) {
            return;
        }
        if !self.panels.pending {
            return self.preview_file(path, window, cx);
        }
        cx.spawn_in(window, async move |hero, cx| {
            cx.background_executor().timer(RELOAD_RETRY).await;
            let _ = hero.update_in(cx, |hero, window, cx| hero.reload_changed(path, window, cx));
        })
        .detach();
    }

    /// The bar over a file that is gone while its last content is still shown.
    pub(super) fn stale_bar(&self, path: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let failure = self.panels.stale.get(path)?;
        let p = cx.theme().palette;
        let reloaded = path.to_owned();
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.0))
                .px(px(10.0))
                .py(px(6.0))
                .text_size(px(12.0))
                .text_color(p.alias_label_secondary)
                .bg(p.alias_bg_layer_2)
                .border_b(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l1)
                .child(failure.line(cx))
                .child(
                    action(
                        "file-reload-now",
                        cx.t("sidebarDocumentPreview", "reloadNow"),
                        cx,
                    )
                    .on_click(cx.listener(move |hero, _, window, cx| {
                        hero.preview_file(reloaded.clone(), window, cx);
                    })),
                )
                .into_any_element(),
        )
    }

    /// The line after loaded pages when the next page could not be read.
    pub(super) fn page_failure(&self, path: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let failure = self.panels.failures.get(path)?;
        let p = cx.theme().palette;
        let retried = path.to_owned();
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(10.0))
                .py(px(6.0))
                .text_size(px(13.0))
                .line_height(px(21.0))
                .text_color(p.alias_label_secondary)
                .child(failure.line(cx))
                .child(
                    action("file-retry", cx.t("sidebarDocumentPreview", "retry"), cx).on_click(
                        cx.listener(move |hero, _, window, cx| {
                            hero.preview_more(retried.clone(), window, cx);
                        }),
                    ),
                )
                .into_any_element(),
        )
    }

    /// The whole pane of a file with nothing to show: its type, the reason and
    /// what can be done about it.
    pub(super) fn empty_file(&self, path: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let unsupported = self.file_viewer(path) == Viewer::Unsupported;
        let failure = self.panels.failures.get(path);
        let (line, recourse) = match failure {
            _ if unsupported => (
                cx.t("sidebarDocumentPreview", "unsupportedFile"),
                Recourse::Open,
            ),
            Some(failure) => (failure.line(cx), failure.recourse()),
            None => return None,
        };
        let p = cx.theme().palette;
        let hover = p.alias_interactive_bg_hover;
        let retried = path.to_owned();
        let open = (recourse == Recourse::Open)
            .then(|| self.preview_open_target(path, true, cx))
            .flatten();
        let retry = (recourse == Recourse::Retry).then(|| {
            retry_button("file-retry", cx).on_click(cx.listener(move |hero, _, window, cx| {
                hero.preview_file(retried.clone(), window, cx);
            }))
        });
        Some(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap(px(16.0))
                .px(px(24.0))
                .text_size(px(13.0))
                .line_height(px(21.0))
                .text_color(p.alias_label_secondary)
                .child(
                    div().opacity(0.6).child(
                        dsh_client_ui_primitives::units::u129a::FileTypeIcon::path(path.to_owned())
                            .size(36.0)
                            .render(cx),
                    ),
                )
                .child(div().text_center().child(line))
                .children(open)
                .children(retry)
                // Centred a little above the middle.
                .child(div().flex_shrink().flex_basis(gpui::relative(0.12)))
                .into_any_element(),
        )
    }
}

pub(super) fn action(
    id: impl Into<gpui::ElementId>,
    label: SharedString,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let hover = p.alias_bg_layer_3;
    div()
        .id(id)
        .flex_none()
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(radius::SM))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l2)
        .bg(p.alias_bg_layer_2)
        .text_size(px(13.0))
        .line_height(px(16.0))
        .text_color(p.alias_label_primary)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(label)
}
