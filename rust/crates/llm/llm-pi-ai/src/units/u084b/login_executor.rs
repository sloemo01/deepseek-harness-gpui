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
    /// Test-only endpoint override. Production construction leaves this `None`,
    /// so the provider-owned OpenAI token endpoint below remains the only live
    /// destination; the override exists because round-trip tests must verify
    /// exact wire behavior without sending test codes to a real account issuer.
    openai_token_endpoint: Option<String>,
    /// Test-only Kimi issuer override; production resolution continues to use
    /// the documented KIMI_* environment variables or the provider endpoint.
    kimi_oauth_host: Option<String>,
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
            openai_token_endpoint: None,
            kimi_oauth_host: None,
        }
    }

    #[cfg(test)]
    fn with_openai_token_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.openai_token_endpoint = Some(endpoint.into());
        self
    }

    #[cfg(test)]
    fn with_kimi_oauth_host(mut self, host: impl Into<String>) -> Self {
        self.kimi_oauth_host = Some(host.into());
        self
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
        now_ms()
            .checked_add(expires_in.checked_mul(1000).ok_or("Invalid expiry")?)
            .and_then(|expiry| expiry.checked_sub(skew_ms))
            .ok_or("Invalid expiry")?,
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

async fn login_kimi_at(
    client: &reqwest::Client,
    host: &str,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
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

async fn login_kimi(
    client: &reqwest::Client,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let host = std::env::var("KIMI_CODE_OAUTH_HOST")
        .or_else(|_| std::env::var("KIMI_OAUTH_HOST"))
        .unwrap_or_else(|_| "https://auth.kimi.com".into());
    login_kimi_at(client, &host, interaction).await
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
    receiver: tokio::sync::oneshot::Receiver<CallbackOutcome>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for CallbackServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Bind the loopback callback port. A sign-in that was just replaced may still
/// be closing it, so a busy port is retried briefly.
async fn callback_listener(port: u16) -> Result<tokio::net::TcpListener, String> {
    let mut attempts = 0;
    loop {
        match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
            Ok(listener) => return Ok(listener),
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse && attempts < 10 => {
                attempts += 1;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// Read one request up to the end of its headers and return its target.
async fn callback_request(
    mut socket: tokio::net::TcpStream,
) -> Option<(tokio::net::TcpStream, String)> {
    let mut bytes = Vec::new();
    while !bytes.windows(4).any(|end| end == b"\r\n\r\n") {
        if bytes.len() > 64 * 1024 || socket.read_buf(&mut bytes).await.ok()? == 0 {
            return None;
        }
    }
    let request = String::from_utf8_lossy(&bytes);
    let target = request.strip_prefix("GET ")?.split(' ').next()?.to_owned();
    Some((socket, target))
}

type CallbackOutcome = Result<(String, Option<String>), String>;

/// The page a browser sign-in ends on (pi-ai utils/oauth-page.js).
fn oauth_page(success: bool, message: &str, details: Option<&str>) -> String {
    // Error details come from the callback URL.
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    };
    let heading = if success { "Authentication successful" } else { "Authentication failed" };
    let details = details
        .map(|text| format!("<div class=\"details\">{}</div>", escape(text)))
        .unwrap_or_default();
    // Details go last: they are the only text that could name a placeholder.
    include_str!("oauth_page.html")
        .replace("{{heading}}", heading)
        .replace("{{message}}", &escape(message))
        .replace("{{details}}", &details)
}

struct CallbackReply {
    status: &'static str,
    message: String,
    details: Option<String>,
    /// Set only by a request that settles this sign-in.
    outcome: Option<CallbackOutcome>,
}

impl CallbackReply {
    fn page(&self) -> String {
        let body = oauth_page(self.status == "200 OK", &self.message, self.details.as_deref());
        format!(
            "HTTP/1.1 {}\r\ncontent-type: text/html; charset=utf-8\r\ncache-control: no-store\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            self.status,
            body.len()
        )
    }
}

/// Answer one request to the callback server (pi-ai callback-server.js). Only
/// the redirect that carries this attempt's state settles the sign-in; any
/// other request is answered and the server keeps waiting.
fn callback_reply(
    provider: &str,
    path: &str,
    state: Option<&str>,
    target: &str,
) -> CallbackReply {
    let reply = |status, message: String, outcome| CallbackReply {
        status,
        message,
        details: None,
        outcome,
    };
    let url = reqwest::Url::parse(&format!("http://localhost{target}"));
    let Some(url) = url.ok().filter(|url| url.path() == path) else {
        return reply("404 Not Found", "Callback route not found.".into(), None);
    };
    let query = |name: &str| {
        url.query_pairs()
            .find_map(|(key, value)| (key == name).then(|| value.into_owned()))
    };
    let received = query("state");
    if state.is_some() && received.as_deref() != state {
        return reply("400 Bad Request", "State mismatch.".into(), None);
    }
    if let Some(error) = query("error") {
        let description = query("error_description").unwrap_or(error);
        let failure = format!("{provider} authorization failed: {description}");
        return CallbackReply {
            details: Some(description),
            ..reply(
                "400 Bad Request",
                format!("{provider} authorization failed."),
                Some(Err(failure)),
            )
        };
    }
    match query("code").filter(|code| !code.is_empty()) {
        Some(code) => reply(
            "200 OK",
            format!("Signed in to {provider}. You may now close this page."),
            Some(Ok((code, received))),
        ),
        None => reply("400 Bad Request", "Missing authorization code.".into(), None),
    }
}

async fn callback_server(
    provider: &str,
    port: u16,
    path: &str,
    state: Option<String>,
) -> Result<CallbackServer, String> {
    let listener = callback_listener(port).await?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    let redirect_uri = format!("http://localhost:{}{path}", address.port());
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let path = path.to_owned();
    let provider = provider.to_owned();
    let task = tokio::spawn(async move {
        // A browser may hold idle connections open beside the one that carries
        // the callback, so requests are read concurrently.
        let mut requests = tokio::task::JoinSet::new();
        let (mut socket, reply) = loop {
            let (mut socket, target) = tokio::select! {
                accepted = listener.accept() => {
                    let Ok((socket, _)) = accepted else { return };
                    requests.spawn(callback_request(socket));
                    continue;
                }
                Some(request) = requests.join_next() => match request {
                    Ok(Some(request)) => request,
                    _ => continue,
                },
            };
            let reply = callback_reply(&provider, &path, state.as_deref(), &target);
            if reply.outcome.is_some() {
                break (socket, reply);
            }
            let _ = socket.write_all(reply.page().as_bytes()).await;
        };
        let page = reply.page();
        if let Some(outcome) = reply.outcome {
            let _ = socket.write_all(page.as_bytes()).await;
            let _ = socket.shutdown().await;
            let _ = sender.send(outcome);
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
        .ok_or_else(|| "Missing access token".to_owned())?;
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

/// A local sign-in or account handle, independent of provider account claims.
pub fn codex_handle() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn codex_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "network".to_owned())
}

/// Return a pending grant. The subscription coordinator owns the final
/// cancellation check and the atomic choice of which saved account to update.
pub async fn pending_codex_login(
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    login_openai_codex(&codex_client()?, None, interaction).await
}

#[derive(Debug)]
pub enum CodexRefreshError {
    Rejected,
    Transport,
    Malformed,
}

/// Same issuer, client and account-claim validation as the original login.
pub async fn refresh_codex(refresh: &str) -> Result<PiAiCredential, CodexRefreshError> {
    use CodexRefreshError::*;
    let response = codex_client()
        .map_err(|_| Transport)?
        .post("https://auth.openai.com/oauth/token")
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", "app_EMoamEEZ73f0CkXaXp7hrann"),
            ("refresh_token", refresh),
        ])
        .send()
        .await
        .map_err(|_| Transport)?;
    match response.status().as_u16() {
        200..=299 => (),
        400 | 401 => return Err(Rejected),
        _ => return Err(Transport),
    }
    let mut token: Value = response.json().await.map_err(|_| Malformed)?;
    if let Some(fields) = token.as_object_mut() {
        fields
            .entry("refresh_token")
            .or_insert_with(|| json!(refresh));
    }
    openai_credential_from_token(&token).map_err(|_| Malformed)
}

async fn openai_token_exchange(
    client: &reqwest::Client,
    code: String,
    verifier: String,
    redirect_uri: String,
    token_endpoint: Option<&str>,
    interaction: &dyn PiLoginInteraction,
) -> Result<PiAiCredential, String> {
    let send = client
        .post(token_endpoint.unwrap_or("https://auth.openai.com/oauth/token"))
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
    token_endpoint: Option<&str>,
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
                token_endpoint,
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
    token_endpoint: Option<&str>,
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
        return login_openai_codex_device(client, token_endpoint, interaction).await;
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
    openai_token_exchange(
        client,
        code,
        verifier,
        redirect_uri,
        token_endpoint,
        interaction,
    )
    .await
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
        let provider = crate::units::u084a::model::catalog_descriptor(provider_id)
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
                    "kimi-coding" => match self.kimi_oauth_host.as_deref() {
                        Some(host) => login_kimi_at(&self.client, host, interaction).await?,
                        None => login_kimi(&self.client, interaction).await?,
                    },
                    "meta" => login_meta(&self.client, interaction).await?,
                    "openai-codex" => {
                        login_openai_codex(
                            &self.client,
                            self.openai_token_endpoint.as_deref(),
                            interaction,
                        )
                        .await?
                    }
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

    #[derive(Clone, Debug)]
    struct CapturedHttpRequest {
        method: String,
        path: String,
        content_type: Option<String>,
        body: String,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum ProviderScript {
        DeviceSuccess,
        DeviceDenied,
        DeviceSlowDown,
        DeviceExpired,
        OpenAiCode,
    }

    /// Bounded loopback provider double. Capture is capped, request bodies are
    /// capped before allocation growth stops, and Drop aborts accept/connection
    /// tasks so a failed test cannot leak listeners into the shared test host.
    struct OAuthProviderDouble {
        base_url: String,
        requests: Arc<Mutex<Vec<CapturedHttpRequest>>>,
        accept: tokio::task::JoinHandle<()>,
        connections: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>>,
    }

    impl Drop for OAuthProviderDouble {
        fn drop(&mut self) {
            self.accept.abort();
            for task in self.connections.lock().expect("connections").drain(..) {
                task.abort();
            }
        }
    }

    impl OAuthProviderDouble {
        async fn start(script: ProviderScript) -> Self {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .expect("bind provider double");
            let address = listener.local_addr().expect("provider double address");
            let requests = Arc::new(Mutex::new(Vec::new()));
            let token_posts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let connections = Arc::new(Mutex::new(Vec::new()));
            let accept = {
                let requests = requests.clone();
                let token_posts = token_posts.clone();
                let connections = connections.clone();
                tokio::spawn(async move {
                    loop {
                        let Ok((socket, _)) = listener.accept().await else {
                            return;
                        };
                        let task = tokio::spawn(handle_provider_connection(
                            socket,
                            script,
                            requests.clone(),
                            token_posts.clone(),
                        ));
                        connections.lock().expect("connections").push(task);
                    }
                })
            };
            Self {
                base_url: format!("http://{address}"),
                requests,
                accept,
                connections,
            }
        }

        fn url(&self, path: &str) -> String {
            format!("{}{path}", self.base_url)
        }

        /// The requests of the sign-in. Other programs on the machine look at new
        /// local ports with a `GET /`, which no sign-in sends.
        fn captured(&self) -> Vec<CapturedHttpRequest> {
            let mut requests = self.requests.lock().expect("requests").clone();
            requests.retain(|request| request.method != "GET" || request.path != "/");
            requests
        }
    }

    async fn handle_provider_connection(
        mut socket: tokio::net::TcpStream,
        script: ProviderScript,
        requests: Arc<Mutex<Vec<CapturedHttpRequest>>>,
        token_posts: Arc<std::sync::atomic::AtomicUsize>,
    ) {
        const MAX_HTTP_MESSAGE: usize = 64 * 1024;
        let mut bytes = Vec::new();
        let mut chunk = [0_u8; 8192];
        let header_end = loop {
            if let Some(position) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                break position + 4;
            }
            if bytes.len() > MAX_HTTP_MESSAGE {
                return;
            }
            let read = match socket.read(&mut chunk).await {
                Ok(0) => return,
                Ok(read) => read,
                Err(_) => return,
            };
            if bytes.len() + read > MAX_HTTP_MESSAGE {
                return;
            }
            bytes.extend_from_slice(&chunk[..read]);
        };
        let head = String::from_utf8_lossy(&bytes[..header_end]).to_string();
        let mut parts = head.split_whitespace();
        let method = parts.next().unwrap_or_default().to_owned();
        let path = parts.next().unwrap_or_default().to_owned();
        let mut content_type = None;
        let mut content_length = 0_usize;
        for line in head.lines().skip(1) {
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            if name.eq_ignore_ascii_case("content-type") {
                content_type = Some(value.trim().to_owned());
            }
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
        if header_end + content_length > MAX_HTTP_MESSAGE {
            return;
        }
        while bytes.len() < header_end + content_length {
            let read = match socket.read(&mut chunk).await {
                Ok(0) => break,
                Ok(read) => read,
                Err(_) => return,
            };
            bytes.extend_from_slice(&chunk[..read]);
        }
        let body = String::from_utf8_lossy(
            &bytes[header_end..bytes.len().min(header_end + content_length)],
        )
        .to_string();
        {
            let mut captured = requests.lock().expect("requests");
            if captured.len() < 128 {
                captured.push(CapturedHttpRequest {
                    method,
                    path: path.clone(),
                    content_type,
                    body: body.clone(),
                });
            }
        }

        let (status, response_body) = match (script, path.as_str()) {
            (_, "/api/oauth/device_authorization") => (
                "200 OK",
                json!({
                    "device_code":"device-secret",
                    "user_code":"USER-CODE",
                    "verification_uri":"https://example.test/device",
                    "interval":1,
                    "expires_in":30,
                })
                .to_string(),
            ),
            (ProviderScript::DeviceSuccess, "/api/oauth/token") => {
                let post = token_posts.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                if post == 1 {
                    (
                        "400 Bad Request",
                        json!({"error":"authorization_pending"}).to_string(),
                    )
                } else {
                    (
                        "200 OK",
                        json!({
                            "access_token":"device-access",
                            "refresh_token":"device-refresh",
                            "expires_in":3600,
                            "token_type":"Bearer",
                        })
                        .to_string(),
                    )
                }
            }
            (ProviderScript::DeviceDenied, "/api/oauth/token") => (
                "400 Bad Request",
                json!({"error":"access_denied","error_description":"denied by test double"})
                    .to_string(),
            ),
            (ProviderScript::DeviceSlowDown, "/api/oauth/token") => {
                let post = token_posts.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                if post == 1 {
                    (
                        "400 Bad Request",
                        json!({"error":"slow_down","interval":1}).to_string(),
                    )
                } else {
                    (
                        "200 OK",
                        json!({
                            "access_token":"slowed-access",
                            "refresh_token":"slowed-refresh",
                            "expires_in":3600,
                            "token_type":"Bearer",
                        })
                        .to_string(),
                    )
                }
            }
            (ProviderScript::DeviceExpired, "/api/oauth/token") => (
                "400 Bad Request",
                json!({"error":"expired_token"}).to_string(),
            ),
            (ProviderScript::OpenAiCode, "/oauth/token") => (
                "200 OK",
                json!({
                    "access_token":jwt_with_account("acct-roundtrip"),
                    "refresh_token":"openai-refresh",
                    "expires_in":3600,
                    "token_type":"Bearer",
                })
                .to_string(),
            ),
            _ => ("404 Not Found", "{}".to_owned()),
        };
        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncache-control: no-store\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{response_body}",
            response_body.as_bytes().len()
        );
        let _ = socket.write_all(response.as_bytes()).await;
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
                let hex = &value[index + 1..index + 3];
                if let Ok(decoded) = u8::from_str_radix(hex, 16) {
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

    fn jwt_with_account(account_id: &str) -> String {
        let encode = |value: Value| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(value.to_string().as_bytes())
        };
        format!(
            "{}.{}.test-signature",
            encode(json!({"alg":"none","typ":"JWT"})),
            encode(json!({"https://api.openai.com/auth":{"chatgpt_account_id":account_id}})),
        )
    }

    struct BrowserDrivingInteraction {
        prompts: Mutex<Vec<String>>,
        events: Mutex<Vec<PiAuthEvent>>,
        commits: Mutex<Vec<PiAiCredential>>,
        cancellation: CancellationToken,
    }

    impl BrowserDrivingInteraction {
        fn new() -> Self {
            Self {
                prompts: Mutex::new(Vec::new()),
                events: Mutex::new(Vec::new()),
                commits: Mutex::new(Vec::new()),
                cancellation: CancellationToken::new(),
            }
        }
    }

    impl PiLoginInteraction for BrowserDrivingInteraction {
        fn notify(&self, event: PiAuthEvent) {
            if let PiAuthEvent::AuthUrl { url, .. } = &event {
                let url = url.clone();
                tokio::spawn(async move {
                    let parsed = reqwest::Url::parse(&url).expect("authorization URL");
                    let mut redirect_uri = None;
                    let mut state = None;
                    for (name, value) in parsed.query_pairs() {
                        if name == "redirect_uri" {
                            redirect_uri = Some(value.into_owned());
                        } else if name == "state" {
                            state = Some(value.into_owned());
                        }
                    }
                    let callback = format!(
                        "{}?code=roundtrip-code&state={}",
                        redirect_uri.expect("redirect_uri"),
                        state.expect("state")
                    );
                    let response = reqwest::get(callback).await.expect("callback response");
                    assert!(response.status().is_success());
                });
            }
            self.events.lock().expect("events").push(event);
        }

        fn prompt(&self, prompt: PiAuthPrompt) -> BoxFuture<'_, Result<String, String>> {
            let line = prompt_line(&prompt);
            let is_select = matches!(prompt, PiAuthPrompt::Select { .. });
            self.prompts.lock().expect("prompts").push(line);
            Box::pin(async move {
                if is_select {
                    Ok("browser".to_owned())
                } else {
                    futures::future::pending::<Result<String, String>>().await
                }
            })
        }

        fn commit(&self, credential: PiAiCredential) -> BoxFuture<'_, Result<(), String>> {
            self.commits.lock().expect("commits").push(credential);
            Box::pin(async { Ok(()) })
        }

        fn cancellation(&self) -> CancellationToken {
            self.cancellation.clone()
        }
    }

    struct LiveHumanInteraction {
        cancellation: CancellationToken,
        commits: Mutex<Vec<PiAiCredential>>,
    }

    impl PiLoginInteraction for LiveHumanInteraction {
        fn notify(&self, event: PiAuthEvent) {
            eprintln!("live OAuth notice: {event:?}");
        }

        fn prompt(&self, prompt: PiAuthPrompt) -> BoxFuture<'_, Result<String, String>> {
            let message = prompt_line(&prompt);
            Box::pin(async move {
                tokio::task::spawn_blocking(move || {
                    eprintln!("{message}");
                    let mut line = String::new();
                    std::io::stdin()
                        .read_line(&mut line)
                        .map_err(|error| error.to_string())?;
                    Ok(line.trim().to_owned())
                })
                .await
                .map_err(|error| error.to_string())?
            })
        }

        fn commit(&self, credential: PiAiCredential) -> BoxFuture<'_, Result<(), String>> {
            self.commits.lock().expect("commits").push(credential);
            Box::pin(async { Ok(()) })
        }

        fn cancellation(&self) -> CancellationToken {
            self.cancellation.clone()
        }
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
            crate::units::u084a::model::catalog_descriptor(id)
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

    fn openai_browser_port_lock() -> &'static tokio::sync::Mutex<()> {
        static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
        LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
    }

    #[tokio::test]
    async fn browser_oauth_emits_authorization_url_before_manual_prompt_without_network() {
        let _port_guard = openai_browser_port_lock().lock().await;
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

    #[tokio::test]
    async fn kimi_device_flow_round_trips_through_provider_double_and_commits_token_shape() {
        let server = OAuthProviderDouble::start(ProviderScript::DeviceSuccess).await;
        let interaction = ScriptedPiInteraction::answers(&[]);
        let executor = NativePiLoginExecutor::new().with_kimi_oauth_host(server.base_url.clone());

        executor
            .login("kimi-coding", "oauth", &interaction)
            .await
            .expect("device flow completes against the provider double");
        let credential = interaction
            .commits
            .lock()
            .expect("commits")
            .first()
            .expect("successful executor login commits its credential")
            .clone();

        assert_eq!(credential["type"], "oauth");
        assert_eq!(credential["access"], "device-access");
        assert_eq!(credential["refresh"], "device-refresh");
        assert!(
            credential["expires"].as_u64().expect("expiry") > now_ms() + 3_000_000,
            "expires_in is converted to the provider credential's absolute millisecond deadline"
        );
        let device_notice = interaction
            .events
            .lock()
            .expect("events")
            .iter()
            .find_map(|event| match event {
                PiAuthEvent::DeviceCode {
                    verification_uri,
                    user_code,
                } => Some((verification_uri.clone(), user_code.clone())),
                _ => None,
            })
            .expect("device flow emits the verification URI and user code");
        assert_eq!(
            device_notice,
            ("https://example.test/device".into(), "USER-CODE".into())
        );

        let captured = server.captured();
        assert_eq!(
            captured.len(),
            3,
            "device start, pending poll, successful poll"
        );
        assert_eq!(captured[0].method, "POST");
        assert_eq!(captured[0].path, "/api/oauth/device_authorization");
        let start_fields = form_fields(&captured[0].body);
        assert_eq!(
            start_fields.get("client_id").map(String::as_str),
            Some("17e5f671-d194-4dfb-9706-5516cb48c098")
        );
        assert!(!start_fields.contains_key("scope"));
        for request in &captured[1..] {
            assert_eq!(request.path, "/api/oauth/token");
            let fields = form_fields(&request.body);
            assert_eq!(
                fields.get("grant_type").map(String::as_str),
                Some("urn:ietf:params:oauth:grant-type:device_code")
            );
            assert_eq!(
                fields.get("device_code").map(String::as_str),
                Some("device-secret")
            );
        }
    }

    #[tokio::test]
    async fn kimi_device_access_denied_is_terminal_and_does_not_commit_or_retry_forever() {
        let server = OAuthProviderDouble::start(ProviderScript::DeviceDenied).await;
        let interaction = ScriptedPiInteraction::answers(&[]);
        let executor = NativePiLoginExecutor::new().with_kimi_oauth_host(server.base_url.clone());

        let error = executor
            .login("kimi-coding", "oauth", &interaction)
            .await
            .expect_err("provider denial fails the login");

        assert_eq!(error, "Kimi Code login was denied.");
        assert_eq!(
            server
                .captured()
                .iter()
                .filter(|request| request.path == "/api/oauth/token")
                .count(),
            1,
            "access_denied is terminal rather than a retryable pending response"
        );
        assert!(
            interaction.commits.lock().expect("commits").is_empty(),
            "a failed device login never commits a credential"
        );
    }

    #[tokio::test]
    async fn kimi_device_slow_down_remains_retryable_until_success() {
        let server = OAuthProviderDouble::start(ProviderScript::DeviceSlowDown).await;
        let interaction = ScriptedPiInteraction::answers(&[]);
        let executor = NativePiLoginExecutor::new().with_kimi_oauth_host(server.base_url.clone());

        executor
            .login("kimi-coding", "oauth", &interaction)
            .await
            .expect("slow_down follows the provider-supplied interval and keeps polling");

        assert_eq!(
            interaction.commits.lock().expect("commits")[0]["access"],
            "slowed-access"
        );
        assert_eq!(
            server
                .captured()
                .iter()
                .filter(|request| request.path == "/api/oauth/token")
                .count(),
            2,
            "one slow_down response is not terminal"
        );
    }

    #[tokio::test]
    async fn kimi_device_expired_token_is_terminal_and_does_not_commit() {
        let server = OAuthProviderDouble::start(ProviderScript::DeviceExpired).await;
        let interaction = ScriptedPiInteraction::answers(&[]);
        let executor = NativePiLoginExecutor::new().with_kimi_oauth_host(server.base_url.clone());

        let error = executor
            .login("kimi-coding", "oauth", &interaction)
            .await
            .expect_err("expired device authorization fails loudly");

        assert_eq!(error, "Kimi Code device authorization expired.");
        assert!(interaction.commits.lock().expect("commits").is_empty());
    }

    /// Browsers open idle connections and ask for icons, and an abandoned tab
    /// may return with an old state. None of them may end the sign-in.
    #[tokio::test]
    async fn unrelated_requests_leave_the_callback_waiting() {
        let mut server = callback_server("OpenAI", 0, "/auth/callback", Some("mine".into()))
            .await
            .unwrap();
        let address = server
            .redirect_uri
            .trim_start_matches("http://localhost:")
            .split('/')
            .next()
            .map(|port| format!("127.0.0.1:{port}"))
            .unwrap();
        let ask = async |target: &str| {
            let mut socket = tokio::net::TcpStream::connect(&address).await.unwrap();
            let request = format!("GET {target} HTTP/1.1\r\nhost: localhost\r\n\r\n");
            socket.write_all(request.as_bytes()).await.unwrap();
            let mut answer = String::new();
            socket.read_to_string(&mut answer).await.unwrap();
            answer
        };
        let _idle = tokio::net::TcpStream::connect(&address).await.unwrap();
        drop(tokio::net::TcpStream::connect(&address).await.unwrap());
        assert!(ask("/favicon.ico").await.starts_with("HTTP/1.1 404"));
        for target in [
            "/auth/callback?code=old&state=theirs",
            "/auth/callback?error=access_denied",
            "/auth/callback?state=mine",
        ] {
            assert!(ask(target).await.starts_with("HTTP/1.1 400"), "{target}");
        }
        let answer = ask("/auth/callback?code=new&scope=openid&state=mine").await;
        assert!(answer.starts_with("HTTP/1.1 200"));
        assert!(answer.contains("<h1>Authentication successful</h1>"));
        assert!(answer.contains("<p>Signed in to OpenAI. You may now close this page.</p>"));
        assert_eq!(
            (&mut server.receiver).await.unwrap(),
            Ok(("new".into(), Some("mine".into())))
        );
    }

    #[test]
    fn a_refused_sign_in_shows_the_escaped_reason() {
        let target = "/cb?state=s&error=access_denied&error_description=%3Cb%3Eno%3C%2Fb%3E";
        let reply = callback_reply("OpenAI", "/cb", Some("s"), target);
        let page = reply.page();
        assert!(page.contains("<title>Authentication failed</title>"));
        assert!(page.contains("<div class=\"details\">&lt;b&gt;no&lt;/b&gt;</div>"));
        assert!(!page.contains("{{"));
        assert_eq!(
            reply.outcome,
            Some(Err("OpenAI authorization failed: <b>no</b>".into()))
        );
    }

    #[tokio::test]
    async fn a_new_attempt_waits_for_the_replaced_one_to_release_its_port() {
        let first = callback_listener(0).await.unwrap();
        let port = first.local_addr().unwrap().port();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(120)).await;
            drop(first);
        });
        assert!(callback_listener(port).await.is_ok());
    }

    #[tokio::test]
    async fn openai_browser_code_round_trip_verifies_pkce_state_redirect_and_token_commit() {
        let _port_guard = openai_browser_port_lock().lock().await;
        let server = OAuthProviderDouble::start(ProviderScript::OpenAiCode).await;
        let executor =
            NativePiLoginExecutor::new().with_openai_token_endpoint(server.url("/oauth/token"));
        let interaction = BrowserDrivingInteraction::new();

        executor
            .login("openai-codex", "oauth", &interaction)
            .await
            .expect("browser authorization-code flow completes");

        let events = interaction.events.lock().expect("events");
        let auth_url = events
            .iter()
            .find_map(|event| match event {
                PiAuthEvent::AuthUrl { url, .. } => Some(url.clone()),
                _ => None,
            })
            .expect("authorization URL notice");
        let parsed = reqwest::Url::parse(&auth_url).expect("authorization URL parses");
        let query: HashMap<String, String> = parsed.query_pairs().into_owned().collect();
        assert_eq!(
            parsed.as_str().split('?').next(),
            Some("https://auth.openai.com/oauth/authorize")
        );
        assert_eq!(
            query.get("client_id").map(String::as_str),
            Some("app_EMoamEEZ73f0CkXaXp7hrann")
        );
        assert_eq!(query.get("response_type").map(String::as_str), Some("code"));
        assert_eq!(
            query.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        assert!(query.get("state").is_some_and(|state| !state.is_empty()));
        let redirect_uri = query
            .get("redirect_uri")
            .expect("loopback redirect URI")
            .clone();
        drop(events);

        let captured = server.captured();
        let token_request = captured
            .iter()
            .find(|request| request.path == "/oauth/token")
            .expect("authorization code reached the provider token endpoint");
        assert_eq!(token_request.method, "POST");
        assert_eq!(
            token_request.content_type.as_deref(),
            Some("application/x-www-form-urlencoded")
        );
        let fields = form_fields(&token_request.body);
        assert_eq!(
            fields.get("grant_type").map(String::as_str),
            Some("authorization_code")
        );
        assert_eq!(
            fields.get("client_id").map(String::as_str),
            Some("app_EMoamEEZ73f0CkXaXp7hrann")
        );
        assert_eq!(
            fields.get("code").map(String::as_str),
            Some("roundtrip-code")
        );
        assert_eq!(
            fields.get("redirect_uri").map(String::as_str),
            Some(redirect_uri.as_str())
        );
        let verifier = fields
            .get("code_verifier")
            .expect("PKCE verifier is sent only to the token endpoint");
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(sha2::Sha256::digest(verifier.as_bytes()));
        assert_eq!(
            query.get("code_challenge").map(String::as_str),
            Some(challenge.as_str()),
            "the public challenge is exactly S256 over the private verifier"
        );
        assert!(
            !auth_url.contains(verifier),
            "the verifier never appears in the browser authorization URL"
        );

        let commits = interaction.commits.lock().expect("commits");
        assert_eq!(commits.len(), 1);
        let credential = &commits[0];
        assert_eq!(credential["type"], "oauth");
        assert_eq!(credential["refresh"], "openai-refresh");
        assert_eq!(credential["accountId"], "acct-roundtrip");
        assert!(
            credential["access"]
                .as_str()
                .is_some_and(|access| access.ends_with(".test-signature")),
            "the committed access token is the provider-issued JWT"
        );
    }

    #[tokio::test]
    #[ignore = "live OAuth provider round trip requires human browser approval; run with cargo test -p dsh-llm-llm-pi-ai live_kimi_device_round_trip -- --ignored --nocapture"]
    async fn live_kimi_device_round_trip() {
        let executor = NativePiLoginExecutor::new();
        let interaction = LiveHumanInteraction {
            cancellation: CancellationToken::new(),
            commits: Mutex::new(Vec::new()),
        };
        executor
            .login("kimi-coding", "oauth", &interaction)
            .await
            .expect("live Kimi device login completes after human approval");
        assert_eq!(interaction.commits.lock().expect("commits").len(), 1);
    }
}
