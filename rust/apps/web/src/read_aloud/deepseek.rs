//! DeepSeek cloud speech synthesis (oracle `dsh-text-to-speech-deepseek`,
//! 0.3.0-rc.3). Each text goes to `/v1/tools/tts`, authenticated through
//! `deepseekAuth` with the account sign-in first and the API key second, and
//! comes back as streamed 24 kHz PCM. Availability is derived from the
//! configured credentials; no service is contacted until text is synthesized.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use dsh_account_deepseek_auth::units::u004a::{
    AuthorizeFailure, DeepSeekAuth, DeepSeekAuthBilling, DeepSeekAuthCandidateResolution, DeepSeekAuthDestination,
    DeepSeekAuthErrorCode, DeepSeekAuthKind, DeepSeekAuthRequest, DeepSeekAuthUnresolved, DeepSeekAuthorization,
};
use futures::stream::BoxStream;
use futures::{Stream, StreamExt};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

/// Plugin name the oracle passes as `consumer`.
const NAME: &str = "text-to-speech-deepseek";
/// Path of the speech synthesis API under the origin of the chosen credential's deployment.
const TTS_PATH: &str = "/v1/tools/tts";
/// Credential kinds the speech synthesis API accepts, in the order they are tried.
const ORDER: [DeepSeekAuthKind; 2] = [DeepSeekAuthKind::Account, DeepSeekAuthKind::ApiKey];
/// The API bills and limits a request by 10,000 units where a Chinese character counts two, so 5,000 code units always fit.
pub(crate) const MAX_CHARACTERS: usize = 5_000;
/// Sample rate of the API's `pcm` format.
pub(crate) const SAMPLE_RATE: u32 = 24_000;
/// `voice_id` values of the API: `stella` is its female default, `tide` its male voice.
pub(crate) const VOICES: [&str; 2] = ["stella", "tide"];
/// Most bytes of an error body that are read; a larger body is reported by its status alone.
const ERROR_BODY_LIMIT: usize = 16 * 1024;
/// Longest service message kept in a diagnostic, in UTF-16 code units.
const MESSAGE_LIMIT: usize = 200;

/// Stable synthesis failure classes that Consumers localize (oracle `SynthesisFailureCode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailureCode {
    SignInRequired,
    ApiKeyInvalid,
    RateLimited,
    QuotaExceeded,
    ServiceUnavailable,
    TextRejected,
    Timeout,
    ServiceError,
}

impl FailureCode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::SignInRequired => "sign-in-required",
            Self::ApiKeyInvalid => "api-key-invalid",
            Self::RateLimited => "rate-limited",
            Self::QuotaExceeded => "quota-exceeded",
            Self::ServiceUnavailable => "service-unavailable",
            Self::TextRejected => "text-rejected",
            Self::Timeout => "timeout",
            Self::ServiceError => "service-error",
        }
    }

    /// Failure classes of the documented error statuses; any other status is `service-error`.
    fn of_status(status: u16) -> Self {
        match status {
            400 | 413 => Self::TextRejected,
            402 => Self::QuotaExceeded,
            404 => Self::ServiceUnavailable,
            408 | 504 => Self::Timeout,
            429 | 503 => Self::RateLimited,
            _ => Self::ServiceError,
        }
    }
}

/// An expected synthesis failure; `code` selects localized guidance and `message` stays a Host diagnostic without
/// credentials or the spoken text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpeechError {
    pub code: FailureCode,
    pub message: String,
}

