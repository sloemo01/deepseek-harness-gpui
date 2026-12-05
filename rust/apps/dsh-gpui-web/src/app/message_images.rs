//! Images and files sent with a message: their place above the bubble, the
//! images' loading, and the full-size preview.

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use dsh_client_ui_primitives::units::u129a::FileTypeIcon;
use dsh_ui_prelude::{
    ActiveTheme, Localize,
    components::{hairline, truncated},
    icon,
    metrics::radius,
};
use gpui::{
    AnyElement, App, Context, Div, FocusHandle, FontWeight, ObjectFit, RenderImage, SharedString,
    WeakEntity, Window, div, img, prelude::*, px,
};
use serde_json::{Value, json};

use super::{Hero, attachments};

const NS: &str = "conversation";
/// Long edge of a lone image.
const SINGLE: f32 = 240.0;
/// Device pixels per CSS pixel of the images kept for the transcript.
const DENSITY: f32 = 2.0;
/// Edge of the square tile, in pixels.
const TILE: f64 = 128.0;
/// Edge of the pieces a preview is drawn in; the atlas takes no larger image
/// than 1024px, and four of these fill one of its textures.
const PIECE: u32 = 512;
/// Longest edge of a preview, in pixels.
pub(super) const PREVIEW_EDGE: f32 = 2560.0;
/// Largest remote image body the page accepts; the Host proxy caps at the same size.
const REMOTE_IMAGE_LIMIT: u32 = 10 * 1024 * 1024;
/// Decoded pixels kept in memory.
const DECODED_BYTES: usize = 32 << 20;

