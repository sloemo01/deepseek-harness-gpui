//! Endpoint model discovery for pi-ai configuration surfaces.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use futures::StreamExt;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use dsh_llm_llm::units::u085a::{
    AttributionIdentity, LlmDiscoveredModel, LlmError, ModelModality, attribution_user_agent,
};

use crate::units::u084c::pi::PiModel;

const ANTHROPIC_VERSION: &str = "2023-06-01";
const ANTHROPIC_MODEL_LIMIT: u32 = 1000;
const GEMINI_MODEL_LIMIT: u32 = 1000;
pub const MAX_DISCOVERY_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

/// Provider-side discovery request with operation-local cancellation attached.
#[derive(Clone, Debug, Default)]
pub struct LlmModelDiscoveryOperation {
    pub provider: Option<String>,
    pub base_url: Option<String>,
    pub api: Option<String>,
    pub api_key: Option<String>,
    pub signal: Option<CancellationToken>,
}

fn positive_integer(candidate: &Value) -> Option<u64> {
    candidate.as_u64().filter(|value| *value > 0)
}

/// First positive integer among candidates.
pub fn capacity(candidates: &[Option<&Value>]) -> Option<u64> {
    for candidate in candidates.iter().flatten() {
        if let Some(value) = positive_integer(*candidate) {
            return Some(value);
        }
    }
    None
}

