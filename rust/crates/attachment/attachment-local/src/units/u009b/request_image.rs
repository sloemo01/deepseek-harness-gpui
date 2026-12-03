//! Deterministic image versions for model requests, cached below the store root.

use std::path::{Path, PathBuf};

use dsh_attachment_attachment::units::u009a::error::AttachmentError as CanonicalError;
use dsh_attachment_attachment::units::u009a::types::{
    ImageRequestTarget, ImageVariantId, RequestImageAttachment, RequestImageDepth,
    RequestImageSpace, StoredImageAttachment,
};
use dsh_prelude::bytes::Bytes;

use super::canonical_store::{canonical_error, canonical_media_type};
use super::{
    DetectedImage, EncodingOutcome, ImageMediaType, REQUEST_IMAGE_TRANSFORM_VERSION, detect_image,
    encode_first_within_limit, sha256_hex,
};

/// Minimum divisor of the long edge after an oversized encoding.
const MIN_SHRINK_FACTOR: f64 = 1.1;
/// Fraction of the hard byte limit that the next size aims for.
const BYTE_HEADROOM: f64 = 0.95;

fn invalid(name: &str) -> CanonicalError {
    CanonicalError::new(
        format!("Image request {name} must be a positive integer."),
        "INVALID_ATTACHMENT_REF",
    )
}

fn validate(target: ImageRequestTarget) -> Result<(), CanonicalError> {
    for (name, value) in [
        ("width", u64::from(target.width)),
        ("height", u64::from(target.height)),
        ("maxImageBytes", target.max_image_bytes),
        ("imageTargetBytes", target.image_target_bytes),
    ] {
        if value == 0 {
            return Err(invalid(name));
        }
    }
    if target.image_target_bytes > target.max_image_bytes {
        return Err(CanonicalError::new(
            "Image request imageTargetBytes must not exceed maxImageBytes.",
            "INVALID_ATTACHMENT_REF",
        ));
    }
    Ok(())
}

/// Dimensions whose long edge is at most `edge`, never enlarged.
fn long_edge((width, height): (u32, u32), edge: u32) -> (u32, u32) {
    if edge >= width.max(height) {
        return (width, height);
    }
    let short = |short: u32, long: u32| {
        ((f64::from(edge) * f64::from(short) / f64::from(long)).round() as u32).max(1)
    };
    if width >= height {
        (edge, short(height, width))
    } else {
        (short(width, height), edge)
    }
}

/// Largest dimensions with the source's shape inside `target`.
fn fit(source: (u32, u32), target: ImageRequestTarget) -> (u32, u32) {
    let scale = (f64::from(target.width) / f64::from(source.0))
        .min(f64::from(target.height) / f64::from(source.1))
        .min(1.0);
    let side = |length: u32| ((f64::from(length) * scale).floor() as u32).max(1);
    (side(source.0), side(source.1))
}

fn create(
    data: &[u8],
    detected: DetectedImage,
    target: ImageRequestTarget,
) -> Result<Vec<u8>, CanonicalError> {
    let source = (detected.width, detected.height);
    let decoded = image::load_from_memory_with_format(data, detected.media_type.format()).map_err(
        |error| {
            CanonicalError::new(
                format!("The image could not be decoded: {error}"),
                "ATTACHMENT_READ_FAILED",
            )
        },
    )?;
    let media_type = if detected.has_alpha {
        ImageMediaType::Webp
    } else {
        ImageMediaType::Jpeg
    };
    let mut size = fit(source, target);
    loop {
        let resized = if size == source {
            decoded.clone()
        } else {
            decoded.resize_exact(size.0, size.1, image::imageops::FilterType::Lanczos3)
        };
        let target_bytes = usize::try_from(target.image_target_bytes).unwrap_or(usize::MAX);
        let encoded = match encode_first_within_limit(&resized, media_type, target_bytes)
            .map_err(canonical_error)?
        {
            EncodingOutcome::Fits(image) | EncodingOutcome::Exhausted { smallest: image } => image,
        };
        let bytes = encoded.data.len() as u64;
        if bytes <= target.max_image_bytes {
            return Ok(encoded.data);
        }
        let edge = size.0.max(size.1);
        if edge == 1 {
            return Err(CanonicalError::new(
                format!(
                    "Image still exceeds the {}-byte request limit at 1x1 pixels. Increase the image byte limit.",
                    target.max_image_bytes
                ),
                "IMAGE_REQUEST_TOO_LARGE",
            ));
        }
        let divisor = (bytes as f64 / (BYTE_HEADROOM * target.max_image_bytes as f64))
            .sqrt()
            .max(MIN_SHRINK_FACTOR);
        let next = ((f64::from(edge) / divisor).floor() as u32).clamp(1, edge - 1);
        size = long_edge(source, next);
    }
}

