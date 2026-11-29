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

/// Canonical object shared by every display-name alias for one file digest.
fn file_object_path(root: &Path, sha256: &str) -> PathBuf {
    root.join("file-objects").join(&sha256[..2]).join(sha256)
}

fn write_failure(error: impl std::fmt::Display) -> CanonicalError {
    CanonicalError::new(
        format!("unable to persist attachment: {error}"),
        "ATTACHMENT_WRITE_FAILED",
    )
}

fn read_failure(error: impl std::fmt::Display) -> CanonicalError {
    CanonicalError::new(
        format!("unable to read attachment: {error}"),
        "ATTACHMENT_READ_FAILED",
    )
}

#[cfg(unix)]
async fn set_mode(path: &Path, mode: u32) -> Result<(), CanonicalError> {
    use std::os::unix::fs::PermissionsExt;
    tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .await
        .map_err(write_failure)
}

#[cfg(not(unix))]
async fn set_mode(path: &Path, mode: u32) -> Result<(), CanonicalError> {
    let mut permissions = tokio::fs::metadata(path)
        .await
        .map_err(write_failure)?
        .permissions();
    permissions.set_readonly(mode == 0o400);
    tokio::fs::set_permissions(path, permissions)
        .await
        .map_err(write_failure)
}

/// Create one owner-private directory level chain. Durable objects are never
/// removed by this store; privacy and read-only publication are the lifecycle
/// boundaries oracle consumers can rely on.
async fn ensure_private_directory(path: &Path, root: &Path) -> Result<(), CanonicalError> {
    tokio::fs::create_dir_all(path)
        .await
        .map_err(write_failure)?;
    let mut level = Some(path);
    while let Some(directory) = level {
        set_mode(directory, 0o700).await?;
        if directory == root {
            break;
        }
        level = directory.parent();
    }
    Ok(())
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> std::io::Result<()> {
    std::fs::File::open(path)?.sync_all()
}

#[cfg(not(unix))]
fn sync_directory(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Persist directory entries from the object parent through the versioned
/// attachment root. Oracle retention is indefinite, but durability still must
/// not depend on a process staying alive after save returns.
fn sync_publication_directories(root: &Path, parent: &Path) -> Result<(), CanonicalError> {
    let mut level = Some(parent);
    while let Some(directory) = level {
        sync_directory(directory).map_err(write_failure)?;
        if directory == root {
            break;
        }
        level = directory.parent();
    }
    Ok(())
}

fn hex_digest(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn digest_file(path: &Path) -> Result<String, CanonicalError> {
    use tokio::io::AsyncReadExt;
    let mut file = tokio::fs::File::open(path).await.map_err(read_failure)?;
    let mut hasher = sha2::Sha256::new();
    use sha2::Digest as _;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).await.map_err(read_failure)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex_digest(&hasher.finalize()))
}

/// Staging-name owner. Publication adds a second hard link and this guard
/// always unlinks the temporary name, including error and panic paths; the
/// durable object itself is deliberately never garbage-collected.
struct TemporaryObject {
    path: PathBuf,
}

impl TemporaryObject {
    fn remove_now(&self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Drop for TemporaryObject {
    fn drop(&mut self) {
        self.remove_now();
    }
}

struct StagedObject {
    temporary: TemporaryObject,
    sha256: String,
    bytes: u64,
}

async fn create_staging_file(
    root: &Path,
) -> Result<(TemporaryObject, tokio::fs::File), CanonicalError> {
    let staging = root.join("tmp");
    ensure_private_directory(&staging, root).await?;
    let path = staging.join(uuid::Uuid::new_v4().to_string());
    let file = tokio::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .await
        .map_err(write_failure)?;
    set_mode(&path, 0o600).await?;
    Ok((TemporaryObject { path }, file))
}

async fn stage_bytes(root: &Path, data: &[u8]) -> Result<StagedObject, CanonicalError> {
    use tokio::io::AsyncWriteExt;
    let (temporary, mut file) = create_staging_file(root).await?;
    let result = async {
        file.write_all(data).await.map_err(write_failure)?;
        file.sync_all().await.map_err(write_failure)?;
        Ok::<(), CanonicalError>(())
    }
    .await;
    result?;
    drop(file);
    Ok(StagedObject {
        temporary,
        sha256: sha256_hex(data),
        bytes: data.len() as u64,
    })
}

async fn stage_stream(
    root: &Path,
    mut stream: BoxStream<'static, Result<Bytes, std::io::Error>>,
) -> Result<StagedObject, CanonicalError> {
    use sha2::Digest as _;
    use tokio::io::AsyncWriteExt;
    let (temporary, mut file) = create_staging_file(root).await?;
    let mut hasher = sha2::Sha256::new();
    let mut bytes = 0u64;
    let result: Result<(), CanonicalError> = async {
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|error| {
                CanonicalError::new(
                    format!("unable to read attachment upload: {error}"),
                    "ATTACHMENT_WRITE_FAILED",
                )
            })?;
            hasher.update(&chunk);
            bytes = bytes.saturating_add(chunk.len() as u64);
            file.write_all(&chunk).await.map_err(write_failure)?;
        }
        file.sync_all().await.map_err(write_failure)?;
        Ok(())
    }
    .await;
    drop(file);
    result?;
    Ok(StagedObject {
        temporary,
        sha256: hex_digest(&hasher.finalize()),
        bytes,
    })
}

async fn verify_existing_object(path: &Path, sha256: &str) -> Result<(), CanonicalError> {
    if digest_file(path).await? == sha256 {
        Ok(())
    } else {
        Err(CanonicalError::new(
            "Stored attachment failed integrity verification.",
            "ATTACHMENT_CORRUPT",
        ))
    }
}

/// Publish a staged object with an exclusive hard link. An existing target is
/// accepted only after a full digest verification; a corrupted object remains
/// in place for explicit operator repair and is never silently replaced.
async fn publish_staged_object(
    root: &Path,
    target: &Path,
    staged: StagedObject,
) -> Result<(), CanonicalError> {
    let parent = target.parent().expect("object path has a shard parent");
    ensure_private_directory(parent, root).await?;
    match tokio::fs::hard_link(&staged.temporary.path, target).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            verify_existing_object(target, &staged.sha256).await?;
        }
        Err(error) => return Err(write_failure(error)),
    }
    // Windows shares the read-only attribute across hard links and refuses to
    // unlink either name once it is set, so the staging name goes first. The
    // RAII guard remains as the failure/panic cleanup path.
    staged.temporary.remove_now();
    set_mode(target, 0o400).await?;
    sync_publication_directories(root, parent)?;
    debug_assert_eq!(
        tokio::fs::metadata(target)
            .await
            .map_err(write_failure)?
            .len(),
        staged.bytes
    );
    Ok(())
}

