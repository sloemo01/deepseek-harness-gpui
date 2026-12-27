//! What kind of picture a file is, and the form in which a model takes it.

use gpui::{AppContext as _, AsyncApp};
use image::RgbaImage;

use crate::platform::{Blob, File};

use super::{attachments, image_tools, image_viewer, photo};

/// Files larger than this are not read as a picture of another kind.
const LIMIT: f64 = 400.0 * 1024.0 * 1024.0;
/// Longest edge of a converted picture. The Host stores no longer one.
pub(crate) const EDGE: u32 = 8192;
/// The size from which a lossless copy becomes a JPEG.
const LARGE: usize = 24 * 1024 * 1024;

/// How many bytes [`of`] needs from the start of a file.
pub(crate) const HEAD: usize = 32;

/// The media type that the ending of `name` stands for.
pub(crate) fn of_name(name: &str) -> Option<&'static str> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    Some(match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "png" | "apng" => "image/png",
        "jpg" | "jpeg" | "jpe" | "jfif" | "jif" | "pjpeg" | "pjp" | "mpo" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" | "dib" => "image/bmp",
        "ico" | "cur" => "image/x-icon",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "heic" | "heics" | "heif" | "heifs" | "hif" | "avci" => "image/heic",
        "jxl" => "image/jxl",
        "jp2" | "j2k" | "j2c" | "jpc" | "jpf" | "jpx" => "image/jp2",
        "tif" | "tiff" => "image/tiff",
        "psd" | "psb" => "image/vnd.adobe.photoshop",
        "icns" => "image/icns",
        "tga" => "image/x-tga",
        "dds" => "image/vnd-ms.dds",
        "exr" => "image/x-exr",
        "hdr" => "image/vnd.radiance",
        "qoi" => "image/qoi",
        "pbm" | "pgm" | "ppm" | "pnm" | "pam" => "image/x-portable-anymap",
        "dng" | "cr2" | "cr3" | "crw" | "nef" | "nrw" | "arw" | "srf" | "sr2" | "raf" | "orf"
        | "rw2" | "pef" | "srw" | "erf" | "3fr" | "fff" | "iiq" | "rwl" | "mrw" | "dcr" => {
            "image/x-raw"
        }
        _ => return None,
    })
}

/// The media type that the first bytes of a file stand for.
fn of_head(head: &[u8]) -> Option<&'static str> {
    let at = |from: usize, bytes: &[u8]| head.get(from..from + bytes.len()) == Some(bytes);
    if at(0, b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if at(0, b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
        Some("image/gif")
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        Some("image/webp")
    } else if at(4, b"ftyp") {
        match head.get(8..12)? {
            b"avif" | b"avis" => Some("image/avif"),
            b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" | b"mif1" | b"msf1" => {
                Some("image/heic")
            }
            _ => None,
        }
    } else if at(0, b"\xff\x0a") || at(0, b"\0\0\0\x0cJXL \r\n\x87\n") {
        Some("image/jxl")
    } else if at(0, b"\0\0\0\x0cjP  \r\n\x87\n") || at(0, b"\xff\x4f\xff\x51") {
        Some("image/jp2")
    } else if at(0, b"II*\0") || at(0, b"MM\0*") {
        Some("image/tiff")
    } else if at(0, b"8BPS") {
        Some("image/vnd.adobe.photoshop")
    } else {
        None
    }
}

/// The media type of the picture `name` that starts with `head`, `None` for
/// other files. The contents decide over the name, except between kinds of
/// file that start alike.
pub(crate) fn of(name: &str, head: &[u8]) -> Option<&'static str> {
    let named = of_name(name);
    let found = of_head(head);
    match (named, found) {
        (_, Some(found)) if attachments::is_image(found) => Some(found),
        // A RAW photo starts like a TIFF.
        (Some(named), Some(_)) if !attachments::is_image(named) => Some(named),
        (_, Some(found)) => Some(found),
        (named, None) => named,
    }
}

/// Whether a model takes `media` only after [`converted`]. The text of an SVG
/// says more than its pixels, so that stays a file.
pub(super) fn foreign(media: &str) -> bool {
    media.starts_with("image/") && media != "image/svg+xml" && !attachments::is_image(media)
}

/// `file` as a picture that models take, `None` when it can't be read.
async fn converted(file: &File, cx: &AsyncApp) -> Option<File> {
    if file.size() > LIMIT {
        return None;
    }
    let (picture, _) = photo::read(&Blob::from(file.clone()), EDGE as f32).await?;
    // Formats for photos are lossy themselves, or far too large otherwise.
    let photo = matches!(
        file.type_().as_str(),
        "image/avif" | "image/heic" | "image/jxl" | "image/jp2" | "image/x-raw"
    );
    let encoded = cx.background_spawn(async move {
        let size = picture.size(0);
        let mut pixels = picture.as_bytes(0)?.to_vec();
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        encoded(RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, pixels)?, photo)
    });
    let (bytes, media) = encoded.await?;
    let name = image_viewer::renamed(&image_tools::file_name(&file.name()), media);
    crate::platform::file_from_bytes(&name, media, bytes)
}

fn encoded(picture: RgbaImage, photo: bool) -> Option<(Vec<u8>, &'static str)> {
    let opaque = picture.pixels().all(|pixel| pixel.0[3] == u8::MAX);
    if opaque && photo {
        return Some((image_tools::jpeg(&picture)?, "image/jpeg"));
    }
    let small = opaque.then(|| picture.clone());
    let png = image_tools::png(picture)?;
    match small {
        Some(picture) if png.len() > LARGE => Some((image_tools::jpeg(&picture)?, "image/jpeg")),
        _ => Some((png, "image/png")),
    }
}

/// `files` with the pictures among them in a form models take. A picture that
/// can't be read stays the file it is.
pub(super) async fn for_model(files: Vec<File>, cx: &AsyncApp) -> Vec<File> {
    let mut taken = Vec::with_capacity(files.len());
    for file in files {
        let file = crate::platform::identified(file).await;
        let picture = if foreign(&file.type_()) { converted(&file, cx).await } else { None };
        taken.push(picture.unwrap_or(file));
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contents_decide_what_a_picture_is() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
        let heic = b"\0\0\0\x24ftypheic\0\0\0\0";
        assert_eq!(of("a.jpeg", b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(of("a.jpeg", png), Some("image/png"));
        assert_eq!(of("a.JPEG", heic), Some("image/heic"));
        assert_eq!(of("photo", png), Some("image/png"));
        assert_eq!(of("a.nef", b"MM\0*\0\0\0\x08"), Some("image/x-raw"));
        assert_eq!(of("a.jpg", b"II*\0\x08\0\0\0"), Some("image/tiff"));
        assert_eq!(of("a.mp4", b"\0\0\0\x20ftypisom"), None);
        assert_eq!(of("notes.txt", b"BM is short"), None);
        assert_eq!(of("a.bmp", b""), Some("image/bmp"));
    }

    #[test]
    fn only_pixels_of_other_kinds_are_converted() {
        assert!(foreign("image/heic") && foreign("image/tiff"));
        assert!(!foreign("image/jpeg") && !foreign("image/svg+xml") && !foreign("text/plain"));
    }

    #[test]
    fn a_picture_with_gaps_keeps_them() {
        let mut picture = RgbaImage::from_pixel(4, 4, image::Rgba([9, 9, 9, 255]));
        assert_eq!(encoded(picture.clone(), true).unwrap().1, "image/jpeg");
        assert_eq!(encoded(picture.clone(), false).unwrap().1, "image/png");
        picture.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        assert_eq!(encoded(picture, true).unwrap().1, "image/png");
    }
}