impl SpeechError {
    pub(crate) fn new(code: FailureCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

/// Whether the provider synthesizes now (oracle `SynthesisAvailability`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Availability {
    Ready,
    /// Neither a DeepSeek account sign-in nor a DeepSeek API key is available.
    SignInRequired,
    /// A credential kind's settings do not resolve.
    Failed(String),
}

/// One replaceable synthesizer; the oracle's `SynthesisProvider` narrowed to what read aloud calls.
pub(crate) trait Synthesizer: Send + Sync {
    /// Inspect the credentials; no service is contacted.
    fn inspect(&self) -> futures::future::BoxFuture<'static, Availability>;
    /// Speak one text as headerless 16-bit little-endian mono PCM at [`SAMPLE_RATE`]. Chunks split anywhere, and
    /// audio already yielded stays valid when a later item fails. Dropping the stream ends the request.
    fn synthesize(&self, text: String, voice: String) -> BoxStream<'static, Result<Bytes, SpeechError>>;
}

/// The DeepSeek provider over the profile's `deepseekAuth`.
pub(crate) struct DeepSeekSpeech {
    auth: Arc<DeepSeekAuth>,
    http: reqwest::Client,
    idle: Duration,
}

impl DeepSeekSpeech {
    /// @param idle - longest wait for the next audio bytes while a consumer is asking, the first bytes included.
    pub(crate) fn new(auth: Arc<DeepSeekAuth>, idle: Duration) -> Self {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("speech synthesis HTTP client");
        Self { auth, http, idle }
    }
}

/// The candidates of every kind in [`ORDER`], each bound to the speech synthesis endpoint of its deployment.
fn candidates(auth: &DeepSeekAuth) -> Vec<DeepSeekAuthCandidateResolution> {
    ORDER
        .iter()
        .flat_map(|kind| {
            auth.candidates(&DeepSeekAuthRequest {
                consumer: NAME.into(),
                accepts: ORDER.to_vec(),
                billing: Some(match kind {
                    DeepSeekAuthKind::Account => DeepSeekAuthBilling::Account,
                    DeepSeekAuthKind::ApiKey => DeepSeekAuthBilling::ApiKey,
                }),
                route: None,
                destination: DeepSeekAuthDestination::Path(TTS_PATH.into()),
                connections: BTreeMap::new(),
                api_key_headers: None,
            })
        })
        .collect()
}

fn unresolved_message(candidate: &DeepSeekAuthUnresolved) -> String {
    format!(
        "The DeepSeek {} {} does not resolve: {}",
        candidate.kind.as_str(),
        candidate.unresolved.as_str(),
        candidate.error
    )
}

/// Ready while a kind has a credential, failed at a kind whose settings do not resolve, else waiting for a credential.
async fn inspect(auth: Arc<DeepSeekAuth>) -> Availability {
    for candidate in candidates(&auth) {
        match candidate {
            DeepSeekAuthCandidateResolution::Unresolved(unresolved) => {
                return Availability::Failed(unresolved_message(&unresolved));
            }
            DeepSeekAuthCandidateResolution::Candidate(candidate) => match candidate.configured().await {
                Ok(true) => return Availability::Ready,
                Ok(false) => {}
                Err(error) => return Availability::Failed(error.to_string()),
            },
        }
    }
    Availability::SignInRequired
}

/// Release the first credential in [`ORDER`]; stops at a kind whose settings do not resolve.
async fn authorize(auth: &DeepSeekAuth, signal: &CancellationToken) -> Result<DeepSeekAuthorization, SpeechError> {
    for candidate in candidates(auth) {
        match candidate {
            DeepSeekAuthCandidateResolution::Unresolved(unresolved) => {
                return Err(SpeechError::new(FailureCode::ServiceError, unresolved_message(&unresolved)));
            }
            DeepSeekAuthCandidateResolution::Candidate(candidate) => match candidate.resolve(Some(signal)).await {
                Ok(Some(authorization)) => return Ok(authorization),
                Ok(None) => {}
                Err(AuthorizeFailure::Auth(error)) if error.code() == DeepSeekAuthErrorCode::InvalidCredential => {
                    return Err(SpeechError::new(FailureCode::ApiKeyInvalid, error.to_string()));
                }
                Err(error) => {
                    return Err(SpeechError::new(
                        FailureCode::ServiceUnavailable,
                        format!("Cloud synthesis request failed: {error}"),
                    ));
                }
            },
        }
    }
    Err(SpeechError::new(
        FailureCode::SignInRequired,
        "Cloud synthesis requires a DeepSeek account sign-in or a DeepSeek API key",
    ))
}

/// Classified response head (oracle `Opened`); diagnostics carry the status and the service's message, never
/// credentials or text.
pub(crate) enum Opened {
    Audio(reqwest::Response),
    CredentialsRejected(String),
    Failed(FailureCode, String),
}

#[derive(Deserialize)]
struct ServiceFailure {
    error: ServiceMessage,
}

#[derive(Deserialize)]
struct ServiceMessage {
    message: String,
}

/// Send the request and classify the response head. Raw PCM is requested, and Markdown filtering is off because the
/// caller sends text that is already plain. A redirect is never followed, so the credential reaches only the
/// deployment that issued it; it fails as a transport failure, as the oracle's `redirect: 'error'` does.
pub(crate) async fn open_synthesis(
    http: &reqwest::Client,
    endpoint: &str,
    headers: &[(String, String)],
    text: &str,
    voice: &str,
) -> Result<Opened, String> {
    let mut request = http.post(endpoint);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let body = serde_json::json!({ "text": text, "voice_id": voice, "format": "pcm", "filter_markdown": false });
    let response = request.json(&body).send().await.map_err(|error| describe_transport(&error))?;
    let status = response.status().as_u16();
    if response.status().is_redirection() {
        return Err(format!("unexpected redirect (HTTP {status})"));
    }
    if status == 401 {
        return Ok(Opened::CredentialsRejected("HTTP 401".into()));
    }
    // A JSON body under status 200 is an error report, not audio.
    let described = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json"));
    if status == 200 && !described {
        return Ok(Opened::Audio(response));
    }
    let detail = service_message(response).await;
    let diagnostic = match detail {
        Some(detail) => format!("HTTP {status}: {detail}"),
        None => format!("HTTP {status}"),
    };
    Ok(Opened::Failed(FailureCode::of_status(status), diagnostic))
}

/// Read the service's error message from a bounded body; a gateway page or an oversized body yields none.
async fn service_message(response: reqwest::Response) -> Option<String> {
    let mut body = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        body.extend_from_slice(&chunk.ok()?);
        if body.len() > ERROR_BODY_LIMIT {
            return None;
        }
    }
    let failure: ServiceFailure = serde_json::from_slice(&body).ok()?;
    let units: Vec<u16> = failure.error.message.encode_utf16().take(MESSAGE_LIMIT).collect();
    Some(String::from_utf16_lossy(&units))
}

