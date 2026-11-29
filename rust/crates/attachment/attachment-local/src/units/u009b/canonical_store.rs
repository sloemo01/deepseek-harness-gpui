//! Canonical content-addressed local attachment store.
//!
//! This module implements the canonical `u009a` [`AttachmentStore`] service
//! contract over the local filesystem exactly as
//! `packages/attachment/attachment-local/src/index.ts` does: admission-time
//! normalization under a bounded compression limiter, content addressing by
//! `sha256:<hex>` attachment identity, immutable objects below
//! `<root>/objects/<shard>/<digest>`, and digest/byte/shape verification on
//! every read. The normalization and detection primitives are the ported
//! helpers in [`super`]; this module owns the canonical typed service the
//! command plane consumes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use dsh_attachment_attachment::units::u009a::error::AttachmentError as CanonicalError;
use dsh_attachment_attachment::units::u009a::store::AttachmentStore;
use dsh_attachment_attachment::units::u009a::types::{
    FileAttachmentRef, ImageAttachmentLimits, ImageAttachmentRef, ImageDimensions, ImageMediaType,
    SaveFileAttachment, SaveFileStreamAttachment, SaveImageAttachment, StoredImageAttachment,
};
use dsh_prelude::async_trait;
use dsh_prelude::bytes::Bytes;
use dsh_prelude::futures::StreamExt;
use dsh_prelude::futures::stream::BoxStream;

use super::{
    CompressionLimiter, DEFAULT_IMAGE_COMPRESSION_CONCURRENCY, DEFAULT_MAX_IMAGE_BYTES,
    DEFAULT_MAX_IMAGE_DIMENSION, DEFAULT_MAX_IMAGE_PIXELS, DEFAULT_MAX_IMAGES_PER_MESSAGE,
    DEFAULT_MAX_MESSAGE_IMAGE_BYTES, DetectedImage, NormalizationPolicy, detect_image,
    normalize_image, sha256_hex,
};

fn canonical_error(error: super::AttachmentError) -> CanonicalError {
    // The legacy helpers report admission/write/read failures through their own
    // error type; the canonical taxonomy carries the same stable codes, so the
    // conversion preserves whichever recognized code the helper raised and
    // falls back to the matching storage class otherwise.
    let code: &'static str = match error.code {
        "IMAGE_ADMISSION_FAILED" => "INVALID_IMAGE",
        "ATTACHMENT_WRITE_FAILED" => "ATTACHMENT_WRITE_FAILED",
        "ATTACHMENT_READ_FAILED" => "ATTACHMENT_READ_FAILED",
        other => match other {
            "TOO_MANY_IMAGES"
            | "IMAGES_TOO_LARGE"
            | "UNSUPPORTED_IMAGE_TYPE"
            | "INVALID_IMAGE_BASE64"
            | "INVALID_IMAGE"
            | "IMAGE_TYPE_MISMATCH"
            | "IMAGE_TOO_LARGE"
            | "IMAGE_TOO_MANY_PIXELS"
            | "IMAGE_DIMENSION_TOO_LARGE"
            | "INVALID_FILE_BASE64"
            | "INVALID_ATTACHMENT_REF"
            | "ATTACHMENT_CORRUPT"
            | "ATTACHMENT_NOT_FOUND"
            | "ATTACHMENT_PROJECTION_UNSUPPORTED"
            | "IMAGE_REQUEST_TOO_LARGE"
            | "ATTACHMENT_FILES_UNSUPPORTED" => other,
            _ => "ATTACHMENT_WRITE_FAILED",
        },
    };
    CanonicalError::new(error.message, code)
}

fn canonical_media_type(media_type: super::ImageMediaType) -> ImageMediaType {
    match media_type {
        super::ImageMediaType::Png => ImageMediaType::Png,
        super::ImageMediaType::Jpeg => ImageMediaType::Jpeg,
        super::ImageMediaType::Webp => ImageMediaType::WebP,
        super::ImageMediaType::Gif => ImageMediaType::Gif,
    }
}

