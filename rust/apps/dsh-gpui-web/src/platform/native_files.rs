//! Native files and images: files are paths on disk, blobs are bytes in
//! memory, images decode through the `image` crate, downloads land in the
//! user's Downloads folder and uploads go through the Host transport.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::RenderImage;

use super::Crop;

/// A file the user picked, dropped or pasted. Mirrors the `web_sys::File`
/// accessors the UI reads.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct File {
    name: String,
    media_type: String,
    size: u64,
    source: FileSource,
}

#[derive(Clone, Debug, PartialEq)]
enum FileSource {
    Path(PathBuf),
    Bytes(Arc<[u8]>),
}

impl File {
    /// A file on disk; `None` when it is not a readable regular file.
    pub(crate) fn from_path(path: PathBuf) -> Option<Self> {
        let metadata = std::fs::metadata(&path).ok()?;
        if !metadata.is_file() {
            return None;
        }
        Some(Self {
            name: path.file_name()?.to_string_lossy().into_owned(),
            media_type: media_type_of(&path, &head(&path)).to_owned(),
            size: metadata.len(),
            source: FileSource::Path(path),
        })
    }

    /// In-memory contents, such as an image pasted from the clipboard.
    pub(crate) fn from_bytes(name: String, media_type: String, bytes: Arc<[u8]>) -> Self {
        Self {
            name,
            media_type,
            size: bytes.len() as u64,
            source: FileSource::Bytes(bytes),
        }
    }

    pub(crate) fn name(&self) -> String {
        self.name.clone()
    }

    pub(crate) fn type_(&self) -> String {
        self.media_type.clone()
    }

    pub(crate) fn size(&self) -> f64 {
        self.size as f64
    }

    pub(crate) fn read(&self) -> Option<Vec<u8>> {
        match &self.source {
            FileSource::Path(path) => std::fs::read(path).ok(),
            FileSource::Bytes(bytes) => Some(bytes.to_vec()),
        }
    }
}

/// Inspect a local drop on a background thread. A directory has no file contents to read.
pub(crate) fn inspect_drop(path: PathBuf) -> Option<(PathBuf, Option<File>)> {
    let metadata = std::fs::metadata(&path).ok()?;
    if metadata.is_dir() {
        return Some((path, None));
    }
    let file = File::from_path(path.clone())?;
    Some((path, Some(file)))
}

/// Bytes with a media type. Mirrors the `web_sys::Blob` accessors the UI reads.
#[derive(Clone, Debug)]
pub(crate) struct Blob {
    bytes: Arc<[u8]>,
    media_type: String,
}

impl Blob {
    pub(crate) fn type_(&self) -> String {
        self.media_type.clone()
    }

    pub(crate) fn size(&self) -> f64 {
        self.bytes.len() as f64
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl From<File> for Blob {
    /// The file's contents; empty when it can no longer be read.
    fn from(file: File) -> Self {
        Self {
            bytes: file.read().unwrap_or_default().into(),
            media_type: file.media_type,
        }
    }
}

/// The first bytes of the file at `path`.
fn head(path: &std::path::Path) -> Vec<u8> {
    use std::io::Read as _;
    let mut head = Vec::with_capacity(crate::app::PICTURE_HEAD);
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.take(crate::app::PICTURE_HEAD as u64).read_to_end(&mut head);
    }
    head
}

/// Media type of the file at `path` that starts with `head`: a picture by its
/// contents, other files by extension, `application/octet-stream` when unknown.
fn media_type_of(path: &std::path::Path, head: &[u8]) -> &'static str {
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    if let Some(picture) = crate::app::picture_type(name, head) {
        return picture;
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match extension.as_str() {
        "mp4" => "video/mp4",
        "m4v" => "video/x-m4v",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "json" => "application/json",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "csv" => "text/csv",
        "zip" => "application/zip",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => "application/octet-stream",
    }
}

pub(crate) fn blob_from_bytes(bytes: &[u8], media_type: &str) -> Option<Blob> {
    Some(Blob {
        bytes: bytes.into(),
        media_type: media_type.to_owned(),
    })
}

/// `file` with the media type of its contents, which [`File::from_path`] has
/// already read.
pub(crate) async fn identified(file: File) -> File {
    file
}

pub(crate) async fn file_bytes(file: &File) -> Option<Vec<u8>> {
    file.read()
}

pub(crate) async fn file_base64(file: &File) -> Option<Rc<str>> {
    Some(base64(&file.read()?).into())
}

/// Standard base64 with padding.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(ALPHABET[((triple >> (18 - 6 * index)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decode `blob` with its natural size; `crops` maps that size to the parts
/// to draw, each resized to its target pixels.
pub(crate) async fn decode_image(
    blob: &Blob,
    crops: impl FnOnce(f64, f64) -> Vec<Crop> + Send + 'static,
) -> Option<(Vec<Arc<RenderImage>>, (f32, f32))> {
    let bytes = blob.bytes.clone();
    // A large photo takes longer than a frame, so the window's thread waits
    // for another one.
    let (send, receive) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = send.send(decode_now(&bytes, crops));
    });
    receive.await.ok()?
}

