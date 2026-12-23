//! Stored pictures for Messages requests, sent inline as Base64.
//!
//! Rust migration of `packages/llm/llm-deepseek/src/images.ts`. The Files
//! upload route has no native store, so every request takes the oracle's
//! bounded inline representation.

use std::collections::HashMap;
use std::sync::Arc;

use dsh_llm_llm::units::u085a::{
    GenerateOptions, ImageAttachmentRef, ImageBudgetRepresentation, LlmError,
    LlmImageRequestBudget, ModelModality, RequestImageAttachment, RequestMessage,
    offloaded_image_text, project_offloaded_images, request_image_budget_failure,
    unique_request_image_refs,
};
use tokio_util::sync::CancellationToken;

use super::request_pricing::{ImageRequestTarget, resolve_request_image_target};
use super::types::{BoxFutureSend, DeepSeekConnectionOptions, ImageAttachmentAccessResolver};

/// Reads one stored picture re-encoded for a request target.
pub type ReadRequestImage = Arc<
    dyn Fn(
            ImageAttachmentRef,
            ImageRequestTarget,
            Option<CancellationToken>,
        ) -> BoxFutureSend<Result<RequestImageAttachment, LlmError>>
        + Send
        + Sync,
>;

/// Stored pictures as one mounted route reaches them.
#[derive(Clone)]
pub struct DeepSeekImages {
    pub read: ReadRequestImage,
    /// Path at which the model's tools can read a picture.
    pub access: ImageAttachmentAccessResolver,
}

/// Builds [`DeepSeekImages`] from the context a route plugin is applied to.
pub type MountImages = Arc<dyn Fn(&dsh_cordis::Context) -> DeepSeekImages + Send + Sync>;

/// A request's history without offloaded pictures, and the bytes of the rest
/// keyed by attachment id.
pub struct PreparedImages {
    pub messages: Vec<RequestMessage>,
    pub versions: HashMap<String, RequestImageAttachment>,
}

