//! Deployment configuration of the local attachment backend.
//!
//! Mirrors `LocalAttachmentStore.Config` in
//! `packages/attachment/attachment-local/src/index.ts`: every admission and
//! normalization limit has an explicit default, the three encoder controls are
//! validated in the constructor's order, and the storage roots derive from the
//! resolved Harness home.

use std::fmt;
use std::path::PathBuf;

use dsh_attachment_attachment::units::u009a::types::{
    ImageAttachmentLimits, ImageMediaType,
};
use dsh_prelude::serde::Deserialize;
use dsh_util_home_paths::units::u075b::{DshHomeCategory, resolve_dsh_home_env};

use super::{
    DEFAULT_IMAGE_COMPRESSION_CONCURRENCY, DEFAULT_MAX_IMAGE_BYTES, DEFAULT_MAX_IMAGE_DIMENSION,
    DEFAULT_MAX_IMAGE_PIXELS, DEFAULT_MAX_IMAGES_PER_MESSAGE, DEFAULT_MAX_MESSAGE_IMAGE_BYTES,
    DEFAULT_NORMALIZED_IMAGE_MAX_BYTES, DEFAULT_NORMALIZED_IMAGE_MAX_DIMENSION,
    DEFAULT_NORMALIZED_IMAGE_MAX_PIXELS, MAX_IMAGE_COMPRESSION_CONCURRENCY, NormalizationPolicy,
};

/// Minimum divisor of the long edge after an oversized request image.
pub const DEFAULT_REQUEST_IMAGE_MIN_SHRINK_FACTOR: f64 = 1.1;
/// Fraction of the hard byte limit used to estimate the next request-image size.
pub const DEFAULT_REQUEST_IMAGE_BYTE_HEADROOM: f64 = 0.95;

/// Wire configuration: every field is optional and defaults resolve here.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct Config {
    /// Explicit harness home; omitted follows `DSH_HOME`, then `~/.dsh`.
    pub dsh_home: Option<String>,
    pub max_image_bytes: Option<u64>,
    pub max_images_per_message: Option<u64>,
    pub max_message_image_bytes: Option<u64>,
    pub max_image_pixels: Option<u64>,
    pub max_image_dimension: Option<u64>,
    pub normalized_image_max_pixels: Option<u64>,
    pub normalized_image_max_dimension: Option<u64>,
    pub normalized_image_max_bytes: Option<u64>,
    pub image_compression_concurrency: Option<f64>,
    pub request_image_min_shrink_factor: Option<f64>,
    pub request_image_byte_headroom: Option<f64>,
}

/// A rejected configuration value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// Encoder controls of one request-image transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RequestImageResizePolicy {
    /// Minimum divisor of the long edge after an oversized encoding.
    pub min_shrink_factor: f64,
    /// Fraction of the hard byte limit used to estimate the next size.
    pub byte_headroom: f64,
}

impl Default for RequestImageResizePolicy {
    fn default() -> Self {
        Self {
            min_shrink_factor: DEFAULT_REQUEST_IMAGE_MIN_SHRINK_FACTOR,
            byte_headroom: DEFAULT_REQUEST_IMAGE_BYTE_HEADROOM,
        }
    }
}

/// Fully resolved deployment configuration.
#[derive(Debug, Clone)]
pub struct ResolvedConfig {
    /// Resolved Harness home.
    pub dsh_home: PathBuf,
    /// Admission limits passed to the service.
    pub limits: ImageAttachmentLimits,
    /// Provider-independent normalization policy.
    pub normalization: NormalizationPolicy,
    /// Instance-level compression bound.
    pub compression_concurrency: usize,
    /// Request-image encoder controls.
    pub request_image: RequestImageResizePolicy,
}

fn integer(field: &str, value: Option<u64>, default: u64) -> Result<u64, ConfigError> {
    match value.unwrap_or(default) {
        value if value >= 1 => Ok(value),
        _ => Err(ConfigError(format!(
            "attachment-local: {field} must be an integer greater than or equal to 1"
        ))),
    }
}

