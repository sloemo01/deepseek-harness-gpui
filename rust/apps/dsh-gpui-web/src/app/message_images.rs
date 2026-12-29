//! Images and files sent with a message: their place above the bubble, and the
//! images' loading.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use dsh_client_ui_primitives::units::u129a::FileTypeIcon;
use dsh_ui_prelude::{
    ActiveTheme, Localize,
    components::{hairline, truncated},
    metrics::radius,
};
use gpui::{
    AnyElement, App, Div, FontWeight, RenderImage, SharedString, WeakEntity, div, prelude::*, px,
};
use serde_json::{Value, json};

use super::{Hero, attachments, image_tools, image_viewer, chat::ChatLine, flight, photo};

const NS: &str = "conversation";
/// Long edge of a lone image.
const SINGLE: f32 = 240.0;
/// Device pixels per CSS pixel of the images kept for the transcript.
const DENSITY: f32 = 2.0;
/// Edge of the square tile, in pixels.
const TILE: f64 = 128.0;
/// Largest remote image body the page accepts; the Host proxy caps at the same size.
const REMOTE_IMAGE_LIMIT: u32 = 10 * 1024 * 1024;
/// Decoded pixels kept in memory.
const DECODED_BYTES: usize = 32 << 20;
/// Time the windows get to draw what they show before images are dropped.
const TRIM_PAUSE: std::time::Duration = std::time::Duration::from_millis(400);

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
    /// Shown as large as a picture in a reply, for the steps that read or took it.
    wide: bool,
    /// The record of a generated image's stored original.
    original: Option<Rc<Value>>,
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
    pub(super) single: Arc<RenderImage>,
    /// Centre crop for square tiles.
    square: Arc<RenderImage>,
    pub(super) natural: (f32, f32),
    pub(super) about: About,
}

/// Where a loaded image came from.
#[derive(Default)]
pub(super) struct About {
    pub(super) name: String,
    /// The chat and record of the stored original. `blob` is then a copy that
    /// may be smaller, so downloads and edits read the original.
    pub(super) original: Option<(String, Rc<Value>)>,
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
    /// Workspace images whose file may have changed since they were read; they
    /// are read again, still shown, the next time they are drawn.
    stale: HashSet<String>,
    /// Whether a trim is on its way.
    trimming: bool,
}

impl Images {
    /// Memory of every decoded image.
    fn bytes(&self) -> usize {
        let ready = self.states.values().filter_map(|(state, _)| match state {
            State::Ready(loaded) => Some(loaded.bytes()),
            _ => None,
        });
        ready.sum()
    }

    /// Least recently drawn images beyond `DECODED_BYTES`, removed. Those drawn
    /// after `mark` are on screen and stay whatever their size: one removed
    /// would load again at once and push out the next.
    fn trim(&mut self, mark: u64) -> Vec<Rc<Loaded>> {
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
            .filter(|(drawn, bytes, _)| {
                total += bytes;
                *drawn <= mark && total > DECODED_BYTES
            })
            .filter_map(|(_, _, key)| match self.states.remove(&key)?.0 {
                State::Ready(loaded) => Some(loaded),
                _ => None,
            })
            .collect()
    }
}

impl Loaded {
    /// Memory this image holds: both decoded copies and the original.
    fn bytes(&self) -> usize {
        let decoded = |image: &Arc<RenderImage>| image.as_bytes(0).map_or(0, <[u8]>::len);
        // `square` may share `single`'s pixels when no crop was needed.
        let square = if Arc::ptr_eq(&self.single, &self.square) { 0 } else { decoded(&self.square) };
        decoded(&self.single) + square + self.blob.size() as usize
    }
}

thread_local! {
    static IMAGES: RefCell<Images> = RefCell::default();
    static SENT: RefCell<Sent> = RefCell::default();
}

