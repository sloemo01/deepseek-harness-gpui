//! Request-time pi-ai auth resolution over the Harness credential plane.
//!
//! This is the Rust half of pi-ai `resolveProviderAuth`: a stored credential
//! owns its provider, OAuth expiry is refreshed inside the credential store's
//! serialized mutation, and ambient environment lookup happens only when no
//! credential is stored. Refresh failures and type mismatches therefore never
//! fall back to an unrelated environment key.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use dsh_llm_llm::units::u085a::LlmError;
use dsh_prelude::futures::future::BoxFuture;

use crate::units::u084a::auth::{PiAiAuthContext, PiAiCredential, PiAiCredentialStore};
use crate::units::u084a::model::{PiAiModel, catalog_descriptor};
use crate::units::u084b::login::is_claude_sign_in;

const DEFAULT_OAUTH_MINIMUM_VALIDITY_MS: u64 = 5 * 60 * 1000;
const KIMI_REFRESH_MAX_RETRIES: usize = 3;
const KIMI_CLIENT_ID: &str = "17e5f671-d194-4dfb-9706-5516cb48c098";
const DEFAULT_KIMI_OAUTH_HOST: &str = "https://auth.kimi.com";

/// Request authentication derived from pi-ai's credential model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PiAiModelAuth {
    pub api_key: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub base_url: Option<String>,
}

impl PiAiModelAuth {
    fn api_key(key: impl Into<String>) -> Self {
        Self {
            api_key: Some(key.into()),
            ..Self::default()
        }
    }

    fn authorization(value: impl Into<String>) -> Self {
        Self {
            headers: BTreeMap::from([("authorization".into(), value.into())]),
            ..Self::default()
        }
    }
}

/// Resolver injected into runtime implementations. It holds no resolved
/// credential state; every request reads through the credential service again,
/// while refresh writes are serialized by that service.
#[derive(Clone)]
pub struct PiAiAuthResolver {
    store: PiAiCredentialStore,
    auth_context: PiAiAuthContext,
    client: reqwest::Client,
    kimi_host_override: Option<String>,
}

impl PiAiAuthResolver {
    pub fn new(store: PiAiCredentialStore, auth_context: PiAiAuthContext) -> Self {
        Self {
            store,
            auth_context,
            client: reqwest::Client::new(),
            kimi_host_override: None,
        }
    }

    #[cfg(test)]
    pub fn with_kimi_host(mut self, host: impl Into<String>) -> Self {
        self.kimi_host_override = Some(host.into());
        self
    }

    /// Resolve request auth exactly inside pi-ai's ownership rules. `None`
    /// means the provider is not configured; callers surface that as an auth
    /// failure rather than inventing a key.
    pub async fn resolve(
        &self,
        model: &PiAiModel,
        request_api_key: Option<&str>,
        signal: Option<&CancellationToken>,
    ) -> Result<Option<PiAiModelAuth>, LlmError> {
        let catalog = catalog_descriptor(&model.provider);
        let catalog_api_key = catalog.is_some_and(|provider| provider.api_key_name.is_some());
        let harness_api_key = catalog.is_none() || request_api_key.is_some();
        let api_key_supported = catalog_api_key || harness_api_key;
        if let Some(key) = request_api_key.filter(|_| api_key_supported) {
            return Ok(Some(PiAiModelAuth::api_key(key)));
        }

        let stored = self.store.read(&model.provider).await.map_err(|error| {
            auth_error(format!(
                "Credential store read failed for {}: {error}",
                model.provider
            ))
        })?;
        if let Some(stored) = stored {
            let kind = stored.get("type").and_then(Value::as_str);
            if kind == Some("oauth") && catalog.is_some_and(|provider| provider.has_oauth) {
                return self.resolve_stored_oauth(model, stored, signal).await;
            }
            if kind == Some("api_key") && api_key_supported {
                return self.resolve_api_key(model, Some(&stored)).await;
            }
            return Ok(None);
        }
        if api_key_supported {
            return self.resolve_api_key(model, None).await;
        }
        Ok(None)
    }

    async fn env_with_credential(
        &self,
        credential: Option<&PiAiCredential>,
        name: &str,
    ) -> Result<Option<String>, LlmError> {
        if let Some(value) = credential
            .and_then(|credential| credential.get("env"))
            .and_then(Value::as_object)
            .and_then(|env| env.get(name))
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        {
            return Ok(Some(value.to_owned()));
        }
        self.auth_context.env(name).await.map_err(|error| {
            auth_error(format!(
                "API key auth failed for environment lookup {name}: {error}"
            ))
        })
    }

    async fn resolve_api_key(
        &self,
        model: &PiAiModel,
        credential: Option<&PiAiCredential>,
    ) -> Result<Option<PiAiModelAuth>, LlmError> {
        if let Some(key) = credential
            .and_then(|credential| credential.get("key"))
            .and_then(Value::as_str)
            .filter(|key| !key.is_empty())
        {
            return Ok(Some(PiAiModelAuth::api_key(key)));
        }
        if catalog_descriptor(&model.provider).is_none() {
            return Ok(Some(PiAiModelAuth::default()));
        }
        let mut sign_in = None;
        for name in api_key_env_vars(&model.provider) {
            if let Some(value) = self.env_with_credential(credential, name).await?
                && !value.is_empty()
            {
                if model.provider == "anthropic" && is_claude_sign_in(&value) {
                    sign_in = Some(PiAiModelAuth::api_key(value));
                    continue;
                }
                if model.provider == "anthropic" && *name == "ANTHROPIC_AUTH_TOKEN" {
                    return Ok(Some(PiAiModelAuth::authorization(format!(
                        "Bearer {value}"
                    ))));
                }
                return Ok(Some(PiAiModelAuth::api_key(value)));
            }
        }
        // Without another key the request reports that this one is not supported.
        Ok(sign_in)
    }