impl ResolvedConfig {
    /// Resolve defaults, validate, and derive the storage roots. Validation
    /// order matches the oracle constructor, so the first reported failure is
    /// the same one.
    pub fn resolve(config: Config) -> Result<Self, ConfigError> {
        let dsh_home = resolve_dsh_home_env(config.dsh_home.as_deref());
        let limits = ImageAttachmentLimits {
            max_image_bytes: integer(
                "maxImageBytes",
                config.max_image_bytes,
                DEFAULT_MAX_IMAGE_BYTES,
            )?,
            max_images_per_message: u32::try_from(integer(
                "maxImagesPerMessage",
                config.max_images_per_message,
                DEFAULT_MAX_IMAGES_PER_MESSAGE as u64,
            )?)
            .map_err(|_| {
                ConfigError(
                    "attachment-local: maxImagesPerMessage exceeds the supported range".into(),
                )
            })?,
            max_message_image_bytes: integer(
                "maxMessageImageBytes",
                config.max_message_image_bytes,
                DEFAULT_MAX_MESSAGE_IMAGE_BYTES,
            )?,
            max_image_pixels: integer(
                "maxImagePixels",
                config.max_image_pixels,
                DEFAULT_MAX_IMAGE_PIXELS,
            )?,
            max_image_dimension: u32::try_from(integer(
                "maxImageDimension",
                config.max_image_dimension,
                u64::from(DEFAULT_MAX_IMAGE_DIMENSION),
            )?)
            .map_err(|_| {
                ConfigError("attachment-local: maxImageDimension exceeds the supported range".into())
            })?,
            media_types: vec![
                ImageMediaType::Png,
                ImageMediaType::Jpeg,
                ImageMediaType::WebP,
                ImageMediaType::Gif,
            ],
        };
        let normalization = NormalizationPolicy {
            max_pixels: integer(
                "normalizedImageMaxPixels",
                config.normalized_image_max_pixels,
                DEFAULT_NORMALIZED_IMAGE_MAX_PIXELS,
            )?,
            max_dimension: u32::try_from(integer(
                "normalizedImageMaxDimension",
                config.normalized_image_max_dimension,
                u64::from(DEFAULT_NORMALIZED_IMAGE_MAX_DIMENSION),
            )?)
            .map_err(|_| {
                ConfigError(
                    "attachment-local: normalizedImageMaxDimension exceeds the supported range"
                        .into(),
                )
            })?,
            max_bytes: usize::try_from(integer(
                "normalizedImageMaxBytes",
                config.normalized_image_max_bytes,
                DEFAULT_NORMALIZED_IMAGE_MAX_BYTES as u64,
            )?)
            .map_err(|_| {
                ConfigError(
                    "attachment-local: normalizedImageMaxBytes exceeds the supported range".into(),
                )
            })?,
        };
        let min_shrink_factor = config
            .request_image_min_shrink_factor
            .unwrap_or(DEFAULT_REQUEST_IMAGE_MIN_SHRINK_FACTOR);
        if !min_shrink_factor.is_finite() || min_shrink_factor <= 1.0 {
            return Err(ConfigError(
                "attachment-local: requestImageMinShrinkFactor must be a finite number greater than one".into(),
            ));
        }
        let byte_headroom = config
            .request_image_byte_headroom
            .unwrap_or(DEFAULT_REQUEST_IMAGE_BYTE_HEADROOM);
        if !byte_headroom.is_finite() || byte_headroom <= 0.0 || byte_headroom > 1.0 {
            return Err(ConfigError(
                "attachment-local: requestImageByteHeadroom must be a finite number in (0, 1]".into(),
            ));
        }
        let compression_concurrency = config
            .image_compression_concurrency
            .unwrap_or(DEFAULT_IMAGE_COMPRESSION_CONCURRENCY as f64);
        if !compression_concurrency.is_finite()
            || compression_concurrency.fract() != 0.0
            || !(1.0..=MAX_IMAGE_COMPRESSION_CONCURRENCY as f64).contains(&compression_concurrency)
        {
            return Err(ConfigError(format!(
                "attachment-local: imageCompressionConcurrency must be an integer from 1 through {MAX_IMAGE_COMPRESSION_CONCURRENCY}"
            )));
        }
        Ok(Self {
            dsh_home,
            limits,
            normalization,
            compression_concurrency: compression_concurrency as usize,
            request_image: RequestImageResizePolicy {
                min_shrink_factor,
                byte_headroom,
            },
        })
    }

    /// Absolute versioned storage root: `<home>/attachments/v1`.
    pub fn root(&self) -> PathBuf {
        self.dsh_home.join("attachments").join("v1")
    }

