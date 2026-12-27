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
    ImageRequestTarget, RequestImageAttachment, SaveFileAttachment, SaveFileStreamAttachment,
    SaveImageAttachment, StoredImageAttachment,
};
use dsh_prelude::async_trait;
use dsh_prelude::bytes::Bytes;
use dsh_prelude::futures::StreamExt;
use dsh_prelude::futures::stream::BoxStream;

use super::config::{RequestImageResizePolicy, ResolvedConfig};
use super::request_image;
use super::{
    CompressionLimiter, DEFAULT_IMAGE_COMPRESSION_CONCURRENCY, DEFAULT_MAX_IMAGE_BYTES,
    DEFAULT_MAX_IMAGE_DIMENSION, DEFAULT_MAX_IMAGE_PIXELS, DEFAULT_MAX_IMAGES_PER_MESSAGE,
    DEFAULT_MAX_MESSAGE_IMAGE_BYTES, DetectedImage, NormalizationPolicy, detect_image,
    normalize_image, sha256_hex,
};

pub(super) fn canonical_error(error: super::AttachmentError) -> CanonicalError {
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

pub(super) fn canonical_media_type(media_type: super::ImageMediaType) -> ImageMediaType {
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
        Some(hex)
            if hex.len() == 64
                && hex
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) =>
        {
            Ok(hex)
        }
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

fn write_failure(action: &str, error: impl std::fmt::Display) -> CanonicalError {
    CanonicalError::new(
        format!("unable to {action}: {error}"),
        "ATTACHMENT_WRITE_FAILED",
    )
}

async fn create_private_dir_all(path: &Path) -> Result<(), CanonicalError> {
    tokio::fs::create_dir_all(path)
        .await
        .map_err(|error| write_failure("create attachment directory", error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
            .await
            .map_err(|error| write_failure("secure attachment directory", error))?;
    }
    Ok(())
}

#[cfg(unix)]
async fn sync_directory(path: &Path) -> std::io::Result<()> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || std::fs::File::open(path)?.sync_all())
        .await
        .map_err(std::io::Error::other)?
}

#[cfg(not(unix))]
async fn sync_directory(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

async fn sync_ancestors_below_root(root: &Path, start: &Path) -> Result<(), CanonicalError> {
    let mut level = start.to_path_buf();
    loop {
        if level == root {
            break;
        }
        sync_directory(&level)
            .await
            .map_err(|error| write_failure("sync attachment directory", error))?;
        if !level.pop() {
            break;
        }
    }
    Ok(())
}

async fn digest_file(path: &Path) -> std::io::Result<String> {
    use sha2::Digest as _;
    use tokio::io::AsyncReadExt as _;

    let mut file = tokio::fs::File::open(path).await?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Staged upload whose file name is removed synchronously when the value is
/// dropped before publication. Publication writes are streaming and bounded;
/// no complete file is retained by this store beyond a caller-supplied
/// non-streaming `Bytes` input.
struct StagedObject {
    path: PathBuf,
    sha256: String,
    bytes: u64,
    cleanup: bool,
}

impl Drop for StagedObject {
    fn drop(&mut self) {
        if self.cleanup {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

async fn stage_immutable_object(
    root: &Path,
    mut data: BoxStream<'static, Result<Bytes, std::io::Error>>,
) -> Result<StagedObject, CanonicalError> {
    use sha2::Digest as _;
    use tokio::io::AsyncWriteExt as _;

    let staging = root.join("tmp");
    create_private_dir_all(&staging).await?;
    let temporary = staging.join(uuid::Uuid::new_v4().to_string());
    let mut staged = StagedObject {
        path: temporary,
        sha256: String::new(),
        bytes: 0,
        cleanup: true,
    };
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged.path)
        .await
        .map_err(|error| write_failure("write attachment object", error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(&staged.path, std::fs::Permissions::from_mode(0o600))
            .await
            .map_err(|error| write_failure("secure attachment staging object", error))?;
    }
    let mut hasher = sha2::Sha256::new();
    while let Some(chunk) = data.next().await {
        let chunk = chunk.map_err(|error| {
            CanonicalError::new(
                format!("unable to read attachment upload: {error}"),
                "ATTACHMENT_WRITE_FAILED",
            )
        })?;
        file.write_all(&chunk)
            .await
            .map_err(|error| write_failure("write attachment object", error))?;
        hasher.update(&chunk);
        staged.bytes = staged.bytes.saturating_add(chunk.len() as u64);
    }
    file.sync_all()
        .await
        .map_err(|error| write_failure("sync attachment object", error))?;
    drop(file);
    staged.sha256 = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(staged)
}

async fn make_readonly(path: &Path) -> Result<(), CanonicalError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(0o400))
            .await
            .map_err(|error| write_failure("protect attachment object", error))
    }
    #[cfg(not(unix))]
    {
        let mut permissions = tokio::fs::metadata(path)
            .await
            .map_err(|error| write_failure("protect attachment object", error))?
            .permissions();
        permissions.set_readonly(true);
        tokio::fs::set_permissions(path, permissions)
            .await
            .map_err(|error| write_failure("protect attachment object", error))
    }
}

async fn publish_staged_object(
    root: &Path,
    target: &Path,
    mut staged: StagedObject,
) -> Result<(), CanonicalError> {
    let parent = target
        .parent()
        .expect("attachment object path has a parent");
    create_private_dir_all(parent).await?;
    match tokio::fs::hard_link(&staged.path, target).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let existing = digest_file(target)
                .await
                .map_err(|read_error| write_failure("verify attachment object", read_error))?;
            if existing != staged.sha256 {
                return Err(CanonicalError::new(
                    "Stored attachment failed integrity verification.",
                    "ATTACHMENT_CORRUPT",
                ));
            }
        }
        Err(error) => return Err(write_failure("publish attachment object", error)),
    }
    tokio::fs::remove_file(&staged.path)
        .await
        .map_err(|error| write_failure("remove attachment staging object", error))?;
    staged.cleanup = false;
    make_readonly(target).await?;
    sync_ancestors_below_root(root, parent).await
}

