use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use dsh_llm_llm::units::u085a::{ImageAttachmentRef, LlmError, RequestImageAttachment};
use dsh_llm_llm::units::u085b::types::GenerateOptions;
use dsh_llm_llm::units::u085c::LlmAdapter;
use futures::{StreamExt, stream::BoxStream};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::units::u084a::adapter::{
    PiAiAdapter, PiAiAdapterOptions, PiAiRuntime, PiAiStreamOptions,
};
use crate::units::u084a::compose::{CanonicalPiAiAdapter, adapter_profiles_from_config};
use crate::units::u084a::model::PiAiModel;
use crate::units::u084c::prefix_binding::PrefixBoundContext;

use super::config::{NoInstalledCatalog, resolve_profiles_with_catalog};
use super::context::{
    ImageRequestTarget, PiAttachmentStore, PiImageRequestContext, to_pi_context_with_images,
};

const TARGET_CAPTURED: &str = "TEST_IMAGE_TARGET_CAPTURED";

#[derive(Default)]
struct CaptureTarget(Mutex<Option<ImageRequestTarget>>);

impl PiAttachmentStore for CaptureTarget {
    fn read_image_request<'a>(
        &'a self,
        _reference: &'a ImageAttachmentRef,
        target: ImageRequestTarget,
        _signal: Option<CancellationToken>,
    ) -> Pin<Box<dyn Future<Output = Result<RequestImageAttachment, LlmError>> + Send + 'a>> {
        assert!(self.0.lock().unwrap().replace(target).is_none());
        // Stop at the resize target so the tests need no encoded image or provider connection.
        Box::pin(async {
            Err(LlmError::new(
                "Captured request image target",
                TARGET_CAPTURED,
            ))
        })
    }
}

struct UnusedRuntime;

#[async_trait::async_trait]
impl PiAiRuntime for UnusedRuntime {
    async fn stream_simple(
        &self,
        _model: PiAiModel,
        _context: PrefixBoundContext,
        _stream_options: PiAiStreamOptions,
    ) -> Result<BoxStream<'static, dsh_llm_llm::units::u085a::StreamChunk>, LlmError> {
        panic!("the attachment test must not reach the provider runtime")
    }
}

fn screenshot(width: u32, height: u32) -> ImageAttachmentRef {
    serde_json::from_value(json!({
        "attachmentId": "synthetic-screenshot",
        "mediaType": "image/png",
        "bytes": 16,
        "width": width,
        "height": height,
    }))
    .unwrap()
}

fn request(image: &ImageAttachmentRef) -> GenerateOptions {
    serde_json::from_value(json!({
        "provider": "custom",
        "model": "vision",
        "messages": [{"role": "user", "content": [{"type": "image", "attachment": image}]}],
    }))
    .unwrap()
}

fn custom_adapter(
    resize: Option<Value>,
    max_dimension: Option<u64>,
    pixel_budget: Option<u64>,
) -> (CanonicalPiAiAdapter, Arc<CaptureTarget>) {
    let providers = serde_json::from_value(json!({
        "custom": {
            "api": "openai-completions",
            "baseURL": "https://example.test/v1",
            "models": [{"id": "vision", "input": ["text", "image"]}],
            "requestImageMaxDimension": max_dimension,
            "requestImagePixelBudget": pixel_budget,
        }
    }))
    .unwrap();
    let mut resolved =
        resolve_profiles_with_catalog(Some(&providers), "strict", &NoInstalledCatalog).unwrap();
    if let Some(resize) = resize {
        resolved
            .get_mut("custom")
            .unwrap()
            .pi_provider
            .as_mut()
            .unwrap()
            .models[0]
            .input_limits = Some(json!({"images": {"resize": resize}}));
    }
    let profiles = Arc::new(adapter_profiles_from_config(&resolved).unwrap());
    let store = Arc::new(CaptureTarget::default());
    let adapter = PiAiAdapter::new(PiAiAdapterOptions {
        configurable_providers: Vec::new(),
        profiles: Box::new(move || profiles.clone()),
        resolve_api_key: Box::new(|_, _| Box::pin(async { Ok(None) })),
        runtime: Arc::new(UnusedRuntime),
        prepare_headers: None,
        resolve_attachments: Some(Box::new({
            let store = store.clone();
            move || Some(store.clone())
        })),
        resolve_image_access: None,
        on_replay_degrade: None,
        on_thinking_omitted: None,
    });
    (CanonicalPiAiAdapter::new(Arc::new(adapter)), store)
}

async fn assert_target(
    adapter: &CanonicalPiAiAdapter,
    store: &CaptureTarget,
    image: ImageAttachmentRef,
    expected: (u32, u32),
) {
    let projection = adapter.image_request_target("custom", "vision", &image);
    let err = adapter
        .stream(request(&image))
        .next()
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(err.failure.code, TARGET_CAPTURED);
    let target = store.0.lock().unwrap().take().unwrap();
    assert_eq!((target.width, target.height), expected);
    assert_eq!((projection.width, projection.height), expected);
}

#[tokio::test]
async fn custom_model_caps_both_screenshot_orientations_without_upscaling() {
    let (adapter, store) = custom_adapter(None, None, None);
    assert_target(&adapter, &store, screenshot(600, 6000), (200, 2000)).await;
    assert_target(&adapter, &store, screenshot(6000, 600), (2000, 200)).await;
    assert_target(&adapter, &store, screenshot(600, 800), (600, 800)).await;
}

#[tokio::test]
async fn explicit_image_limits_win_and_pixel_budget_still_applies() {
    let (adapter, store) = custom_adapter(Some(json!({"maxHeight": 8000})), None, None);
    assert_target(&adapter, &store, screenshot(600, 6000), (600, 6000)).await;
    assert_target(&adapter, &store, screenshot(6000, 600), (2000, 200)).await;

    let (adapter, store) = custom_adapter(
        Some(json!({"maxWidth": 1000, "maxHeight": 8000})),
        Some(3000),
        None,
    );
    assert_target(&adapter, &store, screenshot(600, 6000), (300, 3000)).await;
    assert_target(&adapter, &store, screenshot(6000, 600), (3000, 300)).await;

    let (adapter, store) = custom_adapter(None, None, Some(250_000));
    assert_target(&adapter, &store, screenshot(1000, 1000), (500, 500)).await;
}

#[tokio::test]
async fn context_without_image_policy_caps_screenshot_edges() {
    let store = Arc::new(CaptureTarget::default());
    let context = PiImageRequestContext {
        attachments: store.clone(),
        resolve_image_access: Arc::new(|_| None),
        max_request_image_bytes: None,
        max_request_images: None,
        image_offload_count_quantum: None,
        request_image_policy: None,
    };
    let result = to_pi_context_with_images(
        &request(&screenshot(600, 6000)),
        context,
        false,
        |_| {},
        None,
    )
    .await;
    assert_eq!(result.unwrap_err().failure.code, TARGET_CAPTURED);
    let target = store.0.lock().unwrap().take().unwrap();
    assert_eq!((target.width, target.height), (200, 2000));
}