/// Attachments sent from this window.
#[derive(Default)]
struct Sent {
    /// Request of a message, and its attachments as they were in the draft.
    messages: Vec<(String, Rc<[Attached]>)>,
    /// Key of a stored image, and of the local image it was sent from.
    stored: Vec<(String, String)>,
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
                    wide: false,
                    original: None,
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

/// The images of a tool result, large enough to read in the opened step.
pub(super) fn from_result<'a>(blocks: impl IntoIterator<Item = &'a Value>) -> Rc<[Attached]> {
    from_blocks(blocks)
        .iter()
        .cloned()
        .filter_map(|mut item| {
            let Attached::Image(picture) = &mut item else { return None };
            // Messages keep a smaller copy of the same picture.
            picture.key.push_str(":wide");
            picture.wide = true;
            Some(item)
        })
        .collect()
}

/// The same attachments, with the record of their stored original.
pub(super) fn with_original(attached: Rc<[Attached]>, original: Option<Rc<Value>>) -> Rc<[Attached]> {
    let Some(original) = original else {
        return attached;
    };
    attached
        .iter()
        .cloned()
        .map(|mut item| {
            if let Attached::Image(picture) = &mut item {
                // The same picture sent as a message has no original to read.
                picture.key.push_str(":original");
                picture.original = Some(original.clone());
            }
            item
        })
        .collect()
}

/// Most rows of each list in [`Sent`].
const SENT_KEPT: usize = 64;

/// Attachments of the message `request` sends, read from the local files. The
/// message shows the same images once the Host has it.
pub(super) fn from_files(request: &str, files: &[attachments::Attachment]) -> Rc<[Attached]> {
    let attached: Rc<[Attached]> = files
        .iter()
        .map(|row| match Picture::local(row) {
            Some(picture) => Attached::Image(picture),
            None => Attached::File {
                name: row.file.name().into(),
                bytes: row.file.size() as u64,
            },
        })
        .collect();
    SENT.with_borrow_mut(|sent| keep(&mut sent.messages, (request.to_owned(), attached.clone())));
    attached
}

/// The Host stored the attachments of the message `request` as the content
/// `blocks`, in the order they were sent.
pub(super) fn arrived(request: &str, blocks: &Value) {
    SENT.with_borrow_mut(|sent| {
        let Some((_, local)) = sent.messages.iter().find(|row| row.0 == request) else {
            return;
        };
        let stored = from_blocks(blocks.as_array().into_iter().flatten());
        let same: Vec<_> = local
            .iter()
            .zip(stored.iter())
            .filter_map(|pair| match pair {
                (Attached::Image(local), Attached::Image(stored)) => {
                    Some((stored.key.clone(), local.key.clone()))
                }
                _ => None,
            })
            .collect();
        for pair in same {
            if !sent.stored.contains(&pair) {
                keep(&mut sent.stored, pair);
            }
        }
    });
}

fn keep<T>(rows: &mut Vec<T>, row: T) {
    if rows.len() == SENT_KEPT {
        rows.remove(0);
    }
    rows.push(row);
}

/// The image sent from this window that the Host stored as `key`.
fn sent(key: &str, images: &Images) -> Option<Loaded> {
    SENT.with_borrow(|sent| {
        let (_, local) = sent.stored.iter().rev().find(|row| row.0 == key)?;
        match &images.states.get(local)?.0 {
            State::Ready(loaded) => Some(Loaded {
                blob: loaded.blob.clone(),
                single: loaded.single.clone(),
                square: loaded.square.clone(),
                natural: loaded.natural,
                about: About::default(),
            }),
            _ => None,
        }
    })
}

/// The image in `file`, for [`adopt`].
pub(super) async fn prepare(file: &crate::platform::File) -> Option<Loaded> {
    decode(file.clone().into(), single_fit).await
}

/// Show `loaded` as the draft `id`.
pub(super) fn adopt(id: uuid::Uuid, name: String, loaded: Loaded) {
    let key = format!("local:{id}");
    let about = About { name, original: None };
    IMAGES.with_borrow_mut(|images| {
        images.drawn += 1;
        let now = images.drawn;
        images.states.insert(key, (State::Ready(Rc::new(Loaded { about, ..loaded })), now));
    });
}