async fn publish_immutable_alias(
    root: &Path,
    source: &Path,
    target: &Path,
    sha256: &str,
) -> Result<(), CanonicalError> {
    let parent = target.parent().expect("attachment alias path has a parent");
    create_private_dir_all(parent).await?;
    match tokio::fs::hard_link(source, target).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let existing = digest_file(target)
                .await
                .map_err(|read_error| write_failure("verify attachment alias", read_error))?;
            if existing != sha256 {
                return Err(CanonicalError::new(
                    "Stored attachment failed integrity verification.",
                    "ATTACHMENT_CORRUPT",
                ));
            }
        }
        Err(error) => return Err(write_failure("publish attachment alias", error)),
    }
    make_readonly(target).await?;
    sync_ancestors_below_root(root, parent).await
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

fn is_windows_device_name(name: &str) -> bool {
    let stem = name.split_once('.').map_or(name, |(stem, _)| stem);
    let stem = stem.trim_end_matches(['.', ' ']);
    let stem = stem.to_ascii_lowercase();
    matches!(
        stem.as_str(),
        "con"
            | "prn"
            | "aux"
            | "nul"
            | "com1"
            | "com2"
            | "com3"
            | "com4"
            | "com5"
            | "com6"
            | "com7"
            | "com8"
            | "com9"
            | "lpt1"
            | "lpt2"
            | "lpt3"
            | "lpt4"
            | "lpt5"
            | "lpt6"
            | "lpt7"
            | "lpt8"
            | "lpt9"
    )
}

fn utf8_prefix(value: &str, max_bytes: usize) -> String {
    let mut bytes = 0usize;
    let mut prefix = String::new();
    for character in value.chars() {
        let character_bytes = character.len_utf8();
        if bytes + character_bytes > max_bytes {
            break;
        }
        prefix.push(character);
        bytes += character_bytes;
    }
    prefix
}

/// Sanitize one caller display name into the oracle's safe stored leaf name.
/// Both client path separator styles are stripped, Windows-invalid characters
/// are replaced, device names are prefixed, and the result is bounded to 255
/// UTF-8 bytes without splitting a character.
fn file_leaf_name(value: Option<&str>) -> String {
    let Some(value) = value else {
        return "file".into();
    };
    let leaf = value.rsplit(['/', '\\']).next().unwrap_or(value);
    let mut clean = leaf
        .chars()
        .filter(|ch| !matches!(*ch, '\u{0}'..='\u{1f}' | '\u{7f}'))
        .map(|ch| {
            if matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                ch
            }
        })
        .collect::<String>()
        .trim()
        .trim_end_matches(['.', ' '])
        .to_owned();
    if is_windows_device_name(&clean) {
        clean = format!("_{clean}");
    }
    clean = utf8_prefix(&clean, 255)
        .trim_end_matches(['.', ' '])
        .to_owned();
    if clean.is_empty() || clean == "." || clean == ".." {
        "file".into()
    } else {
        clean
    }
}