    async fn resolve_stored_oauth(
        &self,
        model: &PiAiModel,
        stored: PiAiCredential,
        signal: Option<&CancellationToken>,
    ) -> Result<Option<PiAiModelAuth>, LlmError> {
        let mut credential = stored;
        if oauth_expires_soon(&credential) {
            let post = self
                .refresh_stored_oauth_shielded(&model.provider, signal)
                .await?;
            let Some(post) = post else {
                return Ok(None);
            };
            credential = post;
        }
        oauth_to_auth(&model.provider, &credential)
            .map(Some)
            .map_err(|message| {
                auth_error(format!(
                    "OAuth auth derivation failed for {}: {message}",
                    model.provider
                ))
            })
    }

    /// Race only the caller-visible wait with cancellation. The refresh itself
    /// is spawned so cancelling the caller cannot discard a rotated refresh
    /// token after the network exchange has started.
    async fn refresh_stored_oauth_shielded(
        &self,
        provider: &str,
        signal: Option<&CancellationToken>,
    ) -> Result<Option<PiAiCredential>, LlmError> {
        let resolver = self.clone();
        let provider_owned = provider.to_owned();
        let mut task =
            tokio::spawn(async move { resolver.refresh_stored_oauth(&provider_owned).await });
        let joined = if let Some(signal) = signal {
            tokio::select! {
                _ = signal.cancelled() => {
                    return Err(LlmError::new("Request was aborted", "ABORTED"));
                }
                joined = &mut task => joined,
            }
        } else {
            task.await
        };
        joined.map_err(|error| {
            auth_error(format!(
                "OAuth refresh task for {provider} terminated unexpectedly: {error}"
            ))
        })?
    }

    async fn refresh_stored_oauth(
        &self,
        provider: &str,
    ) -> Result<Option<PiAiCredential>, LlmError> {
        let failure = Arc::new(Mutex::new(None::<String>));
        let client = self.client.clone();
        let kimi_host = self.kimi_host_override.clone();
        let failure_in_mutation = failure.clone();
        let provider_owned = provider.to_owned();
        let mut mutate =
            move |current: Option<PiAiCredential>| -> BoxFuture<'_, Option<PiAiCredential>> {
                let client = client.clone();
                let failure = failure_in_mutation.clone();
                let provider = provider_owned.clone();
                let kimi_host = kimi_host.clone();
                Box::pin(async move {
                    let current = current?;
                    if current.get("type").and_then(Value::as_str) != Some("oauth") {
                        return None;
                    }
                    if !oauth_expires_soon(&current) {
                        return None;
                    }
                    let refresh = refresh_oauth(&client, &provider, &current, kimi_host.as_deref());
                    match tokio::time::timeout(Duration::from_millis(15_000), refresh).await {
                        Ok(Ok(next)) => Some(next),
                        Ok(Err(error)) => {
                            *failure.lock().expect("oauth refresh failure poisoned") = Some(error);
                            None
                        }
                        Err(_) => {
                            *failure.lock().expect("oauth refresh failure poisoned") =
                                Some("OAuth refresh timed out after 15000ms".into());
                            None
                        }
                    }
                })
            };
        let stored = self
            .store
            .modify(provider, &mut mutate)
            .await
            .map_err(|error| {
                auth_error(format!(
                    "Credential store modify failed for {provider}: {error}"
                ))
            })?;
        if let Some(error) = failure
            .lock()
            .expect("oauth refresh failure poisoned")
            .take()
        {
            return Err(auth_error(format!(
                "OAuth refresh failed for {provider}: {error}"
            )));
        }
        Ok(stored
            .filter(|credential| credential.get("type").and_then(Value::as_str) == Some("oauth")))
    }
}

fn auth_error(message: impl Into<String>) -> LlmError {
    LlmError::new(message, "AUTH")
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn oauth_expires_soon(credential: &PiAiCredential) -> bool {
    let Some(expires) = credential.get("expires").and_then(Value::as_f64) else {
        return false;
    };
    (now_ms() + DEFAULT_OAUTH_MINIMUM_VALIDITY_MS) as f64 >= expires
}

fn oauth_field<'a>(credential: &'a PiAiCredential, name: &str) -> Result<&'a str, String> {
    credential
        .get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("stored OAuth credential has no usable {name}"))
}

fn oauth_to_auth(provider: &str, credential: &PiAiCredential) -> Result<PiAiModelAuth, String> {
    let access = oauth_field(credential, "access")?;
    match provider {
        "kimi-coding" => Ok(PiAiModelAuth::authorization(format!("Bearer {access}"))),
        "github-copilot" => Ok(PiAiModelAuth {
            api_key: Some(access.to_owned()),
            base_url: Some(github_copilot_base_url(
                access,
                credential.get("enterpriseUrl").and_then(Value::as_str),
            )),
            ..PiAiModelAuth::default()
        }),
        _ => Ok(PiAiModelAuth::api_key(access)),
    }
}

fn github_copilot_base_url(token: &str, enterprise: Option<&str>) -> String {
    if let Some(host) = token
        .split(';')
        .find_map(|part| part.strip_prefix("proxy-ep="))
    {
        return format!(
            "https://{}",
            host.strip_prefix("proxy.").map_or_else(
                || host.replacen("proxy.", "api.", 1),
                |rest| format!("api.{rest}")
            )
        );
    }
    if let Some(domain) = enterprise.filter(|domain| !domain.is_empty()) {
        let domain = domain
            .trim()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or_default();
        if !domain.is_empty() {
            return format!("https://copilot-api.{domain}");
        }
    }
    "https://api.individual.githubcopilot.com".into()
}

