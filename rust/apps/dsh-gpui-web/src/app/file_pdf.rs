//! PDF files in the sidebar preview. The Host draws the pages; the client keeps
//! the pictures of those near the visible part.

use std::time::Duration;

use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{AnyElement, Context, Pixels, SharedString, Window, div, prelude::*, px};
use serde::Deserialize;

use super::file_image::{Content, INSET, ImageFile, loading, status};
use super::message_images::{self, Piece};
use super::{Hero, file_read};
use crate::transport;

/// Space between pages.
pub(super) const GAP: f32 = 12.0;
/// Largest side of a page picture in device pixels.
const EDGE: f32 = 4096.0;
/// A changed scale is drawn once it has lasted this long.
const SETTLE: Duration = Duration::from_millis(140);
const MAX_PAGES_JSON: u32 = 4 << 20;
const MAX_PAGE_BYTES: u32 = 64 << 20;

/// One page of an open document.
pub(super) struct Page {
    /// Width and height in CSS pixels at 100%.
    pub(super) size: (f32, f32),
    pub(super) pieces: Vec<Piece>,
    /// Device width the pieces were, or are being, drawn at.
    drawn: u32,
    failure: Option<Failure>,
}

#[derive(Clone)]
pub(super) enum Failure {
    Password,
    Other(String),
}

impl Failure {
    fn text(&self, cx: &gpui::App) -> SharedString {
        match self {
            Self::Password => cx.t("sidebarPdf", "password"),
            Self::Other(message) => cx.t_with("sidebarPdf", "failed", &[("message", message)]),
        }
    }
}

async fn request(session: &str, path: &str, page: &str, limit: u32) -> Result<Vec<u8>, Failure> {
    #[derive(Deserialize)]
    struct Refused {
        code: String,
        message: String,
    }
    let encoded = |text: &str| String::from(js_sys::encode_uri_component(text));
    let url = format!(
        "/api/workspace-file.pdf?sessionId={}&path={}{page}",
        encoded(session),
        encoded(path),
    );
    let (status, _, bytes) = transport::http_bytes("GET", &url, limit)
        .await
        .map_err(Failure::Other)?;
    if status == 200 {
        return Ok(bytes);
    }
    Err(match serde_json::from_slice::<Refused>(&bytes) {
        Ok(refused) if refused.code == "password" => Failure::Password,
        Ok(refused) => Failure::Other(refused.message),
        Err(_) => Failure::Other(String::from_utf8_lossy(&bytes).into_owned()),
    })
}

/// Width and height from the header of a PNG.
fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let side = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    Some((side(16)?, side(20)?)).filter(|(width, height)| *width > 0 && *height > 0)
}

async fn page_pieces(
    session: &str,
    path: &str,
    index: usize,
    scale: f32,
) -> Result<Vec<Piece>, Failure> {
    let page = format!("&page={index}&scale={scale}");
    let png = request(session, path, &page, MAX_PAGE_BYTES).await?;
    let drawn = async {
        let size = png_size(&png)?;
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(png.as_slice()));
        let options = web_sys::BlobPropertyBag::new();
        options.set_type("image/png");
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()?;
        message_images::draw_pieces(&blob, size).await
    };
    drawn
        .await
        .ok_or_else(|| Failure::Other("Invalid page image.".into()))
}