/// Name a transport failure with its underlying cause.
fn describe_transport(error: &reqwest::Error) -> String {
    match std::error::Error::source(error) {
        Some(cause) => format!("{error} ({cause})"),
        None => error.to_string(),
    }
}

/// Bound one wait for audio by the idle deadline.
async fn within<T>(idle: Duration, future: impl Future<Output = T>) -> Result<T, SpeechError> {
    tokio::time::timeout(idle, future)
        .await
        .map_err(|_| SpeechError::new(FailureCode::Timeout, format!("No audio arrived within {} ms", idle.as_millis())))
}

fn synthesis(
    auth: Arc<DeepSeekAuth>,
    http: reqwest::Client,
    idle: Duration,
    text: String,
    voice: String,
) -> impl Stream<Item = Result<Bytes, SpeechError>> + Send + 'static {
    async_stream::stream! {
        let signal = CancellationToken::new();
        let _cancel = signal.clone().drop_guard();
        let authorization = match within(idle, authorize(&auth, &signal)).await {
            Ok(Ok(authorization)) => authorization,
            Ok(Err(error)) | Err(error) => { yield Err(error); return; }
        };
        let revoked = authorization.revoked.clone();
        let signed_out = || revoked.as_ref().is_some_and(CancellationToken::is_cancelled);
        let path = url::Url::parse(&authorization.endpoint).map(|url| url.path().to_owned()).unwrap_or_default();
        let opened = within(
            idle,
            open_synthesis(&http, &authorization.endpoint, &authorization.headers, &text, &voice),
        )
        .await;
        let opened = match opened {
            Ok(Ok(opened)) => opened,
            Ok(Err(transport)) => {
                if signed_out() {
                    yield Err(SpeechError::new(FailureCode::SignInRequired, "The DeepSeek account signed out during synthesis"));
                } else {
                    yield Err(SpeechError::new(
                        FailureCode::ServiceUnavailable,
                        format!("Cloud synthesis request failed: {transport}"),
                    ));
                }
                return;
            }
            Err(timeout) => { yield Err(timeout); return; }
        };
        match opened {
            Opened::Audio(response) => {
                let mut received = 0usize;
                let mut body = response.bytes_stream();
                loop {
                    if signed_out() {
                        yield Err(SpeechError::new(FailureCode::SignInRequired, "The DeepSeek account signed out during synthesis"));
                        return;
                    }
                    match within(idle, body.next()).await {
                        Ok(Some(Ok(chunk))) => {
                            received += chunk.len();
                            yield Ok(chunk);
                        }
                        Ok(None) => break,
                        Ok(Some(Err(error))) => {
                            if signed_out() {
                                yield Err(SpeechError::new(FailureCode::SignInRequired, "The DeepSeek account signed out during synthesis"));
                                return;
                            }
                            tracing::error!("[{NAME}] {path} audio ended early after {received} bytes: {}", describe_transport(&error));
                            yield Err(SpeechError::new(
                                FailureCode::ServiceError,
                                format!("Cloud synthesis audio ended early after {received} bytes"),
                            ));
                            return;
                        }
                        Err(timeout) => { yield Err(timeout); return; }
                    }
                }
                if received == 0 {
                    yield Err(SpeechError::new(FailureCode::ServiceError, "Cloud synthesis returned no audio"));
                }
            }
            Opened::CredentialsRejected(diagnostic) => {
                tracing::error!("[{NAME}] {path} rejected the {} credential: {diagnostic}", authorization.kind.as_str());
                if authorization.kind == DeepSeekAuthKind::ApiKey {
                    yield Err(SpeechError::new(
                        FailureCode::ApiKeyInvalid,
                        format!("The DeepSeek API key was rejected ({diagnostic})"),
                    ));
                } else {
                    if let Some(reject) = &authorization.reject {
                        reject().await;
                    }
                    yield Err(SpeechError::new(
                        FailureCode::SignInRequired,
                        format!("The DeepSeek account sign-in was rejected ({diagnostic})"),
                    ));
                }
            }
            Opened::Failed(code, diagnostic) => {
                tracing::error!("[{NAME}] {path} failed ({}): {diagnostic}", code.as_str());
                yield Err(SpeechError::new(code, format!("Cloud synthesis failed: {diagnostic}")));
            }
        }
    }
}

