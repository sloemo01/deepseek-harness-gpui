//! Production pi-ai login protocols.
//!
//! This module owns the provider protocol half of pi-ai `Models.login`. It is
//! deliberately small: no provider catalog copies, no auth resolution, and no
//! caches. The only retained state is in-flight protocol state; credentials are
//! committed through the login interaction exactly where pi-ai commits them
//! after a login operation resolves.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use dsh_prelude::async_trait;
use serde_json::{Value, json};
use sha2::Digest;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::units::u084a::auth::PiAiCredential;
use crate::units::u084b::login::{
    PiAuthEvent, PiAuthLink, PiAuthPrompt, PiAuthPromptOption, PiLoginExecutor, PiLoginInteraction,
    UNSERVED_OAUTH,
};

/// Login executor implementing the provider login protocols.
pub struct NativePiLoginExecutor {
    client: reqwest::Client,
}

impl Default for NativePiLoginExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl NativePiLoginExecutor {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("a reqwest client with only a timeout is valid"),
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn cancelled(interaction: &dyn PiLoginInteraction) -> Result<(), String> {
    interaction
        .cancellation()
        .is_cancelled()
        .then(|| Err("Login cancelled".to_owned()))
        .unwrap_or(Ok(()))
}

async fn asleep(ms: u64, interaction: &dyn PiLoginInteraction) -> Result<(), String> {
    let cancellation = interaction.cancellation();
    tokio::select! {
        _ = tokio::time::sleep(Duration::from_millis(ms)) => Ok(()),
        _ = cancellation.cancelled() => Err("Login cancelled".into()),
    }
}

async fn prompt(
    interaction: &dyn PiLoginInteraction,
    prompt: PiAuthPrompt,
) -> Result<String, String> {
    cancelled(interaction)?;
    interaction.prompt(prompt).await
}

fn select_prompt(message: &str, options: &[(&str, &str)]) -> PiAuthPrompt {
    PiAuthPrompt::Select {
        message: message.into(),
        options: options
            .iter()
            .map(|(id, label)| PiAuthPromptOption {
                id: (*id).into(),
                label: (*label).into(),
                description: None,
            })
            .collect(),
        signal: None,
    }
}

fn secret(message: impl Into<String>) -> PiAuthPrompt {
    PiAuthPrompt::Secret {
        message: message.into(),
        placeholder: None,
        signal: None,
    }
}

fn text(message: impl Into<String>, placeholder: Option<&str>) -> PiAuthPrompt {
    PiAuthPrompt::Text {
        message: message.into(),
        placeholder: placeholder.map(str::to_owned),
        signal: None,
    }
}

fn manual(message: impl Into<String>, placeholder: Option<&str>) -> PiAuthPrompt {
    PiAuthPrompt::ManualCode {
        message: message.into(),
        placeholder: placeholder.map(str::to_owned),
        signal: None,
    }
}

fn pkce() -> (String, String) {
    let a = uuid::Uuid::new_v4();
    let b = uuid::Uuid::new_v4();
    let mut bytes = [0_u8; 32];
    bytes[..16].copy_from_slice(a.as_bytes());
    bytes[16..].copy_from_slice(b.as_bytes());
    let verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(sha2::Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

fn parse_authorization_input(input: &str) -> (Option<String>, Option<String>) {
    let value = input.trim();
    if value.is_empty() {
        return (None, None);
    }
    if let Ok(url) = reqwest::Url::parse(value) {
        let mut code = None;
        let mut state = None;
        for (key, val) in url.query_pairs() {
            match key.as_ref() {
                "code" => code = Some(val.into_owned()),
                "state" => state = Some(val.into_owned()),
                _ => {}
            }
        }
        return (code, state);
    }
    if let Some((code, state)) = value.split_once('#') {
        return (Some(code.into()), Some(state.into()));
    }
    if value.contains("code=") {
        let mut code = None;
        let mut state = None;
        for part in value.split('&') {
            if let Some((key, val)) = part.split_once('=') {
                if key == "code" {
                    code = Some(val.into());
                }
                if key == "state" {
                    state = Some(val.into());
                }
            }
        }
        return (code, state);
    }
    (Some(value.into()), None)
}

async fn post_form(
    client: &reqwest::Client,
    url: &str,
    fields: &[(&str, &str)],
    interaction: &dyn PiLoginInteraction,
) -> Result<(u16, Value), String> {
    let send = client
        .post(url)
        .header("accept", "application/json")
        .form(fields)
        .send();
    let cancellation = interaction.cancellation();
    let response = tokio::select! {
        response = send => response.map_err(|error| error.to_string())?,
        _ = cancellation.cancelled() => return Err("Login cancelled".into()),
    };
    let status = response.status().as_u16();
    let text = response.text().await.map_err(|error| error.to_string())?;
    Ok((
        status,
        serde_json::from_str(&text).unwrap_or_else(|_| json!({"error_description": text})),
    ))
}

struct DeviceStart {
    device_code: String,
    user_code: String,
    verification_uri: String,
    interval: u64,
    expires_in: u64,
}

fn parse_device_start(json: &Value, provider: &str) -> Result<DeviceStart, String> {
    let device_code = json.get("device_code").and_then(Value::as_str);
    let user_code = json.get("user_code").and_then(Value::as_str);
    let verification_uri = json
        .get("verification_uri_complete")
        .or_else(|| json.get("verification_uri"))
        .and_then(Value::as_str);
    let (Some(device_code), Some(user_code), Some(verification_uri)) =
        (device_code, user_code, verification_uri)
    else {
        return Err(format!(
            "Invalid {provider} device authorization response: {json}"
        ));
    };
    if !(verification_uri.starts_with("https://") || verification_uri.starts_with("http://")) {
        return Err(format!(
            "Untrusted verification_uri in {provider} device authorization response"
        ));
    }
    Ok(DeviceStart {
        device_code: device_code.into(),
        user_code: user_code.into(),
        verification_uri: verification_uri.into(),
        interval: json
            .get("interval")
            .and_then(Value::as_u64)
            .unwrap_or(5)
            .max(1),
        expires_in: json
            .get("expires_in")
            .and_then(Value::as_u64)
            .unwrap_or(900),
    })
}

async fn device_token_json(
    client: &reqwest::Client,
    provider: &str,
    device_url: &str,
    token_url: &str,
    client_id: &str,
    scope: Option<&str>,
    interaction: &dyn PiLoginInteraction,
) -> Result<Value, String> {
    let mut start_fields = vec![("client_id", client_id)];
    if let Some(scope) = scope {
        start_fields.push(("scope", scope));
    }
    let (status, start) = post_form(client, device_url, &start_fields, interaction).await?;
    if !(200..300).contains(&status) {
        return Err(format!(
            "{provider} device authorization failed with status {status}: {start}"
        ));
    }
    let device = parse_device_start(&start, provider)?;
    interaction.notify(PiAuthEvent::DeviceCode {
        verification_uri: device.verification_uri,
        user_code: device.user_code,
    });
    let deadline = Instant::now() + Duration::from_secs(device.expires_in);
    let mut interval_ms = device.interval * 1000;
    let mut slowed = false;
    asleep(interval_ms, interaction).await?;
    while Instant::now() < deadline {
        cancelled(interaction)?;
        let (status, json) = post_form(
            client,
            token_url,
            &[
                ("client_id", client_id),
                ("device_code", device.device_code.as_str()),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ],
            interaction,
        )
        .await?;
        if (200..300).contains(&status)
            && json.get("access_token").and_then(Value::as_str).is_some()
        {
            return Ok(json);
        }
        match json.get("error").and_then(Value::as_str) {
            Some("authorization_pending") => {}
            Some("slow_down") => {
                slowed = true;
                interval_ms = json
                    .get("interval")
                    .and_then(Value::as_u64)
                    .map(|seconds| seconds.max(1) * 1000)
                    .unwrap_or(interval_ms + 5000);
            }
            Some("access_denied") => return Err(format!("{provider} login was denied.")),
            Some("expired_token") => {
                return Err(format!("{provider} device authorization expired."));
            }
            Some(error) => {
                let detail = json
                    .get("error_description")
                    .and_then(Value::as_str)
                    .unwrap_or(error);
                return Err(format!("{provider} device token request failed: {detail}"));
            }
            None => {
                return Err(format!(
                    "{provider} device token request failed with status {status}: {json}"
                ));
            }
        }
        let remaining = deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u64;
        if remaining == 0 {
            break;
        }
        asleep(interval_ms.min(remaining), interaction).await?;
    }
    Err(if slowed {
        "Device flow timed out after one or more slow_down responses. This is often caused by clock drift in WSL or VM environments. Please sync or restart the VM clock and try again.".into()
    } else {
        "Device flow timed out".into()
    })
}

fn oauth_credential(access: &str, refresh: &str, expires: u64) -> PiAiCredential {
    json!({"type":"oauth","access":access,"refresh":refresh,"expires":expires})
}

fn credential_from_token_json(
    provider: &str,
    token: &Value,
    skew_ms: u64,
) -> Result<PiAiCredential, String> {
    let access = token.get("access_token").and_then(Value::as_str);
    let refresh = token.get("refresh_token").and_then(Value::as_str);
    let expires_in = token.get("expires_in").and_then(Value::as_u64);
    let (Some(access), Some(refresh), Some(expires_in)) = (access, refresh, expires_in) else {
        return Err(format!("{provider} token response missing fields: {token}"));
    };
    Ok(oauth_credential(
        access,
        refresh,
        now_ms() + expires_in * 1000 - skew_ms,
    ))
}

async fn login_xai(
    client: &reqwest::Client,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let token = device_token_json(
        client,
        "xAI",
        "https://auth.x.ai/oauth2/device/code",
        "https://auth.x.ai/oauth2/token",
        "b1a00492-073a-47ea-816f-4c329264a828",
        Some("openid profile email offline_access grok-cli:access api:access"),
        interaction,
    )
    .await?;
    credential_from_token_json("xAI", &token, 0)
}

async fn login_kimi(
    client: &reqwest::Client,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let host = std::env::var("KIMI_CODE_OAUTH_HOST")
        .or_else(|_| std::env::var("KIMI_OAUTH_HOST"))
        .unwrap_or_else(|_| "https://auth.kimi.com".into());
    let host = host.trim_end_matches('/');
    let token = device_token_json(
        client,
        "Kimi Code",
        &format!("{host}/api/oauth/device_authorization"),
        &format!("{host}/api/oauth/token"),
        "17e5f671-d194-4dfb-9706-5516cb48c098",
        None,
        interaction,
    )
    .await?;
    credential_from_token_json("Kimi Code", &token, 0)
}

async fn login_meta(
    client: &reqwest::Client,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let token = device_token_json(
        client,
        "Meta",
        "https://auth.meta.com/oidc/device/authorization/",
        "https://auth.meta.com/oidc/device/token/",
        "1031625952748946",
        None,
        interaction,
    )
    .await?;
    let identity = token
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("Invalid Meta identity token response: {token}"))?;
    interaction.notify(PiAuthEvent::Progress {
        message: "Enabling Meta Model API access...".into(),
    });
    let send = client
        .post("https://api.meta.ai/muse-code/key")
        .bearer_auth(identity)
        .send();
    let cancellation = interaction.cancellation();
    let response = tokio::select! {
        response = send => response.map_err(|error| error.to_string())?,
        _ = cancellation.cancelled() => return Err("Login cancelled".into()),
    };
    let status = response.status();
    let json: Value = response.json().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "Meta Model API key mint failed with status {status}: {json}"
        ));
    }
    let key = json
        .get("key")
        .or_else(|| json.get("api_key"))
        .or_else(|| json.get("access_token"))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Invalid Meta Model API key response: {json}"))?;
    Ok(oauth_credential(
        key,
        identity,
        now_ms() + 24 * 60 * 60 * 1000,
    ))
}