/// First non-empty string among candidates.
pub fn label(candidates: &[Option<&Value>]) -> Option<String> {
    candidates
        .iter()
        .flatten()
        .filter_map(|value| (*value).as_str())
        .find(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Join endpoint base with the protocol's listing path without losing gateway
/// prefix segments. Anthropic alone normalizes one trailing `/v1`.
pub fn listing_url(base_url: &str, api: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if api == "google-generative-ai" {
        return format!("{base}/models?pageSize={GEMINI_MODEL_LIMIT}");
    }
    if api != "anthropic-messages" {
        return format!("{base}/models");
    }
    let root = base.strip_suffix("/v1").unwrap_or(base);
    format!("{root}/v1/models?limit={ANTHROPIC_MODEL_LIMIT}")
}

fn discovered(
    id: String,
    name: Option<String>,
    context_window: Option<u64>,
    max_tokens: Option<u64>,
) -> LlmDiscoveredModel {
    LlmDiscoveredModel {
        id,
        name: Some(name.unwrap_or_default()).filter(|name| !name.is_empty()),
        context_window: context_window.map(|v| v as f64),
        max_tokens: max_tokens.map(|v| v as f64),
        input_modalities: None,
    }
}

/// Read one OpenAI/Anthropic-style model-listing reply. `data` takes
/// precedence; otherwise an object-valued `models` map supplies endpoint ids
/// from its keys.
pub fn read_listing(body: &Value) -> Result<Vec<LlmDiscoveredModel>, LlmError> {
    let mut listed: Vec<(Option<String>, &Value)> = Vec::new();
    if let Some(data) = body.get("data").and_then(Value::as_array) {
        listed.extend(data.iter().map(|raw| (None, raw)));
    } else {
        let valid_map = body
            .get("models")
            .and_then(Value::as_object)
            .filter(|models| !models.is_empty() || body.get("models").is_some());
        let Some(models) = valid_map else {
            return Err(LlmError::new(
                "the endpoint's model listing has neither a \"data\" array nor a \"models\" object; enter this provider's models by hand",
                "DISCOVERY_FAILED",
            ));
        };
        listed.extend(
            models
                .iter()
                .filter_map(|(key, raw)| raw.as_object().map(|_| (Some(key.clone()), raw))),
        );
    }
    let mut models = Vec::new();
    for (key, raw) in listed {
        let Some(entry) = raw.as_object() else {
            continue;
        };
        let get = |name: &str| entry.get(name);
        let Some(id) = key.filter(|key| !key.is_empty()).or_else(|| {
            get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
        }) else {
            continue;
        };
        let name = label(&[get("name"), get("display_name"), get("displayName")])
            .unwrap_or_else(|| id.clone());
        let context_window = capacity(&[
            get("contextWindow"),
            get("context_window"),
            get("context_length"),
            get("max_input_tokens"),
            get("limit").and_then(|limit| limit.get("context")),
        ]);
        let max_tokens = capacity(&[
            get("maxOutputTokens"),
            get("max_output_tokens"),
            get("maxTokens"),
            get("max_tokens"),
            get("limit").and_then(|limit| limit.get("output")),
            get("top_provider").and_then(|top| top.get("max_completion_tokens")),
        ]);
        models.push(LlmDiscoveredModel {
            id: id.clone(),
            name: Some(name),
            context_window: context_window.map(|v| v as f64),
            max_tokens: max_tokens.map(|v| v as f64),
            input_modalities: None,
        });
    }
    Ok(models)
}

/// Read a Gemini model listing, stripping the resource-name `models/` prefix
/// and skipping entries that declare methods but not `generateContent`.
pub fn read_gemini_listing(body: &Value) -> Result<Vec<LlmDiscoveredModel>, LlmError> {
    let Some(listed) = body.get("models").and_then(Value::as_array) else {
        return Err(LlmError::new(
            "the endpoint's model listing has no \"models\" array; enter this provider's models by hand",
            "DISCOVERY_FAILED",
        ));
    };
    let mut models = Vec::new();
    for raw in listed {
        let Some(entry) = raw.as_object() else {
            continue;
        };
        if entry
            .get("supportedGenerationMethods")
            .and_then(Value::as_array)
            .is_some_and(|methods| {
                !methods
                    .iter()
                    .any(|method| method.as_str() == Some("generateContent"))
            })
        {
            continue;
        }
        let Some(id) = entry
            .get("name")
            .and_then(Value::as_str)
            .map(|name| name.strip_prefix("models/").unwrap_or(name).to_owned())
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        models.push(LlmDiscoveredModel {
            id: id.clone(),
            name: Some(
                entry
                    .get("displayName")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                    .unwrap_or(&id)
                    .to_owned(),
            ),
            context_window: entry
                .get("inputTokenLimit")
                .and_then(positive_integer)
                .map(|v| v as f64),
            max_tokens: entry
                .get("outputTokenLimit")
                .and_then(positive_integer)
                .map(|v| v as f64),
            input_modalities: None,
        });
    }
    Ok(models)
}

/// Accept one probe key after trimming, or classify why no HTTP header can carry it.
pub fn usable_probe_key(raw: &str) -> Result<String, LlmError> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(LlmError::new(
            "this provider's API key is blank; enter it on the Models page, or clear it to probe unauthenticated",
            "INVALID_CREDENTIAL",
        ));
    }
    if !value.bytes().all(|byte| (0x21..=0x7e).contains(&byte)) {
        return Err(LlmError::new(
            "this provider's API key contains characters no HTTP header can carry; paste the raw key only",
            "INVALID_CREDENTIAL",
        ));
    }
    Ok(value.to_owned())
}

pub type ApiKeyResolver = Arc<
    dyn Fn() -> Pin<Box<dyn Future<Output = Result<Option<String>, LlmError>> + Send>>
        + Send
        + Sync,
>;

/// Host-owned profile inputs a configuration draft deliberately omits.
#[derive(Clone, Default)]
pub struct StoredModelDiscoveryProfile {
    pub headers: Option<IndexMap<String, String>>,
    pub resolve_api_key: Option<ApiKeyResolver>,
}

fn invalid_header(url: &str, error: impl std::fmt::Display) -> LlmError {
    let mut failure = LlmError::new(format!("could not reach {url}"), "DISCOVERY_FAILED");
    failure.cause = Some(error.to_string());
    failure
}