impl Hero {
    /// Load a document's page sizes, keeping an open one's zoom and place.
    pub(super) fn load_pdf_file(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        if self.image_file(&path).is_none() {
            self.panels.images.push(ImageFile::new(path.clone()));
        }
        cx.notify();
        cx.spawn(async move |hero, cx| {
            #[derive(Deserialize)]
            struct Document {
                pages: Vec<(f32, f32)>,
            }
            let sizes = request(&session, &path, "", MAX_PAGES_JSON)
                .await
                .and_then(|bytes| {
                    serde_json::from_slice::<Document>(&bytes)
                        .map_err(|error| Failure::Other(error.to_string()))
                });
            let _ = hero.update(cx, |hero, cx| {
                let Some(file) = hero.image_file(&path) else {
                    return;
                };
                let mut old = match &mut file.content {
                    Content::Pages(pages) => std::mem::take(pages),
                    _ => Vec::new(),
                };
                file.content = match sizes {
                    Ok(document) => {
                        // The pictures of the last version stay until they are redrawn.
                        let mut pieces =
                            old.iter_mut().map(|page| std::mem::take(&mut page.pieces));
                        Content::Pages(
                            document
                                .pages
                                .into_iter()
                                .map(|size| Page {
                                    size,
                                    pieces: pieces.next().unwrap_or_default(),
                                    drawn: 0,
                                    failure: None,
                                })
                                .collect(),
                        )
                    }
                    Err(failure) => Content::Unreadable(failure),
                };
                for page in &mut old {
                    message_images::drop_pieces(&mut page.pieces, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn pdf_page(&mut self, path: &str, index: usize) -> Option<&mut Page> {
        match &mut self.image_file(path)?.content {
            Content::Pages(pages) => pages.get_mut(index),
            _ => None,
        }
    }

    /// Draw a page `width` device pixels wide.
    fn draw_pdf_page(&mut self, path: &str, index: usize, width: u32, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let Some(page) = self
            .pdf_page(path, index)
            .filter(|page| page.drawn != width && page.failure.is_none())
        else {
            return;
        };
        let wait = !page.pieces.is_empty();
        let scale = width as f32 / page.size.0;
        page.drawn = width;
        let path = path.to_owned();
        cx.spawn(async move |hero, cx| {
            if wait {
                cx.background_executor().timer(SETTLE).await;
            }
            let wanted = hero.update(cx, |hero, _| {
                hero.pdf_page(&path, index)
                    .is_some_and(|page| page.drawn == width)
            });
            if !wanted.unwrap_or(false) {
                return;
            }
            let pieces = page_pieces(&session, &path, index, scale).await;
            let _ = hero.update(cx, |hero, cx| {
                let page = hero
                    .pdf_page(&path, index)
                    .filter(|page| page.drawn == width);
                let mut unused = match (page, pieces) {
                    (Some(page), Ok(pieces)) => std::mem::replace(&mut page.pieces, pieces),
                    (Some(page), Err(failure)) => {
                        page.failure = Some(failure);
                        std::mem::take(&mut page.pieces)
                    }
                    (None, pieces) => pieces.unwrap_or_default(),
                };
                message_images::drop_pieces(&mut unused, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Draw the pages in `near` and release the pictures outside `kept`.
    fn sync_pdf_pages(
        &mut self,
        path: &str,
        near: &[(usize, u32)],
        kept: std::ops::RangeInclusive<usize>,
        cx: &mut Context<Self>,
    ) {
        for &(index, width) in near {
            self.draw_pdf_page(path, index, width, cx);
        }
        if let Some(ImageFile {
            content: Content::Pages(pages),
            ..
        }) = self.image_file(path)
        {
            for (index, page) in pages.iter_mut().enumerate() {
                if !kept.contains(&index) && page.drawn != 0 {
                    page.drawn = 0;
                    message_images::drop_pieces(&mut page.pieces, cx);
                }
            }
        }
    }

    /// Why a document or page cannot be shown, with Retry.
    fn pdf_failure(
        &self,
        path: &str,
        index: Option<usize>,
        failure: &Failure,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let path = path.to_owned();
        let id = index.map_or("pdf-retry".into(), |index| format!("pdf-retry-{index}"));
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .p(px(10.0))
            .text_size(px(13.0))
            .line_height(px(19.5))
            .text_color(if index.is_some() {
                p.alias_label_document_preview
            } else {
                p.alias_label_secondary
            })
            .child(div().min_w_0().child(failure.text(cx)))
            .child(
                file_read::action(SharedString::from(id), cx.t("sidebarPdf", "retry"), cx)
                    .on_click(cx.listener(move |hero, _, _, cx| {
                        let Some(index) = index else {
                            if let Some(file) = hero.image_file(&path) {
                                file.content = Content::Loading;
                            }
                            return hero.load_pdf_file(path.clone(), cx);
                        };
                        if let Some(page) = hero.pdf_page(&path, index) {
                            (page.failure, page.drawn) = (None, 0);
                            cx.notify();
                        }
                    })),
            )
            .into_any_element()
    }

    pub(super) fn pdf_file_body(
        &self,
        path: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let file = self.shown_image(path);
        let (file, pages) = match file.map(|file| (file, &file.content)) {
            Some((file, Content::Pages(pages))) => (file, pages),
            Some((_, Content::Unreadable(failure))) => {
                return self.pdf_failure(path, None, failure, cx);
            }
            _ => return loading(cx.t("sidebarPdf", "loading"), cx),
        };
        let Some(first) = pages.first() else {
            return status(cx).into_any_element();
        };
        let pane = file.scroll.bounds().size;
        if pane.width <= px(0.0) {
            // The pane is measured by its first layout.
            window.on_next_frame(|window, _| window.refresh());
        }
        let device = window.scale_factor();
        let snap = |length: f32| (length * device).round().max(1.0) / device;
        let room = (f32::from(pane.width) - 2.0 * INSET).max(1.0);
        let zoom = file.zoom(first.size.0, pane.width.into());
        let view = (f32::from(-file.scroll.offset().y), f32::from(pane.height));
        // Pages within `screens` heights of the visible part.
        let within = |top: f32, height: f32, screens: f32| {
            top + height >= view.0 - screens * view.1 && top <= view.0 + (1.0 + screens) * view.1
        };
        let mut top = INSET;
        let mut widest = 0.0_f32;
        let mut near = Vec::new();
        let mut kept: Option<(usize, usize)> = None;
        let mut shown = Vec::new();
        for (index, page) in pages.iter().enumerate() {
            let scale = match file.scale {
                Some(scale) => scale,
                None => (room / page.size.0).min(1.0),
            };
            let (width, height) = (snap(page.size.0 * scale), snap(page.size.1 * scale));
            widest = widest.max(width);
            if within(top, height, 3.0) {
                kept = Some((kept.map_or(index, |(start, _)| start), index));
            }
            if within(top, height, 1.0) {
                let density = device.min(EDGE / width.max(height));
                near.push((index, (width * density).round().max(1.0) as u32));
                shown.push((index, page, snap(top), (width, height)));
            }
            top += height + GAP;
        }
        if pane.width > px(0.0) {
            let (hero, path) = (cx.weak_entity(), path.to_owned());
            let (start, end) = kept.unwrap_or_default();
            cx.defer(move |cx| {
                let _ = hero.update(cx, |hero, cx| {
                    hero.sync_pdf_pages(&path, &near, start..=end, cx);
                });
            });
        }
        let across = widest.max(room) + 2.0 * INSET;
        let sheets: Vec<AnyElement> = shown
            .into_iter()
            .map(|(index, page, top, (width, height))| {
                let place = div()
                    .absolute()
                    .top(px(top))
                    .left(px(snap((across - width) / 2.0)))
                    .w(px(width));
                if let Some(failure) = &page.failure {
                    return place
                        .child(self.pdf_failure(path, Some(index), failure, cx))
                        .into_any_element();
                }
                let place = place.h(px(height));
                if page.pieces.is_empty() {
                    return place.bg(p.alias_bg_skeleton).into_any_element();
                }
                place
                    .bg(gpui::white())
                    .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
                    .children(message_images::piece_images(
                        &page.pieces,
                        (width, height),
                        0.0,
                    ))
                    .into_any_element()
            })
            .collect();
        let content = div()
            .relative()
            .flex_none()
            .w(px(across))
            .h(px((top - GAP + INSET).max(Pixels::into(pane.height))))
            .children(sheets);
        self.zoom_frame(path, zoom, div().child(content), cx)
            .bg(p.alias_bg_document_preview)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::png_size;

    #[test]
    fn the_size_comes_from_the_header() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 1, 0, 0, 0, 0, 32]);
        assert_eq!(png_size(&png), Some((256, 32)));
        assert_eq!(png_size(&png[..20]), None);
    }
}