async fn login_github_copilot(
    client: &reqwest::Client,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let input = prompt(
        interaction,
        text(
            "GitHub Enterprise URL/domain (blank for github.com)",
            Some("company.ghe.com"),
        ),
    )
    .await?;
    cancelled(interaction)?;
    let trimmed = input.trim();
    let domain = if trimmed.is_empty() {
        "github.com".to_owned()
    } else {
        let candidate = if trimmed.contains("://") {
            trimmed.to_owned()
        } else {
            format!("https://{trimmed}")
        };
        reqwest::Url::parse(&candidate)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .ok_or_else(|| "Invalid GitHub Enterprise URL/domain".to_owned())?
    };
    let token = device_token_json(
        client,
        "GitHub Copilot",
        &format!("https://{domain}/login/device/code"),
        &format!("https://{domain}/login/oauth/access_token"),
        "Iv1.b507a08c87ecfe98",
        Some("read:user"),
        interaction,
    )
    .await?;
    let github_token = token
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("Invalid GitHub device token response: {token}"))?;
    let send = client
        .get(format!("https://api.{domain}/copilot_internal/v2/token"))
        .header("accept", "application/json")
        .header("User-Agent", "GitHubCopilotChat/0.35.0")
        .header("Editor-Version", "vscode/1.107.0")
        .header("Editor-Plugin-Version", "copilot-chat/0.35.0")
        .header("Copilot-Integration-Id", "vscode-chat")
        .bearer_auth(github_token)
        .send();
    let cancellation = interaction.cancellation();
    let response = tokio::select! {
        response = send => response.map_err(|error| error.to_string())?,
        _ = cancellation.cancelled() => return Err("Login cancelled".into()),
    };
    let status = response.status();
    let body: Value = response.json().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "GitHub Copilot token exchange failed with status {status}: {body}"
        ));
    }
    let access = body.get("token").and_then(Value::as_str);
    let expires_at = body.get("expires_at").and_then(Value::as_u64);
    let (Some(access), Some(expires_at)) = (access, expires_at) else {
        return Err(format!("Invalid Copilot token response fields: {body}"));
    };
    let mut credential = oauth_credential(
        access,
        github_token,
        expires_at.saturating_mul(1000).saturating_sub(300_000),
    );
    if domain != "github.com" {
        credential["enterpriseUrl"] = json!(domain);
    }
    Ok(credential)
}

