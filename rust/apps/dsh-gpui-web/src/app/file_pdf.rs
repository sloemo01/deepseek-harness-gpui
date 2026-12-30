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
use dsh_ui_prelude::{ActiveTheme, Localize, icon};
use gpui::{
    AnyElement, Bounds, ClipboardItem, Context, CursorStyle, FocusHandle, FontWeight, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, RenderImage, SharedString, Window, bounds, div,
    point, prelude::*, px, size,
};
use serde::Deserialize;

use super::file_image::{Anchor, Content, INSET, ImageFile, loading, status};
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
/// Pixels of all sharp parts of one document together, four bytes each.
const DETAIL_PIXELS: u32 = 8 << 20;
/// Share of the pane drawn sharp beyond each of its edges, for small scrolls.
const DETAIL_MARGIN: f32 = 0.25;
/// A sharp part is asked for once the pages have rested this long.
const DETAIL_SETTLE: Duration = Duration::from_millis(400);

/// `[x, y, width, height]` of a part of a page, in its device pixels.
type Region = [u32; 4];
/// A page's width and height in device pixels, and a part of it.
type Part = ((u32, u32), Region);

/// The sharp part drawn over a page whose whole picture can't be that large.
pub(super) struct Detail {
    page: usize,
    wanted: Part,
    drawn: Option<(Part, Arc<RenderImage>)>,
}

/// The part of the page at `page` to draw sharp while `view` of the content is
/// in the pane, both in CSS pixels. `held`, the part asked for before, stays
/// as long as it covers what is visible.
fn detail_region(
    page: Bounds<f32>,
    view: Bounds<f32>,
    device: f32,
    budget: u32,
    held: Option<Region>,
) -> Option<Region> {
    let full = (
        (page.size.width * device).round(),
        (page.size.height * device).round(),
    );
    let part = |margin: f32| {
        let (across, down) = (view.size.width * margin, view.size.height * margin);
        let left = ((view.origin.x - across - page.origin.x) * device).floor().max(0.0);
        let top = ((view.origin.y - down - page.origin.y) * device).floor().max(0.0);
        let right = ((view.origin.x + view.size.width + across - page.origin.x) * device).ceil().min(full.0);
        let bottom = ((view.origin.y + view.size.height + down - page.origin.y) * device).ceil().min(full.1);
        (right > left && bottom > top)
            .then(|| [left as u32, top as u32, (right - left) as u32, (bottom - top) as u32])
    };
    let visible = part(0.0)?;
    let side = photo::EDGE as u32;
    let fits = |region: &Region| {
        region[2] <= side && region[3] <= side && u64::from(region[2]) * u64::from(region[3]) <= u64::from(budget)
    };
    let covers = |region: &Region| {
        (0..2).all(|axis| {
            region[axis] <= visible[axis] && region[axis] + region[axis + 2] >= visible[axis] + visible[axis + 2]
        })
    };
    if let Some(held) = held.filter(|held| covers(held) && fits(held)) {
        return Some(held);
    }
    if let Some(wide) = part(DETAIL_MARGIN).filter(fits) {
        return Some(wide);
    }
    // Trimmed about its middle.
    let [x, y, width, height] = visible;
    let across = width.min(side);
    let down = height.min(side).min(budget / across.max(1));
    (down > 0).then(|| [x + (width - across) / 2, y + (height - down) / 2, across, down])
}

/// Where the pages of a document lie in the scrolled content, in CSS pixels.
pub(super) struct Layout {
    pub(super) pages: Vec<Bounds<f32>>,
    /// Width of the content.
    pub(super) across: f32,
    /// Height of the content, with the space around the pages.
    pub(super) height: f32,
}

/// A point of a document: a page and the shares of its width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    page: usize,
    x: f32,
    y: f32,
    /// Distance above the page, for a point in the space between pages.
    gap: f32,
}