fn decode_now(
    bytes: &[u8],
    crops: impl FnOnce(f64, f64) -> Vec<Crop>,
) -> Option<(Vec<Arc<RenderImage>>, (f32, f32))> {
    super::cropped(&crate::app::upright(bytes)?, crops)
}

/// Save `blob` into the Downloads folder as `name`, adding ` (n)` before the
/// extension when that name is taken, the way a browser download does.
pub(crate) fn save_blob(name: &str, blob: &Blob) -> Result<(), String> {
    let home = std::env::var_os("HOME").ok_or("HOME is unset")?;
    let directory = PathBuf::from(home).join("Downloads");
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let safe: String = name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '\0') { '_' } else { c })
        .collect();
    let safe = if safe.trim().is_empty() { "download".to_owned() } else { safe };
    let (stem, extension) = match safe.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem.to_owned(), format!(".{extension}")),
        _ => (safe.clone(), String::new()),
    };
    let mut path = directory.join(&safe);
    let mut copy = 1;
    while path.exists() {
        path = directory.join(format!("{stem} ({copy}){extension}"));
        copy += 1;
    }
    std::fs::write(&path, blob.bytes()).map_err(|error| error.to_string())?;
    super::reveal_downloaded(&path);
    Ok(())
}

/// Ask the user for files to attach through the system open panel. Takes the
/// caller's `cx`: it runs inside event handlers, where the app is already
/// borrowed and the global handle would panic.
pub(crate) fn pick_files(
    cx: &mut gpui::App,
) -> Result<impl Future<Output = Vec<File>> + use<>, String> {
    let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: true,
        directories: false,
        multiple: true,
        prompt: None,
    });
    Ok(async move {
        match receiver.await {
            Ok(Ok(Some(paths))) => paths.into_iter().filter_map(File::from_path).collect(),
            _ => Vec::new(),
        }
    })
}

/// POST `file` to the Host `path` with `query`; answers the response text.
/// Progress is reported at the start and the end.
pub(crate) async fn upload_file(
    path: &str,
    query: &[(&str, String)],
    file: &File,
    mut on_progress: impl FnMut(f32) + 'static,
) -> Result<String, String> {
    let bytes = file.read().ok_or("the file could not be read")?;
    on_progress(0.0);
    let mut url = format!("{path}?");
    for (index, (key, value)) in query.iter().enumerate() {
        if index > 0 {
            url.push('&');
        }
        url.push_str(&super::encode_uri_component(key));
        url.push('=');
        url.push_str(&super::encode_uri_component(value));
    }
    let (status, text) = crate::transport::post_bytes(&url, "application/octet-stream", bytes).await?;
    on_progress(1.0);
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}"));
    }
    Ok(text)
}

