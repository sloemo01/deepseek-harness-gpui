//! PDF files in the sidebar preview. The Host draws the pages; the client keeps
//! the pictures of those near the visible part.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use dsh_client_ui_primitives::units::u129a::FileTypeIcon;
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{
    AnyElement, ClipboardItem, Context, CursorStyle, FocusHandle, FontWeight, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, RenderImage, SharedString, Window, div,
    prelude::*, px,
};
use serde::Deserialize;

use super::file_image::{Content, INSET, ImageFile, loading, status};
use super::{Hero, file_read, file_view, photo, press};
use crate::transport;

/// Space between pages.
pub(super) const GAP: f32 = 12.0;
/// Largest side of a page picture in device pixels.
const EDGE: f32 = 4096.0;
/// A changed scale is drawn once it has lasted this long.
const SETTLE: Duration = Duration::from_millis(140);
const MAX_PAGES_JSON: u32 = 4 << 20;
const MAX_PAGE_BYTES: u32 = 64 << 20;
const MAX_TEXT_JSON: u32 = 4 << 20;

/// One line of a page's text in CSS pixels at 100%.
#[derive(Deserialize)]
pub(super) struct TextLine {
    text: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl TextLine {
    fn chars(&self) -> usize {
        self.text.chars().count()
    }

    /// Left edge of character `index`, spacing characters evenly.
    fn edge(&self, index: usize) -> f32 {
        self.x + self.width * index as f32 / self.chars().max(1) as f32
    }
}

/// A place between two characters of a document.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Spot {
    page: usize,
    line: usize,
    char: usize,
}

/// Text selected by dragging over the pages of one document.
struct Selection {
    path: String,
    anchor: Spot,
    focus: Spot,
    dragging: bool,
}

impl Selection {
    fn range(&self) -> (Spot, Spot) {
        (self.anchor.min(self.focus), self.anchor.max(self.focus))
    }
}

thread_local! {
    static SELECTION: RefCell<Option<Selection>> = const { RefCell::new(None) };
    static FOCUS: RefCell<Option<FocusHandle>> = const { RefCell::new(None) };
}

/// The place nearest `point` (page pixels at 100%) among `lines`.
fn spot_at(page: usize, lines: &[TextLine], point: (f32, f32)) -> Option<Spot> {
    let distance = |line: &TextLine| {
        let (top, bottom) = (line.y, line.y + line.height);
        if point.1 < top { top - point.1 } else { (point.1 - bottom).max(0.0) }
    };
    let (index, line) = lines
        .iter()
        .enumerate()
        .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))?;
    let count = line.chars();
    let fraction = ((point.0 - line.x) / line.width.max(1.0)).clamp(0.0, 1.0);
    Some(Spot {
        page,
        line: index,
        char: (fraction * count as f32).round() as usize,
    })
}

/// The characters of `line` (page, index) inside `range`.
fn selected_chars(range: (Spot, Spot), page: usize, line: usize, count: usize) -> Option<(usize, usize)> {
    let here = |char| Spot { page, line, char };
    let (start, end) = (range.0.max(here(0)), range.1.min(here(count)));
    (start < end).then_some((start.char, end.char))
}

/// One page of an open document.
pub(super) struct Page {
    /// Width and height in CSS pixels at 100%.
    pub(super) size: (f32, f32),
    pub(super) picture: Option<Arc<RenderImage>>,
    /// Device width the picture was, or is being, drawn at.
    drawn: u32,
    failure: Option<Failure>,
    /// The page's text lines once fetched; `Some(empty)` while fetching.
    text: Option<Vec<TextLine>>,
}