impl Synthesizer for DeepSeekSpeech {
    fn inspect(&self) -> futures::future::BoxFuture<'static, Availability> {
        Box::pin(inspect(self.auth.clone()))
    }

    fn synthesize(&self, text: String, voice: String) -> BoxStream<'static, Result<Bytes, SpeechError>> {
        synthesis(self.auth.clone(), self.http.clone(), self.idle, text, voice).boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;

    /// One local endpoint answering every request with the given response.
    async fn serve(response: impl Fn() -> axum::response::Response + Clone + Send + Sync + 'static) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = axum::Router::new().fallback(move || {
            let response = response.clone();
            async move { response() }
        });
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{address}/v1/tools/tts")
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap()
    }

    async fn head(endpoint: &str) -> Result<Opened, String> {
        open_synthesis(&client(), endpoint, &[("authorization".into(), "Bearer test".into())], "hi", "stella").await
    }

    #[tokio::test]
    async fn response_heads_classify_as_the_oracle_does() {
        let audio =
            serve(|| (StatusCode::OK, [("content-type", "audio/pcm")], vec![1u8, 2, 3, 4]).into_response()).await;
        assert!(matches!(head(&audio).await, Ok(Opened::Audio(_))));

        let rejected = serve(|| StatusCode::UNAUTHORIZED.into_response()).await;
        assert!(
            matches!(head(&rejected).await, Ok(Opened::CredentialsRejected(diagnostic)) if diagnostic == "HTTP 401")
        );

        let reported = serve(|| {
            (StatusCode::OK, [("content-type", "application/json")], r#"{"error":{"message":"bad voice"}}"#)
                .into_response()
        })
        .await;
        assert!(matches!(
            head(&reported).await,
            Ok(Opened::Failed(FailureCode::ServiceError, diagnostic)) if diagnostic == "HTTP 200: bad voice"
        ));

        for (status, code) in [
            (400, FailureCode::TextRejected),
            (402, FailureCode::QuotaExceeded),
            (404, FailureCode::ServiceUnavailable),
            (408, FailureCode::Timeout),
            (413, FailureCode::TextRejected),
            (429, FailureCode::RateLimited),
            (500, FailureCode::ServiceError),
            (503, FailureCode::RateLimited),
            (504, FailureCode::Timeout),
        ] {
            let endpoint = serve(move || StatusCode::from_u16(status).unwrap().into_response()).await;
            assert!(
                matches!(head(&endpoint).await, Ok(Opened::Failed(actual, ref diagnostic)) if actual == code && diagnostic == &format!("HTTP {status}")),
                "status {status}"
            );
        }

        let gateway = serve(|| (StatusCode::BAD_GATEWAY, "<html>gateway</html>").into_response()).await;
        assert!(
            matches!(head(&gateway).await, Ok(Opened::Failed(FailureCode::ServiceError, diagnostic)) if diagnostic == "HTTP 502")
        );
    }

    #[tokio::test]
    async fn a_redirect_is_a_transport_failure_and_is_not_followed() {
        let target = serve(|| (StatusCode::OK, [("content-type", "audio/pcm")], vec![9u8; 4]).into_response()).await;
        let redirect =
            serve(move || (StatusCode::TEMPORARY_REDIRECT, [("location", target.clone())], "").into_response()).await;
        assert!(head(&redirect).await.is_err());
    }

    #[tokio::test]
    async fn a_long_service_message_keeps_its_first_200_code_units() {
        let endpoint = serve(|| {
            let message = "m".repeat(300);
            (
                StatusCode::TOO_MANY_REQUESTS,
                [("content-type", "application/json")],
                format!(r#"{{"error":{{"message":"{message}"}}}}"#),
            )
                .into_response()
        })
        .await;
        let Ok(Opened::Failed(FailureCode::RateLimited, diagnostic)) = head(&endpoint).await else {
            panic!("classified")
        };
        assert_eq!(diagnostic, format!("HTTP 429: {}", "m".repeat(200)));
    }
}