struct CallbackServer {
    redirect_uri: String,
    receiver: tokio::sync::oneshot::Receiver<Result<(String, Option<String>), String>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for CallbackServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn callback_server(
    provider: &str,
    port: u16,
    path: &str,
    state: Option<String>,
) -> Result<CallbackServer, String> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    let redirect_uri = format!("http://localhost:{}{path}", address.port());
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let path = path.to_owned();
    let provider = provider.to_owned();
    let task = tokio::spawn(async move {
        let mut sender = Some(sender);
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut bytes = vec![0_u8; 8192];
            let Ok(count) = socket.read(&mut bytes).await else {
                continue;
            };
            let request = String::from_utf8_lossy(&bytes[..count]).to_string();
            let target = request.split_whitespace().nth(1).unwrap_or("/");
            let parsed = reqwest::Url::parse(&format!("http://localhost{target}"));
            let mut outcome = Err("Malformed OAuth callback".to_owned());
            let mut success = false;
            if let Ok(url) = parsed {
                if url.path() == path {
                    let mut code = None;
                    let mut got_state = None;
                    let mut oauth_error = None;
                    for (key, value) in url.query_pairs() {
                        match key.as_ref() {
                            "code" => code = Some(value.into_owned()),
                            "state" => got_state = Some(value.into_owned()),
                            "error" => oauth_error = Some(value.into_owned()),
                            _ => {}
                        }
                    }
                    outcome = if let Some(error) = oauth_error {
                        Err(format!("{provider} authorization failed: {error}"))
                    } else if state
                        .as_deref()
                        .is_some_and(|expected| got_state.as_deref() != Some(expected))
                    {
                        Err("OAuth state mismatch".into())
                    } else if let Some(code) = code {
                        success = true;
                        Ok((code, got_state))
                    } else {
                        Err("Missing authorization code".into())
                    };
                }
            }
            let message = if success {
                format!("Signed in to {provider}. You may now close this page.")
            } else {
                format!("{provider} authorization failed.")
            };
            let body = format!("<!doctype html><title>{provider} sign-in</title><p>{message}</p>");
            let status = if success { "200 OK" } else { "400 Bad Request" };
            let response = format!(
                "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncache-control: no-store\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
            if let Some(sender) = sender.take() {
                let terminal = outcome.is_ok()
                    || outcome
                        .as_ref()
                        .err()
                        .is_some_and(|error| error != "Malformed OAuth callback");
                if terminal {
                    let _ = sender.send(outcome);
                    if success {
                        break;
                    }
                }
            }
        }
    });
    Ok(CallbackServer {
        redirect_uri,
        receiver,
        task,
    })
}

async fn callback_or_manual(
    interaction: &dyn PiLoginInteraction,
    mut server: Option<CallbackServer>,
    redirect_uri: &str,
) -> Result<(String, Option<String>), String> {
    let manual_prompt = interaction.prompt(manual(
        "Complete login in your browser, or paste the authorization code / redirect URL here:",
        Some(redirect_uri),
    ));
    tokio::pin!(manual_prompt);
    if let Some(server) = server.as_mut() {
        let cancellation = interaction.cancellation();
        tokio::select! {
            received = &mut server.receiver => match received {
                Ok(result) => result,
                Err(_) => Err("OAuth callback server closed".into()),
            },
            input = &mut manual_prompt => {
                let input = input?;
                let (code, state) = parse_authorization_input(&input);
                code.map(|code| (code, state)).ok_or_else(|| "Missing authorization code".into())
            },
            _ = cancellation.cancelled() => Err("Login cancelled".into()),
        }
    } else {
        let input = manual_prompt.await?;
        let (code, state) = parse_authorization_input(&input);
        code.map(|code| (code, state))
            .ok_or_else(|| "Missing authorization code".into())
    }
}

