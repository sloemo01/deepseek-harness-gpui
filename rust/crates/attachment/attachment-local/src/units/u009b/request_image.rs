//! Deterministic image versions for model requests, cached below the store root.

use std::path::{Path, PathBuf};

use dsh_attachment_attachment::units::u009a::error::AttachmentError as CanonicalError;
use dsh_attachment_attachment::units::u009a::types::{
    ImageRequestTarget, ImageVariantId, RequestImageAttachment, RequestImageDepth,
    RequestImageSpace, StoredImageAttachment,
};
use dsh_prelude::bytes::Bytes;

use super::canonical_store::{canonical_error, canonical_media_type};
use super::config::RequestImageResizePolicy;
use super::{
    DetectedImage, EncodingOutcome, IMAGE_ENCODING_QUALITIES, ImageMediaType,
    REQUEST_IMAGE_TRANSFORM_VERSION, decode_upright, detect_image, encode_first_within_limit, sha256_hex,
};

/// Fixed lossy-WebP effort shared by every request-image encoding.
const WEBP_ENCODING_EFFORT: u8 = 0;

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
    policy: RequestImageResizePolicy,
) -> Result<Vec<u8>, CanonicalError> {
    let source = (detected.width, detected.height);
    let (decoded, _) = decode_upright(data, detected.media_type.format()).map_err(|error| {
        CanonicalError::new(
            format!("The image could not be decoded: {error}"),
            "ATTACHMENT_READ_FAILED",
        )
    })?;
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
        let divisor = (bytes as f64 / (policy.byte_headroom * target.max_image_bytes as f64))
            .sqrt()
            .max(policy.min_shrink_factor);
        let next = ((f64::from(edge) / divisor).floor() as u32).clamp(1, edge - 1);
        size = long_edge(source, next);
    }
}

/// Complete deterministic identity input of one request transform, in the
/// oracle's JSON key order and number spelling so equal inputs keep equal
/// cache identities across the two hosts.
fn variant_descriptor(
    id: &str,
    target: ImageRequestTarget,
    policy: RequestImageResizePolicy,
) -> String {
    let qualities = IMAGE_ENCODING_QUALITIES
        .iter()
        .map(|quality| quality.to_string())
        .collect::<Vec<_>>()
        .join(",");
    format!(
        concat!(
            r#"{{"transformVersion":"{}","attachmentId":"{}","targetWidth":{},"targetHeight":{},"#,
            r#""maxImageBytes":{},"imageTargetBytes":{},"#,
            r#""resize":{{"minShrinkFactor":{},"byteHeadroom":{}}},"#,
            r#""encoding":{{"webpQualities":[{}],"webpEffort":{},"jpegQualities":[{}],"#,
            r#""order":["alpha:webp","opaque:jpeg"],"colourspace":"srgb"}}}}"#,
        ),
        REQUEST_IMAGE_TRANSFORM_VERSION,
        id,
        target.width,
        target.height,
        target.max_image_bytes,
        target.image_target_bytes,
        policy.min_shrink_factor,
        policy.byte_headroom,
        qualities,
        WEBP_ENCODING_EFFORT,
        qualities,
    )
}

fn variant_digest(id: &str, target: ImageRequestTarget, policy: RequestImageResizePolicy) -> String {
    sha256_hex(variant_descriptor(id, target, policy).as_bytes())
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
    policy: RequestImageResizePolicy,
) -> Result<RequestImageAttachment, CanonicalError> {
    validate(target)?;
    let StoredImageAttachment { reference, data } = stored;
    let digest = variant_digest(reference.attachment_id.as_str(), target, policy);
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
        let created = create(&data, source, target, policy)?;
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

    #[test]
    fn variant_descriptor_matches_the_oracle_json_order() {
        let target = ImageRequestTarget {
            width: 400,
            height: 400,
            max_image_bytes: 10_000_000,
            image_target_bytes: 9_500_000,
        };
        let descriptor = variant_descriptor("sha256:abc", target, RequestImageResizePolicy::default());
        assert_eq!(
            descriptor,
            concat!(
                r#"{"transformVersion":"request-image-v7","attachmentId":"sha256:abc","#,
                r#""targetWidth":400,"targetHeight":400,"maxImageBytes":10000000,"#,
                r#""imageTargetBytes":9500000,"resize":{"minShrinkFactor":1.1,"byteHeadroom":0.95},"#,
                r#""encoding":{"webpQualities":[85,75,60],"webpEffort":0,"jpegQualities":[85,75,60],"#,
                r#""order":["alpha:webp","opaque:jpeg"],"colourspace":"srgb"}}"#,
            )
        );
        assert_eq!(
            variant_digest("sha256:abc", target, RequestImageResizePolicy::default()),
            sha256_hex(descriptor.as_bytes())
        );
        let resized = variant_digest(
            "sha256:abc",
            target,
            RequestImageResizePolicy {
                min_shrink_factor: 1.5,
                byte_headroom: 0.5,
            },
        );
        assert_ne!(resized, variant_digest("sha256:abc", target, RequestImageResizePolicy::default()));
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