async fn publish_bytes(
    root: &Path,
    target: &Path,
    data: &[u8],
    sha256: &str,
) -> Result<(), CanonicalError> {
    let staged = stage_bytes(root, data).await?;
    if staged.sha256 != sha256 {
        return Err(CanonicalError::new(
            "Attachment bytes do not match their publication digest.",
            "ATTACHMENT_CORRUPT",
        ));
    }
    publish_staged_object(root, target, staged).await
}

/// Publish another durable hard-link name for an existing immutable object.
/// Every alias is an independent directory entry; none owns the bytes, and
/// the backend performs no reference-counted collection.
async fn publish_immutable_alias(
    root: &Path,
    source: &Path,
    target: &Path,
    sha256: &str,
) -> Result<(), CanonicalError> {
    let parent = target.parent().expect("file alias has a digest parent");
    ensure_private_directory(parent, root).await?;
    match tokio::fs::hard_link(source, target).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            verify_existing_object(target, sha256).await?;
        }
        Err(error) => return Err(write_failure(error)),
    }
    set_mode(target, 0o400).await?;
    sync_publication_directories(root, parent)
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

fn utf8_prefix(value: &str, max_bytes: usize) -> String {
    let mut bytes = 0usize;
    let mut end = 0usize;
    for (index, character) in value.char_indices() {
        let width = character.len_utf8();
        if bytes + width > max_bytes {
            break;
        }
        bytes += width;
        end = index + width;
    }
    value[..end].to_owned()
}

fn windows_device_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end_matches(['.', ' ']);
    let uppercase = stem.to_ascii_uppercase();
    matches!(uppercase.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (uppercase.len() == 4
            && (uppercase.starts_with("COM") || uppercase.starts_with("LPT"))
            && uppercase.as_bytes()[3].is_ascii_digit()
            && uppercase.as_bytes()[3] != b'0')
}