impl Layout {
    /// The pages of `sizes`, at 100%, at `scale` or each fitting the pane.
    pub(super) fn new(
        sizes: impl Iterator<Item = (f32, f32)>,
        scale: Option<f32>,
        pane_width: f32,
        device: f32,
    ) -> Self {
        let snap = |length: f32| (length * device).round().max(1.0) / device;
        let room = (pane_width - 2.0 * INSET).max(1.0);
        let sizes: Vec<(f32, f32)> = sizes
            .map(|(width, height)| {
                let scale = scale.unwrap_or_else(|| (room / width).min(1.0));
                (snap(width * scale), snap(height * scale))
            })
            .collect();
        let across = sizes.iter().fold(room, |widest, size| widest.max(size.0)) + 2.0 * INSET;
        let mut top = INSET;
        let pages = sizes
            .into_iter()
            .map(|(width, height)| {
                let place = bounds(point(snap((across - width) / 2.0), snap(top)), size(width, height));
                top += height + GAP;
                place
            })
            .collect();
        Self {
            pages,
            across,
            height: top - GAP + INSET,
        }
    }

    pub(super) fn of(pages: &[Page], scale: Option<f32>, pane_width: f32, device: f32) -> Self {
        Self::new(pages.iter().map(|page| page.size), scale, pane_width, device)
    }

    /// The first page that reaches down to `y`, or the last.
    pub(super) fn page_at(&self, y: f32) -> usize {
        self.pages
            .iter()
            .position(|page| page.origin.y + page.size.height >= y)
            .unwrap_or(self.pages.len().saturating_sub(1))
    }

    /// What is at `at` in a pane scrolled by `offset`.
    pub(super) fn place(&self, offset: (f32, f32), at: (f32, f32)) -> Option<Place> {
        let (x, y) = (at.0 - offset.0, at.1 - offset.1);
        let index = self.page_at(y);
        let page = self.pages.get(index)?;
        let above = y - page.origin.y;
        Some(Place {
            page: index,
            x: (x - page.origin.x) / page.size.width,
            y: above.max(0.0) / page.size.height,
            gap: above.min(0.0),
        })
    }

