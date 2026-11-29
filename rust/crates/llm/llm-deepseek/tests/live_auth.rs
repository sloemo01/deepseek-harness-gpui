//! Live network verification of the DeepSeek auth paths and error states.
//!
//! These tests are `#[ignore]`d because they need network egress; the
//! streaming case needs a real credential. Run explicitly:
//!
//! ```sh
//! DEEPSEEK_API_KEY=... cargo test -p dsh-llm-llm-deepseek --test live_auth -- --ignored --nocapture
//! ```
//!
//! Memory note: each test streams at most one bounded response (128 max
//! tokens) and drops the stream before assertion, so nothing unbounded is
//! retained regardless of provider behavior.

use std::sync::Arc;

use futures::StreamExt;

use dsh_llm_llm::units::u085a::{
    ContentBlock, FinishReason, GenerateOptions, LlmAdapter, RequestMessage, RequestUserInput,
    StreamChunk,
};
use dsh_llm_llm_deepseek::units::u087a::{DeepSeekAdapter, PROVIDER_ID};

fn live_options() -> GenerateOptions {
    GenerateOptions {
        provider: PROVIDER_ID.into(),
        model: "deepseek-flash".into(),
        reasoning_effort: None,
        messages: vec![RequestMessage::UserInput(RequestUserInput::new(vec![
            ContentBlock::text_block("Reply with the single word: ok"),
        ]))],
        system: None,
        tools: None,
        tool_history: None,
        temperature: None,
        max_tokens: Some(128.0),
        stop: None,
        signal: None,
        session_id: None,
        purpose: None,
    }
}

/// A rejected credential surfaces as the oracle's `AUTH` error state, never a
/// generic transport failure: HTTP 401/403 and `authentication_error` classify
/// through `providerError` in `transport.rs`.
#[tokio::test]
#[ignore = "needs network egress to api.deepseek.com"]
async fn live_rejected_key_classifies_as_auth() {
    let key = "definitely-invalid-live-test-key".to_owned();
    let mut adapter = DeepSeekAdapter::new(Arc::new(move || Some(key.clone())));
    adapter.base_url = std::env::var("DEEPSEEK_TEST_BASE_URL")
        .unwrap_or_else(|_| "https://api.deepseek.com/anthropic".into());

    let outcome = LlmAdapter::stream(&adapter, live_options()).await;
    let failure = match outcome {
        Err(error) => error.failure,
        Ok(mut stream) => {
            let mut failure = None;
            while let Some(chunk) = stream.next().await {
                if let StreamChunk::Finish {
                    reason: FinishReason::Error { failure: f },
                    ..
                } = chunk
                {
                    failure = Some(f);
                    break;
                }
            }
            failure.expect("an invalid key must finish the stream with an error")
        }
    };
    assert_eq!(
        failure.code, "AUTH",
        "a rejected credential must classify as AUTH, got {failure:?}"
    );
}

/// A real key completes a bounded streamed generation. This verifies the auth
/// header path end to end: `resolveAuth` releases `x-api-key` headers, the
/// provider accepts them, and the stream translates to a terminal chunk.
#[tokio::test]
#[ignore = "needs network egress and DEEPSEEK_API_KEY"]
async fn live_streaming_generation_with_released_credential() {
    let Some(key) = std::env::var("DEEPSEEK_API_KEY").ok().filter(|key| !key.is_empty()) else {
        eprintln!("DEEPSEEK_API_KEY unset; skipping");
        return;
    };
    let credential = key.clone();
    let hook: dsh_llm_llm_deepseek::units::u087a::RequestAuthHook = Arc::new(move |_endpoint| {
        let mut headers = std::collections::BTreeMap::new();
        headers.insert("x-api-key".to_owned(), credential.clone());
        Box::pin(async move {
            Ok(Some(dsh_llm_llm_deepseek::units::u087b::types::DeepSeekRequestAuth {
                headers,
                revoked: None,
                on_request_error: None,
            }))
        })
    });
    let mut adapter = DeepSeekAdapter::new(Arc::new(move || Some(key.clone())));
    adapter.base_url = std::env::var("DEEPSEEK_TEST_BASE_URL")
        .unwrap_or_else(|_| "https://api.deepseek.com/anthropic".into());
    adapter.request_auth = Some(hook);

    let mut stream = LlmAdapter::stream(&adapter, live_options())
        .await
        .expect("a valid credential must dispatch");
    let mut saw_text = false;
    let mut terminal = None;
    while let Some(chunk) = stream.next().await {
        match &chunk {
            StreamChunk::TextDelta { .. } | StreamChunk::BlockStart { .. } => saw_text = true,
            StreamChunk::Finish { .. } => {
                terminal = Some(chunk);
                break;
            }
            _ => {}
        }
    }
    let terminal = terminal.expect("a live stream must terminate");
    match terminal {
        StreamChunk::Finish { reason, .. } => {
            assert!(
                !matches!(reason, FinishReason::Error { .. }),
                "live generation must not finish with an error: {reason:?}"
            );
        }
        other => panic!("expected a finish chunk, got {other:?}"),
    }
    assert!(saw_text, "live generation must produce content blocks");
}