fn legacy_media_type(media_type: ImageMediaType) -> super::ImageMediaType {
    match media_type {
        ImageMediaType::Png => super::ImageMediaType::Png,
        ImageMediaType::Jpeg => super::ImageMediaType::Jpeg,
        ImageMediaType::WebP => super::ImageMediaType::Webp,
        ImageMediaType::Gif => super::ImageMediaType::Gif,
    }
}

/// Digest identity embedded in every content-addressed attachment id.
fn attachment_digest(reference_id: &str) -> Result<&str, CanonicalError> {
    let hex = reference_id.strip_prefix("sha256:");
    match hex {
        Some(hex) if hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) => Ok(hex),
        _ => Err(CanonicalError::new(
            "Attachment reference is invalid.",
            "INVALID_ATTACHMENT_REF",
        )),
    }
}

fn object_path(root: &Path, sha256: &str) -> PathBuf {
    root.join("objects").join(&sha256[..2]).join(sha256)
}

/// Publish bytes as an immutable content-addressed object below `root`: a
/// temporary sibling plus rename so readers never observe a partial object,
/// with deduplication by digest when the object already exists.
async fn publish_object(root: &Path, sha256: &str, data: &[u8]) -> Result<(), CanonicalError> {
    let path = object_path(root, sha256);
    if tokio::fs::metadata(&path).await.is_ok() {
        return Ok(());
    }
    let parent = path.parent().expect("object path has shard parent");
    tokio::fs::create_dir_all(parent).await.map_err(|error| {
        CanonicalError::new(
            format!("unable to create attachment object directory: {error}"),
            "ATTACHMENT_WRITE_FAILED",
        )
    })?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temporary = parent.join(format!(".{sha256}.tmp-{nonce}"));
    tokio::fs::write(&temporary, data).await.map_err(|error| {
        CanonicalError::new(
            format!("unable to write attachment object: {error}"),
            "ATTACHMENT_WRITE_FAILED",
        )
    })?;
    match tokio::fs::rename(&temporary, &path).await {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = tokio::fs::remove_file(&temporary).await;
            if tokio::fs::metadata(&path).await.is_ok() {
                Ok(())
            } else {
                Err(CanonicalError::new(
                    format!("unable to publish attachment object: {error}"),
                    "ATTACHMENT_WRITE_FAILED",
                ))
            }
        }
    }
}

/// Strip local path information and control characters from one display name,
/// exactly as the oracle's `displayName`.
fn display_name(value: Option<&str>) -> Option<String> {
    let value = value?;
    let leaf = value
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(value)
        .chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(255)
        .collect::<String>();
    if leaf.is_empty() { None } else { Some(leaf) }
}

/// Final path component for one verbatim file, falling back to `attachment`.
fn file_leaf_name(value: Option<&str>) -> String {
    display_name(value).unwrap_or_else(|| "attachment".into())
}

/// Persistent content-addressed local attachment store. Instances are cheap
/// clones over shared immutable configuration; all mutable concurrency state
/// lives in the compression limiter's semaphore.
#[derive(Clone)]
pub struct LocalAttachmentStore {
    root: PathBuf,
    limits: ImageAttachmentLimits,
    policy: NormalizationPolicy,
    compression: CompressionLimiter,
}

impl LocalAttachmentStore {
    /// Open the store below `<dsh_home>/attachments/v1` with the oracle's
    /// default deployment limits.
    pub fn open(dsh_home: &Path) -> Self {
        Self::with_limits(dsh_home, default_image_limits())
    }

    /// Open the store with explicit admission limits and default normalization.
    pub fn with_limits(dsh_home: &Path, limits: ImageAttachmentLimits) -> Self {
        Self::with_policy(
            dsh_home,
            limits,
            NormalizationPolicy::default(),
            DEFAULT_IMAGE_COMPRESSION_CONCURRENCY,
        )
    }