    /// The scroll offset that puts `place` at `at` in a pane of size `pane`.
    pub(super) fn offset(&self, place: Place, at: (f32, f32), pane: (f32, f32)) -> (f32, f32) {
        let Some(page) = self.pages.get(place.page.min(self.pages.len().saturating_sub(1))) else {
            return (0.0, 0.0);
        };
        let x = page.origin.x + place.x * page.size.width;
        let y = page.origin.y + place.y * page.size.height + place.gap;
        (
            (at.0 - x).clamp((pane.0 - self.across).min(0.0), 0.0),
            (at.1 - y).clamp((pane.1 - self.height).min(0.0), 0.0),
        )
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod sharp_tests {
    use super::*;

    #[test]
    fn a_document_comes_back_at_the_same_page_and_zoom() {
        let page = |size| Page { size, picture: None, drawn: 0, failure: None, text: None };
        let pages = || Content::Pages((0..20).map(|_| page((800.0, 1000.0))).collect());
        let mut file = ImageFile::new("a.pdf".into());
        file.content = pages();
        file.scale = Some(1.5);
        file.laid.set((600.0, 2.0));
        // Page 12, 300 pixels down.
        let top = Layout::new((0..20).map(|_| (800.0, 1000.0)), Some(1.5), 600.0, 2.0).pages[11].origin.y;
        file.scroll.set_offset(point(px(0.0), px(-(top + 300.0))));
        let kept = file.kept().unwrap();
        let mut again = ImageFile::new("a.pdf".into());
        again.restore(&kept);
        assert_eq!(again.scale, Some(1.5));
        let Some(Anchor::Place(place)) = again.anchor.get() else { panic!("no place to go to") };
        assert_eq!(place.page, 11);
        assert!((place.y - 0.2).abs() < 0.001, "{place:?}");
        // Not laid out yet: the place kept before stays.
        assert_eq!(again.kept(), None);
    }

    #[test]
    fn the_top_of_the_pane_stays_while_the_width_changes() {
        let sizes = || (0..8).map(|_| (800.0, 1000.0));
        let narrow = Layout::new(sizes(), None, 424.0, 2.0);
        let offset = (0.0, -(narrow.pages[4].origin.y + 100.0));
        let wide = Layout::new(sizes(), None, 624.0, 2.0);
        let moved = wide.offset(narrow.place(offset, (0.0, 0.0)).unwrap(), (0.0, 0.0), (624.0, 600.0));
        assert!((-moved.1 - (wide.pages[4].origin.y + 150.0)).abs() < 1.0, "{moved:?}");
        assert_eq!(wide.offset(narrow.place((0.0, 0.0), (0.0, 0.0)).unwrap(), (0.0, 0.0), (624.0, 600.0)), (0.0, 0.0));
    }

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<f32> {
        bounds(point(x, y), size(width, height))
    }

    #[test]
    fn the_sharp_part_has_the_density_of_the_screen_and_a_limit() {
        // A letter page at 400% on a screen of two pixels per point.
        let page = rect(12.0, 12.0, 3264.0, 4224.0);
        let view = rect(100.0, 1000.0, 600.0, 800.0);
        let region = detail_region(page, view, 2.0, DETAIL_PIXELS, None).unwrap();
        // The visible 600 by 800 and a quarter of it on every side.
        assert_eq!(region, [0, 1576, 1676, 2400]);
        // It stays while it covers what is visible, and moves when it doesn't.
        let near = rect(120.0, 1050.0, 600.0, 800.0);
        assert_eq!(detail_region(page, near, 2.0, DETAIL_PIXELS, Some(region)), Some(region));
        let far = rect(120.0, 2000.0, 600.0, 800.0);
        assert_ne!(detail_region(page, far, 2.0, DETAIL_PIXELS, Some(region)), Some(region));
        let small = detail_region(page, view, 2.0, 1 << 20, None).unwrap();
        assert!(small[2] * small[3] <= 1 << 20, "{small:?}");
        let off = rect(100.0, 9000.0, 600.0, 800.0);
        assert_eq!(detail_region(page, off, 2.0, DETAIL_PIXELS, None), None);
    }

    #[test]
    fn a_zoom_from_fit_width_keeps_the_point_on_a_wider_page() {
        let sizes = [(800.0, 1000.0), (1600.0, 1100.0), (800.0, 1000.0)];
        let fit = Layout::new(sizes.into_iter(), None, 424.0, 2.0);
        // Each page fits by itself.
        assert_eq!((fit.pages[0].size.width, fit.pages[1].size.width), (400.0, 400.0));
        let offset = (0.0, -(fit.pages[1].origin.y - 50.0));
        let place = fit.place(offset, (200.0, 100.0)).unwrap();
        assert_eq!(place.page, 1);
        let larger = Layout::new(sizes.into_iter(), Some(0.5), 424.0, 2.0);
        let moved = larger.offset(place, (200.0, 100.0), (424.0, 600.0));
        let after = larger.place(moved, (200.0, 100.0)).unwrap();
        assert_eq!(after.page, 1);
        assert!((after.x - place.x).abs() < 0.01 && (after.y - place.y).abs() < 0.01, "{place:?} {after:?}");
    }
}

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

impl Page {
    /// A page that only has a size.
    pub(super) fn sized(size: (f32, f32)) -> Self {
        Self { size, picture: None, drawn: 0, failure: None, text: None }
    }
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
    pub(super) fn release_details(&mut self, mut release: impl FnMut(Arc<RenderImage>)) {
        for detail in std::mem::take(&mut self.details) {
            if let Some((_, picture)) = detail.drawn {
                release(picture);
            }
        }
    }

    pub(super) fn park_pages(&mut self, mut release: impl FnMut(Arc<RenderImage>)) {
        self.pdf_revision = None;
        self.release_details(&mut release);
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

/// What a warning of the toolbar says, and where its open state lives.
struct Notice {
    id: &'static str,
    panel: &'static str,
    close: &'static str,
    motion: &'static str,
    label: SharedString,
    title: SharedString,
    description: SharedString,
    count: SharedString,
    close_label: Option<SharedString>,
    rows: Vec<SharedString>,
    open: bool,
    set_open: fn(&mut ImageFile, bool),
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
        self.panels.open_image(&path);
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
                file.release_details(|picture| cx.drop_image(picture, None));
                file.pages_open = false;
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

    /// Ask for the sharp parts in `sharp` and release those of other pages.
    fn sync_pdf_details(&mut self, path: &str, sharp: &[(usize, Part)], cx: &mut Context<Self>) {
        let Some(session) = self.file_scope() else {
            return;
        };
        let Some(file) = self.image_file(path) else {
            return;
        };
        let Some(revision) = file.pdf_revision.clone() else {
            return;
        };
        file.details.retain_mut(|detail| {
            let keep = sharp.iter().any(|(index, _)| *index == detail.page);
            if !keep && let Some((_, picture)) = detail.drawn.take() {
                cx.drop_image(picture, None);
            }
            keep
        });
        let offset = file.scroll.offset();
        for &(index, part) in sharp {
            match file.details.iter_mut().find(|detail| detail.page == index) {
                Some(detail) if detail.wanted == part => continue,
                Some(detail) => detail.wanted = part,
                None => file.details.push(Detail { page: index, wanted: part, drawn: None }),
            }
            let Content::Pages(pages) = &file.content else {
                return;
            };
            let Some(page) = pages.get(index) else {
                continue;
            };
            let ((width, _), [x, y, across, down]) = part;
            let scale = width as f32 / page.size.0;
            let query = format!("&page={index}&scale={scale}&x={x}&y={y}&w={across}&h={down}");
            let (path, session, revision) = (path.to_owned(), session.clone(), revision.clone());
            cx.spawn(async move |hero, cx| {
                let mut rested = offset;
                loop {
                    cx.background_executor().timer(DETAIL_SETTLE).await;
                    let now = hero.update(cx, |hero, _| {
                        let current = hero.current_pdf(&path, &session, &revision);
                        let file = hero.shown_image(&path).filter(|_| current)?;
                        let mut details = file.details.iter();
                        details
                            .any(|detail| detail.page == index && detail.wanted == part)
                            .then(|| file.scroll.offset())
                    });
                    let Some(now) = now.ok().flatten() else {
                        return;
                    };
                    if now == rested {
                        break;
                    }
                    rested = now;
                }
                let picture = async {
                    let png = request(&session, &path, &query, MAX_PAGE_BYTES).await.ok()?;
                    let blob = crate::platform::blob_from_bytes(png.as_slice(), "image/png")?;
                    let (picture, natural) = photo::read(&blob, photo::EDGE).await?;
                    // A Host without this request answers with the whole page.
                    (natural == (across as f32, down as f32)).then_some(picture)
                }
                .await;
                let _ = hero.update(cx, |hero, cx| {
                    let current = hero.current_pdf(&path, &session, &revision);
                    let detail = hero.image_file(&path).filter(|_| current).and_then(|file| {
                        let mut details = file.details.iter_mut();
                        details.find(|detail| detail.page == index && detail.wanted == part)
                    });
                    let mut unused = match (detail, picture) {
                        (Some(detail), Some(picture)) => detail.drawn.replace((part, picture)).map(|old| old.1),
                        (_, picture) => picture,
                    };
                    photo::release(&mut unused, cx);
                    cx.notify();
                });
            })
            .detach();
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
            .text_color(p.alias_label_secondary)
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
                        if let Some(file) = hero.image_file(&path) {
                            file.pages_open = false;
                        }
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
        const NS: &str = "sidebarOffice";
        let file = self.shown_image(path)?;
        if file.missing_fonts.is_empty() {
            return None;
        }
        let count = file.missing_fonts.len().to_string();
        let notice = Notice {
            id: "missing-fonts",
            panel: "missing-fonts-panel",
            close: "missing-fonts-close",
            motion: "pdf-panel",
            label: cx.t_with(NS, "viewMissingFonts", &[("count", &count)]),
            title: cx.t(NS, "missingFontsTitle"),
            description: cx.t(NS, "missingFontsDescription"),
            count: cx.t_with(NS, "missingFontsCount", &[("count", &count)]),
            close_label: None,
            rows: file.missing_fonts.clone(),
            open: file.fonts_open,
            set_open: |file, open| file.fonts_open = open,
        };
        Some(self.toolbar_notice(path, notice, cx))
    }

    /// The toolbar's warning about pages that could not be drawn, with the list.
    pub(super) fn page_notice(&self, path: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        const NS: &str = "sidebarPdf";
        let file = self.shown_image(path)?;
        let Content::Pages(pages) = &file.content else {
            return None;
        };
        let rows: Vec<SharedString> = pages
            .iter()
            .enumerate()
            .filter(|(_, page)| page.failure.is_some())
            .map(|(index, _)| cx.t_with(NS, "pageImage", &[("page", &(index + 1).to_string())]))
            .collect();
        if rows.is_empty() {
            return None;
        }
        let count = rows.len().to_string();
        let notice = Notice {
            id: "failed-pages",
            panel: "failed-pages-panel",
            close: "failed-pages-close",
            motion: "failed-pages-motion",
            label: cx.t_with(NS, "viewFailedPages", &[("count", &count)]),
            title: cx.t(NS, "failedPagesTitle"),
            description: cx.t(NS, "failedPagesDescription"),
            count: cx.t_with(NS, "failedPagesCount", &[("count", &count)]),
            close_label: Some(cx.t(NS, "closeDetails")),
            rows,
            open: file.pages_open,
            set_open: |file, open| file.pages_open = open,
        };
        Some(self.toolbar_notice(path, notice, cx))
    }

    /// A warning button of the toolbar and the panel it opens.
    fn toolbar_notice(&self, path: &str, notice: Notice, cx: &mut Context<Self>) -> AnyElement {
        let Notice { id, open, set_open, close_label, .. } = notice;
        let p = cx.theme().palette;
        let set = |open: bool| {
            let path = path.to_owned();
            move |hero: &mut Self, cx: &mut Context<Self>| {
                if let Some(file) = hero.image_file(&path) {
                    set_open(file, open);
                    cx.notify();
                }
            }
        };
        let (toggle, outside, close) = (set(!open), set(false), set(false));
        let label = notice.label;
        let button = file_view::bare_tool(
            id,
            "warning-triangle-outline",
            p.alias_state_warn_label,
            p.alias_state_warn_tertiary,
            open,
        )
        .when(!open, |button| {
            button.child(hint(id, label, Side::Bottom).delay(500).live())
        })
        .on_click(cx.listener(move |hero, event, _, cx| {
            if !press::closed_by(id, event) {
                toggle(hero, cx);
            }
        }));
        let panel = open.then(|| {
            let rows = notice.rows.into_iter().map(|row| {
                div()
                    .py(px(8.0))
                    .border_t(hairline())
                    .border_color(p.alias_border_l2)
                    .child(row)
            });
            div()
                .id(notice.panel)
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
                    press::dismissed(id, event.position);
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
                                .child(notice.title),
                        )
                        .child(
                            file_view::bare_tool(
                                notice.close,
                                "close-outline",
                                p.alias_label_primary,
                                p.alias_interactive_bg_hover,
                                false,
                            )
                            .w(px(36.0))
                            .when_some(close_label, |button, label| {
                                button.child(hint(notice.close, label, Side::Bottom).delay(500))
                            })
                            .on_click(cx.listener(move |hero, _, _, cx| close(hero, cx))),
                        ),
                )
                .child(
                    div()
                        .mt(px(8.0))
                        .mb(px(16.0))
                        .text_color(p.alias_label_secondary)
                        .child(notice.description),
                )
                .child(
                    div()
                        .mb(px(6.0))
                        .text_size(px(12.0))
                        .line_height(px(19.2))
                        .text_color(p.alias_label_tertiary)
                        .child(notice.count),
                )
                .children(rows)
        });
        div()
            .relative()
            .flex_none()
            .child(button)
            .children(panel.map(|panel| {
                gpui::deferred(
                    gpui::anchored()
                        .snap_to_window_with_margin(px(12.0))
                        .child(div().pt(px(8.0)).child(super::motion::menu(notice.motion, panel))),
                )
                .with_priority(2)
            }))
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
        if pages.is_empty() {
            return status(cx).into_any_element();
        }
        let pane = file.scroll.bounds().size;
        if pane.width <= px(0.0) {
            // The pane is measured by its first layout.
            window.on_next_frame(|window, _| window.refresh());
        }
        let device = window.scale_factor();
        let snap = |length: f32| (length * device).round().max(1.0) / device;
        let layout = Layout::of(pages, file.scale, pane.width.into(), device);
        if pane.width > px(0.0) {
            // A kept place, or the one at the top left while the width changes.
            let (width, height) = (f32::from(pane.width), f32::from(pane.height));
            let (before, _) = file.laid.get();
            let place = match file.anchor.take() {
                Some(Anchor::Place(place)) => Some(place),
                _ if file.scale.is_none() && before > 0.0 && before != width => {
                    let offset = file.scroll.offset();
                    let offset = (offset.x.into(), offset.y.into());
                    Layout::of(pages, None, before, device).place(offset, (0.0, 0.0))
                }
                _ => None,
            };
            if let Some(place) = place {
                let (x, y) = layout.offset(place, (0.0, 0.0), (width, height));
                file.scroll.set_offset(point(px(x), px(y)));
            }
            file.laid.set((width, device));
        }
        let zoom = file.scale.or_else(|| file.fitted()).unwrap_or(1.0);
        let scrolled = file.scroll.offset();
        let view = (f32::from(-scrolled.y), f32::from(pane.height));
        let window_of_content = bounds(
            point(f32::from(-scrolled.x), view.0),
            size(f32::from(pane.width), view.1),
        );
        // Pages within `screens` heights of the visible part.
        let within = |top: f32, height: f32, screens: f32| {
            top + height >= view.0 - screens * view.1 && top <= view.0 + (1.0 + screens) * view.1
        };
        let mut near = Vec::new();
        let mut kept: Option<(usize, usize)> = None;
        let mut shown = Vec::new();
        let mut sharp = Vec::new();
        let mut budget = DETAIL_PIXELS;
        for (index, (page, place)) in pages.iter().zip(&layout.pages).enumerate() {
            let (width, height) = (place.size.width, place.size.height);
            let top = place.origin.y;
            if within(top, height, 3.0) {
                kept = Some((kept.map_or(index, |(start, _)| start), index));
            }
            if within(top, height, 1.0) {
                let density = device.min(EDGE / width.max(height));
                near.push((index, (width * density).round().max(1.0) as u32));
                shown.push((index, page, top, (width, height)));
                if density < device && page.failure.is_none() {
                    let full = ((width * device).round() as u32, (height * device).round() as u32);
                    let held = file.details.iter().find(|detail| detail.page == index);
                    let held = held.filter(|detail| detail.wanted.0 == full).map(|detail| detail.wanted.1);
                    if let Some(region) = detail_region(*place, window_of_content, device, budget, held) {
                        budget -= region[2] * region[3];
                        sharp.push((index, (full, region)));
                    }
                }
            }
        }
        if pane.width > px(0.0) {
            let (hero, path) = (cx.weak_entity(), path.to_owned());
            let (start, end) = kept.unwrap_or_default();
            cx.defer(move |cx| {
                let _ = hero.update(cx, |hero, cx| {
                    hero.sync_pdf_pages(&path, &near, start..=end, cx);
                    hero.sync_pdf_details(&path, &sharp, cx);
                });
            });
        }
        let across = layout.across;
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
                    .w(px(width))
                    .h(px(height));
                if let Some(failure) = &page.failure {
                    let number = (index + 1).to_string();
                    return place
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .overflow_hidden()
                        .bg(p.alias_bg_layer_1)
                        .child(icon("warning-triangle-outline").size(28.0).color(p.alias_state_warn_label))
                        .child(
                            div()
                                .px(px(10.0))
                                .text_center()
                                .text_size(px(13.0))
                                .text_color(p.alias_label_primary)
                                .child(cx.t_with("sidebarPdf", "pageFailed", &[("page", &number)])),
                        )
                        .child(self.pdf_failure(path, Some(index), failure, cx))
                        .into_any_element();
                }
                let Some(picture) = &page.picture else {
                    return place.bg(p.alias_bg_skeleton).into_any_element();
                };
                let scale = width / page.size.0;
                let detail = file.details.iter().find(|detail| detail.page == index);
                let detail = detail.and_then(|detail| detail.drawn.as_ref()).map(|(part, picture)| {
                    let ((full_width, full_height), [x, y, part_width, part_height]) = *part;
                    let (across, down) = (width / full_width as f32, height / full_height as f32);
                    div()
                        .absolute()
                        .left(px(x as f32 * across))
                        .top(px(y as f32 * down))
                        .w(px(part_width as f32 * across))
                        .h(px(part_height as f32 * down))
                        .child(photo::photo(picture, 0.0))
                });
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
                    .children(detail)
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
            .h(px(layout.height.max(Pixels::into(pane.height))))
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
            .children(sheets)
            .child({
                let (scroll, used) = (file.scroll.clone(), pane.width);
                gpui::canvas(
                    move |_, window, _| {
                        if scroll.bounds().size.width != used {
                            window.on_next_frame(|window, _| window.refresh());
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_0()
            });
        self.zoom_frame(path, zoom, div().child(content), cx)
            .bg(p.alias_bg_document_preview)
            .into_any_element()
    }
}