async fn decode(blob: crate::platform::Blob, fit: fn((f32, f32)) -> (f32, f32)) -> Option<Loaded> {
    let (drawn, natural) = attachments::decode(&blob, move |width, height| {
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
        about: About::default(),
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

async fn fetch(
    session: String,
    reference: Value,
    fit: fn((f32, f32)) -> (f32, f32),
) -> Result<Loaded, String> {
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
    decode(blob, fit).await.ok_or_else(|| "undecodable image".into())
}

async fn read(source: Source, session: Option<String>, wide: bool) -> Result<Loaded, String> {
    match source {
        Source::Stored(reference) => {
            let fit = if wide { markdown_fit } else { single_fit };
            fetch(session.ok_or("no session")?, reference, fit).await
        }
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

/// The picture a page shows at `address`, which is `http`, `https` or `data:`.
pub(super) async fn from_page(address: &str) -> Option<crate::platform::File> {
    let (media, bytes) = match address.strip_prefix("data:") {
        Some(data) => inline_picture(data)?,
        None => {
            let target = format!(
                "/api/markdown-image?url={}",
                crate::platform::encode_uri_component(address)
            );
            let reply = crate::transport::http_bytes("GET", &target, REMOTE_IMAGE_LIMIT).await;
            let (status, media, data) = reply
                .inspect_err(|error| log::warn!("picture of a page: {error}"))
                .ok()?;
            if status != 200 {
                log::warn!("picture of a page: image proxy answered {status}");
                return None;
            }
            (media, data.to_vec())
        }
    };
    let media = media.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    let name = page_name(address);
    if attachments::is_image(&media) {
        return crate::platform::file_from_bytes(&image_viewer::renamed(&name, &media), &media, bytes);
    }
    // Other kinds go to the model as PNG, or as a file when they are no pixels.
    match image_tools::upright(&bytes).and_then(image_tools::png) {
        Some(bytes) => {
            let name = image_viewer::renamed(&name, "image/png");
            crate::platform::file_from_bytes(&name, "image/png", bytes)
        }
        None if media.starts_with("image/") => {
            let name = image_viewer::renamed(&name, &media);
            crate::platform::file_from_bytes(&name, &media, bytes)
        }
        None => None,
    }
}

/// Type and contents of a `data:` address without its scheme.
fn inline_picture(data: &str) -> Option<(String, Vec<u8>)> {
    let (head, body) = data.split_once(',')?;
    let body = crate::platform::decode_uri_component(body)?;
    let Some(media) = head.strip_suffix(";base64") else {
        return Some((head.to_owned(), body.into_bytes()));
    };
    let body: String = body.split_ascii_whitespace().collect();
    Some((media.to_owned(), crate::platform::base64_decode(&body)?.to_vec()))
}

/// A file name for the picture at `address`.
fn page_name(address: &str) -> String {
    let path = address.split_once("://").map_or("", |(_, rest)| rest);
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let last = path.split_once('/').and_then(|(_, path)| path.rsplit('/').next());
    let last = last.and_then(crate::platform::decode_uri_component).unwrap_or_default();
    if last.is_empty() { "image".to_owned() } else { image_tools::file_name(&last) }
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
            wide: false,
            original: None,
        })
    }

    /// A remote image a reply's Markdown names; `None` unless `url` starts with
    /// `http://` or `https://`.
    pub(super) fn remote(url: &str) -> Option<Self> {
        (url.starts_with("http://") || url.starts_with("https://")).then(|| Self {
            key: format!("remote:{url}"),
            source: Source::Remote { url: url.to_owned() },
            size: None,
            wide: false,
            original: None,
        })
    }

    /// The image of a composer attachment, `None` for other files.
    pub(super) fn local(row: &attachments::Attachment) -> Option<Self> {
        attachments::is_image(&row.file.type_()).then(|| Self {
            key: format!("local:{}", row.id),
            source: Source::Local(row.file.clone()),
            size: None,
            wide: false,
            original: None,
        })
    }

    /// Width and height, when known before the image is read.
    pub(super) fn size(&self) -> Option<(f32, f32)> {
        self.size
    }

    /// Whether it is known to be an animated image before it is read.
    pub(super) fn animated(&self) -> bool {
        let media = match &self.source {
            Source::Stored(record) => record["mediaType"].as_str().unwrap_or_default().to_owned(),
            Source::Local(file) => file.type_(),
            Source::Workspace { media, .. } => (*media).to_owned(),
            Source::Remote { .. } => String::new(),
        };
        media == "image/gif"
    }

    fn about(&self, session: Option<&str>) -> About {
        About {
            name: self.name(),
            original: session.map(str::to_owned).zip(self.original.clone()),
        }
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
                    let sent = match &self.source {
                        Source::Stored(_) => sent(&self.key, images),
                        _ => None,
                    };
                    let ready = sent.map(|loaded| Rc::new(Loaded { about: self.about(session), ..loaded }));
                    let state = ready.clone().map_or(State::Loading, State::Ready);
                    images.states.insert(self.key.clone(), (state, now));
                    ready.map(|loaded| Ok(Some(loaded)))
                }
            }
        });
        if let Some(state) = known {
            if matches!(state, Ok(Some(_)))
                && IMAGES.with_borrow_mut(|images| images.stale.remove(&self.key))
            {
                self.read_into_cache(session, cx);
            }
            return state;
        }
        self.read_into_cache(session, cx);
        Ok(None)
    }

    /// Read the image and show it. One already shown stays when that fails.
    fn read_into_cache(&self, session: Option<&str>, cx: &App) {
        let key = self.key.clone();
        let about = self.about(session);
        let image = read(self.source.clone(), session.map(str::to_owned), self.wide);
        cx.spawn(async move |cx| {
            let result = image.await;
            let old = IMAGES.with_borrow_mut(|images| {
                images.drawn += 1;
                let now = images.drawn;
                let state = match result {
                    Ok(loaded) => State::Ready(Rc::new(Loaded { about, ..loaded })),
                    Err(error) => {
                        log::warn!("message image: {error}");
                        if matches!(images.states.get(&key), Some((State::Ready(_), _))) {
                            return None;
                        }
                        State::Failed
                    }
                };
                match images.states.insert(key, (state, now))?.0 {
                    State::Ready(old) => Some(old),
                    _ => None,
                }
            });
            let _ = cx.update(|cx| {
                release(old, cx);
                cx.refresh_windows();
                trim_soon(cx);
            });
        })
        .detach();
    }

    fn retry(&self) {
        IMAGES.with_borrow_mut(|images| images.states.remove(&self.key));
    }
}

