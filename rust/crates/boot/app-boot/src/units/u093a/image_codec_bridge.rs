//! Image conversion for the worker's `attachments` service.
//!
//! `@deepseek-ai/dsh-attachment-local` runs in the plugin worker and keeps its
//! store layout, files and limits. Its image methods convert pictures with the
//! `sharp` native module; they call here instead, and the native store performs
//! them over the same directories and the same configuration.

use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use dsh_attachment_attachment::units::u009a::error::AttachmentError;
use dsh_attachment_attachment::units::u009a::store::AttachmentStore;
use dsh_attachment_attachment::units::u009a::types::{ImageMediaType, SaveImageAttachment};
use dsh_attachment_attachment_local::units::u009b::canonical_store::LocalAttachmentStore;
use dsh_attachment_attachment_local::units::u009b::config::{Config, ResolvedConfig};
use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_prelude::serde::{self, Deserialize};
use dsh_prelude::serde_json::{self, Value, json};

const PREFIX: &str = "attachments/";

/// Host-side owner of the worker attachment store's image operations.
#[derive(Default)]
pub struct ImageCodecBridgeHandler {
    /// The store last used, with the configuration it was opened from.
    store: Mutex<Option<(Value, Arc<LocalAttachmentStore>)>>,
}

#[derive(Deserialize)]
#[serde(crate = "self::serde", rename_all = "camelCase")]
struct WireImage {
    media_type: ImageMediaType,
    name: Option<String>,
    data: String,
}

impl ImageCodecBridgeHandler {
    fn store(&self, config: &Value) -> Result<Arc<LocalAttachmentStore>, String> {
        let mut current = self.store.lock().expect("attachment store poisoned");
        if let Some((opened, store)) = current.as_ref()
            && opened == config
        {
            return Ok(store.clone());
        }
        let parsed: Config = parse(config, "configuration")?;
        let resolved = ResolvedConfig::resolve(parsed).map_err(|error| error.to_string())?;
        let store = Arc::new(LocalAttachmentStore::open_configured(&resolved));
        *current = Some((config.clone(), store.clone()));
        Ok(store)
    }

    async fn dispatch(&self, method: &str, params: &Value) -> Result<Value, String> {
        let store = self.store(&params["config"])?;
        match method {
            "validateImage" => {
                store.validate_image(&image(&params["image"])?).await.map_err(coded)?;
                Ok(Value::Null)
            }
            "saveImage" => {
                let saved = store.save_image(image(&params["image"])?).await.map_err(coded)?;
                to_json(saved)
            }
            "saveImages" => {
                let images = params["images"].as_array().ok_or("saveImages expects images")?;
                let images = images.iter().map(image).collect::<Result<Vec<_>, _>>()?;
                to_json(store.save_images(images).await.map_err(coded)?)
            }
            "readImageRequest" => {
                let request = store
                    .read_image_request(
                        &parse(&params["ref"], "image reference")?,
                        parse(&params["target"], "image target")?,
                    )
                    .await
                    .map_err(coded)?;
                Ok(json!({
                    "variantId": request.variant_id,
                    "attachment": request.attachment,
                    "data": BASE64.encode(&request.data),
                    "mediaType": request.media_type,
                    "bytes": request.bytes,
                    "width": request.width,
                    "height": request.height,
                    "depth": request.depth,
                    "space": request.space,
                    "hasAlpha": request.has_alpha,
                }))
            }
            other => Err(format!("unknown attachment operation {other}")),
        }
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for ImageCodecBridgeHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        self.dispatch(method, &params).await.map(Some)
    }
}

fn image(value: &Value) -> Result<SaveImageAttachment, String> {
    let wire: WireImage = parse(value, "image")?;
    let data = BASE64.decode(wire.data).map_err(|error| format!("invalid image bytes: {error}"))?;
    Ok(SaveImageAttachment { data: data.into(), media_type: wire.media_type, name: wire.name })
}

fn parse<T: serde::de::DeserializeOwned>(value: &Value, what: &str) -> Result<T, String> {
    T::deserialize(value).map_err(|error| format!("invalid attachment {what}: {error}"))
}