async fn browser_authorization_code(
    provider: &str,
    authorize: reqwest::Url,
    port: u16,
    path: &str,
    fallback_ephemeral: bool,
    expected_state: Option<String>,
    verifier_as_state: bool,
    interaction: &dyn PiLoginInteraction,
) -> Result<(String, String, String, String), String> {
    let (verifier, challenge) = pkce();
    let state = if verifier_as_state {
        Some(verifier.clone())
    } else {
        expected_state
    };
    let server = match callback_server(provider, port, path, state.clone()).await {
        Ok(server) => Some(server),
        Err(_) if fallback_ephemeral => {
            callback_server(provider, 0, path, state.clone()).await.ok()
        }
        Err(_) => None,
    };
    let redirect_uri = server
        .as_ref()
        .map(|server| server.redirect_uri.clone())
        .unwrap_or_else(|| format!("http://localhost:{port}{path}"));
    let mut url = authorize;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    if let Some(state) = &state {
        url.query_pairs_mut().append_pair("state", state);
    }
    interaction.notify(PiAuthEvent::AuthUrl {
        url: url.to_string(),
        instructions: Some("Complete login in your browser. If the browser is on another machine, paste the final redirect URL here.".into()),
    });
    let (code, received_state) = callback_or_manual(interaction, server, &redirect_uri).await?;
    if let Some(expected) = &state {
        if received_state
            .as_deref()
            .is_some_and(|received| received != expected)
        {
            return Err("OAuth state mismatch".into());
        }
    }
    let exchange_state = received_state.or(state).unwrap_or_else(|| verifier.clone());
    Ok((code, verifier, redirect_uri, exchange_state))
}

async fn exchange_form_token(
    client: &reqwest::Client,
    provider: &str,
    url: &str,
    fields: Vec<(String, String)>,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    interaction.notify(PiAuthEvent::Progress {
        message: "Exchanging authorization code for tokens...".into(),
    });
    let borrowed: Vec<(&str, &str)> = fields
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    let (status, token) = post_form(client, url, &borrowed, interaction).await?;
    if !(200..300).contains(&status) {
        return Err(format!(
            "{provider} token exchange failed ({status}): {token}"
        ));
    }
    credential_from_token_json(provider, &token, 0)
}

async fn exchange_anthropic(
    client: &reqwest::Client,
    code: &str,
    state: &str,
    verifier: &str,
    redirect_uri: &str,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    interaction.notify(PiAuthEvent::Progress {
        message: "Exchanging authorization code for tokens...".into(),
    });
    let send = client
        .post("https://platform.claude.com/v1/oauth/token")
        .json(&json!({
            "grant_type": "authorization_code",
            "client_id": "9d1c250a-e61b-44d9-88ed-5944d1962f5e",
            "code": code,
            "state": state,
            "redirect_uri": redirect_uri,
            "code_verifier": verifier,
        }))
        .send();
    let cancellation = interaction.cancellation();
    let response = tokio::select! {
        response = send => response.map_err(|error| error.to_string())?,
        _ = cancellation.cancelled() => return Err("Login cancelled".into()),
    };
    let status = response.status();
    let text = response.text().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "Anthropic token exchange failed ({status}): {text}"
        ));
    }
    let token: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    credential_from_token_json("Anthropic", &token, 300_000)
}

async fn login_anthropic(
    client: &reqwest::Client,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let method = prompt(
        interaction,
        select_prompt(
            "Select Anthropic login method:",
            &[
                ("browser", "Browser login (default)"),
                ("copy_code", "Copy code login (headless)"),
            ],
        ),
    )
    .await?;
    cancelled(interaction)?;
    if method == "copy_code" {
        let (verifier, challenge) = pkce();
        let mut url = reqwest::Url::parse("https://claude.ai/oauth/authorize")
            .map_err(|error| error.to_string())?;
        url.query_pairs_mut()
            .append_pair("code", "true")
            .append_pair("client_id", "9d1c250a-e61b-44d9-88ed-5944d1962f5e")
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", "https://platform.claude.com/oauth/code/callback")
            .append_pair("scope", "org:create_api_key user:profile user:inference user:sessions:claude_code user:mcp_servers user:file_upload")
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &verifier);
        interaction.notify(PiAuthEvent::AuthUrl {
            url: url.to_string(),
            instructions: Some("Complete login in your browser, then copy the code Anthropic shows and paste it here.".into()),
        });
        let input = prompt(
            interaction,
            manual(
                "Paste the code Anthropic shows after you sign in:",
                Some("code#state"),
            ),
        )
        .await?;
        let (code, state) = parse_authorization_input(&input);
        if state.as_deref().is_some_and(|state| state != verifier) {
            return Err("OAuth state mismatch".into());
        }
        let code = code.ok_or_else(|| "Missing authorization code".to_owned())?;
        return exchange_anthropic(
            client,
            &code,
            &verifier,
            &verifier,
            "https://platform.claude.com/oauth/code/callback",
            interaction,
        )
        .await;
    }
    if method != "browser" {
        return Err(format!("Unknown Anthropic login method: {method}"));
    }
    let authorize = reqwest::Url::parse("https://claude.ai/oauth/authorize?code=true&client_id=9d1c250a-e61b-44d9-88ed-5944d1962f5e&scope=org%3Acreate_api_key%20user%3Aprofile%20user%3Ainference%20user%3Asessions%3Aclaude_code%20user%3Amcp_servers%20user%3Afile_upload").map_err(|error| error.to_string())?;
    let (code, verifier, redirect_uri, state) = browser_authorization_code(
        "Anthropic",
        authorize,
        53692,
        "/callback",
        true,
        None,
        true,
        interaction,
    )
    .await?;
    exchange_anthropic(client, &code, &state, &verifier, &redirect_uri, interaction).await
}

