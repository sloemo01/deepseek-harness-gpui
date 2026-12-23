//! Cordis face of `@deepseek-ai/dsh-attachment-local`.
//!
//! The oracle plugin is a service class deriving `AttachmentStore` and
//! published as `attachments`; its `Config` schema is the deployment surface
//! this module resolves. Mounting publishes the sized store cell the native
//! command plane reads; teardown drops it.

use std::sync::Arc;

use dsh_attachment_attachment::units::u009a::store::{
    ATTACHMENTS_SERVICE_KEY, AttachmentStore, AttachmentStoreProvider,
};
use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};

use crate::units::u009b::canonical_store::LocalAttachmentStore;
use crate::units::u009b::config::{Config, ResolvedConfig};

/// Plugin name used in activation diagnostics.
pub const PLUGIN_NAME: &str = "attachment-local";

/// Publishes one [`LocalAttachmentStore`] built from the resolved deployment
/// configuration.
pub struct AttachmentLocalPlugin {
    config: ResolvedConfig,
}

impl AttachmentLocalPlugin {
    /// Resolve a raw `Config` value once, at load time, so a rejected
    /// deployment option fails before the service appears.
    pub fn resolve(value: Value) -> Result<Self> {
        let config: Config =
            dsh_prelude::serde_json::from_value(value).map_err(|error| {
                anyhow!("attachment-local config: {error}")
            })?;
        let config = ResolvedConfig::resolve(config)
            .map_err(|error| anyhow!("{error}"))?;
        Ok(Self { config })
    }

    /// Build the plugin from an already resolved configuration.
    pub fn with_config(config: ResolvedConfig) -> Self {
        Self { config }
    }

    /// The resolved storage roots and policies this mount uses.
    pub fn config(&self) -> &ResolvedConfig {
        &self.config
    }

    /// Open the store this plugin publishes.
    pub fn store(&self) -> LocalAttachmentStore {
        LocalAttachmentStore::open_configured(&self.config)
    }
}

#[async_trait]
impl Plugin for AttachmentLocalPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let store: Arc<dyn AttachmentStore> = Arc::new(self.store());
        ctx.provide(
            ATTACHMENTS_SERVICE_KEY,
            Arc::new(AttachmentStoreProvider(store)),
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_attachment_attachment::units::u009a::types::{
        ImageMediaType, ImageRequestTarget, SaveFileAttachment, SaveImageAttachment,
    };
    use dsh_cordis::Runtime;
    use dsh_prelude::{bytes::Bytes, serde_json::json};

    fn png(width: u32, height: u32) -> Bytes {
        let image = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x * 3) as u8, (y * 5) as u8, 0x40])
        });
        let mut data = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut data, image::ImageFormat::Png)
            .unwrap();
        data.into_inner().into()
    }

    fn test_home(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "dsh-attachment-plugin-{name}-{}",
            dsh_prelude::uuid::Uuid::new_v4()
        ))
    }

    #[tokio::test]
    async fn mounting_publishes_the_attachment_store() {
        let home = test_home("mount");
        let plugin = AttachmentLocalPlugin::resolve(json!({
            "dshHome": home.to_string_lossy(),
            "imageCompressionConcurrency": 1,
        }))
        .unwrap();
        let mut runtime = Runtime::new();
        runtime.mount(&plugin).await.unwrap();
        let store = runtime
            .get::<AttachmentStoreProvider>(ATTACHMENTS_SERVICE_KEY)
            .expect("attachments service is published")
            .0
            .clone();
        assert_eq!(store.image_limits().max_image_bytes, 50 * 1024 * 1024);
        assert_eq!(store.image_limits().max_images_per_message, 20);

        let reference = store
            .save_image(SaveImageAttachment {
                data: png(4, 2),
                media_type: ImageMediaType::Png,
                name: Some("pixel.png".into()),
            })
            .await
            .unwrap();
        let digest = reference.attachment_id.as_str().trim_start_matches("sha256:");
        let expected = home
            .join("attachments")
            .join("v1")
            .join("objects")
            .join(&digest[..2])
            .join(digest);
        assert_eq!(
            store.image_host_path(&reference),
            Some(expected.to_string_lossy().into_owned())
        );
        assert!(expected.exists(), "{} is missing", expected.display());
        assert_eq!(store.read_image(&reference).await.unwrap().data, png(4, 2));

        let file = store
            .save_file(SaveFileAttachment {
                data: Bytes::from_static(b"\x00\x01\x02"),
                name: Some("notes.bin".into()),
            })
            .await
            .unwrap();
        let file_digest = file.attachment_id.as_str().trim_start_matches("sha256:");
        let file_path = std::path::PathBuf::from(store.file_host_path(&file).unwrap());
        assert!(file_path.starts_with(
            home.join("attachments")
                .join("v1")
                .join("files")
                .join(&file_digest[..2])
                .join(file_digest)
        ));
        assert_eq!(std::fs::read(&file_path).unwrap(), b"\x00\x01\x02");
        runtime.shutdown().await;
        let _ = std::fs::remove_dir_all(&home);
    }

    #[tokio::test]
    async fn request_images_are_cached_below_the_harness_cache_root() {
        let home = test_home("cache-root");
        let plugin =
            AttachmentLocalPlugin::resolve(json!({ "dshHome": home.to_string_lossy() })).unwrap();
        let mut runtime = Runtime::new();
        runtime.mount(&plugin).await.unwrap();
        let store = runtime
            .get::<AttachmentStoreProvider>(ATTACHMENTS_SERVICE_KEY)
            .expect("attachments service is published")
            .0
            .clone();
        let reference = store
            .save_image(SaveImageAttachment {
                data: png(64, 32),
                media_type: ImageMediaType::Png,
                name: None,
            })
            .await
            .unwrap();
        let request = store
            .read_image_request(
                &reference,
                ImageRequestTarget {
                    width: 16,
                    height: 16,
                    max_image_bytes: 4_096,
                    image_target_bytes: 4_096,
                },
            )
            .await
            .unwrap();
        assert_eq!((request.width, request.height), (16, 8));
        let digest = request.variant_id.as_str().trim_start_matches("sha256:");
        let cached = home
            .join("cache")
            .join("attachments")
            .join("request-images")
            .join(&digest[..2])
            .join(digest);
        assert!(cached.exists(), "{} is missing", cached.display());
        assert!(
            !home
                .join("attachments")
                .join("v1")
                .join("request-images")
                .exists()
        );
        runtime.shutdown().await;
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn rejected_deployment_options_fail_before_mounting() {
        let error = AttachmentLocalPlugin::resolve(json!({ "imageCompressionConcurrency": 9 }))
            .err()
            .expect("out-of-range concurrency rejected");
        assert_eq!(
            format!("{error:#}"),
            "attachment-local: imageCompressionConcurrency must be an integer from 1 through 8"
        );
        let error = AttachmentLocalPlugin::resolve(json!({ "requestImageByteHeadroom": 1.5 }))
            .err()
            .expect("headroom outside (0, 1] rejected");
        assert_eq!(
            format!("{error:#}"),
            "attachment-local: requestImageByteHeadroom must be a finite number in (0, 1]"
        );
        let error = AttachmentLocalPlugin::resolve(json!({ "maxImageBytes": "big" }))
            .err()
            .expect("wrong number type rejected");
        assert!(
            format!("{error:#}").starts_with("attachment-local config: "),
            "{error:#}"
        );
    }
}