fn ensure_file_reference(reference: &FileAttachmentRef) -> Result<&str, CanonicalError> {
    let sha256 = attachment_digest(reference.attachment_id.as_str())?;
    if reference.name != file_leaf_name(Some(&reference.name)) {
        return Err(CanonicalError::new(
            "File attachment reference is invalid.",
            "INVALID_ATTACHMENT_REF",
        ));
    }
    Ok(sha256)
}

fn stored_file_object_path(root: &Path, sha256: &str) -> PathBuf {
    root.join("file-objects").join(&sha256[..2]).join(sha256)
}

fn stored_file_path(root: &Path, reference: &FileAttachmentRef) -> Result<PathBuf, CanonicalError> {
    let sha256 = ensure_file_reference(reference)?;
    Ok(root
        .join("files")
        .join(&sha256[..2])
        .join(sha256)
        .join(&reference.name))
}

/// Persistent content-addressed local attachment store. Instances are cheap
/// clones over shared immutable configuration; all mutable concurrency state
/// lives in the compression limiter's semaphore.
#[derive(Clone)]
pub struct LocalAttachmentStore {
    root: PathBuf,
    cache_root: PathBuf,
    limits: ImageAttachmentLimits,
    policy: NormalizationPolicy,
    request_policy: RequestImageResizePolicy,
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
        Self {
            root: dsh_home.join("attachments").join("v1"),
            cache_root: dsh_home.join("cache").join("attachments"),
            limits,
            policy: NormalizationPolicy::default(),
            request_policy: RequestImageResizePolicy::default(),
            compression: CompressionLimiter::new(DEFAULT_IMAGE_COMPRESSION_CONCURRENCY),
        }
    }

    /// Open the store exactly as the resolved deployment configuration selects
    /// it: versioned storage root, request-image cache root, normalization
    /// policy, encoder controls, and instance compression bound.
    pub fn open_configured(config: &ResolvedConfig) -> Self {
        Self {
            root: config.root(),
            cache_root: config.cache_root(),
            limits: config.limits.clone(),
            policy: config.normalization,
            request_policy: config.request_image,
            compression: CompressionLimiter::new(config.compression_concurrency),
        }
    }

    /// The absolute versioned storage root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The absolute request-image cache root.
    pub fn cache_root(&self) -> &Path {
        &self.cache_root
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
            coordinate_space: None,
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

enum FileReadState {
    Start {
        root: PathBuf,
        reference: FileAttachmentRef,
    },
    Active {
        file: tokio::fs::File,
        hasher: sha2::Sha256,
        bytes: u64,
        buffer: Vec<u8>,
        sha256: String,
        expected_bytes: u64,
    },
    Done,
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
                if error.kind() == std::io::ErrorKind::NotFound {
                    CanonicalError::new("Attachment object is missing.", "ATTACHMENT_NOT_FOUND")
                } else {
                    CanonicalError::new(
                        format!("Unable to read image attachment: {error}"),
                        "ATTACHMENT_READ_FAILED",
                    )
                }
            })?;
        if data.len() as u64 != reference.bytes || sha256_hex(&data) != sha256 {
            return Err(CanonicalError::new(
                "The image attachment is corrupt.",
                "ATTACHMENT_CORRUPT",
            ));
        }
        let detected = detect_image(&data, u64::MAX, u32::MAX).map_err(canonical_error)?;
        let (width, height) = Self::detected_for_verify(detected);
        // Earlier builds saved reduced pictures a little smaller than recorded.
        let reduced = reference.original_dimensions.is_some()
            && width <= reference.width
            && height <= reference.height;
        if (width, height) != (reference.width, reference.height) && !reduced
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

    async fn read_image_request(
        &self,
        reference: &ImageAttachmentRef,
        target: ImageRequestTarget,
    ) -> Result<RequestImageAttachment, CanonicalError> {
        let stored = self.read_image(reference).await?;
        let root = self.cache_root.clone();
        let policy = self.request_policy;
        self.compression
            .run(async move { request_image::read(&root, stored, target, policy).await })
            .await
            .map_err(canonical_error)?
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
        let reference = FileAttachmentRef {
            attachment_id: dsh_attachment_attachment::units::u009a::types::AttachmentId::new(
                format!("sha256:{sha256}"),
            )
            .expect("sha256 digest identity is never empty"),
            name: file_leaf_name(input.name.as_deref()),
            bytes: input.data.len() as u64,
        };
        let data = input.data;
        let staged = stage_immutable_object(
            &self.root,
            Box::pin(dsh_prelude::futures::stream::once(async move {
                Ok::<Bytes, std::io::Error>(data)
            })),
        )
        .await?;
        if staged.sha256 != sha256 || staged.bytes != reference.bytes {
            return Err(CanonicalError::new(
                "Attachment bytes do not match their publication digest.",
                "ATTACHMENT_CORRUPT",
            ));
        }
        let object = stored_file_object_path(&self.root, &sha256);
        publish_staged_object(&self.root, &object, staged).await?;
        let alias = stored_file_path(&self.root, &reference)?;
        publish_immutable_alias(&self.root, &object, &alias, &sha256).await?;
        Ok(reference)
    }

    async fn save_file_stream(
        &self,
        input: SaveFileStreamAttachment,
    ) -> Result<FileAttachmentRef, CanonicalError> {
        let name = file_leaf_name(input.name.as_deref());
        let staged = stage_immutable_object(&self.root, input.data).await?;
        let sha256 = staged.sha256.clone();
        let bytes = staged.bytes;
        let reference = FileAttachmentRef {
            attachment_id: dsh_attachment_attachment::units::u009a::types::AttachmentId::new(
                format!("sha256:{sha256}"),
            )
            .expect("sha256 digest identity is never empty"),
            name,
            bytes,
        };
        let object = stored_file_object_path(&self.root, &sha256);
        publish_staged_object(&self.root, &object, staged).await?;
        let alias = stored_file_path(&self.root, &reference)?;
        publish_immutable_alias(&self.root, &object, &alias, &sha256).await?;
        Ok(reference)
    }

    fn file_host_path(&self, reference: &FileAttachmentRef) -> Option<String> {
        stored_file_path(&self.root, reference)
            .ok()
            .map(|path| path.display().to_string())
    }

    fn read_file_stream(
        &self,
        reference: &FileAttachmentRef,
    ) -> BoxStream<'static, Result<Bytes, CanonicalError>> {
        // The state machine is lazy and consumer-driven: every poll reads at
        // most one 64 KiB chunk, so large files never aggregate in memory and
        // slow consumers naturally apply backpressure to filesystem reads.
        let state = FileReadState::Start {
            root: self.root.clone(),
            reference: reference.clone(),
        };
        Box::pin(dsh_prelude::futures::stream::unfold(
            state,
            |state| async move {
                use sha2::Digest as _;
                use tokio::io::AsyncReadExt as _;

                let mut state = state;
                loop {
                    match state {
                        FileReadState::Start { root, reference } => {
                            let sha256 = match ensure_file_reference(&reference) {
                                Ok(sha256) => sha256.to_owned(),
                                Err(error) => return Some((Err(error), FileReadState::Done)),
                            };
                            let path = root
                                .join("files")
                                .join(&sha256[..2])
                                .join(&sha256)
                                .join(&reference.name);
                            let expected_bytes = reference.bytes;
                            match tokio::fs::File::open(&path).await {
                                Ok(file) => {
                                    state = FileReadState::Active {
                                        file,
                                        hasher: sha2::Sha256::new(),
                                        bytes: 0,
                                        buffer: vec![0u8; 1 << 16],
                                        sha256,
                                        expected_bytes,
                                    };
                                }
                                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                                    return Some((
                                        Err(CanonicalError::new(
                                            "File attachment object is missing.",
                                            "ATTACHMENT_NOT_FOUND",
                                        )),
                                        FileReadState::Done,
                                    ));
                                }
                                Err(error) => {
                                    return Some((
                                        Err(CanonicalError::new(
                                            format!("Unable to read file attachment: {error}"),
                                            "ATTACHMENT_READ_FAILED",
                                        )),
                                        FileReadState::Done,
                                    ));
                                }
                            }
                        }
                        FileReadState::Active {
                            mut file,
                            mut hasher,
                            mut bytes,
                            mut buffer,
                            sha256,
                            expected_bytes,
                        } => match file.read(&mut buffer).await {
                            Ok(0) => {
                                let digest = format!("{:x}", hasher.finalize());
                                if bytes != expected_bytes || digest != sha256 {
                                    return Some((
                                        Err(CanonicalError::new(
                                            "Stored file attachment failed integrity verification.",
                                            "ATTACHMENT_CORRUPT",
                                        )),
                                        FileReadState::Done,
                                    ));
                                }
                                return None;
                            }
                            Ok(read) => {
                                hasher.update(&buffer[..read]);
                                bytes = bytes.saturating_add(read as u64);
                                let chunk = Bytes::copy_from_slice(&buffer[..read]);
                                return Some((
                                    Ok(chunk),
                                    FileReadState::Active {
                                        file,
                                        hasher,
                                        bytes,
                                        buffer,
                                        sha256,
                                        expected_bytes,
                                    },
                                ));
                            }
                            Err(error) => {
                                return Some((
                                    Err(CanonicalError::new(
                                        format!("Unable to read file attachment: {error}"),
                                        "ATTACHMENT_READ_FAILED",
                                    )),
                                    FileReadState::Done,
                                ));
                            }
                        },
                        FileReadState::Done => return None,
                    }
                }
            },
        ))
    }
}