    /// Open the store with the complete oracle deployment policy.
    pub fn with_policy(
        dsh_home: &Path,
        limits: ImageAttachmentLimits,
        policy: NormalizationPolicy,
        compression_concurrency: usize,
    ) -> Self {
        Self {
            root: dsh_home.join("attachments").join("v1"),
            limits,
            policy,
            compression: CompressionLimiter::new(compression_concurrency),
        }
    }

    /// The absolute versioned storage root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Decode, normalize, and digest one submitted image without touching
    /// storage, exactly as the oracle's `prepareImageFile`.
    fn prepare(
        input: &SaveImageAttachment,
        limits: &ImageAttachmentLimits,
        policy: NormalizationPolicy,
    ) -> Result<(Vec<u8>, ImageAttachmentRef), CanonicalError> {
        if input.data.len() as u64 > limits.max_image_bytes {
            return Err(CanonicalError::image_too_large());
        }
        if input.data.is_empty() {
            return Err(CanonicalError::new("Image is empty.", "INVALID_IMAGE"));
        }
        let detected = detect_image(
            &input.data,
            limits.max_image_pixels,
            limits.max_image_dimension,
        )
        .map_err(canonical_error)?;
        if detected.media_type != legacy_media_type(input.media_type) {
            return Err(CanonicalError::new(
                "Declared image type does not match its bytes.",
                "IMAGE_TYPE_MISMATCH",
            ));
        }
        let normalized = normalize_image(&input.data, detected, policy).map_err(canonical_error)?;
        let sha256 = sha256_hex(&normalized.data);
        let downscaled = detected.width != normalized.width || detected.height != normalized.height;
        let reference = ImageAttachmentRef {
            attachment_id: dsh_attachment_attachment::units::u009a::types::AttachmentId::new(
                format!("sha256:{sha256}"),
            )
            .expect("sha256 digest identity is never empty"),
            media_type: canonical_media_type(normalized.media_type),
            bytes: normalized.data.len() as u64,
            width: normalized.width,
            height: normalized.height,
            name: display_name(input.name.as_deref()),
            original_dimensions: downscaled.then_some(ImageDimensions {
                width: detected.width,
                height: detected.height,
            }),
        };
        Ok((normalized.data, reference))
    }

    fn detected_for_verify(detected: DetectedImage) -> (u32, u32) {
        (detected.width, detected.height)
    }
}

fn default_image_limits() -> ImageAttachmentLimits {
    ImageAttachmentLimits {
        max_image_bytes: DEFAULT_MAX_IMAGE_BYTES,
        max_images_per_message: DEFAULT_MAX_IMAGES_PER_MESSAGE as u32,
        max_message_image_bytes: DEFAULT_MAX_MESSAGE_IMAGE_BYTES,
        max_image_pixels: DEFAULT_MAX_IMAGE_PIXELS,
        max_image_dimension: DEFAULT_MAX_IMAGE_DIMENSION,
        media_types: vec![
            ImageMediaType::Png,
            ImageMediaType::Jpeg,
            ImageMediaType::WebP,
            ImageMediaType::Gif,
        ],
    }
}

#[async_trait]
impl AttachmentStore for LocalAttachmentStore {
    fn image_limits(&self) -> &ImageAttachmentLimits {
        &self.limits
    }

    async fn validate_image(&self, input: &SaveImageAttachment) -> Result<(), CanonicalError> {
        let input = input.clone();
        let limits = self.limits.clone();
        let policy = self.policy;
        self.compression
            .run(async move { Self::prepare(&input, &limits, policy).map(|_| ()) })
            .await
            .map_err(canonical_error)?
    }

    async fn save_image(
        &self,
        input: SaveImageAttachment,
    ) -> Result<ImageAttachmentRef, CanonicalError> {
        let limits = self.limits.clone();
        let policy = self.policy;
        let prepared_input = input.clone();
        let (data, reference) = self
            .compression
            .run(async move { Self::prepare(&prepared_input, &limits, policy) })
            .await
            .map_err(canonical_error)??;
        let sha256 = attachment_digest(reference.attachment_id.as_str())?.to_owned();
        if sha256_hex(&data) != sha256 || data.len() as u64 != reference.bytes {
            return Err(CanonicalError::new(
                "Prepared attachment bytes do not match their reference.",
                "ATTACHMENT_CORRUPT",
            ));
        }
        publish_object(&self.root, &sha256, &data).await?;
        Ok(reference)
    }