fn to_json(value: impl serde::Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

/// The `{code, message}` envelope the worker rebuilds into `AttachmentError`.
fn coded(error: AttachmentError) -> String {
    json!({ "code": error.code, "message": error.message }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec, NodeJsBridge};

    const ERRORS: &str = r#"
export class AttachmentError extends Error {
  constructor(message, code) { super(message); this.name = 'AttachmentError'; this.code = code; }
}
"#;

    /// The members of the plugin's store the worker reads, with image methods
    /// that fail the way they do when `sharp` cannot load.
    const STORE: &str = r#"
import { AttachmentError } from '@deepseek-ai/dsh-attachment';
const broken = async () => { throw new Error('Could not load the "sharp" module'); };
export class LocalAttachmentStore {
  root = `${process.env.STORE_HOME}/attachments/v1`;
  imageLimits = { maxImageBytes: 1e6, maxImagesPerMessage: 2, maxMessageImageBytes: 2e6, maxImagePixels: 1e6, maxImageDimension: 4096 };
  normalizationPolicy = { maxPixels: 1e6, maxDimension: 2048, maxBytes: 1e6 };
  requestImageResizePolicy = { minShrinkFactor: 1.1, byteHeadroom: 0.95 };
  imageCompressionConcurrency = 2;
  validateImageBatch(inputs) { if (inputs.length > 2) throw new AttachmentError('too many', 'TOO_MANY_IMAGES'); }
}
Object.assign(LocalAttachmentStore.prototype, { validateImage: broken, saveImage: broken, saveImages: broken, readImageRequest: broken });
export async function apply() {
  const store = new LocalAttachmentStore();
  const png = Buffer.from(process.env.STORE_PNG, 'base64');
  const image = { data: new Uint8Array(png), mediaType: 'image/png', name: 'a.png' };
  const ref = await store.saveImage(image);
  const request = await store.readImageRequest(ref, { width: 4, height: 4, maxImageBytes: 1e6, imageTargetBytes: 1e6 });
  const refusal = (promise) => promise.then(() => 'accepted', (error) => [error instanceof AttachmentError, error.code]);
  globalThis.__store = {
    ref: [ref.width, ref.height, ref.name],
    batch: (await store.saveImages([image, image])).map((saved) => saved.attachmentId === ref.attachmentId),
    request: [request.width, request.height, Buffer.isBuffer(request.data), request.data.length === request.bytes],
    valid: await refusal(store.validateImage(image)),
    broken: await refusal(store.saveImage({ ...image, data: Buffer.from('no picture') })),
    crowded: await refusal(store.saveImages([image, image, image])),
  };
}
"#;

    #[tokio::test]
    async fn the_plugins_store_converts_images_in_the_host() {
        let temp = tempfile::tempdir().unwrap();
        let package = |name: &str, source: &str| {
            let directory = temp.path().join("node_modules/@deepseek-ai").join(name);
            std::fs::create_dir_all(&directory).unwrap();
            let manifest = json!({ "name": format!("@deepseek-ai/{name}"), "type": "module", "exports": "./index.js" });
            std::fs::write(directory.join("package.json"), manifest.to_string()).unwrap();
            std::fs::write(directory.join("index.js"), source).unwrap();
        };
        // An 8 x 8 grey PNG.
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAAAAADhZOFXAAAADklEQVR4nGNogAIGyhgAgIQgAQ2AJGEAAAAASUVORK5CYII=";
        package("dsh-attachment", ERRORS);
        package(
            "dsh-attachment-local",
            &STORE
                .replace("process.env.STORE_HOME", &json!(temp.path().join("home")).to_string())
                .replace("process.env.STORE_PNG", &json!(png).to_string()),
        );
        let bridge = NodeJsBridge::default();
        bridge.add_host_service_handler(Arc::new(ImageCodecBridgeHandler::default()));
        let scope = EvalScope::new();
        let spec = JsPluginSpec::new("store", "@deepseek-ai/dsh-attachment-local")
            .with_base_url(temp.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        assert_eq!(
            bridge.eval_expression("globalThis.__store", &scope).await.unwrap().into_json(),
            json!({
                "ref": [8, 8, "a.png"],
                "batch": [true, true],
                "request": [4, 4, true, true],
                "valid": "accepted",
                "broken": [true, "INVALID_IMAGE"],
                "crowded": [true, "TOO_MANY_IMAGES"],
            })
        );
        bridge.shutdown().await.unwrap();
    }
}