async fn read_bounded_response(response: reqwest::Response, url: &str) -> Result<String, LlmError> {
    let oversized = || {
        LlmError::new(
            format!("{url} answered with more than {MAX_DISCOVERY_RESPONSE_BYTES} bytes"),
            "DISCOVERY_FAILED",
        )
    };
    if response
        .content_length()
        .is_some_and(|length| length as usize > MAX_DISCOVERY_RESPONSE_BYTES)
    {
        return Err(oversized());
    }
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| {
            LlmError::new(format!("could not read {url}: {error}"), "DISCOVERY_FAILED")
        })?;
        if bytes.len() + chunk.len() > MAX_DISCOVERY_RESPONSE_BYTES {
            return Err(oversized());
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|error| {
        LlmError::new(
            format!("{url} did not answer with UTF-8 JSON: {error}"),
            "DISCOVERY_FAILED",
        )
    })
}

fn catalog_discovered(model: &PiModel) -> LlmDiscoveredModel {
    LlmDiscoveredModel {
        id: model.id.clone(),
        name: Some(model.name.clone()),
        context_window: Some(model.context_window as f64),
        max_tokens: Some(model.max_tokens as f64),
        input_modalities: Some(
            model
                .input
                .iter()
                .filter_map(|input| match input.as_str() {
                    "text" => Some(ModelModality::Text),
                    "image" => Some(ModelModality::Image),
                    _ => None,
                })
                .collect(),
        ),
    }
}

fn aborted() -> LlmError {
    LlmError::new("model discovery aborted by caller", "ABORTED")
}

/// Interrogate one draft provider endpoint for advertised models. Installed
/// catalog rows are supplied through `catalog_models` by integration; when
/// present they answer without network I/O.
pub async fn discover_models_with_catalog(
    request: LlmModelDiscoveryOperation,
    stored_profile: Option<StoredModelDiscoveryProfile>,
    catalog_models: Option<Vec<PiModel>>,
) -> Result<Vec<LlmDiscoveredModel>, LlmError> {
    if request.provider.is_some() {
        if let Some(models) = catalog_models.filter(|models| !models.is_empty()) {
            return Ok(models.iter().map(catalog_discovered).collect());
        }
    }
    if request.base_url.as_deref().is_none_or(str::is_empty) {
        return Err(LlmError::new(
            format!(
                "pi-ai ships no catalog for provider \"{}\", so its models can only come from its endpoint; set a baseURL, or enter this provider's models by hand",
                request.provider.as_deref().unwrap_or("")
            ),
            "DISCOVERY_FAILED",
        ));
    }
    let api = request.api.as_deref().unwrap_or("openai-completions");
    if !matches!(
        api,
        "anthropic-messages" | "google-generative-ai" | "openai-completions" | "openai-responses"
    ) {
        return Err(LlmError::new(
            format!(
                "pi-ai protocol \"{api}\" has no model listing this build can read; enter this provider's models by hand"
            ),
            "DISCOVERY_UNSUPPORTED",
        ));
    }
    let base_url = request.base_url.as_deref().unwrap_or_default();
    let url = listing_url(base_url, api);
    let supplied = match request.api_key {
        Some(key) => Some(key),
        None => match stored_profile
            .as_ref()
            .and_then(|profile| profile.resolve_api_key.clone())
        {
            Some(resolve) => resolve().await?,
            None => None,
        },
    };
    let api_key = supplied.as_deref().map(usable_probe_key).transpose()?;
    let client = reqwest::Client::new();
    let mut headers = reqwest::header::HeaderMap::new();
    if let Some(stored_headers) = stored_profile
        .as_ref()
        .and_then(|profile| profile.headers.as_ref())
    {
        for (name, value) in stored_headers {
            let name = reqwest::header::HeaderName::try_from(name.as_str())
                .map_err(|error| invalid_header(&url, error))?;
            let value = reqwest::header::HeaderValue::try_from(value.as_str())
                .map_err(|error| invalid_header(&url, error))?;
            headers.insert(name, value);
        }
    }
    headers.insert(
        reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static("application/json"),
    );
    if api == "anthropic-messages" {
        headers.insert(
            reqwest::header::HeaderName::from_static("anthropic-version"),
            reqwest::header::HeaderValue::from_static(ANTHROPIC_VERSION),
        );
        if let Some(key) = &api_key {
            headers.insert(
                reqwest::header::HeaderName::from_static("x-api-key"),
                reqwest::header::HeaderValue::from_str(key)
                    .map_err(|error| invalid_header(&url, error))?,
            );
        }
    } else if api == "google-generative-ai" {
        if let Some(key) = &api_key {
            headers.insert(
                reqwest::header::HeaderName::from_static("x-goog-api-key"),
                reqwest::header::HeaderValue::from_str(key)
                    .map_err(|error| invalid_header(&url, error))?,
            );
        }
    } else if let Some(key) = &api_key {
        headers.insert(
            reqwest::header::AUTHORIZATION,
            reqwest::header::HeaderValue::from_str(&format!("Bearer {key}"))
                .map_err(|error| invalid_header(&url, error))?,
        );
    }
    headers.insert(
        reqwest::header::USER_AGENT,
        reqwest::header::HeaderValue::from_str(&attribution_user_agent(
            &AttributionIdentity::default(),
        ))
        .map_err(|error| {
            LlmError::new(
                format!("could not reach {url}: {error}"),
                "DISCOVERY_FAILED",
            )
        })?,
    );
    let builder = client.get(&url).headers(headers);
    let send = builder.send();
    let response = if let Some(signal) = request.signal.clone() {
        tokio::select! {
            _ = signal.cancelled() => return Err(aborted()),
            response = send => response,
        }
    } else {
        send.await
    };
    let response = response.map_err(|error| {
        if request
            .signal
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            aborted()
        } else {
            let mut failure = LlmError::new(format!("could not reach {url}"), "DISCOVERY_FAILED");
            failure.cause = Some(error.to_string());
            failure
        }
    })?;
    let status = response.status();
    if !status.is_success() {
        return Err(LlmError::new(
            format!(
                "{url} answered {}{}",
                status.as_u16(),
                if status.as_u16() == 401 || status.as_u16() == 403 {
                    "; check the API key"
                } else {
                    ""
                }
            ),
            "DISCOVERY_FAILED",
        ));
    }
    let text = if let Some(signal) = request.signal.clone() {
        tokio::select! {
            _ = signal.cancelled() => return Err(aborted()),
            text = read_bounded_response(response, &url) => text?,
        }
    } else {
        read_bounded_response(response, &url).await?
    };
    let body: Value = serde_json::from_str(&text).map_err(|error| {
        let mut failure = LlmError::new(
            format!("{url} did not answer with JSON"),
            "DISCOVERY_FAILED",
        );
        failure.cause = Some(error.to_string());
        failure
    })?;
    if api == "google-generative-ai" {
        read_gemini_listing(&body)
    } else {
        read_listing(&body)
    }
}