fn openai_credential_from_token(token: &Value) -> Result<PiAiCredential, String> {
    let mut credential = credential_from_token_json("OpenAI Codex", token, 0)?;
    let access = token
        .get("access_token")
        .and_then(Value::as_str)
        .expect("credential_from_token_json validated access");
    let payload = access
        .split('.')
        .nth(1)
        .ok_or_else(|| "Failed to extract accountId from token".to_owned())?;
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| "Failed to extract accountId from token".to_owned())?;
    let claims: Value = serde_json::from_slice(&decoded)
        .map_err(|_| "Failed to extract accountId from token".to_owned())?;
    let account_id = claims
        .get("https://api.openai.com/auth")
        .and_then(|auth| auth.get("chatgpt_account_id"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Failed to extract accountId from token".to_owned())?;
    credential["accountId"] = json!(account_id);
    Ok(credential)
}

async fn openai_token_exchange(
    client: &reqwest::Client,
    code: String,
    verifier: String,
    redirect_uri: String,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let send = client
        .post("https://auth.openai.com/oauth/token")
        .header("content-type", "application/x-www-form-urlencoded")
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", "app_EMoamEEZ73f0CkXaXp7hrann"),
            ("code", code.as_str()),
            ("code_verifier", verifier.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
        ])
        .send();
    let cancellation = interaction.cancellation();
    let response = tokio::select! {
        response = send => response.map_err(|error| error.to_string())?,
        _ = cancellation.cancelled() => return Err("Login cancelled".into()),
    };
    let status = response.status();
    let body: Value = response.json().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "OpenAI Codex token exchange failed ({status}): {body}"
        ));
    }
    openai_credential_from_token(&body)
}

async fn login_openai_codex_device(
    client: &reqwest::Client,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let send = client
        .post("https://auth.openai.com/api/accounts/deviceauth/usercode")
        .json(&json!({"client_id":"app_EMoamEEZ73f0CkXaXp7hrann"}))
        .send();
    let cancellation = interaction.cancellation();
    let response = tokio::select! {
        response = send => response.map_err(|error| error.to_string())?,
        _ = cancellation.cancelled() => return Err("Login cancelled".into()),
    };
    let status = response.status();
    let body: Value = response.json().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "OpenAI Codex device code request failed with status {status}: {body}"
        ));
    }
    let device_id = body.get("device_auth_id").and_then(Value::as_str);
    let user_code = body.get("user_code").and_then(Value::as_str);
    let interval = body
        .get("interval")
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str()?.trim().parse().ok())
        })
        .unwrap_or(5)
        .max(1);
    let (Some(device_id), Some(user_code)) = (device_id, user_code) else {
        return Err(format!("Invalid OpenAI Codex device code response: {body}"));
    };
    interaction.notify(PiAuthEvent::DeviceCode {
        verification_uri: "https://auth.openai.com/codex/device".into(),
        user_code: user_code.to_owned(),
    });
    let deadline = Instant::now() + Duration::from_secs(15 * 60);
    let mut interval_ms = interval * 1000;
    while Instant::now() < deadline {
        cancelled(interaction)?;
        let send = client
            .post("https://auth.openai.com/api/accounts/deviceauth/token")
            .json(&json!({"device_auth_id":device_id,"user_code":user_code}))
            .send();
        let cancellation = interaction.cancellation();
        let response = tokio::select! {
            response = send => response.map_err(|error| error.to_string())?,
            _ = cancellation.cancelled() => return Err("Login cancelled".into()),
        };
        let status = response.status();
        let body: Value = response.json().await.unwrap_or_else(|_| json!({}));
        if status.is_success() {
            let code = body.get("authorization_code").and_then(Value::as_str);
            let verifier = body.get("code_verifier").and_then(Value::as_str);
            let (Some(code), Some(verifier)) = (code, verifier) else {
                return Err(format!(
                    "Invalid OpenAI Codex device auth token response: {body}"
                ));
            };
            return openai_token_exchange(
                client,
                code.to_owned(),
                verifier.to_owned(),
                "https://auth.openai.com/deviceauth/callback".into(),
                interaction,
            )
            .await;
        }
        let error_code = body
            .get("error")
            .and_then(|error| {
                if error.is_object() {
                    error.get("code")
                } else {
                    Some(error)
                }
            })
            .and_then(Value::as_str);
        if status.as_u16() == 403
            || status.as_u16() == 404
            || error_code == Some("deviceauth_authorization_pending")
        {
        } else if error_code == Some("slow_down") {
            interval_ms += 5000;
        } else {
            return Err(format!(
                "OpenAI Codex device auth failed with status {status}: {body}"
            ));
        }
        let remaining = deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u64;
        if remaining == 0 {
            break;
        }
        asleep(interval_ms.min(remaining), interaction).await?;
    }
    Err("Device flow timed out".into())
}

async fn login_openai_codex(
    client: &reqwest::Client,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let method = prompt(
        interaction,
        select_prompt(
            "Select OpenAI Codex login method:",
            &[
                ("browser", "Browser login (default)"),
                ("device_code", "Device code login (headless)"),
            ],
        ),
    )
    .await?;
    if method == "device_code" {
        return login_openai_codex_device(client, interaction).await;
    }
    if method != "browser" {
        return Err(format!("Unknown OpenAI Codex login method: {method}"));
    }
    let state = uuid::Uuid::new_v4().simple().to_string();
    let authorize = reqwest::Url::parse("https://auth.openai.com/oauth/authorize?client_id=app_EMoamEEZ73f0CkXaXp7hrann&scope=openid%20profile%20email%20offline_access&id_token_add_organizations=true&codex_cli_simplified_flow=true&originator=pi").map_err(|error| error.to_string())?;
    let (code, verifier, redirect_uri, _) = browser_authorization_code(
        "OpenAI",
        authorize,
        1455,
        "/auth/callback",
        false,
        Some(state),
        false,
        interaction,
    )
    .await?;
    interaction.notify(PiAuthEvent::Progress {
        message: "Exchanging authorization code for tokens...".into(),
    });
    openai_token_exchange(client, code, verifier, redirect_uri, interaction).await
}