/// Put an image on the clipboard as PNG.
pub(crate) async fn copy_image(blob: Blob) -> Result<(), String> {
    let png = if blob.type_() == "image/png" {
        blob.bytes().to_vec()
    } else {
        let decoded = crate::app::upright(blob.bytes()).ok_or("the picture could not be read")?;
        let mut out = std::io::Cursor::new(Vec::new());
        decoded
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|error| error.to_string())?;
        out.into_inner()
    };
    let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, png);
    super::with_app(move |cx| cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image)));
    Ok(())
}

/// Bytes of standard base64 `text`; `None` when it is not base64.
pub(crate) fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for byte in text.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

/// Files on the clipboard for a paste: files copied in Finder, else an image.
pub(crate) fn clipboard_files(cx: &gpui::App) -> Vec<File> {
    if let Some(paths) = cx.read_paths_from_clipboard() {
        return paths.into_iter().filter_map(File::from_path).collect();
    }
    cx.read_image_from_clipboard()
        .map(pasted_image)
        .into_iter()
        .collect()
}

/// Whether a paste also inserts text: text beside a picture does, the names of
/// files copied in Finder do not.
pub(crate) fn clipboard_has_text(cx: &gpui::App) -> bool {
    cx.read_paths_from_clipboard().is_none()
        && cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|text| !text.is_empty())
}

/// A clipboard picture as a file. macOS offers many pictures as TIFF only,
/// which no model takes, so those become PNG.
fn pasted_image(image: gpui::Image) -> File {
    use gpui::ImageFormat;
    let png = matches!(image.format, ImageFormat::Tiff | ImageFormat::Bmp)
        .then(|| as_png(&image.bytes))
        .flatten();
    let (media_type, bytes) = match png {
        Some(png) => ("image/png", png),
        None => (image.format.mime_type(), image.bytes),
    };
    let extension = media_type.rsplit('/').next().unwrap_or("png");
    let extension = extension.trim_end_matches("+xml");
    File::from_bytes(format!("pasted-image.{extension}"), media_type.to_owned(), bytes.into())
}

fn as_png(bytes: &[u8]) -> Option<Vec<u8>> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let decoded = image::load_from_memory(bytes)
        .inspect_err(|error| log::warn!("pasted picture: {error}"))
        .ok()?;
    let mut out = Vec::new();
    decoded
        .write_with_encoder(PngEncoder::new_with_quality(
            &mut out,
            CompressionType::Fast,
            FilterType::Adaptive,
        ))
        .inspect_err(|error| log::warn!("pasted picture: {error}"))
        .ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tiff_on_the_clipboard_becomes_a_png() {
        let picture = image::DynamicImage::new_rgba8(3, 2);
        let mut tiff = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut tiff, image::ImageFormat::Tiff).unwrap();
        let tiff = gpui::Image::from_bytes(gpui::ImageFormat::Tiff, tiff.into_inner());
        let file = pasted_image(tiff);
        assert_eq!((file.name().as_str(), file.type_().as_str()), ("pasted-image.png", "image/png"));
        let bytes = file.read().unwrap();
        assert_eq!(image::guess_format(&bytes).unwrap(), image::ImageFormat::Png);
        assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 3);
    }

    #[test]
    fn a_png_on_the_clipboard_keeps_its_bytes() {
        let png = gpui::Image::from_bytes(gpui::ImageFormat::Png, vec![1, 2, 3]);
        assert_eq!(pasted_image(png).read().unwrap(), [1, 2, 3]);
    }
}

/// A file named `name` holding `bytes` of `media_type`.
pub(crate) fn file_from_bytes(name: &str, media_type: &str, bytes: Vec<u8>) -> Option<File> {
    Some(File::from_bytes(name.to_owned(), media_type.to_owned(), bytes.into()))
}

/// The contents of `blob` as a file named `name`.
pub(crate) fn blob_file(blob: &Blob, name: &str) -> Option<File> {
    file_from_bytes(name, &blob.type_(), blob.bytes().to_vec())
}