/// Final path component for one verbatim file, safe on every supported host.
/// The oracle fallback is `file`; sanitization is part of reference validity,
/// so reads reject a name that does not round-trip through this function.
fn file_leaf_name(value: Option<&str>) -> String {
    let Some(value) = value else {
        return "file".into();
    };
    let leaf = value.rsplit(['/', '\\']).next().unwrap_or(value);
    let mut clean = leaf
        .chars()
        .filter(|character| !character.is_control())
        .map(|character| match character {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            _ => character,
        })
        .collect::<String>()
        .trim()
        .trim_end_matches(['.', ' '])
        .to_owned();
    if windows_device_name(&clean) {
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

fn file_reference_parts(
    reference: &FileAttachmentRef,
) -> Result<(String, PathBuf), CanonicalError> {
    let sha256 = attachment_digest(reference.attachment_id.as_str())?.to_owned();
    if reference.name != file_leaf_name(Some(&reference.name)) {
        return Err(CanonicalError::new(
            "File attachment reference is invalid.",
            "INVALID_ATTACHMENT_REF",
        ));
    }
    let path = reference.name.clone();
    Ok((sha256, PathBuf::from(path)))
}

fn file_alias_path(root: &Path, reference: &FileAttachmentRef) -> Result<PathBuf, CanonicalError> {
    let (sha256, name) = file_reference_parts(reference)?;
    Ok(root
        .join("files")
        .join(&sha256[..2])
        .join(sha256)
        .join(name))
}

/// Persistent content-addressed local attachment store. Instances are cheap
/// clones over shared immutable configuration; all mutable concurrency state
/// lives in the compression limiter's semaphore.
///
/// Retention follows the oracle exactly: published image objects, canonical
/// file objects, and file-name aliases are immutable and are never deleted
/// automatically. Session history, forks, prompts, and upload receipts may
/// reference an object, but they are not ownership handles and there is no
/// reference count or garbage-collection sweep. Objects committed before a
/// later admission/command failure therefore remain as harmless orphans until
/// an operator removes them explicitly; only write staging names are owned and
/// cleaned by this implementation.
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
        Self {
            root: dsh_home.join("attachments").join("v1"),
            limits,
            policy: NormalizationPolicy::default(),
            compression: CompressionLimiter::new(DEFAULT_IMAGE_COMPRESSION_CONCURRENCY),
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
        publish_bytes(
            &self.root,
            &object_path(&self.root, &sha256),
            &data,
            &sha256,
        )
        .await?;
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
            publish_bytes(
                &self.root,
                &object_path(&self.root, &sha256),
                &data,
                &sha256,
            )
            .await?;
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
                        format!("The image attachment is unavailable: {error}"),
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
        let reference = FileAttachmentRef {
            attachment_id: dsh_attachment_attachment::units::u009a::types::AttachmentId::new(
                format!("sha256:{sha256}"),
            )
            .expect("sha256 digest identity is never empty"),
            name: file_leaf_name(input.name.as_deref()),
            bytes: input.data.len() as u64,
        };
        let object = file_object_path(&self.root, &sha256);
        publish_bytes(&self.root, &object, &input.data, &sha256).await?;
        let alias = file_alias_path(&self.root, &reference)?;
        // If alias publication fails, the canonical object intentionally stays
        // behind as an orphan. Oracle attachment GC is deferred because session
        // lineage can share immutable content, so no rollback deletes it here.
        publish_immutable_alias(&self.root, &object, &alias, &sha256).await?;
        Ok(reference)
    }

    async fn save_file_stream(
        &self,
        input: SaveFileStreamAttachment,
    ) -> Result<FileAttachmentRef, CanonicalError> {
        // Chunks flow through one 64 KiB-at-a-time staging file and incremental
        // digest; neither upload nor read backpressure materializes the file in
        // memory. Temporary-path cleanup is RAII, while committed objects are
        // retention-neutral immutable data and are never automatically removed.
        let name = file_leaf_name(input.name.as_deref());
        let staged = stage_stream(&self.root, input.data).await?;
        let sha256 = staged.sha256.clone();
        let bytes = staged.bytes;
        let object = file_object_path(&self.root, &sha256);
        publish_staged_object(&self.root, &object, staged).await?;
        let reference = FileAttachmentRef {
            attachment_id: dsh_attachment_attachment::units::u009a::types::AttachmentId::new(
                format!("sha256:{sha256}"),
            )
            .expect("sha256 digest identity is never empty"),
            name,
            bytes,
        };
        let alias = file_alias_path(&self.root, &reference)?;
        publish_immutable_alias(&self.root, &object, &alias, &sha256).await?;
        Ok(reference)
    }

    fn file_host_path(&self, reference: &FileAttachmentRef) -> Option<String> {
        Some(
            file_alias_path(&self.root, reference)
                .ok()?
                .display()
                .to_string(),
        )
    }

    async fn read_file_stream(
        &self,
        reference: &FileAttachmentRef,
    ) -> Result<BoxStream<'static, Result<Bytes, std::io::Error>>, CanonicalError> {
        let (sha256, _) = file_reference_parts(reference)?;
        let path = file_alias_path(&self.root, reference)?;
        let file = tokio::fs::File::open(&path).await.map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                CanonicalError::new("File attachment object is missing.", "ATTACHMENT_NOT_FOUND")
            } else {
                CanonicalError::new(
                    format!("Unable to read file attachment: {error}"),
                    "ATTACHMENT_READ_FAILED",
                )
            }
        })?;
        let expected_bytes = reference.bytes;
        let expected_sha256 = sha256;
        use sha2::Digest as _;
        use tokio::io::AsyncReadExt;
        let stream = dsh_prelude::futures::stream::unfold(
            (file, vec![0u8; 64 * 1024], sha2::Sha256::new(), 0u64, false),
            move |(mut file, mut buffer, mut hasher, mut bytes, mut finished)| {
                let expected_sha256 = expected_sha256.clone();
                async move {
                    if finished {
                        return None;
                    }
                    match file.read(&mut buffer).await {
                        Ok(0) => {
                            finished = true;
                            let actual = hex_digest(&hasher.clone().finalize());
                            if bytes == expected_bytes && actual == expected_sha256 {
                                None
                            } else {
                                Some((
                                    Err(std::io::Error::new(
                                        std::io::ErrorKind::InvalidData,
                                        "Stored file attachment failed integrity verification.",
                                    )),
                                    (file, buffer, hasher, bytes, finished),
                                ))
                            }
                        }
                        Ok(read) => {
                            hasher.update(&buffer[..read]);
                            bytes = bytes.saturating_add(read as u64);
                            let chunk = Bytes::copy_from_slice(&buffer[..read]);
                            Some((Ok(chunk), (file, buffer, hasher, bytes, finished)))
                        }
                        Err(error) => {
                            finished = true;
                            Some((Err(error), (file, buffer, hasher, bytes, finished)))
                        }
                    }
                }
            },
        );
        Ok(Box::pin(stream))
    }
}