    /// Absolute request-image cache root: `<home>/cache/attachments`.
    pub fn cache_root(&self) -> PathBuf {
        self.dsh_home
            .join(DshHomeCategory::Cache.as_str())
            .join("attachments")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn wire(value: dsh_prelude::serde_json::Value) -> Config {
        dsh_prelude::serde_json::from_value(value).expect("config decodes")
    }

    #[test]
    fn every_omitted_limit_resolves_to_its_documented_default() {
        let resolved = ResolvedConfig::resolve(wire(dsh_prelude::serde_json::json!({
            "dshHome": "/tmp/dsh-attachment-config-defaults",
        })))
        .unwrap();
        assert_eq!(
            resolved.root(),
            Path::new("/tmp/dsh-attachment-config-defaults/attachments/v1")
        );
        assert_eq!(
            resolved.cache_root(),
            Path::new("/tmp/dsh-attachment-config-defaults/cache/attachments")
        );
        assert_eq!(resolved.limits.max_image_bytes, 50 * 1024 * 1024);
        assert_eq!(resolved.limits.max_images_per_message, 20);
        assert_eq!(resolved.limits.max_message_image_bytes, 200 * 1024 * 1024);
        assert_eq!(resolved.limits.max_image_pixels, 64_000_000);
        assert_eq!(resolved.limits.max_image_dimension, 65_535);
        assert_eq!(
            resolved.limits.media_types,
            [
                ImageMediaType::Png,
                ImageMediaType::Jpeg,
                ImageMediaType::WebP,
                ImageMediaType::Gif
            ]
        );
        assert_eq!(resolved.normalization.max_pixels, 2048 * 2048);
        assert_eq!(resolved.normalization.max_dimension, 8192);
        assert_eq!(resolved.normalization.max_bytes, 4 * 1024 * 1024);
        assert_eq!(resolved.compression_concurrency, 2);
        assert_eq!(resolved.request_image.min_shrink_factor, 1.1);
        assert_eq!(resolved.request_image.byte_headroom, 0.95);
    }

    #[test]
    fn compression_concurrency_accepts_one_and_rejects_out_of_range_values() {
        let accepted = ResolvedConfig::resolve(wire(dsh_prelude::serde_json::json!({
            "dshHome": "/tmp/dsh-attachment-config-concurrency",
            "imageCompressionConcurrency": 8,
        })))
        .unwrap()
        .compression_concurrency;
        assert_eq!(accepted, 8);
        for value in [0.0, 1.5, 9.0] {
            let error = ResolvedConfig::resolve(wire(dsh_prelude::serde_json::json!({
                "dshHome": "/tmp/dsh-attachment-config-concurrency",
                "imageCompressionConcurrency": value,
            })))
            .err()
            .expect("out-of-range concurrency rejected");
            assert_eq!(
                error.0,
                "attachment-local: imageCompressionConcurrency must be an integer from 1 through 8"
            );
        }
    }

    #[test]
    fn request_image_controls_reject_the_oracle_boundaries() {
        for value in [0.0, 1.0] {
            let error = ResolvedConfig::resolve(wire(dsh_prelude::serde_json::json!({
                "requestImageMinShrinkFactor": value,
            })))
            .err()
            .expect("non-shrinking factor rejected");
            assert_eq!(
                error.0,
                "attachment-local: requestImageMinShrinkFactor must be a finite number greater than one"
            );
        }
        for value in [0.0, 1.1] {
            let error = ResolvedConfig::resolve(wire(dsh_prelude::serde_json::json!({
                "requestImageByteHeadroom": value,
            })))
            .err()
            .expect("headroom outside (0, 1] rejected");
            assert_eq!(
                error.0,
                "attachment-local: requestImageByteHeadroom must be a finite number in (0, 1]"
            );
        }
        assert!(
            ResolvedConfig::resolve(wire(dsh_prelude::serde_json::json!({
                "requestImageByteHeadroom": 1.0,
            })))
            .is_ok()
        );
    }

    #[test]
    fn admission_limits_must_stay_positive() {
        let error = ResolvedConfig::resolve(wire(dsh_prelude::serde_json::json!({
            "maxImagesPerMessage": 0,
        })))
        .err()
        .expect("zero image count rejected");
        assert_eq!(
            error.0,
            "attachment-local: maxImagesPerMessage must be an integer greater than or equal to 1"
        );
    }
}