async fn login_openrouter(
    client: &reqwest::Client,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let authorize =
        reqwest::Url::parse("https://openrouter.ai/auth").map_err(|error| error.to_string())?;
    let path = format!("/oauth/callback/{}", uuid::Uuid::new_v4());
    let (code, verifier, _, _) = browser_authorization_code(
        "OpenRouter",
        authorize,
        0,
        &path,
        false,
        None,
        false,
        interaction,
    )
    .await?;
    interaction.notify(PiAuthEvent::Progress {
        message: "Exchanging authorization code for an API key...".into(),
    });
    let send = client
        .post("https://openrouter.ai/api/v1/auth/keys")
        .json(&json!({"code":code,"code_verifier":verifier,"code_challenge_method":"S256"}))
        .send();
    let cancellation = interaction.cancellation();
    let response = tokio::select! {
        response = send => response.map_err(|error| error.to_string())?,
        _ = cancellation.cancelled() => return Err("Login cancelled".into()),
    };
    let status = response.status();
    let body: Value = response.json().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "OpenRouter OAuth key exchange failed (HTTP {status}): {body}"
        ));
    }
    let key = body
        .get("key")
        .and_then(Value::as_str)
        .filter(|key| !key.is_empty())
        .ok_or_else(|| "OpenRouter OAuth response carries no \"key\"".to_owned())?;
    Ok(json!({"type":"oauth","access":key,"refresh":key,"expires":u64::MAX}))
}

async fn login_radius(
    client: &reqwest::Client,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let method = prompt(
        interaction,
        select_prompt(
            "Sign in to Radius:",
            &[
                ("browser", "Sign in with browser (recommended)"),
                (
                    "device-code",
                    "Sign in with device code (when signing in from another device)",
                ),
            ],
        ),
    )
    .await?;
    if method == "device-code" {
        let token = device_token_json(
            client,
            "Radius",
            "https://radius.pi.dev/v1/oauth/device",
            "https://radius.pi.dev/v1/oauth/token",
            "pi-gateway",
            Some("gateway offline_access"),
            interaction,
        )
        .await?;
        return credential_from_token_json("Radius", &token, 60_000);
    }
    if method != "browser" {
        return Err(format!("Unknown Radius sign-in method: {method}"));
    }
    let send = client
        .get("https://radius.pi.dev/v1/oauth")
        .header("accept", "application/json")
        .send();
    let cancellation = interaction.cancellation();
    let response = tokio::select! {
        response = send => response.map_err(|error| error.to_string())?,
        _ = cancellation.cancelled() => return Err("Login cancelled".into()),
    };
    let status = response.status();
    let discovery: Value = response.json().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "Could not load Radius OAuth config from https://radius.pi.dev: {status}: {discovery}"
        ));
    }
    let endpoint = discovery
        .get("authorizationEndpoint")
        .and_then(Value::as_str)
        .ok_or_else(|| "Invalid Radius OAuth config from https://radius.pi.dev".to_owned())?;
    let mut authorize = reqwest::Url::parse(endpoint)
        .map_err(|_| "Invalid Radius OAuth config from https://radius.pi.dev".to_owned())?;
    authorize
        .query_pairs_mut()
        .append_pair("client_id", "pi-gateway")
        .append_pair("scope", "gateway offline_access")
        .append_pair("handoff", "url");
    let state = uuid::Uuid::new_v4().simple().to_string();
    let (code, verifier, redirect_uri, _) = browser_authorization_code(
        "Radius",
        authorize,
        1456,
        "/oauth/callback",
        false,
        Some(state),
        false,
        interaction,
    )
    .await?;
    exchange_form_token(
        client,
        "Radius",
        "https://radius.pi.dev/v1/oauth/token",
        vec![
            ("grant_type".into(), "authorization_code".into()),
            ("client_id".into(), "pi-gateway".into()),
            ("redirect_uri".into(), redirect_uri),
            ("code".into(), code),
            ("code_verifier".into(), verifier),
        ],
        interaction,
    )
    .await
}

async fn api_key_login(
    provider_id: &str,
    provider_name: &str,
    key_name: Option<&str>,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    match provider_id {
        "amazon-bedrock" => {
            let method = prompt(
                interaction,
                select_prompt(
                    "Select Amazon Bedrock authentication method:",
                    &[
                        ("bearer-token", "Bearer token"),
                        ("aws-profile", "AWS profile"),
                        ("credential-chain", "Existing AWS credential chain"),
                    ],
                ),
            )
            .await?;
            cancelled(interaction)?;
            if method == "bearer-token" {
                let key = prompt(interaction, secret("Enter Amazon Bedrock bearer token")).await?;
                return Ok(json!({"type":"api_key","key":key}));
            }
            interaction.notify(PiAuthEvent::Info {
                message: "Amazon Bedrock supports AWS profiles, IAM credentials, and role-based credentials.".into(),
                links: Some(vec![PiAuthLink { url: "https://docs.aws.amazon.com/sdkref/latest/guide/standardized-credentials.html".into() }]),
            });
            if method == "aws-profile" {
                let profile = prompt(interaction, text("Enter AWS profile name", None)).await?;
                return Ok(json!({"type":"api_key","env":{"AWS_PROFILE":profile}}));
            }
            if method != "credential-chain" {
                return Err(format!("Unknown Amazon Bedrock auth method: {method}"));
            }
            prompt(
                interaction,
                text(
                    "Configure AWS credentials, then press Enter to continue",
                    None,
                ),
            )
            .await?;
            Ok(json!({"type":"api_key"}))
        }
        "google-vertex" => {
            let method = prompt(
                interaction,
                select_prompt(
                    "Select Google Vertex AI authentication method:",
                    &[
                        ("api-key", "Google Cloud API key"),
                        ("adc", "Application Default Credentials"),
                        ("service-account", "Service account credentials file"),
                    ],
                ),
            )
            .await?;
            cancelled(interaction)?;
            if method == "api-key" {
                let key = prompt(interaction, secret("Enter Google Cloud API key")).await?;
                return Ok(json!({"type":"api_key","key":key}));
            }
            if method != "adc" && method != "service-account" {
                return Err(format!("Unknown Google Vertex AI auth method: {method}"));
            }
            interaction.notify(PiAuthEvent::Info {
                message: if method == "adc" {
                    "Run `gcloud auth application-default login`, then provide the project and location.".into()
                } else {
                    "Provide a service account credentials file, project, and location.".into()
                },
                links: Some(vec![PiAuthLink { url: "https://cloud.google.com/docs/authentication/provide-credentials-adc".into() }]),
            });
            let project = prompt(interaction, text("Enter Google Cloud project ID", None)).await?;
            let location = prompt(interaction, text("Enter Google Cloud location", None)).await?;
            let mut env = json!({"GOOGLE_CLOUD_PROJECT":project,"GOOGLE_CLOUD_LOCATION":location});
            if method == "service-account" {
                let path = prompt(
                    interaction,
                    text("Enter service account credentials file path", None),
                )
                .await?;
                env["GOOGLE_APPLICATION_CREDENTIALS"] = json!(path);
            }
            Ok(json!({"type":"api_key","env":env}))
        }
        "cloudflare-workers-ai" | "cloudflare-ai-gateway" => {
            let key = prompt(interaction, secret("Enter Cloudflare API token")).await?;
            let account = prompt(interaction, text("Enter Cloudflare account ID", None)).await?;
            let mut env = json!({"CLOUDFLARE_ACCOUNT_ID":account});
            if provider_id == "cloudflare-ai-gateway" {
                let gateway =
                    prompt(interaction, text("Enter Cloudflare AI Gateway ID", None)).await?;
                env["CLOUDFLARE_GATEWAY_ID"] = json!(gateway);
            }
            Ok(json!({"type":"api_key","key":key,"env":env}))
        }
        _ => {
            let key = prompt(
                interaction,
                secret(format!("Enter {}", key_name.unwrap_or(provider_name))),
            )
            .await?;
            cancelled(interaction)?;
            Ok(json!({"type":"api_key","key":key}))
        }
    }
}