    async fn save_images(
        &self,
        inputs: Vec<SaveImageAttachment>,
    ) -> Result<Vec<ImageAttachmentRef>, CanonicalError> {
        self.validate_image_batch(&inputs)?;
        // Prepare every member before any publication so a refused batch
        // starts no writes, exactly as the oracle's saveImages.
        let mut prepared = Vec::with_capacity(inputs.len());
        for input in inputs {
            let limits = self.limits.clone();
            let policy = self.policy;
            prepared.push(
                self.compression
                    .run(async move { Self::prepare(&input, &limits, policy) })
                    .await
                    .map_err(canonical_error)??,
            );
        }
        let mut references = Vec::with_capacity(prepared.len());
        for (data, reference) in prepared {
            let sha256 = attachment_digest(reference.attachment_id.as_str())?.to_owned();
            publish_object(&self.root, &sha256, &data).await?;
            references.push(reference);
        }
        Ok(references)
    }

    async fn read_image(
        &self,
        reference: &ImageAttachmentRef,
    ) -> Result<StoredImageAttachment, CanonicalError> {
        let sha256 = attachment_digest(reference.attachment_id.as_str())?.to_owned();
        let data = tokio::fs::read(object_path(&self.root, &sha256))
            .await
            .map_err(|error| {
                CanonicalError::new(
                    format!("The image attachment is unavailable: {error}"),
                    "ATTACHMENT_READ_FAILED",
                )
            })?;
        if data.len() as u64 != reference.bytes || sha256_hex(&data) != sha256 {
            return Err(CanonicalError::new(
                "The image attachment is corrupt.",
                "ATTACHMENT_CORRUPT",
            ));
        }
        let detected = detect_image(&data, u64::MAX, u32::MAX).map_err(canonical_error)?;
        let (width, height) = Self::detected_for_verify(detected);
        if width != reference.width
            || height != reference.height
            || canonical_media_type(detected.media_type) != reference.media_type
        {
            return Err(CanonicalError::new(
                "The image attachment is corrupt.",
                "ATTACHMENT_CORRUPT",
            ));
        }
        Ok(StoredImageAttachment {
            reference: reference.clone(),
            data: Bytes::from(data),
        })
    }

    fn image_host_path(&self, reference: &ImageAttachmentRef) -> Option<String> {
        let sha256 = attachment_digest(reference.attachment_id.as_str()).ok()?;
        Some(object_path(&self.root, sha256).display().to_string())
    }

    async fn save_file(
        &self,
        input: SaveFileAttachment,
    ) -> Result<FileAttachmentRef, CanonicalError> {
        let sha256 = sha256_hex(&input.data);
        publish_object(&self.root, &sha256, &input.data).await?;
        Ok(FileAttachmentRef {
            attachment_id: dsh_attachment_attachment::units::u009a::types::AttachmentId::new(
                format!("sha256:{sha256}"),
            )
            .expect("sha256 digest identity is never empty"),
            name: file_leaf_name(input.name.as_deref()),
            bytes: input.data.len() as u64,
        })
    }