/// Discovery before installed-catalog integration: every provider is treated
/// as hand-declared and reaches the endpoint path.
pub async fn discover_models(
    request: LlmModelDiscoveryOperation,
    stored_profile: Option<StoredModelDiscoveryProfile>,
) -> Result<Vec<LlmDiscoveredModel>, LlmError> {
    discover_models_with_catalog(request, stored_profile, None).await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn listing_url_preserves_gateway_paths_and_normalizes_anthropic_v1() {
        assert_eq!(
            listing_url("https://g.example/openai/v1/", "openai-completions"),
            "https://g.example/openai/v1/models"
        );
        assert_eq!(
            listing_url("https://a.example/v1", "anthropic-messages"),
            "https://a.example/v1/models?limit=1000"
        );
        assert_eq!(
            listing_url("https://g.example/v1beta", "google-generative-ai"),
            "https://g.example/v1beta/models?pageSize=1000"
        );
    }

    #[test]
    fn listing_accepts_data_and_enriched_models_map() {
        let data =
            read_listing(&json!({"data":[{"id":"a","contextWindow":100,"maxOutputTokens":10}]}))
                .unwrap();
        assert_eq!(data[0].id, "a");
        assert_eq!(data[0].context_window, Some(100.0));
        let mapped = read_listing(&json!({"models":{"alias":{"id":"canonical","name":"Alias","limit":{"context":50,"output":5}},"meta":1}})).unwrap();
        assert_eq!(mapped[0].id, "alias");
        assert_eq!(mapped[0].max_tokens, Some(5.0));
    }

    #[test]
    fn gemini_listing_strips_resource_prefix_and_filters_methods() {
        let models = read_gemini_listing(&json!({"models":[
            {"name":"models/chat","displayName":"Chat","inputTokenLimit":10,"outputTokenLimit":2,"supportedGenerationMethods":["generateContent"]},
            {"name":"models/embed","supportedGenerationMethods":["embedContent"]}
        ]})).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "chat");
    }

    #[test]
    fn probe_key_validation_trims_and_rejects_header_unsafe_text() {
        assert_eq!(usable_probe_key("  abc-123  ").unwrap(), "abc-123");
        assert!(usable_probe_key(" ").unwrap_err().failure.code == "INVALID_CREDENTIAL");
        assert!(usable_probe_key("bad\nkey").is_err());
    }

    #[tokio::test]
    async fn generated_headers_replace_stored_header_values() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind listing server");
        let address = listener.local_addr().expect("server address");
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept probe");
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut bytes = Vec::new();
            let mut chunk = [0_u8; 1024];
            while !bytes.windows(4).any(|tail| tail == b"\r\n\r\n") {
                let read = socket.read(&mut chunk).await.expect("read probe");
                if read == 0 {
                    break;
                }
                bytes.extend_from_slice(&chunk[..read]);
            }
            let body = br#"{"data":[{"id":"listed"}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            socket
                .write_all(response.as_bytes())
                .await
                .expect("write response head");
            socket.write_all(body).await.expect("write response body");
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let mut stored_headers = IndexMap::new();
        stored_headers.insert("Accept".to_owned(), "text/plain".to_owned());
        stored_headers.insert("User-Agent".to_owned(), "deployment-owned".to_owned());
        stored_headers.insert(
            "Authorization".to_owned(),
            "Bearer deployment-key".to_owned(),
        );
        stored_headers.insert("X-Company-Code".to_owned(), "private-tenant".to_owned());
        let models = discover_models_with_catalog(
            LlmModelDiscoveryOperation {
                provider: Some("acme-gateway".into()),
                base_url: Some(format!("http://{address}")),
                api: Some("openai-completions".into()),
                api_key: Some("typed-key".into()),
                signal: None,
            },
            Some(StoredModelDiscoveryProfile {
                headers: Some(stored_headers),
                resolve_api_key: None,
            }),
            None,
        )
        .await
        .expect("endpoint listing succeeds");
        assert_eq!(models[0].id, "listed");
        let request = server.await.expect("server joins").to_lowercase();
        assert_eq!(request.matches("accept:").count(), 1);
        assert!(request.contains("accept: application/json"));
        assert_eq!(request.matches("user-agent:").count(), 1);
        assert!(!request.contains("deployment-owned"));
        assert_eq!(request.matches("authorization:").count(), 1);
        assert!(request.contains("authorization: bearer typed-key"));
        assert!(request.contains("x-company-code: private-tenant"));
    }

    /// Live endpoint proof for the NVIDIA NIM OpenAI-compatible listing. Run
    /// explicitly with NVIDIA_NIM_API_KEY set; sandboxed migration lanes do not
    /// receive that secret.
    #[tokio::test]
    #[ignore = "requires NVIDIA_NIM_API_KEY and network access"]
    async fn live_nvidia_nim_model_discovery_lists_chat_models() {
        let Some(key) = std::env::var("NVIDIA_NIM_API_KEY")
            .ok()
            .filter(|value| !value.is_empty())
        else {
            panic!("NVIDIA_NIM_API_KEY is required for this ignored live test");
        };
        let models = discover_models_with_catalog(
            LlmModelDiscoveryOperation {
                provider: Some("nim-live".into()),
                base_url: Some("https://integrate.api.nvidia.com/v1".into()),
                api: Some("openai-completions".into()),
                api_key: Some(key),
                signal: None,
            },
            None,
            None,
        )
        .await
        .expect("NVIDIA NIM model listing succeeds");
        assert!(
            models.iter().any(|model| model.id.contains("nemotron")),
            "NVIDIA NIM listing should contain a Nemotron chat model: {models:?}"
        );
    }
}