fn variant_digest(id: &str, target: ImageRequestTarget) -> String {
    sha256_hex(
        format!(
            "{REQUEST_IMAGE_TRANSFORM_VERSION}\n{id}\n{}\n{}\n{}\n{}\n{MIN_SHRINK_FACTOR}\n{BYTE_HEADROOM}",
            target.width, target.height, target.max_image_bytes, target.image_target_bytes,
        )
        .as_bytes(),
    )
}

/// A cached version that still satisfies `target`.
async fn cached(path: &Path, target: ImageRequestTarget) -> Option<(Vec<u8>, DetectedImage)> {
    let data = tokio::fs::read(path).await.ok()?;
    let detected = detect_image(&data, u64::MAX, u32::MAX).ok()?;
    (data.len() as u64 <= target.max_image_bytes
        && detected.width <= target.width
        && detected.height <= target.height)
        .then_some((data, detected))
}

async fn write_cached(path: &PathBuf, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    tokio::fs::write(&temporary, data).await?;
    let published = tokio::fs::rename(&temporary, path).await;
    if published.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    published
}

/// Generate or reuse the version of `stored` for `target`.
pub(super) async fn read(
    root: &Path,
    stored: StoredImageAttachment,
    target: ImageRequestTarget,
) -> Result<RequestImageAttachment, CanonicalError> {
    validate(target)?;
    let StoredImageAttachment { reference, data } = stored;
    let digest = variant_digest(reference.attachment_id.as_str(), target);
    let path = root.join("request-images").join(&digest[..2]).join(&digest);
    let source = detect_image(&data, u64::MAX, u32::MAX).map_err(canonical_error)?;
    let unchanged = target.width >= source.width
        && target.height >= source.height
        && data.len() as u64 <= target.image_target_bytes;
    let (data, detected) = if unchanged {
        (data, source)
    } else if let Some((data, detected)) = cached(&path, target).await {
        (Bytes::from(data), detected)
    } else {
        let created = create(&data, source, target)?;
        let detected = detect_image(&created, u64::MAX, u32::MAX).map_err(canonical_error)?;
        write_cached(&path, &created).await.map_err(|error| {
            CanonicalError::new(
                format!("Unable to store the request image: {error}"),
                "ATTACHMENT_WRITE_FAILED",
            )
        })?;
        (Bytes::from(created), detected)
    };
    Ok(RequestImageAttachment {
        variant_id: ImageVariantId::new(format!("sha256:{digest}"))
            .expect("a digest identity is never empty"),
        attachment: reference,
        bytes: data.len() as u64,
        data,
        media_type: canonical_media_type(detected.media_type),
        width: detected.width,
        height: detected.height,
        depth: RequestImageDepth::Uchar,
        space: RequestImageSpace::Srgb,
        has_alpha: detected.has_alpha,
    })
}

#[cfg(test)]
mod tests {
    use dsh_attachment_attachment::units::u009a::store::AttachmentStore;
    use dsh_attachment_attachment::units::u009a::types::{
        ImageMediaType as MediaType, SaveImageAttachment,
    };

    use super::super::canonical_store::LocalAttachmentStore;
    use super::*;

    fn png(width: u32, height: u32) -> Bytes {
        let image = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x * 7) as u8, (y * 13) as u8, (x * y) as u8])
        });
        let mut data = std::io::Cursor::new(Vec::new());
        image.write_to(&mut data, image::ImageFormat::Png).unwrap();
        data.into_inner().into()
    }

    #[tokio::test]
    async fn request_images_fit_their_target_and_repeat_exactly() {
        let home = std::env::temp_dir().join(format!("dsh-request-image-{}", uuid::Uuid::new_v4()));
        let store = LocalAttachmentStore::open(&home);
        let reference = store
            .save_image(SaveImageAttachment {
                data: png(400, 200),
                media_type: MediaType::Png,
                name: None,
            })
            .await
            .unwrap();
        let roomy = ImageRequestTarget {
            width: 4000,
            height: 4000,
            max_image_bytes: 10_000_000,
            image_target_bytes: 10_000_000,
        };
        let same = store.read_image_request(&reference, roomy).await.unwrap();
        assert_eq!(
            (same.width, same.height, same.bytes),
            (400, 200, reference.bytes)
        );

        let small = ImageRequestTarget {
            width: 100,
            height: 100,
            ..roomy
        };
        let first = store.read_image_request(&reference, small).await.unwrap();
        assert_eq!((first.width, first.height), (100, 50));
        let second = store.read_image_request(&reference, small).await.unwrap();
        assert_eq!(first.data, second.data);
        assert_eq!(first.variant_id, second.variant_id);

        let tight = ImageRequestTarget {
            max_image_bytes: 2_000,
            image_target_bytes: 2_000,
            ..roomy
        };
        let squeezed = store.read_image_request(&reference, tight).await.unwrap();
        assert!(squeezed.bytes <= 2_000);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