fn parse_expires_in(value: &Value, provider: &str) -> Result<u64, String> {
    value
        .get("expires_in")
        .and_then(Value::as_u64)
        .filter(|expires| *expires > 0)
        .ok_or_else(|| format!("{provider} OAuth token response missing fields: {value}"))
}

fn oauth_token_credential(
    value: &Value,
    provider: &str,
    skew_ms: u64,
) -> Result<PiAiCredential, String> {
    let access = value.get("access_token").and_then(Value::as_str);
    let refresh = value.get("refresh_token").and_then(Value::as_str);
    let (Some(access), Some(refresh)) = (access, refresh) else {
        return Err(format!(
            "{provider} OAuth token response missing fields: {value}"
        ));
    };
    let expires_in = parse_expires_in(value, provider)?;
    Ok(json!({
        "type":"oauth",
        "access":access,
        "refresh":refresh,
        "expires":now_ms().saturating_add(expires_in.saturating_mul(1000)).saturating_sub(skew_ms),
    }))
}

async fn response_json(
    response: reqwest::Response,
    provider: &str,
    action: &str,
) -> Result<Value, String> {
    let status = response.status();
    let text = response.text().await.map_err(|error| error.to_string())?;
    let value =
        serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({"error_description":text}));
    if !status.is_success() {
        let detail = value
            .get("error_description")
            .or_else(|| value.get("error"))
            .or_else(|| value.get("message"))
            .and_then(Value::as_str)
            .map(|detail| format!(": {detail}"))
            .unwrap_or_default();
        return Err(format!(
            "{provider} OAuth {action} failed with status {status}{detail}"
        ));
    }
    Ok(value)
}

async fn refresh_kimi(
    client: &reqwest::Client,
    credential: &PiAiCredential,
    host_override: Option<&str>,
) -> Result<PiAiCredential, String> {
    let refresh = oauth_field(credential, "refresh")?;
    let host = host_override.map(str::to_owned).unwrap_or_else(|| {
        std::env::var("KIMI_CODE_OAUTH_HOST")
            .or_else(|_| std::env::var("KIMI_OAUTH_HOST"))
            .unwrap_or_else(|_| DEFAULT_KIMI_OAUTH_HOST.into())
    });
    let url = format!("{}/api/oauth/token", host.trim_end_matches('/'));
    let mut last_error = None;
    for attempt in 0..=KIMI_REFRESH_MAX_RETRIES {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(
                1000 * 2_u64.pow((attempt - 1) as u32),
            ))
            .await;
        }
        let response = match client
            .post(&url)
            .header("accept", "application/json")
            .form(&[
                ("client_id", KIMI_CLIENT_ID),
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh),
            ])
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => {
                last_error = Some(error.to_string());
                continue;
            }
        };
        let status = response.status();
        let text = response.text().await.map_err(|error| error.to_string())?;
        let value = serde_json::from_str::<Value>(&text)
            .unwrap_or_else(|_| json!({"error_description":text}));
        if status.is_success() {
            return oauth_token_credential(&value, "Kimi Code", 0);
        }
        let invalid = matches!(status.as_u16(), 401 | 403)
            || value.get("error").and_then(Value::as_str) == Some("invalid_grant");
        if invalid {
            let description = value
                .get("error_description")
                .and_then(Value::as_str)
                .map(|detail| format!(": {detail}"))
                .unwrap_or_default();
            return Err(format!(
                "Kimi Code token refresh unauthorized (status {status}){description}"
            ));
        }
        last_error = Some(format!(
            "Kimi Code token refresh failed with status {status}: {value}"
        ));
        if status.as_u16() != 429 && !status.is_server_error() {
            break;
        }
    }
    Err(last_error.unwrap_or_else(|| "Kimi Code token refresh failed".into()))
}

fn parse_github_copilot_model_ids(
    raw: &Value,
    allow_policy_fallback: bool,
) -> Result<Vec<String>, String> {
    let data = raw
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| "Invalid Copilot models response".to_owned())?;
    let mut account_models = Vec::new();
    for item in data {
        let Some(id) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        if item
            .pointer("/capabilities/supports/tool_calls")
            .and_then(Value::as_bool)
            == Some(false)
        {
            continue;
        }
        account_models.push((
            id.to_owned(),
            item.get("model_picker_enabled").and_then(Value::as_bool) == Some(true),
            item.pointer("/policy/state").and_then(Value::as_str),
        ));
    }
    let picker_ids = account_models
        .iter()
        .filter(|(_, picker, policy)| *picker && *policy != Some("disabled"))
        .map(|(id, _, _)| id.clone())
        .collect::<Vec<_>>();
    if !picker_ids.is_empty() || !allow_policy_fallback {
        return Ok(picker_ids);
    }
    Ok(account_models
        .into_iter()
        .filter(|(_, _, policy)| *policy == Some("enabled"))
        .map(|(id, _, _)| id)
        .collect())
}

async fn fetch_github_copilot_model_ids(
    client: &reqwest::Client,
    access: &str,
    enterprise: Option<&str>,
) -> Result<Vec<String>, String> {
    let base_url = github_copilot_base_url(access, enterprise);
    let response = client
        .get(format!("{base_url}/models"))
        .header("accept", "application/json")
        .header("User-Agent", "GitHubCopilotChat/0.35.0")
        .header("Editor-Version", "vscode/1.107.0")
        .header("Editor-Plugin-Version", "copilot-chat/0.35.0")
        .header("Copilot-Integration-Id", "vscode-chat")
        .header("X-GitHub-Api-Version", "2026-06-01")
        .bearer_auth(access)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let value = response_json(response, "GitHub Copilot", "model catalog refresh").await?;
    parse_github_copilot_model_ids(
        &value,
        base_url == "https://api.individual.githubcopilot.com",
    )
}