/// Shared store instance behind one allocation.
pub fn shared(store: LocalAttachmentStore) -> Arc<dyn AttachmentStore> {
    Arc::new(store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_attachment_attachment::units::u009a::types::AttachmentId;
    use dsh_prelude::futures::stream;

    fn test_home(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "dsh-attachment-edge-{name}-{}",
            uuid::Uuid::new_v4()
        ))
    }

    fn cleanup(home: &Path) {
        let _ = std::fs::remove_dir_all(home);
    }

    fn file_reference(sha256: &str, name: &str, bytes: u64) -> FileAttachmentRef {
        FileAttachmentRef {
            attachment_id: AttachmentId::new(format!("sha256:{sha256}")).unwrap(),
            name: name.into(),
            bytes,
        }
    }

    async fn collect_file(
        store: &LocalAttachmentStore,
        reference: &FileAttachmentRef,
    ) -> Result<(Vec<u8>, Vec<usize>), CanonicalError> {
        let mut stream = store.read_file_stream(reference);
        let mut data = Vec::new();
        let mut chunk_sizes = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            chunk_sizes.push(chunk.len());
            data.extend_from_slice(&chunk);
        }
        Ok((data, chunk_sizes))
    }

    async fn first_file_error(
        store: &LocalAttachmentStore,
        reference: &FileAttachmentRef,
    ) -> CanonicalError {
        let mut stream = store.read_file_stream(reference);
        match stream.next().await {
            Some(Err(error)) => error,
            other => panic!("expected file stream error, got {other:?}"),
        }
    }

    #[test]
    fn file_leaf_names_match_oracle_edge_cases() {
        assert_eq!(file_leaf_name(None), "file");
        assert_eq!(file_leaf_name(Some("notes.pdf")), "notes.pdf");
        assert_eq!(file_leaf_name(Some("/home/user/data.csv")), "data.csv");
        assert_eq!(
            file_leaf_name(Some("C:\\Users\\me\\report.docx")),
            "report.docx"
        );
        assert_eq!(file_leaf_name(Some("a\u{0}b\u{1f}.txt")), "ab.txt");
        assert_eq!(
            file_leaf_name(Some("a<b>c:d\"e|f?g*h.txt")),
            "a_b_c_d_e_f_g_h.txt"
        );
        assert_eq!(file_leaf_name(Some("report. ")), "report");
        assert_eq!(file_leaf_name(Some("CON")), "_CON");
        assert_eq!(file_leaf_name(Some("com1.txt")), "_com1.txt");
        assert_eq!(file_leaf_name(Some("com10.txt")), "com10.txt");
        assert_eq!(file_leaf_name(Some("   ")), "file");
        assert_eq!(file_leaf_name(Some("..")), "file");
        let multibyte = file_leaf_name(Some(&"文".repeat(100)));
        assert!(multibyte.len() <= 255);
        assert!(!multibyte.is_empty());
    }

    #[tokio::test]
    async fn binary_and_zero_byte_files_use_digest_leaf_paths_and_deduplicate_aliases() {
        let home = test_home("binary-dedup");
        let store = LocalAttachmentStore::open(&home);
        let binary = Bytes::from(vec![0, 1, 2, 250, 251, 252, 0, 255]);
        let first = store
            .save_file(SaveFileAttachment {
                data: binary.clone(),
                name: Some("blob.bin".into()),
            })
            .await
            .unwrap();
        assert_eq!(first.bytes, binary.len() as u64);
        let first_path = PathBuf::from(store.file_host_path(&first).unwrap());
        assert!(
            first_path.ends_with(Path::new(&first.attachment_id.as_str()[7..]).join("blob.bin"))
        );
        assert_eq!(std::fs::read(&first_path).unwrap(), binary.as_ref());

        let duplicate = store
            .save_file(SaveFileAttachment {
                data: binary.clone(),
                name: Some("blob.bin".into()),
            })
            .await
            .unwrap();
        assert_eq!(duplicate, first);
        let renamed = store
            .save_file(SaveFileAttachment {
                data: binary,
                name: Some("other.bin".into()),
            })
            .await
            .unwrap();
        assert_eq!(renamed.attachment_id, first.attachment_id);
        let renamed_path = PathBuf::from(store.file_host_path(&renamed).unwrap());
        assert_eq!(
            std::fs::read(&renamed_path).unwrap(),
            std::fs::read(&first_path).unwrap()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(
                std::fs::metadata(&renamed_path).unwrap().ino(),
                std::fs::metadata(&first_path).unwrap().ino()
            );
        }

        let empty = store
            .save_file(SaveFileAttachment {
                data: Bytes::new(),
                name: Some("empty.bin".into()),
            })
            .await
            .unwrap();
        assert_eq!(empty.bytes, 0);
        assert_eq!(
            std::fs::read(store.file_host_path(&empty).unwrap()).unwrap(),
            Vec::<u8>::new()
        );
        cleanup(&home);
    }

    #[tokio::test]
    async fn large_binary_streams_round_trip_in_bounded_chunks() {
        let home = test_home("large-stream");
        let store = LocalAttachmentStore::open(&home);
        let expected = (0..((1usize << 16) + 3))
            .map(|index| (index % 251) as u8)
            .collect::<Vec<_>>();
        let chunks = expected
            .chunks(8192)
            .map(|chunk| Ok::<Bytes, std::io::Error>(Bytes::copy_from_slice(chunk)))
            .collect::<Vec<_>>();
        let reference = store
            .save_file_stream(SaveFileStreamAttachment {
                data: Box::pin(stream::iter(chunks)),
                name: Some("large.bin".into()),
            })
            .await
            .unwrap();
        assert_eq!(reference.bytes, expected.len() as u64);
        assert_eq!(
            std::fs::read(store.file_host_path(&reference).unwrap()).unwrap(),
            expected
        );

        let (read, sizes) = collect_file(&store, &reference).await.unwrap();
        assert_eq!(read, expected);
        assert!(
            sizes.len() > 1,
            "large reads must not be one in-memory object"
        );
        assert!(sizes.iter().all(|size| *size <= 1 << 16));
        cleanup(&home);
    }

    #[tokio::test]
    async fn missing_hash_and_invalid_file_references_fail_closed() {
        let home = test_home("missing-hash");
        let store = LocalAttachmentStore::open(&home);
        let missing = file_reference(&"c".repeat(64), "missing.bin", 1);
        let error = first_file_error(&store, &missing).await;
        assert_eq!(error.code, "ATTACHMENT_NOT_FOUND");

        let uppercase = file_reference(&"C".repeat(64), "missing.bin", 1);
        let error = first_file_error(&store, &uppercase).await;
        assert_eq!(error.code, "INVALID_ATTACHMENT_REF");

        let unsanitized = file_reference(&"c".repeat(64), "../escape", 1);
        let error = first_file_error(&store, &unsanitized).await;
        assert_eq!(error.code, "INVALID_ATTACHMENT_REF");
        cleanup(&home);
    }

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(width, height)
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .unwrap();
        out.into_inner()
    }

    /// `jpeg` with an EXIF block that holds only `orientation`.
    fn noted(jpeg: Vec<u8>, orientation: u8) -> Vec<u8> {
        let mut out = jpeg[..2].to_vec();
        out.extend(b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
        out.extend([orientation, 0, 0, 0, 0, 0, 0]);
        out.extend(&jpeg[2..]);
        out
    }

    async fn saved(name: &str, data: Vec<u8>) -> (ImageAttachmentRef, StoredImageAttachment) {
        let home = test_home(name);
        let store = LocalAttachmentStore::open(&home);
        let reference = store
            .save_image(SaveImageAttachment {
                data: Bytes::from(data),
                media_type: ImageMediaType::Jpeg,
                name: None,
            })
            .await
            .unwrap();
        let stored = store.read_image(&reference).await.unwrap();
        cleanup(&home);
        (reference, stored)
    }

    #[tokio::test]
    async fn a_reduced_picture_of_any_shape_is_read_again() {
        for (width, height) in [(2161, 3843), (3001, 2113)] {
            let (reference, _) = saved("reduced", jpeg(width, height)).await;
            assert!(reference.original_dimensions.is_some(), "{width}x{height}");
        }
    }

    #[tokio::test]
    async fn a_picture_recorded_larger_than_it_was_saved_is_read() {
        let home = test_home("earlier-size");
        let store = LocalAttachmentStore::open(&home);
        let mut reference = store
            .save_image(SaveImageAttachment {
                data: Bytes::from(jpeg(60, 40)),
                media_type: ImageMediaType::Jpeg,
                name: None,
            })
            .await
            .unwrap();
        reference.width += 1;
        let error = store.read_image(&reference).await.err().unwrap();
        assert_eq!(error.code, "ATTACHMENT_CORRUPT");
        reference.original_dimensions = Some(ImageDimensions { width: 122, height: 80 });
        assert!(store.read_image(&reference).await.is_ok());
        cleanup(&home);
    }

    #[tokio::test]
    async fn a_photo_is_stored_the_way_its_camera_was_held() {
        let (reference, stored) = saved("turned", noted(jpeg(40, 20), 6)).await;
        assert_eq!((reference.width, reference.height), (20, 40));
        let picture = image::load_from_memory(&stored.data).unwrap();
        assert_eq!((picture.width(), picture.height()), (20, 40));
    }

    #[tokio::test]
    async fn missing_image_hash_reports_not_found() {
        let home = test_home("missing-image-hash");
        let store = LocalAttachmentStore::open(&home);
        let reference = ImageAttachmentRef {
            attachment_id: AttachmentId::new(format!("sha256:{}", "d".repeat(64))).unwrap(),
            media_type: ImageMediaType::Png,
            bytes: 1,
            width: 1,
            height: 1,
            name: None,
            coordinate_space: None,
            original_dimensions: None,
        };
        let error = store.read_image(&reference).await.err().unwrap();
        assert_eq!(error.code, "ATTACHMENT_NOT_FOUND");
        cleanup(&home);
    }

    #[tokio::test]
    async fn read_stream_verifies_integrity_after_yielding_file_chunks() {
        let home = test_home("corrupt-read");
        let store = LocalAttachmentStore::open(&home);
        let reference = store
            .save_file(SaveFileAttachment {
                data: Bytes::from_static(&[1, 2, 3]),
                name: Some("data.bin".into()),
            })
            .await
            .unwrap();
        let path = PathBuf::from(store.file_host_path(&reference).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        std::fs::write(&path, [3, 2, 1]).unwrap();

        let mut stream = store.read_file_stream(&reference);
        assert_eq!(stream.next().await.unwrap().unwrap().as_ref(), &[3, 2, 1]);
        let error = match stream.next().await {
            Some(Err(error)) => error,
            other => panic!("expected integrity failure after the final chunk, got {other:?}"),
        };
        assert_eq!(error.code, "ATTACHMENT_CORRUPT");
        cleanup(&home);
    }

    #[tokio::test]
    async fn duplicate_upload_rejects_a_corrupted_existing_alias() {
        let home = test_home("corrupt-duplicate");
        let store = LocalAttachmentStore::open(&home);
        let data = Bytes::from_static(&[1, 2, 3]);
        let reference = store
            .save_file(SaveFileAttachment {
                data: data.clone(),
                name: Some("alias.bin".into()),
            })
            .await
            .unwrap();
        let path = PathBuf::from(store.file_host_path(&reference).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        std::fs::write(&path, [9, 9, 9]).unwrap();
        let error = store
            .save_file(SaveFileAttachment {
                data,
                name: Some("alias.bin".into()),
            })
            .await
            .err()
            .unwrap();
        assert_eq!(error.code, "ATTACHMENT_CORRUPT");
        cleanup(&home);
    }
}