fn release(images: impl IntoIterator<Item = Rc<Loaded>>, cx: &mut App) {
    for loaded in images {
        cx.drop_image(loaded.single.clone(), None);
        cx.drop_image(loaded.square.clone(), None);
    }
}

/// Once the windows have drawn again, drop the images beyond the budget that
/// none of them showed.
fn trim_soon(cx: &App) {
    let due = IMAGES.with_borrow_mut(|images| {
        let due = !images.trimming && images.bytes() > DECODED_BYTES;
        images.trimming |= due;
        due
    });
    if !due {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(TRIM_PAUSE).await;
        let mark = IMAGES.with_borrow(|images| images.drawn);
        let _ = cx.update(|cx| cx.refresh_windows());
        cx.background_executor().timer(TRIM_PAUSE).await;
        let dropped = IMAGES.with_borrow_mut(|images| {
            images.trimming = false;
            images.trim(mark)
        });
        let _ = cx.update(|cx| release(dropped, cx));
    })
    .detach();
}

/// The files of `session` may have changed, or its chat is shown again: read
/// its workspace images once more and retry those that failed.
/// Returns whether an existing image row may need to be built again.
pub(super) fn files_changed(session: &str) -> bool {
    IMAGES.with_borrow_mut(|images| {
        if images.states.is_empty() {
            return false;
        }
        let own = format!("workspace:{session}:");
        let before = images.states.len();
        images.states.retain(|key, (state, _)| {
            !(matches!(state, State::Failed) && (key.starts_with(&own) || key.starts_with("remote:")))
        });
        let mut shown = images.states.keys().filter(|key| key.starts_with(&own)).cloned().peekable();
        let changed = before != images.states.len() || shown.peek().is_some();
        images.stale.extend(shown);
        changed
    })
}