#[derive(Clone)]
pub(super) enum Failure {
    Password,
    /// A text of the `sidebarOffice` catalog.
    Office(&'static str),
    Other(String),
}

impl Failure {
    fn text(&self, cx: &gpui::App) -> SharedString {
        match self {
            Self::Password => cx.t("sidebarPdf", "password"),
            Self::Office(key) => cx.t_with(
                "sidebarDocumentPreview",
                "error.unavailable",
                &[("message", &cx.t("sidebarOffice", key))],
            ),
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
    let encoded = |text: &str| crate::platform::encode_uri_component(text);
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
        Ok(refused) => match refused.code.as_str() {
            "office-unavailable" => Failure::Office("unavailable"),
            "office-invalid" => Failure::Office("invalid"),
            "office-tooLarge" => Failure::Office("tooLarge"),
            "office-timeout" => Failure::Office("timeout"),
            "office-failed" => Failure::Office("failed"),
            _ => Failure::Other(refused.message),
        },
        Err(_) => Failure::Other(String::from_utf8_lossy(&bytes).into_owned()),
    })
}

async fn page_picture(
    session: &str,
    path: &str,
    index: usize,
    scale: f32,
) -> Result<Arc<RenderImage>, Failure> {
    let page = format!("&page={index}&scale={scale}");
    let png = request(session, path, &page, MAX_PAGE_BYTES).await?;
    let drawn = async {
        let blob = crate::platform::blob_from_bytes(png.as_slice(), "image/png")?;
        Some(photo::read(&blob, photo::EDGE).await?.0)
    };
    drawn
        .await
        .ok_or_else(|| Failure::Other("Invalid page image.".into()))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn parked_pdf_releases_pixels_and_rearms_requests() {
    let mut file = ImageFile::new("same.pdf".into());
    let request = Rc::new(());
    file.pdf_revision = Some(request.clone());
    file.scale = Some(2.);
    let image = image::RgbaImage::new(3, 2);
    let picture = Arc::new(RenderImage::new([image::Frame::new(image)]));
    let weak = Arc::downgrade(&picture);
    file.content = Content::Pages(vec![Page {
        size: (3., 2.), picture: Some(picture), drawn: 3, failure: None, text: Some(Vec::new()),
    }]);
    file.park_pages(drop);
    assert!(weak.upgrade().is_none());
    assert_eq!(file.scale, Some(2.));
    assert!(file.pdf_revision.is_none());
    let Content::Pages(pages) = &file.content else { panic!("lost page geometry") };
    assert_eq!(pages[0].size, (3., 2.));
    assert_eq!(pages[0].drawn, 0);
    assert!(pages[0].text.is_none());
}

impl ImageFile {
    pub(super) fn park_pages(&mut self, mut release: impl FnMut(Arc<RenderImage>)) {
        self.pdf_revision = None;
        if let Content::Pages(pages) = &mut self.content {
            for page in pages {
                if let Some(picture) = page.picture.take() {
                    release(picture);
                }
                page.drawn = 0;
                if page.text.as_ref().is_some_and(Vec::is_empty) {
                    page.text = None;
                }
            }
        }
    }
}

impl Hero {
    fn current_pdf(&self, path: &str, scope: &str, revision: &Rc<()>) -> bool {
        self.file_scope().as_deref() == Some(scope)
            && self.shown_image(path)
                .and_then(|file| file.pdf_revision.as_ref())
                .is_some_and(|id| Rc::ptr_eq(id, revision))
    }

    /// Load a document's page sizes, keeping an open one's zoom and place.
    pub(super) fn load_pdf_file(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(session) = self.file_scope() else {
            return;
        };
        if self.image_file(&path).is_none() {
            self.panels.images.push(ImageFile::new(path.clone()));
        }
        let revision = Rc::new(());
        self.image_file(&path).unwrap().pdf_revision = Some(revision.clone());
        cx.notify();
        cx.spawn(async move |hero, cx| {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Document {
                pages: Vec<(f32, f32)>,
                #[serde(default)]
                missing_fonts: Vec<String>,
            }
            let sizes = request(&session, &path, "", MAX_PAGES_JSON)
                .await
                .and_then(|bytes| {
                    serde_json::from_slice::<Document>(&bytes)
                        .map_err(|error| Failure::Other(error.to_string()))
                });
            let _ = hero.update(cx, |hero, cx| {
                if !hero.current_pdf(&path, &session, &revision) {
                    return;
                }
                let Some(file) = hero.image_file(&path) else {
                    return;
                };
                // Page requests for the previous geometry cannot fill the new pages.
                file.pdf_revision = Some(Rc::new(()));
                let mut old = match &mut file.content {
                    Content::Pages(pages) => std::mem::take(pages),
                    _ => Vec::new(),
                };
                file.content = match sizes {
                    Ok(document) => {
                        let fonts = document.missing_fonts.into_iter();
                        file.missing_fonts = fonts.map(SharedString::from).collect();
                        file.fonts_open = false;
                        // The pictures of the last version stay until they are redrawn.
                        let mut kept = old.iter_mut().map(|page| page.picture.take());
                        Content::Pages(
                            document
                                .pages
                                .into_iter()
                                .map(|size| {
                                    let picture = kept.next().flatten();
                                    Page {
                                        size,
                                        picture,
                                        drawn: 0,
                                        failure: None,
                                        text: None,
                                    }
                                })
                                .collect(),
                        )
                    }
                    Err(failure) => Content::Unreadable(failure),
                };
                for page in &mut old {
                    photo::release(&mut page.picture, cx);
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
        let Some(session) = self.file_scope() else {
            return;
        };
        let Some(revision) = self.shown_image(path).and_then(|file| file.pdf_revision.clone()) else {
            return;
        };
        let Some(page) = self
            .pdf_page(path, index)
            .filter(|page| page.drawn != width && page.failure.is_none())
        else {
            return;
        };
        let wait = page.picture.is_some();
        let scale = width as f32 / page.size.0;
        page.drawn = width;
        let path = path.to_owned();
        cx.spawn(async move |hero, cx| {
            if wait {
                cx.background_executor().timer(SETTLE).await;
            }
            let wanted = hero.update(cx, |hero, _| {
                hero.current_pdf(&path, &session, &revision)
                    && hero.pdf_page(&path, index).is_some_and(|page| page.drawn == width)
            });
            if !wanted.unwrap_or(false) {
                return;
            }
            let picture = page_picture(&session, &path, index, scale).await;
            let _ = hero.update(cx, |hero, cx| {
                let page = if hero.current_pdf(&path, &session, &revision) {
                    hero.pdf_page(&path, index).filter(|page| page.drawn == width)
                } else {
                    None
                };
                let mut unused = match (page, picture) {
                    (Some(page), Ok(picture)) => page.picture.replace(picture),
                    (Some(page), Err(failure)) => {
                        page.failure = Some(failure);
                        page.picture.take()
                    }
                    (None, picture) => picture.ok(),
                };
                photo::release(&mut unused, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Fetch the text lines of a page once, for selection.
    fn load_pdf_text(&mut self, path: &str, index: usize, cx: &mut Context<Self>) {
        let Some(session) = self.file_scope() else {
            return;
        };
        let Some(revision) = self.shown_image(path).and_then(|file| file.pdf_revision.clone()) else {
            return;
        };
        let Some(page) = self.pdf_page(path, index).filter(|page| page.text.is_none()) else {
            return;
        };
        page.text = Some(Vec::new());
        let path = path.to_owned();
        cx.spawn(async move |hero, cx| {
            #[derive(Deserialize)]
            struct Text {
                lines: Vec<TextLine>,
            }
            let query = format!("&text={index}");
            let lines = request(&session, &path, &query, MAX_TEXT_JSON)
                .await
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Text>(&bytes).ok())
                .map_or_else(Vec::new, |text| text.lines);
            let _ = hero.update(cx, |hero, cx| {
                if hero.current_pdf(&path, &session, &revision)
                    && let Some(page) = hero.pdf_page(&path, index)
                {
                    page.text = Some(lines);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The place under `position` in the shown pages of `path`.
    fn pdf_spot(&self, path: &str, places: &[(usize, f32, f32, f32)], position: Point<Pixels>) -> Option<Spot> {
        let file = self.shown_image(path)?;
        let Content::Pages(pages) = &file.content else {
            return None;
        };
        let origin = file.scroll.bounds().origin + file.scroll.offset();
        let (x, y) = (f32::from(position.x - origin.x), f32::from(position.y - origin.y));
        // The page whose vertical span is nearest the pointer.
        let &(index, left, top, scale) = places.iter().min_by(|a, b| {
            let gap = |place: &(usize, f32, f32, f32)| {
                let height = pages[place.0].size.1 * place.3;
                if y < place.2 { place.2 - y } else { (y - place.2 - height).max(0.0) }
            };
            gap(a).total_cmp(&gap(b))
        })?;
        let lines = pages[index].text.as_deref()?;
        spot_at(index, lines, ((x - left) / scale, (y - top) / scale))
    }

    /// The selected text of `path`, lines joined by newlines.
    fn pdf_selected_text(&self, path: &str) -> Option<String> {
        let range = SELECTION.with_borrow(|selection| {
            selection.as_ref().filter(|selection| selection.path == path).map(Selection::range)
        })?;
        let Content::Pages(pages) = &self.shown_image(path)?.content else {
            return None;
        };
        let mut parts = Vec::new();
        for (page_index, page) in pages.iter().enumerate().take(range.1.page + 1).skip(range.0.page) {
            for (line_index, line) in page.text.iter().flatten().enumerate() {
                if let Some((from, to)) = selected_chars(range, page_index, line_index, line.chars()) {
                    parts.push(line.text.chars().skip(from).take(to - from).collect::<String>());
                }
            }
        }
        (!parts.is_empty()).then(|| parts.join("\n"))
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
            self.load_pdf_text(path, index, cx);
        }
        if let Some(ImageFile {
            content: Content::Pages(pages),
            ..
        }) = self.image_file(path)
        {
            for (index, page) in pages.iter_mut().enumerate() {
                if !kept.contains(&index) && page.drawn != 0 {
                    page.drawn = 0;
                    photo::release(&mut page.picture, cx);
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
        let office = matches!(failure, Failure::Office(_))
            .then(|| FileTypeIcon::path(path.to_owned()).size(36.0).render(cx));
        let centered = office.is_some();
        let path = path.to_owned();
        let id = index.map_or("pdf-retry".into(), |index| format!("pdf-retry-{index}"));
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .p(px(10.0))
            .text_size(px(13.0))
            .line_height(px(19.5))
            .when(centered, |body| {
                body.size_full()
                    .flex_col()
                    .justify_center()
                    .gap(px(16.0))
                    .px(px(24.0))
                    .line_height(px(21.0))
                    .text_center()
            })
            .children(office)
            .text_color(if index.is_some() {
                p.alias_label_document_preview
            } else {
                p.alias_label_secondary
            })
            .child(div().min_w_0().child(failure.text(cx)))
            .child(
                file_read::action(SharedString::from(id), cx.t("sidebarPdf", "retry"), cx)
                    .when(centered, |button| button.border_0())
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
            // Centred a little above the middle.
            .when(centered, |body| {
                body.child(div().flex_shrink().flex_basis(gpui::relative(0.12)))
            })
            .into_any_element()
    }

    /// The toolbar's warning about fonts the Host does not have, with the list.
    pub(super) fn font_notice(&self, path: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        const NOTICE: &str = "missing-fonts";
        const NS: &str = "sidebarOffice";
        let file = self.shown_image(path)?;
        if file.missing_fonts.is_empty() {
            return None;
        }
        let p = cx.theme().palette;
        let open = file.fonts_open;
        let count = file.missing_fonts.len().to_string();
        let set = |open: bool| {
            let path = path.to_owned();
            move |hero: &mut Self, cx: &mut Context<Self>| {
                if let Some(file) = hero.image_file(&path) {
                    file.fonts_open = open;
                    cx.notify();
                }
            }
        };
        let label = cx.t_with(NS, "viewMissingFonts", &[("count", &count)]);
        let (toggle, outside, close) = (set(!open), set(false), set(false));
        let button = file_view::bare_tool(
            NOTICE,
            "warning-triangle-outline",
            p.alias_state_warn_label,
            p.alias_state_warn_tertiary,
            open,
        )
        .when(!open, |button| {
            button.child(hint(NOTICE, label, Side::Bottom).delay(500).live())
        })
        .on_click(cx.listener(move |hero, event, _, cx| {
            if !press::closed_by(NOTICE, event) {
                toggle(hero, cx);
            }
        }));
        let panel = open.then(|| {
            let fonts = file.missing_fonts.iter().map(|font| {
                div()
                    .py(px(8.0))
                    .border_t(hairline())
                    .border_color(p.alias_border_l2)
                    .child(font.clone())
            });
            div()
                .id("missing-fonts-panel")
                .occlude()
                .w(px(340.0))
                .max_h(px(480.0))
                .overflow_y_scroll()
                .p(px(16.0))
                .rounded(px(radius::LG))
                .bg(p.alias_bg_layer_2)
                .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
                .text_size(px(13.0))
                .line_height(px(20.8))
                .text_color(p.alias_label_primary)
                .on_mouse_down_out(cx.listener(move |hero, event: &MouseDownEvent, _, cx| {
                    press::dismissed(NOTICE, event.position);
                    outside(hero, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(cx.t(NS, "missingFontsTitle")),
                        )
                        .child(
                            file_view::bare_tool(
                                "missing-fonts-close",
                                "close-outline",
                                p.alias_label_primary,
                                p.alias_interactive_bg_hover,
                                false,
                            )
                            .w(px(36.0))
                            .on_click(cx.listener(move |hero, _, _, cx| close(hero, cx))),
                        ),
                )
                .child(
                    div()
                        .mt(px(8.0))
                        .mb(px(16.0))
                        .text_color(p.alias_label_secondary)
                        .child(cx.t(NS, "missingFontsDescription")),
                )
                .child(
                    div()
                        .mb(px(6.0))
                        .text_size(px(12.0))
                        .line_height(px(19.2))
                        .text_color(p.alias_label_tertiary)
                        .child(cx.t_with(NS, "missingFontsCount", &[("count", &count)])),
                )
                .children(fonts)
        });
        Some(
            div()
                .relative()
                .flex_none()
                .child(button)
                .children(panel.map(|panel| {
                    gpui::deferred(
                        gpui::anchored()
                            .snap_to_window_with_margin(px(12.0))
                            .child(div().pt(px(8.0)).child(super::motion::menu("pdf-panel", panel))),
                    )
                    .with_priority(2)
                }))
                .into_any_element(),
        )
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
            _ => {
                let office = super::file_view::is_office(path);
                let catalog = if office {
                    "sidebarOffice"
                } else {
                    "sidebarPdf"
                };
                return loading(cx.t(catalog, "loading"), cx);
            }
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
        let selected = SELECTION.with_borrow(|selection| {
            selection.as_ref().filter(|selection| selection.path == path).map(Selection::range)
        });
        let places: Vec<(usize, f32, f32, f32)> = shown
            .iter()
            .map(|(index, page, top, (width, _))| {
                (*index, snap((across - width) / 2.0), *top, width / page.size.0)
            })
            .collect();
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
                let Some(picture) = &page.picture else {
                    return place.bg(p.alias_bg_skeleton).into_any_element();
                };
                let scale = width / page.size.0;
                let marks = selected.into_iter().flat_map(|range| {
                    let lines = page.text.iter().flatten().enumerate();
                    lines.filter_map(move |(line_index, line)| {
                        let (from, to) = selected_chars(range, index, line_index, line.chars())?;
                        let (start, end) = (line.edge(from), line.edge(to));
                        Some(
                            div()
                                .absolute()
                                .left(px(start * scale))
                                .top(px(line.y * scale))
                                .w(px((end - start) * scale))
                                .h(px(line.height * scale))
                                .bg(p.alias_bg_document_selection),
                        )
                    })
                });
                place
                    .bg(gpui::white())
                    .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
                    .child(photo::photo(picture, 0.0))
                    .children(marks)
                    .into_any_element()
            })
            .collect();
        let focus = FOCUS.with_borrow_mut(|focus| focus.get_or_insert_with(|| cx.focus_handle()).clone());
        let (pressed, moved, copied) = (path.to_owned(), path.to_owned(), path.to_owned());
        let move_places = places.clone();
        let content = div()
            .relative()
            .flex_none()
            .w(px(across))
            .h(px((top - GAP + INSET).max(Pixels::into(pane.height))))
            .cursor(CursorStyle::IBeam)
            .track_focus(&focus)
            .on_key_down(cx.listener(move |hero, event: &KeyDownEvent, _, cx| {
                let keys = &event.keystroke;
                if (keys.modifiers.platform || keys.modifiers.control) && keys.key == "c" {
                    if let Some(text) = hero.pdf_selected_text(&copied) {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |hero, event: &MouseDownEvent, window, cx| {
                    window.focus(&focus);
                    let spot = hero.pdf_spot(&pressed, &places, event.position);
                    SELECTION.set(spot.map(|spot| Selection {
                        path: pressed.clone(),
                        anchor: spot,
                        focus: spot,
                        dragging: true,
                    }));
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |hero, event: &MouseMoveEvent, _, cx| {
                let dragging = SELECTION.with_borrow(|selection| {
                    selection.as_ref().is_some_and(|selection| selection.dragging && selection.path == moved)
                });
                if !dragging {
                    return;
                }
                if event.pressed_button != Some(MouseButton::Left) {
                    SELECTION.with_borrow_mut(|selection| {
                        if let Some(selection) = selection {
                            selection.dragging = false;
                        }
                    });
                    return;
                }
                if let Some(spot) = hero.pdf_spot(&moved, &move_places, event.position) {
                    SELECTION.with_borrow_mut(|selection| {
                        if let Some(selection) = selection {
                            selection.focus = spot;
                        }
                    });
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |_, _: &gpui::MouseUpEvent, _, _| {
                    SELECTION.with_borrow_mut(|selection| {
                        if let Some(selection) = selection {
                            selection.dragging = false;
                        }
                    });
                }),
            )
            .children(sheets);
        self.zoom_frame(path, zoom, div().child(content), cx)
            .bg(p.alias_bg_document_preview)
            .into_any_element()
    }
}