async fn refresh_github_copilot(
    client: &reqwest::Client,
    credential: &PiAiCredential,
) -> Result<PiAiCredential, String> {
    let refresh = oauth_field(credential, "refresh")?;
    let enterprise = credential.get("enterpriseUrl").and_then(Value::as_str);
    let domain = enterprise.unwrap_or("github.com");
    let response = client
        .get(format!("https://api.{domain}/copilot_internal/v2/token"))
        .header("accept", "application/json")
        .header("User-Agent", "GitHubCopilotChat/0.35.0")
        .header("Editor-Version", "vscode/1.107.0")
        .header("Editor-Plugin-Version", "copilot-chat/0.35.0")
        .header("Copilot-Integration-Id", "vscode-chat")
        .bearer_auth(refresh)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let value = response_json(response, "GitHub Copilot", "token refresh").await?;
    let access = value.get("token").and_then(Value::as_str);
    let expires_at = value.get("expires_at").and_then(Value::as_u64);
    let (Some(access), Some(expires_at)) = (access, expires_at) else {
        return Err(format!("Invalid Copilot token response fields: {value}"));
    };
    let available_model_ids = fetch_github_copilot_model_ids(client, access, enterprise).await?;
    let mut next = json!({
        "type":"oauth",
        "access":access,
        "refresh":refresh,
        "expires":expires_at.saturating_mul(1000).saturating_sub(300_000),
        "availableModelIds":available_model_ids,
    });
    if let Some(enterprise) = enterprise {
        next["enterpriseUrl"] = json!(enterprise);
    }
    Ok(next)
}

async fn refresh_oauth(
    client: &reqwest::Client,
    provider: &str,
    credential: &PiAiCredential,
    kimi_host_override: Option<&str>,
) -> Result<PiAiCredential, String> {
    match provider {
        "kimi-coding" => refresh_kimi(client, credential, kimi_host_override).await,
        "github-copilot" => refresh_github_copilot(client, credential).await,
        "openrouter" => Ok(credential.clone()),
        _ => Err(format!(
            "OAuth refresh for provider \"{provider}\" requires a protocol integration this runtime does not serve"
        )),
    }
}