#[async_trait]
impl PiLoginExecutor for NativePiLoginExecutor {
    async fn login(
        &self,
        provider_id: &str,
        auth_type: &str,
        interaction: &dyn PiLoginInteraction,
    ) -> Result<(), String> {
        cancelled(interaction)?;
        let provider = crate::units::u084a::model::catalog_provider(provider_id)
            .ok_or_else(|| format!("Unknown provider: {provider_id}"))?;
        let credential = match auth_type {
            "api_key" => {
                if provider.api_key_name.is_none() {
                    return Err(format!("{} does not support api_key login", provider.name));
                }
                api_key_login(
                    provider_id,
                    &provider.name,
                    provider.api_key_name.as_deref(),
                    interaction,
                )
                .await?
            }
            "oauth" => {
                if !provider.has_oauth || UNSERVED_OAUTH.contains(&provider.id.as_str()) {
                    return Err(format!("{} does not support oauth login", provider.name));
                }
                match provider_id {
                    "anthropic" => login_anthropic(&self.client, interaction).await?,
                    "github-copilot" => login_github_copilot(&self.client, interaction).await?,
                    "kimi-coding" => login_kimi(&self.client, interaction).await?,
                    "meta" => login_meta(&self.client, interaction).await?,
                    "openai-codex" => login_openai_codex(&self.client, interaction).await?,
                    "openrouter" => login_openrouter(&self.client, interaction).await?,
                    "radius" => login_radius(&self.client, interaction).await?,
                    "xai" => login_xai(&self.client, interaction).await?,
                    _ => return Err(format!("{} does not support oauth login", provider.name)),
                }
            }
            _ => {
                return Err(format!(
                    "{} does not support {auth_type} login",
                    provider.name
                ));
            }
        };
        cancelled(interaction)?;
        interaction.commit(credential).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap, VecDeque};
    use std::sync::{Arc, Mutex};

    use dsh_credentials_authorization::units::u005b::{
        AuthorizationInteraction, AuthorizationNotice, AuthorizationPrompt, AuthorizationService,
    };
    use dsh_credentials_credentials::units::u007a::{
        CredentialInfo, CredentialKey, CredentialProvider, CredentialRecord, CredentialRecordEntry,
        CredentialRecordInfo, CredentialRef, CredentialStoreError, ResolvedCredential,
    };
    use dsh_prelude::async_trait;
    use tokio_util::sync::CancellationToken;

    use super::*;
    use crate::units::u084a::auth::record_key_for;
    use crate::units::u084b::login::register_pi_ai_flows;
    use crate::units::u084c::provider::pi_provider_descriptor_from_catalog;
    use futures::future::BoxFuture;

    #[derive(Default)]
    struct MemoryCredentials {
        refs: tokio::sync::Mutex<HashMap<String, String>>,
        records: tokio::sync::Mutex<BTreeMap<CredentialKey, CredentialRecord>>,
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
            let next = mutate(records.get(key).cloned()).await;
            match next {
                Some(record) => {
                    records.insert(key.clone(), record.clone());
                    Ok(Some(record))
                }
                None => {
                    records.remove(key);
                    Ok(None)
                }
            }
        }