/// One attachment of a sent message, in message order.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Attached {
    Image(Picture),
    File { name: SharedString, bytes: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Picture {
    key: String,
    source: Source,
    size: Option<(f32, f32)>,
}

impl Picture {
    /// File name the image is downloaded under.
    fn name(&self) -> String {
        match &self.source {
            Source::Stored(reference) => reference["name"].as_str().unwrap_or("image").to_owned(),
            Source::Local(file) => file.name(),
            Source::Workspace { path, .. } => {
                path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
            }
            Source::Remote { url } => {
                let name = url.split(['?', '#']).next().unwrap_or(url);
                name.rsplit('/')
                    .find(|part| !part.is_empty() && !part.contains(':'))
                    .unwrap_or("image")
                    .to_owned()
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Source {
    /// An image the Host keeps, by its attachment reference.
    Stored(Value),
    /// An image still in the composer, or in a message being sent.
    Local(crate::platform::File),
    /// A workspace file a reply's Markdown shows.
    Workspace { path: String, media: &'static str },
    /// An `http(s)` image a reply's Markdown names, fetched through the Host's
    /// image proxy so the page's `img-src` policy stays closed.
    Remote { url: String },
}

pub(super) struct Loaded {
    /// The original, for the full-size preview.
    pub(super) blob: crate::platform::Blob,
    /// The image as a lone attachment shows it.
    single: Arc<RenderImage>,
    /// Centre crop for square tiles.
    square: Arc<RenderImage>,
    pub(super) natural: (f32, f32),
}

enum State {
    Loading,
    Ready(Rc<Loaded>),
    Failed,
}

/// Decoded images by key, with the order in which they were last drawn.
#[derive(Default)]
struct Images {
    states: HashMap<String, (State, u64)>,
    drawn: u64,
}

impl Images {
    /// Least recently drawn images beyond `DECODED_BYTES`, removed. The newest
    /// one stays whatever its size.
    fn trim(&mut self) -> Vec<Rc<Loaded>> {
        let mut ready: Vec<_> = self
            .states
            .iter()
            .filter_map(|(key, (state, drawn))| match state {
                State::Ready(loaded) => Some((*drawn, loaded.bytes(), key.clone())),
                _ => None,
            })
            .collect();
        ready.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        let mut total = 0;
        ready
            .into_iter()
            .enumerate()
            .filter(|(ix, (_, bytes, _))| {
                total += bytes;
                *ix > 0 && total > DECODED_BYTES
            })
            .filter_map(|(_, (_, _, key))| match self.states.remove(&key)?.0 {
                State::Ready(loaded) => Some(loaded),
                _ => None,
            })
            .collect()
    }
}

impl Loaded {
    fn bytes(&self) -> usize {
        self.single.as_bytes(0).map_or(0, <[u8]>::len)
    }
}

thread_local! {
    static IMAGES: RefCell<Images> = RefCell::default();
}

/// Attachments of the content `blocks` of a logged or queued message.
pub(super) fn from_blocks<'a>(blocks: impl IntoIterator<Item = &'a Value>) -> Rc<[Attached]> {
    blocks
        .into_iter()
        .filter_map(|block| {
            let stored = block
                .get("attachment")
                .filter(|stored| stored.is_object())?;
            match block["type"].as_str()? {
                "image" => Some(Attached::Image(Picture {
                    key: stored["attachmentId"].as_str()?.to_owned(),
                    size: stored["width"]
                        .as_f64()
                        .zip(stored["height"].as_f64())
                        .map(|(width, height)| (width as f32, height as f32)),
                    source: Source::Stored(stored.clone()),
                })),
                "file" => Some(Attached::File {
                    name: stored["name"].as_str()?.to_owned().into(),
                    bytes: stored["bytes"].as_u64().unwrap_or_default(),
                }),
                _ => None,
            }
        })
        .collect()
}

/// Attachments of a message being sent, read from the local files.
pub(super) fn from_files(files: &[attachments::Attachment]) -> Rc<[Attached]> {
    files
        .iter()
        .map(|row| match Picture::local(row) {
            Some(picture) => Attached::Image(picture),
            None => Attached::File {
                name: row.file.name().into(),
                bytes: row.file.size() as u64,
            },
        })
        .collect()
}

async fn decode(blob: crate::platform::Blob, fit: fn((f32, f32)) -> (f32, f32)) -> Option<Loaded> {
    let (drawn, natural) = attachments::decode(&blob, |width, height| {
        let (w, h) = fit((width as f32, height as f32));
        let ratio = f64::from(w / h);
        let single = (
            (
                0.0,
                0.0,
                width.min(height * ratio),
                height.min(width / ratio),
            ),
            (f64::from(w * DENSITY), f64::from(h * DENSITY)),
        );
        let side = width.min(height);
        let square = (
            ((width - side) / 2.0, (height - side) / 2.0, side, side),
            (TILE, TILE),
        );
        vec![single, square]
    })
    .await?;
    let [single, square] = drawn.try_into().ok()?;
    Some(Loaded {
        blob,
        single,
        square,
        natural,
    })
}

/// The bytes of a `session/attachment` result.
fn stored_blob(value: &Value) -> Option<crate::platform::Blob> {
    let media_type = value.pointer("/attachment/mediaType")?.as_str()?;
    let bytes = crate::platform::base64_decode(value["data"].as_str()?)?;
    crate::platform::blob_from_bytes(bytes.as_slice(), media_type)
}

/// Response limit for `session/attachment`: base64 of a 64 MiB file plus JSON.
const ATTACHMENT_RESPONSE_LIMIT: u32 = 96 * 1024 * 1024;

async fn fetch(session: String, reference: Value) -> Result<Loaded, String> {
    let args = json!({"request": {"sessionId": session, "attachment": reference}});
    // The image travels base64-encoded inside JSON, so the default 1 MiB
    // response cap would reject any image larger than about 750 KB.
    let value: Value = crate::transport::unary_result_within(
        "session/attachment",
        args,
        ATTACHMENT_RESPONSE_LIMIT,
    )
    .await
    .map_err(|error| match error {
        crate::transport::UnaryFailure::Transport(message) => message,
        crate::transport::UnaryFailure::Remote(error) => error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("request failed")
            .to_owned(),
    })?
    .ok_or("missing attachment")?;
    let blob = stored_blob(&value).ok_or("unreadable attachment")?;
    decode(blob, single_fit).await.ok_or_else(|| "undecodable image".into())
}

async fn read(source: Source, session: Option<String>) -> Result<Loaded, String> {
    match source {
        Source::Stored(reference) => fetch(session.ok_or("no session")?, reference).await,
        Source::Remote { url } => {
            let target = format!(
                "/api/markdown-image?url={}",
                crate::platform::encode_uri_component(&url)
            );
            let (status, media, data) =
                crate::transport::http_bytes("GET", &target, REMOTE_IMAGE_LIMIT).await?;
            if status != 200 {
                return Err(format!("image proxy answered {status}"));
            }
            let blob = crate::platform::blob_from_bytes(data.as_slice(), &media)
                .ok_or("unreadable image")?;
            decode(blob, markdown_fit)
                .await
                .ok_or_else(|| "undecodable image".into())
        }
        Source::Local(file) => decode(file.into(), single_fit)
            .await
            .ok_or_else(|| "undecodable image".into()),
        Source::Workspace { path, media } => {
            let data = crate::transport::read_file_bytes(&session.ok_or("no session")?, &path).await?;
            let blob = crate::platform::blob_from_bytes(data.as_slice(), media)
                .ok_or("unreadable image")?;
            decode(blob, markdown_fit)
                .await
                .ok_or_else(|| "undecodable image".into())
        }
    }
}

impl Picture {
    /// A workspace image a reply's Markdown names, `None` for a path that is
    /// not an image type.
    pub(super) fn workspace(session: &str, path: &str) -> Option<Self> {
        let media = super::file_image::media_type(path)?;
        Some(Self {
            key: format!("workspace:{session}:{path}"),
            source: Source::Workspace {
                path: path.to_owned(),
                media,
            },
            size: None,
        })
    }

    /// A remote image a reply's Markdown names; `None` unless `url` starts with
    /// `http://` or `https://`.
    pub(super) fn remote(url: &str) -> Option<Self> {
        (url.starts_with("http://") || url.starts_with("https://")).then(|| Self {
            key: format!("remote:{url}"),
            source: Source::Remote { url: url.to_owned() },
            size: None,
        })
    }

    /// The image of a composer attachment, `None` for other files.
    pub(super) fn local(row: &attachments::Attachment) -> Option<Self> {
        attachments::is_image(&row.file.type_()).then(|| Self {
            key: format!("local:{}", row.id),
            source: Source::Local(row.file.clone()),
            size: None,
        })
    }

    /// The decoded image, `None` while it loads and an error once it failed.
    /// The first call starts the loading.
    pub(super) fn loaded(&self, session: Option<&str>, cx: &App) -> Result<Option<Rc<Loaded>>, ()> {
        let known = IMAGES.with_borrow_mut(|images| {
            images.drawn += 1;
            let now = images.drawn;
            match images.states.get_mut(&self.key) {
                Some((state, drawn)) => {
                    *drawn = now;
                    match state {
                        State::Loading => Some(Ok(None)),
                        State::Ready(loaded) => Some(Ok(Some(loaded.clone()))),
                        State::Failed => Some(Err(())),
                    }
                }
                None => {
                    images
                        .states
                        .insert(self.key.clone(), (State::Loading, now));
                    None
                }
            }
        });
        if let Some(state) = known {
            return state;
        }
        let key = self.key.clone();
        let image = read(self.source.clone(), session.map(str::to_owned));
        cx.spawn(async move |cx| {
            let state = match image.await {
                Ok(loaded) => State::Ready(Rc::new(loaded)),
                Err(error) => {
                    log::warn!("message image: {error}");
                    State::Failed
                }
            };
            let dropped = IMAGES.with_borrow_mut(|images| {
                images.drawn += 1;
                let now = images.drawn;
                images.states.insert(key, (state, now));
                images.trim()
            });
            let _ = cx.update(|cx| {
                for loaded in dropped {
                    cx.drop_image(loaded.single.clone(), None);
                    cx.drop_image(loaded.square.clone(), None);
                }
                cx.refresh_windows();
            });
        })
        .detach();
        Ok(None)
    }

    fn retry(&self) {
        IMAGES.with_borrow_mut(|images| images.states.remove(&self.key));
    }
}

impl Loaded {
    /// The image cropped to a square tile.
    pub(super) fn square(&self) -> Arc<RenderImage> {
        self.square.clone()
    }
}

/// Display size of a lone image: its long edge at 240px, its shape at most 4:1,
/// and never larger than the image itself.
fn single_fit((width, height): (f32, f32)) -> (f32, f32) {
    let ratio = (width / height).clamp(0.25, 4.0);
    let (w, h) = if ratio >= 1.0 {
        (SINGLE, SINGLE / ratio)
    } else {
        (SINGLE * ratio, SINGLE)
    };
    let scale = (width / w).min(height / h).min(1.0);
    ((w * scale).round().max(1.0), (h * scale).round().max(1.0))
}

/// The attachments of one message, in a row that wraps to the bubble's side.
pub(super) fn row(
    key: &str,
    attached: &[Attached],
    session: Option<&str>,
    max_width: f32,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let tile = attached.len() > 1;
    let gallery: Rc<[Rc<Loaded>]> = attached
        .iter()
        .filter_map(|item| match item {
            Attached::Image(picture) => picture.loaded(session, cx).ok().flatten(),
            Attached::File { .. } => None,
        })
        .collect();
    (!attached.is_empty()).then(|| {
        div()
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(px(8.0))
            .w(px(max_width))
            .children(attached.iter().enumerate().map(|(ix, item)| match item {
                Attached::Image(picture) => image(
                    format!("{key}:image:{ix}"),
                    picture,
                    session,
                    tile,
                    &gallery,
                    hero,
                    cx,
                ),
                Attached::File { name, bytes } => file_card(name, *bytes, cx),
            }))
            .into_any_element()
    })
}

fn image(
    id: String,
    picture: &Picture,
    session: Option<&str>,
    tile: bool,
    gallery: &Rc<[Rc<Loaded>]>,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let loaded = picture.loaded(session, cx);
    let (width, height) = if tile {
        (64.0, 64.0)
    } else {
        let natural = loaded
            .as_ref()
            .ok()
            .and_then(|loaded| Some(loaded.as_ref()?.natural));
        let (width, height) = picture
            .size
            .or(natural)
            .map_or((SINGLE, SINGLE), single_fit);
        (width.max(44.0), height.max(44.0))
    };
    let frame = div()
        .id(SharedString::from(id))
        .relative()
        .flex_none()
        .overflow_hidden()
        .cursor_pointer()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_tertiary);
    let Ok(loaded) = loaded else {
        let failed = picture.clone();
        return frame
            .max_w(px(SINGLE))
            .border(hairline())
            .border_color(p.alias_border_l2_darkmode_thin)
            .bg(p.alias_interactive_bg_hover_danger)
            .map(|frame| {
                if tile {
                    frame.size(px(64.0)).p(px(4.0)).rounded(px(radius::XL))
                } else {
                    frame.px(px(12.0)).py(px(10.0)).rounded(px(radius::MD))
                }
            })
            .on_click(move |_, window, _| {
                failed.retry();
                window.refresh();
            })
            .child(cx.t(NS, "image.loadFailed"))
            .into_any_element();
    };
    let frame = frame
        .flex()
        .items_center()
        .justify_center()
        .w(px(width))
        .h(px(height))
        .rounded(px(radius::XL))
        .bg(p.alias_interactive_bg_hover);
    let outline = div()
        .absolute()
        .inset_0()
        .rounded(px(radius::XL))
        .border(hairline())
        .border_color(p.alias_border_l2_darkmode_thin);
    match loaded {
        None => frame.child(
            div()
                .when(tile, |label| label.px(px(4.0)).text_center())
                .child(cx.t(NS, "image.loading")),
        ),
        Some(loaded) => {
            let (hero, shown, gallery) = (hero.clone(), loaded.clone(), gallery.clone());
            let source = if tile { &loaded.square } else { &loaded.single };
            frame
                .on_click(move |_, window, cx| {
                    let _ = hero.update(cx, |hero, cx| {
                        hero.open_gallery(gallery.clone(), &shown, window, cx)
                    });
                })
                .on_mouse_down(
                    gpui::MouseButton::Right,
                    super::object_menu::trigger(super::object_menu::Object::Image(
                        super::object_menu::ImageObject {
                            blob: loaded.blob.clone(),
                            name: picture.name(),
                            path: None,
                        },
                    )),
                )
                .child(
                    img(source.clone())
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .rounded(px(radius::XL)),
                )
        }
    }
    .child(outline)
    .into_any_element()
}

/// Oracle Markdown image size: natural, within 640 by 360.
fn markdown_fit((width, height): (f32, f32)) -> (f32, f32) {
    let scale = (640.0 / width).min(360.0 / height).min(1.0);
    (width * scale, height * scale)
}

/// A reply's Markdown image (oracle `.imageButton`): its fitted size with
/// rounded corners; clicking zooms it and a right press opens its menu.
/// While it loads, or once it fails, the alt text stands in.
pub(super) fn markdown_image(
    picture: &Picture,
    alt: SharedString,
    session: Option<&str>,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let Ok(Some(loaded)) = picture.loaded(session, cx) else {
        return div().child(alt).into_any_element();
    };
    let (width, height) = markdown_fit(loaded.natural);
    let (hero, shown) = (hero.clone(), loaded.clone());
    let path = match &picture.source {
        Source::Workspace { path, .. } => Some(path.clone()),
        _ => None,
    };
    div()
        .id(SharedString::from(format!("md-image:{}", picture.key)))
        .flex_none()
        .w(px(width))
        .h(px(height))
        .cursor(gpui::CursorStyle::ZoomIn)
        .on_click(move |_, window, cx| {
            let _ = hero.update(cx, |hero, cx| hero.open_lightbox(&shown, window, cx));
        })
        .on_mouse_down(
            gpui::MouseButton::Right,
            super::object_menu::trigger(super::object_menu::Object::Image(
                super::object_menu::ImageObject {
                    blob: loaded.blob.clone(),
                    name: picture.name(),
                    path,
                },
            )),
        )
        .child(
            img(loaded.single.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
                .rounded(px(12.0)),
        )
        .into_any_element()
}

fn file_card(name: &SharedString, bytes: u64, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let meta = super::composer_files::file_meta(name, bytes);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.0))
        .w(px(240.0))
        .min_h(px(64.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(radius::LG))
        .border(hairline())
        .border_color(p.alias_border_l2)
        .bg(p.specific_input_major)
        .child(
            div()
                .flex_none()
                .size(px(28.0))
                .child(FileTypeIcon::path(name.to_string()).size(28.0).render(cx)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    truncated(name.clone())
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary),
                )
                .child(
                    truncated(meta)
                        .text_size(px(12.0))
                        .line_height(px(15.0))
                        .text_color(p.alias_label_tertiary),
                ),
        )
        .into_any_element()
}

/// The 24px image of a queued message.
pub(super) fn queued(picture: &Picture, session: Option<&str>, cx: &App) -> Div {
    let p = cx.theme().palette;
    let loaded = picture.loaded(session, cx).ok().flatten();
    div()
        .relative()
        .flex_none()
        .size(px(24.0))
        .rounded(px(radius::XS))
        .bg(p.alias_bg_base)
        .children(loaded.map(|loaded| {
            img(loaded.square.clone())
                .size_full()
                .rounded(px(radius::XS))
        }))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(radius::XS))
                .border(hairline())
                .border_color(p.alias_border_l1),
        )
}

/// One part of a preview: its image and its place and size in device pixels.
pub(super) struct Piece {
    image: Arc<RenderImage>,
    at: (u32, u32),
    size: (u32, u32),
}

/// The open full-size preview.
pub(super) struct Lightbox {
    pub(super) loaded: Rc<Loaded>,
    /// The images shown with this one, in order; it is one of them.
    pub(super) gallery: Rc<[Rc<Loaded>]>,
    pub(super) viewer: super::image_viewer::Viewer,
    /// Device pixels the pieces were, or are being, drawn at.
    size: (u32, u32),
    pieces: Vec<Piece>,
    focus: FocusHandle,
    before: Option<FocusHandle>,
}

impl Lightbox {
    fn drop_pieces(&mut self, cx: &mut App) {
        drop_pieces(&mut self.pieces, cx);
    }
}

/// Release the textures of `pieces`.
pub(super) fn drop_pieces(pieces: &mut Vec<Piece>, cx: &mut App) {
    for piece in pieces.drain(..) {
        cx.drop_image(piece.image, None);
    }
}

/// Draw a whole image at `size` device pixels, in parts the atlas can hold.
pub(super) async fn draw_pieces(blob: &crate::platform::Blob, size: (u32, u32)) -> Option<Vec<Piece>> {
    let places = piece_places(size);
    let crops = places.clone();
    let (images, _) = attachments::decode(blob, move |width, height| {
        let (sx, sy) = (width / f64::from(size.0), height / f64::from(size.1));
        crops
            .into_iter()
            .map(|((x, y), (w, h))| {
                let (w, h) = (f64::from(w), f64::from(h));
                (
                    (f64::from(x) * sx, f64::from(y) * sy, w * sx, h * sy),
                    (w, h),
                )
            })
            .collect()
    })
    .await?;
    Some(
        images
            .into_iter()
            .zip(places)
            .map(|(image, (at, size))| Piece { image, at, size })
            .collect(),
    )
}

/// Pieces laid out over a `width` by `height` box with rounded corners.
pub(super) fn piece_images(
    pieces: &[Piece],
    (width, height): (f32, f32),
    corner: f32,
) -> Vec<gpui::Img> {
    let drawn = pieces.last().map_or((1, 1), |last| {
        (last.at.0 + last.size.0, last.at.1 + last.size.1)
    });
    let (sx, sy) = (width / drawn.0 as f32, height / drawn.1 as f32);
    pieces
        .iter()
        .map(|piece| {
            let ((x, y), (w, h)) = (piece.at, piece.size);
            let (right, bottom) = (x + w == drawn.0, y + h == drawn.1);
            img(piece.image.clone())
                .absolute()
                .left(px(x as f32 * sx))
                .top(px(y as f32 * sy))
                .w(px(w as f32 * sx))
                .h(px(h as f32 * sy))
                .when(x == 0 && y == 0, |img| img.rounded_tl(px(corner)))
                .when(right && y == 0, |img| img.rounded_tr(px(corner)))
                .when(x == 0 && bottom, |img| img.rounded_bl(px(corner)))
                .when(right && bottom, |img| img.rounded_br(px(corner)))
        })
        .collect()
}

fn piece_places((width, height): (u32, u32)) -> Vec<((u32, u32), (u32, u32))> {
    let steps = |length: u32| {
        (0..length)
            .step_by(PIECE as usize)
            .map(move |start| (start, PIECE.min(length - start)))
    };
    steps(height)
        .flat_map(|(y, h)| steps(width).map(move |(x, w)| ((x, y), (w, h))))
        .collect()
}

impl Hero {
    pub(super) fn open_lightbox(
        &mut self,
        loaded: &Rc<Loaded>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_draft_lightbox(loaded, None, window, cx);
    }

    /// Open `shown` with the other images of its `gallery` a step away.
    pub(super) fn open_gallery(
        &mut self,
        gallery: Rc<[Rc<Loaded>]>,
        shown: &Rc<Loaded>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_draft_lightbox(shown, None, window, cx);
        if let Some(open) = self.lightbox.as_mut() {
            open.gallery = gallery;
        }
    }

    /// Show the image `step` places along the gallery from the current one.
    pub(super) fn step_gallery(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut() else {
            return;
        };
        let Some(index) = open.gallery.iter().position(|image| Rc::ptr_eq(image, &open.loaded)) else {
            return;
        };
        let Some(next) = index
            .checked_add_signed(step)
            .and_then(|next| open.gallery.get(next).cloned())
        else {
            return;
        };
        open.drop_pieces(cx);
        open.loaded = next;
        open.size = (0, 0);
        open.viewer = super::image_viewer::Viewer::new(None);
        cx.notify();
    }

    /// Open the preview of `loaded`, which is the composer draft `draft` if given.
    pub(super) fn open_draft_lightbox(
        &mut self,
        loaded: &Rc<Loaded>,
        draft: Option<uuid::Uuid>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        self.lightbox = Some(Lightbox {
            loaded: loaded.clone(),
            gallery: Rc::from([loaded.clone()]),
            viewer: super::image_viewer::Viewer::new(draft),
            size: (0, 0),
            pieces: Vec::new(),
            focus: focus.clone(),
            before: window.focused(cx),
        });
        window.focus(&focus);
        cx.notify();
    }

    /// Redraw the open preview at `size` device pixels.
    fn draw_lightbox(&mut self, size: (u32, u32), cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut().filter(|open| open.size != size) else {
            return;
        };
        open.size = size;
        let loaded = open.loaded.clone();
        cx.spawn(async move |hero, cx| {
            let Some(pieces) = draw_pieces(&loaded.blob, size).await else {
                return;
            };
            let _ = hero.update(cx, |hero, cx| {
                let Some(open) = hero
                    .lightbox
                    .as_mut()
                    .filter(|open| open.size == size && Rc::ptr_eq(&open.loaded, &loaded))
                else {
                    return;
                };
                open.drop_pieces(cx);
                open.pieces = pieces;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn close_lightbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut open) = self.lightbox.take() {
            open.drop_pieces(cx);
            if let Some(before) = open.before {
                window.focus(&before);
            }
        }
        cx.notify();
    }

    /// Oracle `ImageLightbox`, with the viewer's zoom, pan, toolbar and
    /// annotations: the original over a dimmed page.
    pub(super) fn lightbox(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.lightbox.as_ref()?;
        let natural = open.loaded.natural;
        let viewport = window.viewport_size();
        let device = window.scale_factor();
        let frame = open.viewer.frame(
            (f32::from(viewport.width), f32::from(viewport.height)),
            natural,
            device,
        );
        // Redraw only when the needed density passes a half-octave step, so
        // zooming does not decode the image on every frame.
        let wanted = (frame.scale * device).max(f32::EPSILON);
        let step = 2_f32.powf((wanted.log2() * 2.0).ceil() / 2.0);
        let density = step.min(PREVIEW_EDGE / natural.0.max(natural.1));
        let size = (
            (natural.0 * density).round().max(1.0) as u32,
            (natural.1 * density).round().max(1.0) as u32,
        );
        self.draw_lightbox(size, cx);
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_prominent(p.alias_border_l4);
        let marks = self.viewer_marks(&frame);
        let stage = self.viewer_stage(cx);
        let bar = self.viewer_bar(&frame, cx);
        let panel = self.viewer_panel(window, cx);
        let steps = self.viewer_steps(&frame, cx);
        let open = self.lightbox.as_ref()?;
        let corner = if frame.scale > frame.fit { 0.0 } else { radius::LG };
        Some(
            div()
                .id("image-lightbox")
                .track_focus(&open.focus)
                .occlude()
                .absolute()
                .inset_0()
                .bg(p.alias_bg_mask_1)
                .on_key_down(cx.listener(|hero, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        hero.close_lightbox(window, cx);
                    } else if !hero.viewer_note_focused(window, cx) {
                        match event.keystroke.key.as_str() {
                            "left" if hero.viewer_can_step() => hero.step_gallery(-1, cx),
                            "right" if hero.viewer_can_step() => hero.step_gallery(1, cx),
                            _ => {}
                        }
                        // A stopped key never reaches a text field's input
                        // handler, so a focused note keeps its keys.
                        cx.stop_propagation();
                    }
                }))
                .child(
                    div()
                        .id("image-lightbox-image")
                        .absolute()
                        .left(px(frame.left))
                        .top(px(frame.top))
                        .w(px(frame.width))
                        .h(px(frame.height))
                        .rounded(px(corner))
                        .bg(p.specific_input_major)
                        .shadow(shadow)
                        .children(piece_images(&open.pieces, (frame.width, frame.height), corner)),
                )
                .child(stage)
                .children(marks)
                .children(panel)
                .children(steps)
                .children(bar)
                .child(
                    div()
                        .id("image-lightbox-close")
                        .absolute()
                        .top(px(20.0))
                        .right(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(36.0))
                        .rounded_full()
                        .border(hairline())
                        .border_color(p.alias_border_l2_darkmode_thin)
                        .bg(p.specific_input_major)
                        .cursor_pointer()
                        .occlude()
                        .on_click(cx.listener(|hero, _, window, cx| {
                            cx.stop_propagation();
                            hero.close_lightbox(window, cx);
                        }))
                        .child(
                            icon("close-outline")
                                .size(18.0)
                                .color(p.alias_label_primary),
                        ),
                )
                .into_any_element(),
        )
    }
}