/// Environment variables read by pi-ai's standard env-api-key auth, plus the
/// Anthropic token spellings whose ordering is provider-specific.
pub fn api_key_env_vars(provider: &str) -> &'static [&'static str] {
    match provider {
        "github-copilot" => &["COPILOT_GITHUB_TOKEN"],
        "anthropic" => &[
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_OAUTH_TOKEN",
            "ANTHROPIC_API_KEY",
        ],
        "ant-ling" => &["ANT_LING_API_KEY"],
        "qwen-token-plan" => &["QWEN_TOKEN_PLAN_TEAM_API_KEY", "QWEN_TOKEN_PLAN_API_KEY"],
        "qwen-token-plan-individual" => &["QWEN_TOKEN_PLAN_INDIVIDUAL_API_KEY", "QWEN_TOKEN_PLAN_API_KEY"],
        "qwen-token-plan-cn" => &["QWEN_TOKEN_PLAN_TEAM_CN_API_KEY", "QWEN_TOKEN_PLAN_CN_API_KEY"],
        "qwen-token-plan-individual-cn" => &["QWEN_TOKEN_PLAN_INDIVIDUAL_CN_API_KEY", "QWEN_TOKEN_PLAN_CN_API_KEY"],
        "openai" => &["OPENAI_API_KEY"],
        "azure" => &["AZURE_OPENAI_API_KEY"],
        "nvidia" => &["NVIDIA_API_KEY"],
        "deepseek" => &["DEEPSEEK_API_KEY"],
        "google" => &["GEMINI_API_KEY"],
        "google-vertex" => &["GOOGLE_CLOUD_API_KEY"],
        "gmi-cloud" => &["GMI_API_KEY"],
        "groq" => &["GROQ_API_KEY"],
        "cerebras" => &["CEREBRAS_API_KEY"],
        "xai" => &["XAI_API_KEY"],
        "typesafe" => &["TYPESAFE_API_KEY"],
        "radius" => &["RADIUS_API_KEY"],
        "openrouter" => &["OPENROUTER_API_KEY"],
        "vercel-ai-gateway" => &["AI_GATEWAY_API_KEY"],
        "zai" => &["ZAI_API_KEY"],
        "zai-coding-cn" => &["ZAI_CODING_CN_API_KEY"],
        "mistral" => &["MISTRAL_API_KEY"],
        "minimax" => &["MINIMAX_API_KEY"],
        "minimax-cn" => &["MINIMAX_CN_API_KEY"],
        "moonshotai" | "moonshotai-cn" => &["MOONSHOT_API_KEY"],
        "huggingface" => &["HF_TOKEN"],
        "fireworks" => &["FIREWORKS_API_KEY"],
        "together" => &["TOGETHER_API_KEY"],
        "baseten" => &["BASETEN_API_KEY"],
        "opencode" | "opencode-go" => &["OPENCODE_API_KEY"],
        "kimi-coding" => &["KIMI_API_KEY"],
        "meta" => &["META_API_KEY"],
        "cloudflare-workers-ai" | "cloudflare-ai-gateway" => &["CLOUDFLARE_API_KEY"],
        "xiaomi" => &["XIAOMI_API_KEY"],
        "xiaomi-token-plan-cn" => &["XIAOMI_TOKEN_PLAN_CN_API_KEY"],
        "xiaomi-token-plan-ams" => &["XIAOMI_TOKEN_PLAN_AMS_API_KEY"],
        "xiaomi-token-plan-sgp" => &["XIAOMI_TOKEN_PLAN_SGP_API_KEY"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};
    use std::sync::Arc;

    use async_trait::async_trait;
    use futures::StreamExt;
    use serde_json::{Map, json};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::{Mutex as TokioMutex, mpsc};
    use tokio::task::JoinHandle;

    use dsh_credentials_credentials::units::u007a::{
        CredentialInfo, CredentialKey, CredentialProvider, CredentialRecord, CredentialRecordEntry,
        CredentialRecordInfo, CredentialRef, CredentialStoreError, ResolvedCredential,
    };
    use dsh_util_launch_environment::units::u078a::{
        LaunchEnvironmentLayerInput, LaunchEnvironmentSource, create_launch_environment_snapshot,
    };

    use super::*;
    use crate::units::u084a::adapter::{PiAiRuntime, PiAiStreamOptions};
    use crate::units::u084a::auth::record_key_for;
    use crate::units::u084c::openai_completions::NativeOpenAiPiAiRuntime;
    use crate::units::u084c::pi::{PiContext, PiMessage};
    use crate::units::u084c::prefix_binding::PrefixBoundContext;

    #[derive(Default)]
    struct MemoryCredentials {
        refs: TokioMutex<HashMap<String, String>>,
        records: TokioMutex<BTreeMap<CredentialKey, CredentialRecord>>,
    }

    #[async_trait]
    impl CredentialProvider for MemoryCredentials {
        async fn resolve(
            &self,
            reference: &CredentialRef,
        ) -> Result<Option<ResolvedCredential>, CredentialStoreError> {
            Ok(self
                .refs
                .lock()
                .await
                .get(reference.as_str())
                .map(|value| ResolvedCredential {
                    value: value.clone(),
                    source: "memory".into(),
                }))
        }

        async fn describe(
            &self,
            reference: &CredentialRef,
        ) -> Result<CredentialInfo, CredentialStoreError> {
            Ok(CredentialInfo {
                configured: self.refs.lock().await.contains_key(reference.as_str()),
                source: Some("memory".into()),
                writable: true,
                masked: None,
            })
        }

        async fn set(
            &self,
            reference: &CredentialRef,
            value: &str,
        ) -> Result<(), CredentialStoreError> {
            self.refs
                .lock()
                .await
                .insert(reference.to_string(), value.to_owned());
            Ok(())
        }

        async fn unset(&self, reference: &CredentialRef) -> Result<(), CredentialStoreError> {
            self.refs.lock().await.remove(reference.as_str());
            Ok(())
        }

        async fn read_record(
            &self,
            key: &CredentialKey,
        ) -> Result<Option<CredentialRecord>, CredentialStoreError> {
            Ok(self.records.lock().await.get(key).cloned())
        }

        async fn describe_record(
            &self,
            key: &CredentialKey,
        ) -> Result<CredentialRecordInfo, CredentialStoreError> {
            let record = self.records.lock().await.get(key).cloned();
            Ok(CredentialRecordInfo {
                configured: record.is_some(),
                kind: record
                    .as_ref()
                    .map(CredentialRecord::kind)
                    .map(str::to_owned),
                writable: true,
            })
        }

        async fn list_records(&self) -> Result<Vec<CredentialRecordEntry>, CredentialStoreError> {
            Ok(self
                .records
                .lock()
                .await
                .iter()
                .map(|(key, record)| CredentialRecordEntry {
                    key: key.clone(),
                    kind: record.kind().into(),
                })
                .collect())
        }

        async fn modify_record<'a>(
            &'a self,
            key: &'a CredentialKey,
            mutate: dsh_credentials_credentials::units::u007a::CredentialMutation<'a>,
        ) -> Result<Option<CredentialRecord>, CredentialStoreError> {
            let mut records = self.records.lock().await;
            let current = records.get(key).cloned();
            let next = mutate(current.clone()).await;
            let Some(next) = next else { return Ok(current) };
            records.insert(key.clone(), next.clone());
            Ok(Some(next))
        }

        async fn delete_record(&self, key: &CredentialKey) -> Result<(), CredentialStoreError> {
            self.records.lock().await.remove(key);
            Ok(())
        }
    }

    struct CapturedRequest {
        path: String,
        authorization: Option<String>,
        body: Value,
        form: HashMap<String, String>,
    }

    fn percent_decode(value: &str) -> String {
        let bytes = value.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b'+' {
                out.push(b' ');
                index += 1;
            } else if bytes[index] == b'%' && index + 2 < bytes.len() {
                if let Ok(decoded) = u8::from_str_radix(&value[index + 1..index + 3], 16) {
                    out.push(decoded);
                    index += 3;
                } else {
                    out.push(bytes[index]);
                    index += 1;
                }
            } else {
                out.push(bytes[index]);
                index += 1;
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    fn form_fields(body: &str) -> HashMap<String, String> {
        body.split('&')
            .filter_map(|part| {
                let (name, value) = part.split_once('=')?;
                Some((percent_decode(name), percent_decode(value)))
            })
            .collect()
    }

    struct LocalServer {
        base_url: String,
        requests: mpsc::UnboundedReceiver<CapturedRequest>,
        accept: JoinHandle<()>,
    }

    impl Drop for LocalServer {
        fn drop(&mut self) {
            self.accept.abort();
        }
    }

    async fn start_server(kimi_refresh_status: u16) -> LocalServer {
        start_server_with_delay(kimi_refresh_status, 0).await
    }

    async fn start_server_with_delay(
        kimi_refresh_status: u16,
        refresh_delay_ms: u64,
    ) -> LocalServer {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, requests) = mpsc::unbounded_channel();
        let accept = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let tx = tx.clone();
                tokio::spawn(async move {
                    let mut bytes = Vec::new();
                    let mut chunk = [0_u8; 8192];
                    let header_end = loop {
                        if let Some(position) =
                            bytes.windows(4).position(|part| part == b"\r\n\r\n")
                        {
                            break position + 4;
                        }
                        if bytes.len() > 64 * 1024 {
                            return;
                        }
                        let read = match socket.read(&mut chunk).await {
                            Ok(0) => return,
                            Ok(read) => read,
                            Err(_) => return,
                        };
                        bytes.extend_from_slice(&chunk[..read]);
                    };
                    let head = String::from_utf8_lossy(&bytes[..header_end]).to_string();
                    let path = head
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or_default()
                        .to_owned();
                    let authorization = head.lines().find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("authorization")
                            .then(|| value.trim().to_owned())
                    });
                    let mut content_type = None;
                    let mut content_length = 0_usize;
                    for line in head.lines() {
                        let Some((name, value)) = line.split_once(':') else {
                            continue;
                        };
                        if name.eq_ignore_ascii_case("content-type") {
                            content_type = Some(value.trim().to_ascii_lowercase());
                        }
                        if name.eq_ignore_ascii_case("content-length") {
                            content_length = value.trim().parse().unwrap_or(0);
                        }
                    }
                    while bytes.len() < header_end + content_length {
                        let read = match socket.read(&mut chunk).await {
                            Ok(0) => break,
                            Ok(read) => read,
                            Err(_) => return,
                        };
                        bytes.extend_from_slice(&chunk[..read]);
                    }
                    let raw_body = String::from_utf8_lossy(
                        &bytes[header_end..bytes.len().min(header_end + content_length)],
                    )
                    .to_string();
                    let request_body = serde_json::from_str(&raw_body).unwrap_or_default();
                    let form = if content_type
                        .as_deref()
                        .is_some_and(|kind| kind.starts_with("application/x-www-form-urlencoded"))
                    {
                        form_fields(&raw_body)
                    } else {
                        HashMap::new()
                    };
                    let _ = tx.send(CapturedRequest {
                        path: path.clone(),
                        authorization,
                        body: request_body,
                        form,
                    });
                    if path == "/api/oauth/token" && refresh_delay_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(refresh_delay_ms)).await;
                    }
                    let (status, body, content_type) = if path == "/api/oauth/token" {
                        if kimi_refresh_status == 200 {
                            ("200 OK", json!({"access_token":"refreshed-access","refresh_token":"refreshed-refresh","expires_in":3600}).to_string(), "application/json")
                        } else {
                            (
                                "401 Unauthorized",
                                json!({"error":"invalid_grant","error_description":"revoked"})
                                    .to_string(),
                                "application/json",
                            )
                        }
                    } else if path == "/chat/completions" {
                        ("200 OK", concat!(
                            "data: {\"id\":\"cmpl-test\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"ok\"},\"finish_reason\":null}]}\n\n",
                            "data: {\"id\":\"cmpl-test\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":21,\"completion_tokens\":8,\"prompt_tokens_details\":{\"cached_tokens\":17,\"cache_write_tokens\":2}}}\n\n",
                            "data: [DONE]\n\n"
                        ).to_owned(), "text/event-stream")
                    } else {
                        ("404 Not Found", "{}".to_owned(), "application/json")
                    };
                    let response = format!(
                        "HTTP/1.1 {status}\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });
        LocalServer {
            base_url: format!("http://{addr}"),
            requests,
            accept,
        }
    }

    fn environment(
        entries: &[(&str, &str)],
    ) -> dsh_util_launch_environment::units::u078a::LaunchEnvironmentSnapshot {
        create_launch_environment_snapshot(&[LaunchEnvironmentLayerInput {
            source: LaunchEnvironmentSource::Process,
            path: None,
            values: entries
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
        }])
    }

    fn resolver_with_record(
        record: CredentialRecord,
        env: &[(&str, &str)],
        kimi_host: Option<String>,
    ) -> (PiAiAuthResolver, Arc<MemoryCredentials>) {
        let memory = Arc::new(MemoryCredentials::default());
        memory
            .records
            .try_lock()
            .unwrap()
            .insert(record_key_for("kimi-coding").unwrap(), record);
        let erased: Arc<dyn CredentialProvider> = memory.clone();
        let resolver = PiAiAuthResolver::new(
            PiAiCredentialStore::new(Some(erased.clone())),
            PiAiAuthContext::new(Some(erased), environment(env)),
        );
        let resolver = if let Some(host) = kimi_host {
            resolver.with_kimi_host(host)
        } else {
            resolver
        };
        (resolver, memory)
    }

    fn kimi_model(base_url: &str) -> PiAiModel {
        PiAiModel {
            id: "kimi-k2".into(),
            name: "Kimi K2".into(),
            api: "openai-completions".into(),
            base_url: Some(base_url.into()),
            provider: "kimi-coding".into(),
            reasoning: false,
            input: vec![],
            context_window: Some(8192.0),
            max_tokens: Some(1024.0),
            extra: Map::new(),
        }
    }

    fn context() -> PrefixBoundContext {
        PrefixBoundContext {
            context: PiContext {
                system_prompt: None,
                messages: vec![PiMessage::User {
                    content: json!("hello"),
                    timestamp: 0.0,
                }],
                tools: None,
            },
            digest: None,
        }
    }

    fn oauth(access: &str, refresh: &str, expires: u64) -> CredentialRecord {
        CredentialRecord::Grant {
            payload: json!({"type":"oauth","access":access,"refresh":refresh,"expires":expires}),
        }
    }

    fn assert_kimi_refresh_form(request: &CapturedRequest, refresh_token: &str) {
        assert_eq!(
            request.form.get("client_id").map(String::as_str),
            Some("17e5f671-d194-4dfb-9706-5516cb48c098")
        );
        assert_eq!(
            request.form.get("grant_type").map(String::as_str),
            Some("refresh_token")
        );
        assert_eq!(
            request.form.get("refresh_token").map(String::as_str),
            Some(refresh_token)
        );
    }

    async fn drain(
        stream: &mut futures::stream::BoxStream<'static, dsh_llm_llm::units::u085a::StreamChunk>,
    ) {
        while stream.next().await.is_some() {}
    }

    fn empty_resolver(env: &[(&str, &str)]) -> PiAiAuthResolver {
        let memory = Arc::new(MemoryCredentials::default());
        let erased: Arc<dyn CredentialProvider> = memory;
        PiAiAuthResolver::new(
            PiAiCredentialStore::new(Some(erased.clone())),
            PiAiAuthContext::new(Some(erased), environment(env)),
        )
    }

    #[test]
    fn github_copilot_model_catalog_follows_picker_then_policy_fallback() {
        let raw = json!({"data":[
            {"id":"picker-disabled","model_picker_enabled":true,"policy":{"state":"disabled"},"capabilities":{"supports":{"tool_calls":true}}},
            {"id":"picker","model_picker_enabled":true,"capabilities":{"supports":{"tool_calls":true}}},
            {"id":"no-tools","model_picker_enabled":true,"capabilities":{"supports":{"tool_calls":false}}}
        ]});
        assert_eq!(
            parse_github_copilot_model_ids(&raw, true).unwrap(),
            vec!["picker".to_owned()]
        );
        let fallback = json!({"data":[
            {"id":"enabled","model_picker_enabled":false,"policy":{"state":"enabled"}},
            {"id":"unconfigured","model_picker_enabled":false,"policy":{"state":"unconfigured"}}
        ]});
        assert_eq!(
            parse_github_copilot_model_ids(&fallback, true).unwrap(),
            vec!["enabled".to_owned()]
        );
        assert!(
            parse_github_copilot_model_ids(&fallback, false)
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn resolution_order_is_explicit_then_stored_then_ambient() {
        let model = kimi_model("http://127.0.0.1:1");
        let explicit = empty_resolver(&[("KIMI_API_KEY", "ambient")])
            .resolve(&model, Some("explicit"), None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(explicit.api_key.as_deref(), Some("explicit"));

        let (stored_resolver, _) = resolver_with_record(
            CredentialRecord::ApiKey {
                key: Some("stored-key".into()),
                env: None,
            },
            &[("KIMI_API_KEY", "ambient-wrong")],
            None,
        );
        let stored = stored_resolver
            .resolve(&model, None, None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.api_key.as_deref(), Some("stored-key"));

        let ambient = empty_resolver(&[("KIMI_API_KEY", "ambient-key")])
            .resolve(&model, None, None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ambient.api_key.as_deref(), Some("ambient-key"));
    }

    #[tokio::test]
    async fn expired_stored_kimi_oauth_refreshes_and_authenticates_inference_request() {
        let mut server = start_server(200).await;
        let (resolver, memory) = resolver_with_record(
            oauth("expired-access", "old-refresh", 1),
            &[("KIMI_API_KEY", "ambient-wrong")],
            Some(server.base_url.clone()),
        );
        let runtime = NativeOpenAiPiAiRuntime::with_auth(resolver);
        let mut stream = PiAiRuntime::stream_simple(
            &runtime,
            kimi_model(&server.base_url),
            context(),
            PiAiStreamOptions::default(),
        )
        .await
        .expect("stored OAuth credential configures the request");
        drain(&mut stream).await;

        let refresh_request = server.requests.recv().await.unwrap();
        assert_eq!(refresh_request.path, "/api/oauth/token");
        assert_kimi_refresh_form(&refresh_request, "old-refresh");
        let inference = server.requests.recv().await.unwrap();
        assert_eq!(inference.path, "/chat/completions");
        assert_eq!(
            inference.authorization.as_deref(),
            Some("Bearer refreshed-access")
        );
        let stored = memory.records.lock().await.values().next().unwrap().clone();
        let CredentialRecord::Grant { payload } = stored else {
            panic!("oauth record")
        };
        assert_eq!(payload["access"], "refreshed-access");
        assert_eq!(payload["refresh"], "refreshed-refresh");
    }

    #[tokio::test]
    async fn valid_stored_kimi_oauth_owns_provider_and_ignores_ambient_key() {
        let mut server = start_server(200).await;
        let (resolver, _) = resolver_with_record(
            oauth("stored-access", "stored-refresh", now_ms() + 3_600_000),
            &[("KIMI_API_KEY", "ambient-wrong")],
            Some(server.base_url.clone()),
        );
        let runtime = NativeOpenAiPiAiRuntime::with_auth(resolver);
        let mut stream = PiAiRuntime::stream_simple(
            &runtime,
            kimi_model(&server.base_url),
            context(),
            PiAiStreamOptions::default(),
        )
        .await
        .expect("valid stored OAuth credential configures the request");
        drain(&mut stream).await;
        let inference = server.requests.recv().await.unwrap();
        assert_eq!(inference.path, "/chat/completions");
        assert_eq!(
            inference.authorization.as_deref(),
            Some("Bearer stored-access")
        );
        assert!(
            server.requests.try_recv().is_err(),
            "valid OAuth must not refresh"
        );
    }

    #[tokio::test]
    async fn revoked_refresh_fails_loud_without_inference_or_ambient_fallback() {
        let mut server = start_server(401).await;
        let (resolver, memory) = resolver_with_record(
            oauth("dead-access", "revoked-refresh", 1),
            &[("KIMI_API_KEY", "ambient-wrong")],
            Some(server.base_url.clone()),
        );
        let runtime = NativeOpenAiPiAiRuntime::with_auth(resolver);
        let error = match PiAiRuntime::stream_simple(
            &runtime,
            kimi_model(&server.base_url),
            context(),
            PiAiStreamOptions::default(),
        )
        .await
        {
            Ok(_) => panic!("revocation must not fall back to the ambient key"),
            Err(error) => error,
        };
        assert!(error.failure.message.contains("OAuth refresh failed"));
        assert!(error.failure.message.contains("unauthorized"));

        let refresh_request = server.requests.recv().await.unwrap();
        assert_eq!(refresh_request.path, "/api/oauth/token");
        assert_kimi_refresh_form(&refresh_request, "revoked-refresh");
        assert!(
            server.requests.try_recv().is_err(),
            "no inference request may be sent"
        );
        let stored = memory.records.lock().await.values().next().unwrap().clone();
        let CredentialRecord::Grant { payload } = stored else {
            panic!("oauth record")
        };
        assert_eq!(
            payload["access"], "dead-access",
            "failed refresh leaves the record untouched"
        );
    }
    #[tokio::test]
    async fn concurrent_expired_requests_share_one_locked_refresh() {
        let mut server = start_server(200).await;
        let (resolver, _) = resolver_with_record(
            oauth("expired-access", "old-refresh", 1),
            &[],
            Some(server.base_url.clone()),
        );
        let runtime = std::sync::Arc::new(NativeOpenAiPiAiRuntime::with_auth(resolver));
        let first = {
            let runtime = runtime.clone();
            let model = kimi_model(&server.base_url);
            async move {
                let mut stream = PiAiRuntime::stream_simple(
                    runtime.as_ref(),
                    model,
                    context(),
                    PiAiStreamOptions::default(),
                )
                .await?;
                drain(&mut stream).await;
                Ok::<(), LlmError>(())
            }
        };
        let second = {
            let runtime = runtime.clone();
            let model = kimi_model(&server.base_url);
            async move {
                let mut stream = PiAiRuntime::stream_simple(
                    runtime.as_ref(),
                    model,
                    context(),
                    PiAiStreamOptions::default(),
                )
                .await?;
                drain(&mut stream).await;
                Ok::<(), LlmError>(())
            }
        };
        let (first, second) = tokio::join!(first, second);
        first.unwrap();
        second.unwrap();
        let mut refreshes = 0;
        let mut inference = 0;
        while let Ok(request) = server.requests.try_recv() {
            if request.path == "/api/oauth/token" {
                refreshes += 1;
            }
            if request.path == "/chat/completions" {
                inference += 1;
                assert_eq!(
                    request.authorization.as_deref(),
                    Some("Bearer refreshed-access")
                );
            }
        }
        assert_eq!(
            refreshes, 1,
            "the credential-store lock must double-check rotation"
        );
        assert_eq!(inference, 2);
    }

    #[tokio::test]
    async fn caller_cancellation_does_not_discard_a_started_refresh_rotation() {
        let mut server = start_server_with_delay(200, 200).await;
        let (resolver, memory) = resolver_with_record(
            oauth("expired-access", "old-refresh", 1),
            &[],
            Some(server.base_url.clone()),
        );
        let runtime = NativeOpenAiPiAiRuntime::with_auth(resolver);
        let cancellation = tokio_util::sync::CancellationToken::new();
        let cancel = cancellation.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel.cancel();
        });
        let error = match PiAiRuntime::stream_simple(
            &runtime,
            kimi_model(&server.base_url),
            context(),
            PiAiStreamOptions {
                signal: Some(cancellation),
                ..PiAiStreamOptions::default()
            },
        )
        .await
        {
            Ok(_) => panic!("cancelled caller must return before refresh completion"),
            Err(error) => error,
        };
        assert_eq!(error.failure.code, "ABORTED");
        tokio::time::sleep(Duration::from_millis(350)).await;
        let stored = memory.records.lock().await.values().next().unwrap().clone();
        let CredentialRecord::Grant { payload } = stored else {
            panic!("oauth record")
        };
        assert_eq!(payload["access"], "refreshed-access");
        assert_eq!(payload["refresh"], "refreshed-refresh");
        assert!(
            server.requests.try_recv().is_ok(),
            "refresh reached the mock provider"
        );
    }

    #[tokio::test]
    async fn production_plugin_runtime_authenticates_with_stored_kimi_oauth() {
        let mut server = start_server(200).await;
        let (resolver, _) = resolver_with_record(
            oauth("stored-access", "stored-refresh", now_ms() + 3_600_000),
            &[("KIMI_API_KEY", "ambient-wrong")],
            Some(server.base_url.clone()),
        );
        let runtime = crate::units::u084b::plugin::OpenAiCompletionsPiAiRuntime::new(resolver);
        let mut stream = PiAiRuntime::stream_simple(
            &runtime,
            kimi_model(&server.base_url),
            context(),
            PiAiStreamOptions::default(),
        )
        .await
        .expect("production runtime consumes the stored credential");
        let chunks = stream.collect::<Vec<_>>().await;
        let inference = server.requests.recv().await.unwrap();
        assert_eq!(inference.path, "/chat/completions");
        assert_eq!(inference.body["stream_options"]["include_usage"], true);
        assert!(
            chunks.iter().any(|chunk| matches!(
                chunk,
                dsh_llm_llm::units::u085a::StreamChunk::Usage { usage }
                    if usage.input_tokens == 2.0
                        && usage.output_tokens == 8.0
                        && usage.total_tokens == Some(29.0)
                        && usage.cache_read_tokens == Some(17.0)
                        && usage.cache_write_tokens == Some(2.0)
            )),
            "production runtime maps disjoint oracle usage buckets"
        );
        assert_eq!(
            inference.authorization.as_deref(),
            Some("Bearer stored-access")
        );
    }
}