/// Shared store instance behind one allocation.
pub fn shared(store: LocalAttachmentStore) -> Arc<dyn AttachmentStore> {
    Arc::new(store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_attachment_attachment::units::u009a::types::SaveFileStreamAttachment;

    struct TestHome(PathBuf);

    impl TestHome {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("dsh-attachment-lifecycle-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&path).expect("create test home");
            Self(path)
        }
    }

    impl Drop for TestHome {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn read_all(
        mut stream: BoxStream<'static, Result<Bytes, std::io::Error>>,
    ) -> Result<Vec<u8>, std::io::Error> {
        let mut data = Vec::new();
        while let Some(chunk) = stream.next().await {
            data.extend_from_slice(&chunk?);
        }
        Ok(data)
    }

    #[tokio::test]
    async fn equal_file_bytes_share_one_object_and_each_name_is_an_independent_alias() {
        let home = TestHome::new();
        let store = LocalAttachmentStore::open(&home.0);
        let data = Bytes::from_static(b"shared immutable bytes");
        let first = store
            .save_file(SaveFileAttachment {
                data: data.clone(),
                name: Some("a.txt".into()),
            })
            .await
            .expect("first file saves");
        let renamed = store
            .save_file(SaveFileAttachment {
                data,
                name: Some("b.txt".into()),
            })
            .await
            .expect("equal bytes deduplicate");
        assert_eq!(first.attachment_id, renamed.attachment_id);
        let sha256 = attachment_digest(first.attachment_id.as_str()).expect("digest id");
        let canonical = file_object_path(store.root(), sha256);
        let first_alias = file_alias_path(store.root(), &first).expect("first alias path");
        let renamed_alias = file_alias_path(store.root(), &renamed).expect("renamed alias path");
        assert!(canonical.exists(), "canonical file object is published");
        assert!(
            first_alias.exists(),
            "first display-name alias is published"
        );
        assert!(
            renamed_alias.exists(),
            "renamed display-name alias is published"
        );
        assert_eq!(
            store.file_host_path(&first).expect("host path"),
            first_alias.display().to_string()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(
                std::fs::metadata(&first_alias)
                    .expect("first metadata")
                    .ino(),
                std::fs::metadata(&renamed_alias)
                    .expect("renamed metadata")
                    .ino(),
                "aliases are hard links to one immutable object"
            );
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&first_alias)
                    .expect("first metadata")
                    .permissions()
                    .mode()
                    & 0o777,
                0o400
            );
        }

        drop(store);
        let reopened = LocalAttachmentStore::open(&home.0);
        let stream = reopened
            .read_file_stream(&renamed)
            .await
            .expect("reopened store reads retained object");
        assert_eq!(
            read_all(stream)
                .await
                .expect("object survives store instance lifecycle"),
            b"shared immutable bytes"
        );
    }

    #[tokio::test]
    async fn failed_alias_publication_leaves_orphaned_canonical_object_unremoved() {
        let home = TestHome::new();
        let store = LocalAttachmentStore::open(&home.0);
        let data = Bytes::from_static(b"orphan candidate");
        let sha256 = sha256_hex(&data);
        let conflicting_alias = store
            .root()
            .join("files")
            .join(&sha256[..2])
            .join(&sha256)
            .join("conflicted.bin");
        std::fs::create_dir_all(conflicting_alias.parent().expect("alias parent"))
            .expect("create conflicting alias parent");
        std::fs::write(&conflicting_alias, b"different bytes").expect("write conflicting alias");

        let error = store
            .save_file(SaveFileAttachment {
                data: data.clone(),
                name: Some("conflicted.bin".into()),
            })
            .await
            .expect_err("conflicting alias is rejected");
        assert_eq!(error.code, "ATTACHMENT_CORRUPT");
        assert!(
            file_object_path(store.root(), &sha256).exists(),
            "the committed canonical object is an orphan and must not be rolled back"
        );

        std::fs::remove_file(&conflicting_alias).expect("operator removes conflicting alias");
        let reference = store
            .save_file(SaveFileAttachment {
                data,
                name: Some("conflicted.bin".into()),
            })
            .await
            .expect("save succeeds after explicit repair");
        let stream = store
            .read_file_stream(&reference)
            .await
            .expect("repaired alias reads");
        assert_eq!(
            read_all(stream).await.expect("read exact bytes"),
            b"orphan candidate"
        );
    }

    #[tokio::test]
    async fn failed_stream_upload_removes_only_the_temporary_staging_name() {
        let home = TestHome::new();
        let store = LocalAttachmentStore::open(&home.0);
        let stream: BoxStream<'static, Result<Bytes, std::io::Error>> =
            Box::pin(dsh_prelude::futures::stream::iter(vec![
                Ok(Bytes::from_static(b"partial")),
                Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "source failed",
                )),
            ]));
        let error = store
            .save_file_stream(SaveFileStreamAttachment {
                data: stream,
                name: Some("failed.bin".into()),
            })
            .await
            .expect_err("source failure rejects upload");
        assert_eq!(error.code, "ATTACHMENT_WRITE_FAILED");
        let tmp = store.root().join("tmp");
        assert_eq!(
            std::fs::read_dir(&tmp)
                .expect("tmp directory exists")
                .count(),
            0,
            "RAII staging ownership removes the temporary file"
        );
        assert_eq!(
            std::fs::read_dir(store.root().join("file-objects"))
                .map(|entries| entries.count())
                .unwrap_or(0),
            0,
            "no durable object is published by a failed upload"
        );
    }

    #[tokio::test]
    async fn file_reads_are_bounded_chunks_and_verify_the_complete_digest() {
        let home = TestHome::new();
        let store = LocalAttachmentStore::open(&home.0);
        let data = vec![7u8; 64 * 1024 + 3];
        let reference = store
            .save_file(SaveFileAttachment {
                data: Bytes::from(data.clone()),
                name: Some("large.bin".into()),
            })
            .await
            .expect("large file saves");
        let mut stream = store
            .read_file_stream(&reference)
            .await
            .expect("large file opens");
        let mut sizes = Vec::new();
        let mut round_trip = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.expect("stored file verifies");
            sizes.push(chunk.len());
            round_trip.extend_from_slice(&chunk);
        }
        assert_eq!(round_trip, data);
        assert_eq!(
            sizes,
            vec![64 * 1024, 3],
            "reads never aggregate the object"
        );

        let mut mismatched = reference;
        mismatched.bytes += 1;
        let mut stream = store
            .read_file_stream(&mismatched)
            .await
            .expect("verification failure is deferred to stream completion");
        while let Some(chunk) = stream.next().await {
            if chunk.is_err() {
                return;
            }
        }
        panic!("byte-count mismatch must fail digest verification");
    }
}