impl Loaded {
    /// The image cropped to a square tile.
    pub(super) fn square(&self) -> &Arc<RenderImage> {
        &self.square
    }
}

/// The place of the `ix`th attachment of the row or message `key`.
pub(super) fn place(key: &str, ix: usize) -> SharedString {
    format!("{key}:image:{ix}").into()
}

/// Every picture of a chat in the order it is shown, with its place.
pub(super) fn of_chat(lines: &[ChatLine]) -> Vec<(SharedString, Picture)> {
    let mut found = Vec::new();
    for line in lines {
        let (key, attached, files) = match line {
            ChatLine::User { key, attached, .. } => (key, attached, true),
            ChatLine::Pictures { key, pictures } => (key, pictures, false),
            ChatLine::Step { member, .. } => (&member.key, &member.step.generated, false),
            _ => continue,
        };
        // Files count in a message, whose row shows them between the images.
        let images = attached.iter().filter(|item| files || matches!(item, Attached::Image(_)));
        found.extend(images.enumerate().filter_map(|(ix, item)| match item {
            Attached::Image(picture) => Some((place(key, ix), picture.clone())),
            Attached::File { .. } => None,
        }));
    }
    found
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
    flying: bool,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let tile = attached.len() > 1;
    (!attached.is_empty()).then(|| {
        div()
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(px(8.0))
            .w(px(max_width))
            .children(attached.iter().enumerate().map(|(ix, item)| {
                let (card, picture) = match item {
                    Attached::Image(picture) => (
                        image(place(key, ix), picture, session, tile, hero, cx),
                        picture.loaded(session, cx).ok().flatten(),
                    ),
                    Attached::File { name, bytes } => (file_card(name, *bytes, cx), None),
                };
                if flying {
                    let picture = picture.map(|loaded| (loaded.single.clone(), px(radius::XL)));
                    flight::carry(ix, card, picture)
                } else {
                    card
                }
            }))
            .into_any_element()
    })
}

/// The pictures a turn produced, one under another at the reply's side.
pub(super) fn gallery(
    key: &str,
    pictures: &[Attached],
    session: Option<&str>,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let pictures = pictures.iter().filter_map(|item| match item {
        Attached::Image(picture) => Some(picture),
        Attached::File { .. } => None,
    });
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(8.0))
        .children(pictures.enumerate().map(|(ix, picture)| {
            image(place(key, ix), picture, session, false, hero, cx)
        }))
        .into_any_element()
}

