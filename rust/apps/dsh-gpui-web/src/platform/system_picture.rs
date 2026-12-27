//! Pictures that only macOS reads, such as HEIC, JPEG XL, Photoshop and RAW
//! files, through ImageIO.

use core_foundation::{
    base::{CFType, TCFType},
    boolean::CFBoolean,
    data::CFData,
    dictionary::{CFDictionary, CFDictionaryRef},
    number::CFNumber,
    string::{CFString, CFStringRef},
};
use core_graphics::{
    base::{kCGBitmapByteOrderDefault, kCGImageAlphaPremultipliedLast},
    color_space::{CGColorSpace, kCGColorSpaceSRGB},
    context::CGContext,
    geometry::{CGPoint, CGRect, CGSize},
    image::CGImage,
    sys::CGImageRef,
};
use foreign_types::ForeignType as _;
use image::RgbaImage;

/// `CGImageSourceRef`, a Core Foundation object.
type Source = core_foundation::base::CFTypeRef;

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: CFStringRef;
    static kCGImageSourceCreateThumbnailWithTransform: CFStringRef;
    static kCGImageSourceThumbnailMaxPixelSize: CFStringRef;
    static kCGImagePropertyPixelWidth: CFStringRef;
    fn CGImageSourceCreateWithData(data: core_foundation::data::CFDataRef, options: CFDictionaryRef) -> Source;
    fn CGImageSourceGetCount(source: Source) -> usize;
    fn CGImageSourceGetType(source: Source) -> CFStringRef;
    fn CGImageSourceGetPrimaryImageIndex(source: Source) -> usize;
    fn CGImageSourceCopyPropertiesAtIndex(source: Source, index: usize, options: CFDictionaryRef) -> CFDictionaryRef;
    fn CGImageSourceCreateThumbnailAtIndex(source: Source, index: usize, options: CFDictionaryRef) -> CGImageRef;
}

/// The upright picture in `bytes`, with no side longer than `edge`.
pub(crate) fn system_picture(bytes: &[u8], edge: u32) -> Option<RgbaImage> {
    let data = CFData::from_buffer(bytes);
    // SAFETY: `data` is a valid object; the result follows the create rule.
    let source = unsafe {
        let source = CGImageSourceCreateWithData(data.as_concrete_TypeRef(), std::ptr::null());
        if source.is_null() {
            return None;
        }
        CFType::wrap_under_create_rule(source)
    };
    let picture = reduced(&source, main_picture(&source)?, edge)?;
    drawn(&picture)
}

/// The index of the picture to show: the largest of an icon's, else the one
/// the file names as its main one.
fn main_picture(source: &CFType) -> Option<usize> {
    // SAFETY: `source` is a valid image source; the type follows the get rule.
    let (count, kind, main) = unsafe {
        let source = source.as_CFTypeRef();
        let kind = CGImageSourceGetType(source);
        if kind.is_null() {
            return None;
        }
        let kind = CFString::wrap_under_get_rule(kind).to_string();
        (CGImageSourceGetCount(source), kind, CGImageSourceGetPrimaryImageIndex(source))
    };
    if count == 0 || kind == "com.adobe.pdf" {
        return None;
    }
    if !matches!(kind.as_str(), "com.microsoft.ico" | "com.microsoft.cur" | "com.apple.icns") {
        return Some(main.min(count - 1));
    }
    (0..count).max_by_key(|index| width(source, *index))
}

fn width(source: &CFType, index: usize) -> i64 {
    // SAFETY: `index` is below the source's count; the properties follow the
    // create rule and the key is a constant of the framework.
    unsafe {
        let found = CGImageSourceCopyPropertiesAtIndex(source.as_CFTypeRef(), index, std::ptr::null());
        if found.is_null() {
            return 0;
        }
        let found = CFDictionary::<CFString, CFType>::wrap_under_create_rule(found);
        let key = CFString::wrap_under_get_rule(kCGImagePropertyPixelWidth);
        let width = found.find(&key).and_then(|width| width.downcast::<CFNumber>());
        width.and_then(|width| width.to_i64()).unwrap_or(0)
    }
}