        async fn delete_record(&self, key: &CredentialKey) -> Result<(), CredentialStoreError> {
            self.records.lock().await.remove(key);
            Ok(())
        }
    }

    struct ScriptedPiInteraction {
        answers: Mutex<VecDeque<Result<String, String>>>,
        prompts: Mutex<Vec<String>>,
        events: Mutex<Vec<PiAuthEvent>>,
        commits: Mutex<Vec<PiAiCredential>>,
        credentials: Option<Arc<MemoryCredentials>>,
        cancellation: CancellationToken,
    }

    impl ScriptedPiInteraction {
        fn answers(answers: &[&str]) -> Self {
            Self {
                answers: Mutex::new(
                    answers
                        .iter()
                        .map(|answer| Ok((*answer).to_owned()))
                        .collect(),
                ),
                prompts: Mutex::new(Vec::new()),
                events: Mutex::new(Vec::new()),
                commits: Mutex::new(Vec::new()),
                credentials: None,
                cancellation: CancellationToken::new(),
            }
        }

        fn with_store(credentials: Arc<MemoryCredentials>, answers: &[&str]) -> Self {
            let mut interaction = Self::answers(answers);
            interaction.credentials = Some(credentials);
            interaction
        }
    }

    fn prompt_line(prompt: &PiAuthPrompt) -> String {
        match prompt {
            PiAuthPrompt::Select { message, .. }
            | PiAuthPrompt::Secret { message, .. }
            | PiAuthPrompt::Text { message, .. }
            | PiAuthPrompt::ManualCode { message, .. } => message.clone(),
        }
    }

    impl PiLoginInteraction for ScriptedPiInteraction {
        fn notify(&self, event: PiAuthEvent) {
            self.events.lock().expect("events").push(event);
        }

        fn prompt(&self, prompt: PiAuthPrompt) -> BoxFuture<'_, Result<String, String>> {
            self.prompts
                .lock()
                .expect("prompts")
                .push(prompt_line(&prompt));
            let answer = self
                .answers
                .lock()
                .expect("answers")
                .pop_front()
                .unwrap_or_else(|| Err("script exhausted".into()));
            Box::pin(async move { answer })
        }

        fn commit(&self, credential: PiAiCredential) -> BoxFuture<'_, Result<(), String>> {
            self.commits
                .lock()
                .expect("commits")
                .push(credential.clone());
            let credentials = self.credentials.clone();
            Box::pin(async move {
                if let Some(credentials) = credentials {
                    let key = record_key_for("deepseek").map_err(|error| error.to_string())?;
                    let record = crate::units::u084a::auth::to_record(&credential);
                    let mut once = Some(record);
                    let mut mutate = move |_current| {
                        let record = once.take();
                        Box::pin(async move { record }) as BoxFuture<'_, Option<CredentialRecord>>
                    };
                    credentials
                        .modify_record(&key, &mut mutate)
                        .await
                        .map_err(|error| error.to_string())?;
                }
                Ok(())
            })
        }

        fn cancellation(&self) -> CancellationToken {
            self.cancellation.clone()
        }
    }

    struct Surface {
        answer: String,
        notices: Mutex<Vec<AuthorizationNotice>>,
    }

    #[async_trait]
    impl AuthorizationInteraction for Surface {
        fn notify(&self, notice: AuthorizationNotice) -> Result<(), String> {
            self.notices.lock().expect("notices").push(notice);
            Ok(())
        }

        async fn prompt(
            &self,
            _prompt: AuthorizationPrompt,
        ) -> Result<String, dsh_credentials_authorization::units::u005b::AuthorizationError>
        {
            Ok(self.answer.clone())
        }
    }

    fn memory() -> Arc<MemoryCredentials> {
        Arc::new(MemoryCredentials::default())
    }

    #[tokio::test]
    async fn api_key_login_prompts_and_commits_the_record_models_login_would_write() {
        let credentials = memory();
        let executor = NativePiLoginExecutor::new();
        let interaction = ScriptedPiInteraction::with_store(credentials.clone(), &["sk-test"]);

        executor
            .login("deepseek", "api_key", &interaction)
            .await
            .expect("deepseek api-key login commits");

        assert_eq!(
            interaction.prompts.lock().expect("prompts").as_slice(),
            &["Enter DeepSeek API key".to_owned()]
        );
        let key = record_key_for("deepseek").expect("record key");
        let stored = credentials
            .read_record(&key)
            .await
            .expect("read")
            .expect("stored");
        assert!(matches!(
            stored,
            CredentialRecord::ApiKey { key: Some(key), .. } if key == "sk-test"
        ));
    }

    #[tokio::test]
    async fn authorization_service_begin_runs_registered_flow_and_confirms_commit() {
        let credentials = memory();
        let service = AuthorizationService::new(credentials.clone());
        let executor = Arc::new(NativePiLoginExecutor::new());
        let ids = vec!["deepseek".to_owned()];
        let lookup = |id: &str| {
            crate::units::u084a::model::catalog_provider(id)
                .map(pi_provider_descriptor_from_catalog)
        };
        let registrations = register_pi_ai_flows(&service, executor, &ids, &lookup, |_| {})
            .expect("deepseek flow registers");
        assert_eq!(registrations.len(), 1);
        let outcome = service
            .begin(
                record_key_for("deepseek").expect("key"),
                Some("api-key".into()),
                Arc::new(Surface {
                    answer: "sk-live".into(),
                    notices: Mutex::new(Vec::new()),
                }),
                None,
            )
            .await
            .expect("authorization completes");
        assert!(matches!(
            outcome.status,
            dsh_credentials_authorization::units::u005b::AuthorizationStatus::Authorized
        ));
        let description = service
            .describe(&record_key_for("deepseek").expect("key"))
            .expect("flow remains registered");
        assert_eq!(description.methods[0].id, "api-key");
        drop(registrations);
        assert!(
            service
                .describe(&record_key_for("deepseek").expect("key"))
                .is_none()
        );
    }

    #[tokio::test]
    async fn browser_oauth_emits_authorization_url_before_manual_prompt_without_network() {
        let executor = NativePiLoginExecutor::new();
        let interaction = ScriptedPiInteraction::answers(&["browser"]);
        interaction
            .answers
            .lock()
            .expect("answers")
            .push_back(Err("stop before token exchange".into()));

        let error = executor
            .login("openai-codex", "oauth", &interaction)
            .await
            .expect_err("scripted stop prevents a network token exchange");
        assert_eq!(error, "stop before token exchange");
        let events = interaction.events.lock().expect("events");
        let auth_url = events
            .iter()
            .find_map(|event| match event {
                PiAuthEvent::AuthUrl { url, .. } => Some(url.clone()),
                _ => None,
            })
            .expect("oauth login emits an authorization URL");
        assert!(auth_url.starts_with("https://auth.openai.com/oauth/authorize?"));
        assert!(auth_url.contains("client_id=app_EMoamEEZ73f0CkXaXp7hrann"));
        assert!(auth_url.contains("code_challenge="));
        assert!(auth_url.contains("redirect_uri="));
        assert_eq!(
            interaction.prompts.lock().expect("prompts").len(),
            2,
            "the oracle first asks browser/device, then for the manual redirect fallback"
        );
    }
}