fn image(
    place: SharedString,
    picture: &Picture,
    session: Option<&str>,
    tile: bool,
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
        let size = picture.size.or(natural);
        if picture.wide {
            size.map_or((SINGLE, SINGLE), markdown_fit)
        } else {
            let (width, height) = size.map_or((SINGLE, SINGLE), single_fit);
            (width.max(44.0), height.max(44.0))
        }
    };
    let frame = div()
        .id(place.clone())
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
        .map(|frame| {
            if picture.wide {
                frame.max_w_full().child(Room { width, height })
            } else {
                frame.w(px(width)).h(px(height))
            }
        })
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
                .when(picture.wide, |label| label.absolute())
                .when(tile, |label| label.px(px(4.0)).text_center())
                .child(cx.t(NS, "image.loading")),
        ),
        Some(loaded) => {
            let (hero, shown, from) = (hero.clone(), loaded.clone(), place.clone());
            let source = if tile { &loaded.square } else { &loaded.single };
            frame
                .on_click(move |_, window, cx| {
                    let _ = hero.update(cx, |hero, cx| {
                        hero.open_picture(from.clone(), &shown, window, cx)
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
                .child(photo::tile(&place, source, radius::XL))
        }
    }
    .child(outline)
    .into_any_element()
}

/// The room a picture takes: `width` by `height`, smaller in the same shape
/// where less width is left. A `max-width` beside an aspect ratio would leave
/// the parent as high as the unshrunk picture.
struct Room {
    width: f32,
    height: f32,
}

impl Room {
    fn within(&self, available: Option<f32>) -> (f32, f32) {
        let width = available.map_or(self.width, |available| self.width.min(available)).max(0.0);
        (width, self.height * width / self.width.max(1.0))
    }
}

impl IntoElement for Room {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl gpui::Element for Room {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut gpui::Window,
        _: &mut App,
    ) -> (gpui::LayoutId, ()) {
        let room = Room { ..*self };
        let layout = window.request_measured_layout(gpui::Style::default(), move |known, available, _, _| {
            let width = known.width.map(f32::from).or(match available.width {
                gpui::AvailableSpace::Definite(width) => Some(f32::from(width)),
                gpui::AvailableSpace::MinContent => Some(0.0),
                gpui::AvailableSpace::MaxContent => None,
            });
            let (width, height) = room.within(width);
            gpui::size(px(width), px(height))
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        _: &mut gpui::Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        _: &mut (),
        _: &mut gpui::Window,
        _: &mut App,
    ) {
    }
}

/// Oracle Markdown image size: natural, within 640 by 360.
fn markdown_fit(natural: (f32, f32)) -> (f32, f32) {
    markdown_size(natural, f32::INFINITY)
}

/// [`markdown_fit`], also within the reply's `column` width, like the
/// oracle's `max-width: 100%`.
fn markdown_size((width, height): (f32, f32), column: f32) -> (f32, f32) {
    let scale = (640.0_f32.min(column) / width).min(360.0 / height).clamp(0.0, 1.0);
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
    column: f32,
    cx: &App,
) -> AnyElement {
    let Ok(Some(loaded)) = picture.loaded(session, cx) else {
        return div().child(alt).into_any_element();
    };
    let (width, height) = markdown_size(loaded.natural, column);
    let place = SharedString::from(format!("md-image:{}", picture.key));
    let (hero, shown, from) = (hero.clone(), loaded.clone(), place.clone());
    let path = match &picture.source {
        Source::Workspace { path, .. } => Some(path.clone()),
        _ => None,
    };
    div()
        .id(place.clone())
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .cursor(gpui::CursorStyle::ZoomIn)
        .on_click(move |_, window, cx| {
            let _ = hero.update(cx, |hero, cx| hero.open_picture(from.clone(), &shown, window, cx));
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
        .child(photo::tile(&place, &loaded.single, 12.0))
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
            photo::photo(&loaded.square, radius::XS)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_image_shrinks_to_a_narrow_column() {
        assert_eq!(markdown_size((1440.0, 900.0), 1000.0), (576.0, 360.0));
        let room = Room { width: 576.0, height: 360.0 };
        assert_eq!(room.within(None), (576.0, 360.0));
        assert_eq!(room.within(Some(1000.0)), (576.0, 360.0));
        assert_eq!(room.within(Some(288.0)), (288.0, 180.0));
        assert_eq!(markdown_size((1440.0, 900.0), 288.0), (288.0, 180.0));
        assert_eq!(markdown_size((200.0, 100.0), 1000.0), (200.0, 100.0));
        assert_eq!(markdown_fit((1440.0, 900.0)), (576.0, 360.0));
    }

    #[test]
    fn images_on_screen_stay_whatever_their_size() {
        let mut images = Images::default();
        let edge = 2048; // 16 MiB each, half the budget
        for (nth, key) in ["old", "older", "shown", "shown too", "shown as well"].into_iter().enumerate() {
            let frame = image::Frame::new(image::RgbaImage::new(edge, edge));
            let single = Arc::new(RenderImage::new([frame]));
            let loaded = Loaded {
                blob: crate::platform::blob_from_bytes(&[], "image/png").unwrap(),
                square: single.clone(),
                single,
                natural: (1.0, 1.0),
                about: About::default(),
            };
            images.states.insert(key.to_owned(), (State::Ready(Rc::new(loaded)), nth as u64 + 1));
        }
        assert_eq!(images.trim(2).len(), 2);
        assert_eq!(images.states.len(), 3);
        assert!(images.trim(2).is_empty());
        assert_eq!(images.trim(5).len(), 1, "scrolled away, the budget holds");
        assert!(!images.states.contains_key("shown"));
    }

    #[test]
    fn a_picture_of_a_page_is_named_after_its_address() {
        assert_eq!(page_name("https://a.example/x/my%20cat.png?w=200#top"), "my cat.png");
        assert_eq!(page_name("https://a.example"), "image");
        assert_eq!(page_name("data:image/png;base64,AAAA"), "image");
    }

    #[test]
    fn an_inline_picture_is_read_from_its_address() {
        let read = |address: &str| inline_picture(address.strip_prefix("data:").unwrap());
        assert_eq!(read("data:image/png;base64,QU%2FC"), Some(("image/png".into(), vec![0x41, 0x4f, 0xc2])));
        assert_eq!(read("data:image/svg+xml,%3Csvg%3E"), Some(("image/svg+xml".into(), b"<svg>".to_vec())));
        assert_eq!(read("data:image/png;base64"), None);
    }

    #[test]
    fn a_step_picture_is_kept_apart_from_the_small_one_in_a_message() {
        let blocks = [json!({"type": "image", "attachment": {"attachmentId": "A", "width": 3024, "height": 1964}})];
        let (small, wide) = (from_blocks(&blocks), from_result(&blocks));
        let [Attached::Image(small)] = &*small else { panic!() };
        let [Attached::Image(wide)] = &*wide else { panic!() };
        assert_eq!((small.key.as_str(), small.wide), ("A", false));
        assert_eq!((wide.key.as_str(), wide.wide), ("A:wide", true));
    }

    #[test]
    fn a_stored_picture_is_paired_with_the_one_that_was_sent() {
        let local = |id: &str| {
            Attached::Image(Picture {
                key: format!("local:{id}"),
                source: Source::Remote { url: String::new() },
                size: None,
                wide: false,
                original: None,
            })
        };
        let file = Attached::File { name: "a.txt".into(), bytes: 1 };
        SENT.with_borrow_mut(|sent| {
            sent.messages.push(("r".into(), Rc::from([local("one"), file, local("two")])));
        });
        // The Host may store a photo under another name and size.
        let blocks = json!([
            {"type": "text", "text": "hi"},
            {"type": "image", "attachment": {"attachmentId": "A", "name": "one.webp", "bytes": 7}},
            {"type": "file", "attachment": {"attachmentId": "B", "name": "a.txt", "bytes": 1}},
            {"type": "image", "attachment": {"attachmentId": "C", "name": "two.png", "bytes": 9}},
        ]);
        arrived("other", &blocks);
        assert!(SENT.with_borrow(|sent| sent.stored.is_empty()));
        arrived("r", &blocks);
        arrived("r", &blocks);
        let pair = |stored: &str, local: &str| (stored.to_owned(), format!("local:{local}"));
        assert_eq!(SENT.with_borrow(|sent| sent.stored.clone()), [pair("A", "one"), pair("C", "two")]);
    }
}