    async fn save_file_stream(
        &self,
        input: SaveFileStreamAttachment,
    ) -> Result<FileAttachmentRef, CanonicalError> {
        // Stream bounded chunks into a staging file with an incremental digest
        // so verbatim file bytes never aggregate in memory; the final rename is
        // the single publication point, mirroring the oracle's staged stream.
        let staging_root = self.root.join("objects");
        tokio::fs::create_dir_all(&staging_root)
            .await
            .map_err(|error| {
                CanonicalError::new(
                    format!("unable to create attachment object directory: {error}"),
                    "ATTACHMENT_WRITE_FAILED",
                )
            })?;
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let temporary = staging_root.join(format!(".stream.tmp-{nonce}"));
        use sha2::Digest as _;
        let mut hasher = sha2::Sha256::new();
        let mut bytes = 0u64;
        let mut file = tokio::fs::File::create(&temporary).await.map_err(|error| {
            CanonicalError::new(
                format!("unable to write attachment object: {error}"),
                "ATTACHMENT_WRITE_FAILED",
            )
        })?;
        let mut stream = input.data;
        let result: Result<(), CanonicalError> = async {
            use tokio::io::AsyncWriteExt;
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|error| {
                    CanonicalError::new(
                        format!("unable to read attachment upload: {error}"),
                        "ATTACHMENT_WRITE_FAILED",
                    )
                })?;
                hasher.update(&chunk);
                bytes = bytes.saturating_add(chunk.len() as u64);
                file.write_all(&chunk).await.map_err(|error| {
                    CanonicalError::new(
                        format!("unable to write attachment object: {error}"),
                        "ATTACHMENT_WRITE_FAILED",
                    )
                })?;
            }
            file.flush().await.map_err(|error| {
                CanonicalError::new(
                    format!("unable to write attachment object: {error}"),
                    "ATTACHMENT_WRITE_FAILED",
                )
            })?;
            Ok(())
        }
        .await;
        drop(file);
        if let Err(error) = result {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err(error);
        }
        let digest = hasher.finalize();
        let sha256 = digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let path = object_path(&self.root, &sha256);
        if tokio::fs::metadata(&path).await.is_err() {
            let parent = path.parent().expect("object path has shard parent");
            if let Err(error) = tokio::fs::create_dir_all(parent).await {
                let _ = tokio::fs::remove_file(&temporary).await;
                return Err(CanonicalError::new(
                    format!("unable to create attachment object directory: {error}"),
                    "ATTACHMENT_WRITE_FAILED",
                ));
            }
            if let Err(error) = tokio::fs::rename(&temporary, &path).await {
                let _ = tokio::fs::remove_file(&temporary).await;
                if tokio::fs::metadata(&path).await.is_err() {
                    return Err(CanonicalError::new(
                        format!("unable to publish attachment object: {error}"),
                        "ATTACHMENT_WRITE_FAILED",
                    ));
                }
            }
        } else {
            let _ = tokio::fs::remove_file(&temporary).await;
        }
        Ok(FileAttachmentRef {
            attachment_id: dsh_attachment_attachment::units::u009a::types::AttachmentId::new(
                format!("sha256:{sha256}"),
            )
            .expect("sha256 digest identity is never empty"),
            name: file_leaf_name(input.name.as_deref()),
            bytes,
        })
    }

    fn file_host_path(&self, reference: &FileAttachmentRef) -> Option<String> {
        let sha256 = attachment_digest(reference.attachment_id.as_str()).ok()?;
        Some(object_path(&self.root, sha256).display().to_string())
    }

    async fn read_file_stream(
        &self,
        reference: &FileAttachmentRef,
    ) -> Result<BoxStream<'static, Result<Bytes, std::io::Error>>, CanonicalError> {
        let sha256 = attachment_digest(reference.attachment_id.as_str())?.to_owned();
        let data = tokio::fs::read(object_path(&self.root, &sha256))
            .await
            .map_err(|error| {
                CanonicalError::new(
                    format!("The file attachment is unavailable: {error}"),
                    "ATTACHMENT_READ_FAILED",
                )
            })?;
        if data.len() as u64 != reference.bytes || sha256_hex(&data) != sha256 {
            return Err(CanonicalError::new(
                "The file attachment is corrupt.",
                "ATTACHMENT_CORRUPT",
            ));
        }
        Ok(Box::pin(dsh_prelude::futures::stream::once(async move {
            Ok(Bytes::from(data))
        })))
    }
}

/// Shared store instance behind one allocation.
pub fn shared(store: LocalAttachmentStore) -> Arc<dyn AttachmentStore> {
    Arc::new(store)
}