/// Read the pictures `options` refers to. History without pictures needs
/// neither a vision model nor `images`. Pictures over the inline budget of the
/// connection raise `IMAGE_OFFLOAD_REQUIRED`.
pub async fn prepare_images(
    options: &GenerateOptions,
    connection: &DeepSeekConnectionOptions,
    images: Option<&DeepSeekImages>,
) -> Result<PreparedImages, LlmError> {
    let messages = project_offloaded_images(&options.messages, |reference| {
        let access = images.and_then(|images| (images.access)(reference));
        offloaded_image_text(
            reference,
            access.as_ref().map(|access| access.readonly_path.as_str()),
        )
    });
    let references = unique_request_image_refs(&messages);
    let mut versions = HashMap::new();
    if references.is_empty() {
        return Ok(PreparedImages { messages, versions });
    }
    let model = connection
        .models
        .iter()
        .find(|entry| entry.id == options.model)
        .filter(|entry| {
            entry
                .input_modalities
                .as_ref()
                .is_some_and(|modalities| modalities.contains(&ModelModality::Image))
        });
    let (Some(model), Some(images)) = (model, images) else {
        return Err(LlmError::new(
            "DeepSeek Messages image input requires a vision model and attachment service",
            "UNSUPPORTED_CONTENT",
        ));
    };
    if messages.iter().any(|message| {
        !matches!(message.role(), "user" | "tool")
            && message.content().iter().any(|block| block.is_image())
    }) {
        return Err(LlmError::new(
            "DeepSeek Messages supports images only in user messages and tool results",
            "UNSUPPORTED_CONTENT",
        ));
    }
    for reference in references {
        let target =
            resolve_request_image_target(model, reference.width.into(), reference.height.into());
        let id = reference.attachment_id.to_string();
        let version = (images.read)(reference, target, options.signal.clone()).await?;
        versions.insert(id, version);
    }
    let budget = LlmImageRequestBudget {
        representation: ImageBudgetRepresentation::Base64,
        max_bytes: Some(connection.max_inline_request_image_bytes as f64),
        max_images: Some(connection.max_images_per_request as f64),
        byte_quantum: Some(connection.inline_image_offload_byte_quantum as f64),
        count_quantum: Some(connection.image_offload_count_quantum as f64),
    };
    if let Some(failure) = request_image_budget_failure(
        &messages,
        &versions,
        &budget,
        "DeepSeek Messages base64 request images exceed the route budget",
    ) {
        return Err(LlmError::with_failure(failure));
    }
    Ok(PreparedImages { messages, versions })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u087a::serialize_messages_request_body;
    use crate::units::u087b::config::{DeepSeekOptions, resolve_adapter_options};
    use crate::units::u087b::types::ImageAttachmentAccess;
    use serde_json::json;

    fn connection() -> DeepSeekConnectionOptions {
        resolve_adapter_options(&DeepSeekOptions::default(), None).unwrap()
    }

    fn model(connection: &DeepSeekConnectionOptions, vision: bool) -> String {
        let accepts = |entry: &&super::super::types::DeepSeekCatalogModel| {
            entry
                .input_modalities
                .as_ref()
                .is_some_and(|modalities| modalities.contains(&ModelModality::Image))
                == vision
        };
        connection.models.iter().find(accepts).unwrap().id.clone()
    }

    fn picture(id: u8, offloaded: bool) -> serde_json::Value {
        json!({"type": "image", "offloaded": offloaded, "attachment": {
            "attachmentId": format!("sha256:{}", format!("{id:02x}").repeat(32)),
            "mediaType": "image/png", "bytes": 3, "width": 64, "height": 32,
        }})
    }

    fn request(model: String, content: Vec<serde_json::Value>) -> GenerateOptions {
        serde_json::from_value(json!({
            "provider": "deepseek", "model": model,
            "messages": [{"role": "user", "content": content, "source": {"by": "human"}}],
        }))
        .unwrap()
    }

    fn images(bytes: u64) -> DeepSeekImages {
        DeepSeekImages {
            read: Arc::new(move |reference, target, _| {
                let version = RequestImageAttachment {
                    variant_id: serde_json::from_value(json!("picture")).unwrap(),
                    media_type: reference.media_type,
                    attachment: reference,
                    data: vec![1, 2, 3].into(),
                    bytes,
                    width: target.width as u32,
                    height: target.height as u32,
                    depth: serde_json::from_value(json!("uchar")).unwrap(),
                    space: serde_json::from_value(json!("srgb")).unwrap(),
                    has_alpha: false,
                };
                Box::pin(async move { Ok(version) })
            }),
            access: Arc::new(|_| {
                Some(ImageAttachmentAccess {
                    readonly_path: "/stored/picture.png".into(),
                })
            }),
        }
    }

    #[tokio::test]
    async fn a_picture_is_sent_inline_with_its_path() {
        let connection = connection();
        let options = request(model(&connection, true), vec![picture(1, false)]);
        let images = images(3);
        let prepared = prepare_images(&options, &connection, Some(&images))
            .await
            .unwrap();
        let options = GenerateOptions {
            messages: prepared.messages,
            ..options
        };
        let body = serialize_messages_request_body(
            &options,
            &prepared.versions,
            None,
            Some(&images.access),
            true,
        )
        .unwrap();
        let content = &body["messages"][0]["content"];
        assert!(
            content[0]["text"]
                .as_str()
                .unwrap()
                .contains("/stored/picture.png")
        );
        assert_eq!(
            content[1],
            json!({"type": "image", "source": {
                "type": "base64", "media_type": "image/png", "data": "AQID",
            }})
        );
    }

    #[tokio::test]
    async fn an_offloaded_picture_becomes_text_on_any_model() {
        let connection = connection();
        let options = request(model(&connection, false), vec![picture(1, true)]);
        let prepared = prepare_images(&options, &connection, None).await.unwrap();
        assert!(prepared.versions.is_empty());
        assert!(!prepared.messages[0].content()[0].is_image());
    }

    #[tokio::test]
    async fn a_text_model_refuses_a_picture() {
        let connection = connection();
        let options = request(model(&connection, false), vec![picture(1, false)]);
        let error = prepare_images(&options, &connection, Some(&images(3)))
            .await
            .err()
            .unwrap();
        assert_eq!(error.failure.code, "UNSUPPORTED_CONTENT");
    }

    #[tokio::test]
    async fn pictures_over_the_budget_ask_for_offload() {
        let connection = connection();
        let pictures = (1..=3).map(|id| picture(id, false)).collect();
        let options = request(model(&connection, true), pictures);
        let large = images(connection.max_inline_request_image_bytes / 2);
        let error = prepare_images(&options, &connection, Some(&large))
            .await
            .err()
            .unwrap();
        assert_eq!(error.failure.code, "IMAGE_OFFLOAD_REQUIRED");
        assert!(error.failure.offload_images.is_some_and(|count| count > 0.0));
    }
}