fn reduced(source: &CFType, index: usize, edge: u32) -> Option<CGImage> {
    // SAFETY: the keys are constants of the framework, and the picture follows
    // the create rule.
    unsafe {
        let key = |key| CFString::wrap_under_get_rule(key);
        let options = CFDictionary::from_CFType_pairs(&[
            (key(kCGImageSourceCreateThumbnailFromImageAlways), CFBoolean::true_value().as_CFType()),
            (key(kCGImageSourceCreateThumbnailWithTransform), CFBoolean::true_value().as_CFType()),
            (key(kCGImageSourceThumbnailMaxPixelSize), CFNumber::from(edge as i32).as_CFType()),
        ]);
        let picture =
            CGImageSourceCreateThumbnailAtIndex(source.as_CFTypeRef(), index, options.as_concrete_TypeRef());
        (!picture.is_null()).then(|| CGImage::from_ptr(picture))
    }
}

/// The pixels of `picture` in sRGB.
fn drawn(picture: &CGImage) -> Option<RgbaImage> {
    let (width, height) = (picture.width(), picture.height());
    if width == 0 || height == 0 {
        return None;
    }
    // SAFETY: the name is a constant of the framework.
    let space = CGColorSpace::create_with_name(unsafe { kCGColorSpaceSRGB })?;
    let info = kCGImageAlphaPremultipliedLast | kCGBitmapByteOrderDefault;
    let mut context = CGContext::create_bitmap_context(None, width, height, 8, width * 4, &space, info);
    let whole = CGRect::new(&CGPoint::new(0.0, 0.0), &CGSize::new(width as f64, height as f64));
    context.draw_image(whole, picture);
    let mut pixels = context.data().to_vec();
    for pixel in pixels.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        if alpha != 0 && alpha != 255 {
            for part in &mut pixel[..3] {
                *part = ((u32::from(*part) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    RgbaImage::from_raw(width as u32, height as u32, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::process::Command;

    /// A picture that is red above and blue below, written by the system as
    /// `kind`.
    fn written(directory: &Path, kind: &str) -> Vec<u8> {
        let source = directory.join("source.png");
        let picture = RgbaImage::from_fn(64, 32, |_, y| {
            image::Rgba(if y < 16 { [255, 0, 0, 255] } else { [0, 0, 255, 255] })
        });
        picture.save(&source).unwrap();
        let target = directory.join(format!("picture.{kind}"));
        let written = Command::new("/usr/bin/sips")
            .args(["-s", "format", kind])
            .arg(&source)
            .arg("--out")
            .arg(&target)
            .output()
            .unwrap();
        assert!(written.status.success(), "{kind}");
        std::fs::read(target).unwrap()
    }

    #[test]
    fn pictures_only_the_system_reads_are_upright_and_keep_their_colors() {
        let directory = std::env::temp_dir().join(format!("dsh-pictures-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        for kind in ["heic", "avif", "jp2", "psd", "tiff", "exr", "bmp"] {
            let bytes = written(&directory, kind);
            let picture = system_picture(&bytes, 8192).unwrap_or_else(|| panic!("{kind}"));
            assert_eq!(picture.dimensions(), (64, 32), "{kind}");
            let (above, below) = (picture.get_pixel(32, 4), picture.get_pixel(32, 28));
            assert!(above[0] > 200 && above[2] < 60 && above[3] == 255, "{kind}: {above:?}");
            assert!(below[2] > 200 && below[0] < 60, "{kind}: {below:?}");
            assert_eq!(system_picture(&bytes, 16).unwrap().dimensions(), (16, 8), "{kind}");
        }
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn other_contents_are_no_picture() {
        assert!(system_picture(b"", 8192).is_none());
        assert!(system_picture(b"some words", 8192).is_none());
    }
}
