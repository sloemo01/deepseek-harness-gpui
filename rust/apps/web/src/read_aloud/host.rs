//! The `readAloud` Remote namespace (oracle `ReadAloudController`, rc.3).
//! Read-aloud calls never activate, read from, or submit to an Agent, and
//! append no Session event. `plan` and `synthesize` read the stored reply, so
//! a Client can only have a planned segment of that reply spoken.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use dsh_core::events::EventEnvelope;
use futures::stream::BoxStream;
use futures::{Stream, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::deepseek::{Availability, FailureCode, MAX_CHARACTERS, SAMPLE_RATE, SpeechError, Synthesizer, VOICES};
use super::segments::{SegmentRule, TextRange, segment_speech};
use super::speech_text::speech_text;
use super::voice::{SpeechConfig, VoicePreference};

/// Bundle whose rows compose read aloud.
pub(crate) const BUNDLE: &str = "@deepseek-ai/dsh-read-aloud-bundle";
const READ_ALOUD_ROW: &str = "read-aloud";
const READ_ALOUD_PACKAGE: &str = "@deepseek-ai/dsh-read-aloud";
const PROVIDER_ROW: &str = "text-to-speech-deepseek";
const PROVIDER_PACKAGE: &str = "@deepseek-ai/dsh-text-to-speech-deepseek";
/// Audio in one frame sent to the Client, in milliseconds.
const FRAME_MS: u32 = 200;
/// Bytes per sample of 16-bit mono PCM.
const SAMPLE_BYTES: usize = 2;
/// Spoken for a language without a sentence of its own.
const FALLBACK_SAMPLE: &str = "Hello, this is how read aloud sounds.";

/// The sentence `sample` speaks, by language. The Host owns the text, so a Client cannot have other text spoken.
fn sample_text(language: &str) -> &'static str {
    match language {
        "zh" => "你好，这是语音朗读的试听。",
        "en" => "Hello, this is how read aloud sounds.",
        "ja" => "こんにちは、読み上げの試聴です。",
        _ => FALLBACK_SAMPLE,
    }
}

/// Pacing of one reading (oracle `ReadAloudController.Config`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pacing {
    /// Estimated spoken length, in seconds, of the text one synthesis request carries.
    pub segment_seconds: f64,
    /// The Client requests the next segment once this many seconds of received audio, or fewer, remain unplayed.
    pub dispatch_below_seconds: f64,
}

impl Default for Pacing {
    fn default() -> Self {
        Self { segment_seconds: 30.0, dispatch_below_seconds: 15.0 }
    }
}

/// The provider row's deployment choices (oracle `text-to-speech-deepseek` `Config`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProviderOptions {
    pub provider_id: String,
    pub idle: Duration,
}

impl Default for ProviderOptions {
    fn default() -> Self {
        Self { provider_id: "deepseek-tts".into(), idle: Duration::from_millis(30_000) }
    }
}

type FlatRows = std::collections::BTreeMap<String, dsh_vendor_include::units::u102a::FlatEntry>;

/// A composed, enabled row's config: outer `None` while the row is absent or disabled.
fn row_config<'a>(rows: &'a FlatRows, id: &str, package: &str) -> Option<Option<&'a serde_json::Map<String, Value>>> {
    let row = &rows.get(id)?.options;
    if row["name"] != package || row["disabled"] == Value::Bool(true) {
        return None;
    }
    Some(row["config"].as_object())
}

fn number(
    config: Option<&serde_json::Map<String, Value>>,
    key: &str,
    default: f64,
    min: f64,
    max: f64,
) -> Result<f64, String> {
    match config.and_then(|config| config.get(key)) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_f64()
            .filter(|value| (min..=max).contains(value))
            .ok_or_else(|| format!("{key} must be a number from {min} to {max}")),
    }
}

/// Read the bundle's rows, or `None` while the profile does not select the bundle or compose its Host row.
///
/// # Errors
/// A row's configuration does not validate.
pub(crate) fn of_profile(profile_dir: &Path) -> Result<Option<(Pacing, ProviderOptions)>, String> {
    if !crate::plugin_inventory::bundle_enabled(profile_dir, BUNDLE) {
        return Ok(None);
    }
    let rows = crate::plugin_inventory::composed_rows(profile_dir)?;
    let rows = dsh_vendor_include::units::u102a::flatten(&rows);
    let Some(pacing) = row_config(&rows, READ_ALOUD_ROW, READ_ALOUD_PACKAGE) else { return Ok(None) };
    let Some(provider) = row_config(&rows, PROVIDER_ROW, PROVIDER_PACKAGE) else { return Ok(None) };
    let pacing = Pacing {
        segment_seconds: number(pacing, "segmentSeconds", 30.0, 5.0, 300.0)?,
        dispatch_below_seconds: number(pacing, "dispatchBelowSeconds", 15.0, 1.0, 300.0)?,
    };
    let provider_id = match provider.and_then(|config| config.get("providerId")) {
        None | Some(Value::Null) => "deepseek-tts".to_owned(),
        Some(Value::String(id)) if !id.is_empty() => id.clone(),
        Some(_) => return Err("providerId must be a non-empty string".into()),
    };
    let idle = number(provider, "idleTimeoutMs", 30_000.0, 1.0, 2_147_483_647.0)?;
    Ok(Some((pacing, ProviderOptions { provider_id, idle: Duration::from_millis(idle as u64) })))
}

/// Builds a synthesizer for one idle limit; bound once the profile's `deepseekAuth` is known.
pub(crate) type SynthesizerFactory = Arc<dyn Fn(Duration) -> Arc<dyn Synthesizer> + Send + Sync>;
/// Opens a stream with one item per credential or account sign-in change.
pub(crate) type CredentialChanges = Arc<dyn Fn() -> BoxStream<'static, ()> + Send + Sync>;

/// Read aloud as the profile composes it now. The desktop Host reloads bundle switches live without reopening the
/// backend, so each call reads the bundle's rows again and rebuilds the service when they changed.
pub(crate) struct ReadAloudSlot {
    profile_dir: std::path::PathBuf,
    bound: std::sync::OnceLock<(SynthesizerFactory, CredentialChanges)>,
    current: std::sync::Mutex<Option<(Pacing, ProviderOptions, Arc<ReadAloud>)>>,
}

impl ReadAloudSlot {
    pub(crate) fn new(profile_dir: &Path) -> Self {
        Self {
            profile_dir: profile_dir.to_owned(),
            bound: std::sync::OnceLock::new(),
            current: std::sync::Mutex::new(None),
        }
    }

    /// Supply the synthesizer and credential changes; the first binding wins.
    pub(crate) fn bind(&self, synthesizer: SynthesizerFactory, changes: CredentialChanges) {
        let _ = self.bound.set((synthesizer, changes));
    }

    /// The service for the profile's current rows, or `None` while the bundle is off, its Host rows are not composed,
    /// or no synthesizer is bound.
    ///
    /// # Errors
    /// A row's configuration does not validate.
    pub(crate) fn current(&self) -> Result<Option<Arc<ReadAloud>>, String> {
        let Some((synthesizer, changes)) = self.bound.get() else { return Ok(None) };
        let rows = of_profile(&self.profile_dir)?;
        let mut current = self.current.lock().expect("read-aloud slot poisoned");
        if let (Some((pacing, provider)), Some((held_pacing, held_provider, service))) = (&rows, current.as_ref())
            && pacing == held_pacing
            && provider == held_provider
        {
            return Ok(Some(service.clone()));
        }
        if let Some((_, _, previous)) = current.take() {
            previous.close();
        }
        let Some((pacing, provider)) = rows else { return Ok(None) };
        let Some(voice) = VoicePreference::open(&self.profile_dir).map_err(|error| format!("{error:#}"))? else {
            return Ok(None);
        };
        let service = ReadAloud::new(synthesizer(provider.idle), voice, pacing, provider.clone());
        service.watch_credentials(changes());
        *current = Some((pacing, provider, service.clone()));
        Ok(Some(service))
    }

    /// Stop the service; a later [`current`](Self::current) builds it again.
    pub(crate) fn close(&self) {
        if let Some((_, _, service)) = self.current.lock().expect("read-aloud slot poisoned").take() {
            service.close();
        }
    }
}

/// Whether a reading can start now, and the voices to choose from (oracle `ReadAloudStatus`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Status {
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synthesis: Option<SynthesisFacts>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SynthesisFacts {
    pub voices: Vec<String>,
    pub voice: String,
    pub sample_rate: u32,
}

/// One finalized assistant message.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReadingTarget {
    pub session_id: String,
    pub message_id: String,
}

/// How to read one message (oracle `ReadingPlan`).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReadingPlan {
    pub seq: u64,
    pub segments: Vec<TextRange>,
    pub dispatch_below_ms: f64,
    pub sample_rate: u32,
    pub voice: String,
}

/// One segment of a plan (oracle `SegmentRequest`).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SegmentRequest {
    pub session_id: String,
    pub message_id: String,
    pub seq: u64,
    pub voice: String,
    pub start: usize,
    pub end: usize,
}

/// One audition of a voice (oracle `SampleRequest`).
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SampleRequest {
    pub voice: String,
    pub language: String,
}

/// A Remote failure of the namespace: code, message and details.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReadAloudError {
    pub code: &'static str,
    pub message: String,
    pub details: Value,
}

impl ReadAloudError {
    fn not_found() -> Self {
        Self {
            code: "readAloud/message-not-found",
            message: "The Session holds no such assistant message".into(),
            details: json!({ "reason": "message-not-found" }),
        }
    }

    fn stale(message: &str, reason: &str) -> Self {
        Self { code: "readAloud/stale-plan", message: message.into(), details: json!({ "reason": reason }) }
    }

    /// Every failure but the caller's cancellation is reported as a synthesis failure.
    fn synthesis(reason: String, code: Option<FailureCode>) -> Self {
        let details = match code {
            Some(code) => json!({ "reason": reason, "code": code.as_str() }),
            None => json!({ "reason": reason }),
        };
        Self { code: "readAloud/synthesis-failed", message: reason, details }
    }

    fn of_speech(error: SpeechError) -> Self {
        Self::synthesis(error.message, Some(error.code))
    }

    /// An unclassified Host failure.
    fn internal(message: String) -> Self {
        Self { code: "gateway/internal", message, details: json!({}) }
    }
}

/// The configured provider's facts and current voice.
#[derive(Clone, Debug)]
struct ProviderView {
    voices: Vec<String>,
    voice: String,
}

/// An assistant message's visible text and where its event sits in the log.
struct StoredReply {
    seq: u64,
    markdown: String,
}

fn matches_reply(event: &EventEnvelope, message_id: &str) -> bool {
    event.kind == "assistant/message" && event.data["message"]["id"] == message_id
}

fn reply_of(event: &EventEnvelope, message_id: &str) -> Option<StoredReply> {
    if !matches_reply(event, message_id) {
        return None;
    }
    let markdown = event.data["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect();
    Some(StoredReply { seq: event.seq.get(), markdown })
}

/// The newest assistant message with this identity; the reply being read is usually near the end.
pub(crate) fn latest_reply_event<'a>(events: &'a [EventEnvelope], message_id: &str) -> Option<&'a EventEnvelope> {
    events.iter().rev().find(|event| matches_reply(event, message_id))
}

/// The assistant message stored at one sequence number.
fn reply_at(events: &[EventEnvelope], message_id: &str, seq: u64) -> Option<StoredReply> {
    events.iter().find(|event| event.seq.get() == seq).and_then(|event| reply_of(event, message_id))
}

/// Read aloud for one profile.
pub(crate) struct ReadAloud {
    synthesizer: Arc<dyn Synthesizer>,
    voice: Arc<VoicePreference>,
    pacing: Pacing,
    provider: ProviderOptions,
    availability: watch::Sender<Availability>,
    closed: tokio_util::sync::CancellationToken,
}

impl ReadAloud {
    pub(crate) fn new(
        synthesizer: Arc<dyn Synthesizer>,
        voice: Arc<VoicePreference>,
        pacing: Pacing,
        provider: ProviderOptions,
    ) -> Arc<Self> {
        Arc::new(Self {
            synthesizer,
            voice,
            pacing,
            provider,
            availability: watch::channel(Availability::SignInRequired).0,
            closed: tokio_util::sync::CancellationToken::new(),
        })
    }

    /// Inspect the credentials now and again after each item of `changes` (a credential or the account sign-in may
    /// have changed), until [`close`](Self::close).
    pub(crate) fn watch_credentials(self: &Arc<Self>, changes: BoxStream<'static, ()>) {
        let this = Arc::downgrade(self);
        let closed = self.closed.clone();
        tokio::spawn(async move {
            let mut changes = changes;
            loop {
                let Some(service) = this.upgrade() else { return };
                service.refresh().await;
                drop(service);
                tokio::select! {
                    () = closed.cancelled() => return,
                    next = changes.next() => if next.is_none() { return },
                }
            }
        });
    }

    /// Stop inspecting credentials and end every status stream.
    pub(crate) fn close(&self) {
        self.closed.cancel();
    }

    /// Inspect the credentials again and publish the result; called once at start and whenever a credential or the
    /// account sign-in may have changed.
    pub(crate) async fn refresh(&self) {
        let next = self.synthesizer.inspect().await;
        self.availability.send_if_modified(|current| {
            let changed = *current != next;
            *current = next;
            changed
        });
    }

    fn rule(&self) -> SegmentRule {
        SegmentRule { target_ms: self.pacing.segment_seconds * 1000.0, max_characters: MAX_CHARACTERS }
    }

    /// The configured provider, while `defaultProvider` names the one registered provider.
    fn view(&self, config: &SpeechConfig) -> Option<ProviderView> {
        if config.default_provider != self.provider.provider_id {
            return None;
        }
        let voices: Vec<String> = VOICES.iter().map(|voice| (*voice).to_owned()).collect();
        let voice = config.voice.clone().filter(|voice| voices.contains(voice)).unwrap_or_else(|| voices[0].clone());
        Some(ProviderView { voices, voice })
    }

    fn provider_view(&self) -> Result<ProviderView, ReadAloudError> {
        let config = self.voice.current();
        self.view(&config).ok_or_else(|| {
            ReadAloudError::of_speech(SpeechError::new(
                FailureCode::ServiceUnavailable,
                format!("Speech synthesis provider is unavailable: {}", config.default_provider),
            ))
        })
    }

    fn status(&self) -> Status {
        let Some(provider) = self.view(&self.voice.current()) else {
            return Status { state: "unavailable", synthesis: None };
        };
        let state = match &*self.availability.borrow() {
            Availability::Ready => "ready",
            Availability::SignInRequired => "sign-in-required",
            Availability::Failed(_) => "unavailable",
        };
        Status {
            state,
            synthesis: Some(SynthesisFacts {
                voices: provider.voices,
                voice: provider.voice,
                sample_rate: SAMPLE_RATE,
            }),
        }
    }

    /// The current status, then each change of it.
    pub(crate) fn follow(self: &Arc<Self>) -> impl Stream<Item = Value> + Send + 'static {
        let this = self.clone();
        let mut availability = self.availability.subscribe();
        let mut voice = self.voice.changes();
        let closed = self.closed.clone();
        async_stream::stream! {
            let mut last: Option<Status> = None;
            loop {
                let status = this.status();
                if last.as_ref() != Some(&status) {
                    yield serde_json::to_value(&status).expect("status serializes");
                    last = Some(status);
                }
                tokio::select! {
                    () = closed.cancelled() => return,
                    changed = availability.changed() => if changed.is_err() { return },
                    changed = voice.changed() => if changed.is_err() { return },
                }
            }
        }
    }

    /// Save the voice that readings started afterwards use.
    pub(crate) async fn configure(&self, voice: &str) -> Result<(), ReadAloudError> {
        let provider = self.provider_view()?;
        if !provider.voices.iter().any(|offered| offered == voice) {
            return Err(ReadAloudError::internal(format!(
                "Speech synthesis provider {} offers no voice {voice}",
                self.provider.provider_id
            )));
        }
        self.voice.save(voice).await.map_err(|error| ReadAloudError::internal(format!("{error:#}")))
    }

    /// Locate one finalized assistant message and cut its readable text into segments; no text leaves the Host.
    pub(crate) fn plan(&self, events: &[EventEnvelope], target: &ReadingTarget) -> Result<ReadingPlan, ReadAloudError> {
        let provider = self.provider_view()?;
        let reply = latest_reply_event(events, &target.message_id)
            .and_then(|event| reply_of(event, &target.message_id))
            .ok_or_else(ReadAloudError::not_found)?;
        Ok(ReadingPlan {
            seq: reply.seq,
            segments: segment_speech(&speech_text(&reply.markdown), self.rule()),
            dispatch_below_ms: self.pacing.dispatch_below_seconds * 1000.0,
            sample_rate: SAMPLE_RATE,
            voice: provider.voice,
        })
    }

    /// Synthesize one planned segment in the plan's voice. The range must be a segment of the message under the
    /// current configuration, so a Client cannot have other text spoken.
    pub(crate) fn synthesize(
        &self,
        events: &[EventEnvelope],
        request: &SegmentRequest,
    ) -> Result<BoxStream<'static, Result<Value, ReadAloudError>>, ReadAloudError> {
        let provider = self.provider_view()?;
        let reply = reply_at(events, &request.message_id, request.seq).ok_or_else(ReadAloudError::not_found)?;
        let text = speech_text(&reply.markdown);
        let planned = segment_speech(&text, self.rule())
            .iter()
            .any(|segment| segment.start == request.start && segment.end == request.end);
        if !planned {
            return Err(ReadAloudError::stale("The range is not a segment of this message", "range-mismatch"));
        }
        if !provider.voices.contains(&request.voice) {
            return Err(ReadAloudError::stale(
                "The provider does not offer the voice of this plan",
                "voice-not-offered",
            ));
        }
        let units: Vec<u16> = text.encode_utf16().collect();
        Ok(self.speak(String::from_utf16_lossy(&units[request.start..request.end]), request.voice.clone()))
    }

    /// Speak the Host's sample sentence in one voice, so a listener can choose between voices.
    pub(crate) fn sample(
        &self,
        request: &SampleRequest,
    ) -> Result<BoxStream<'static, Result<Value, ReadAloudError>>, ReadAloudError> {
        self.provider_view()?;
        Ok(self.speak(sample_text(&request.language).to_owned(), request.voice.clone()))
    }

    /// One synthesis as frames of whole PCM samples; a text over the provider's limit or a voice it does not offer
    /// fails before any request.
    fn speak(&self, text: String, voice: String) -> BoxStream<'static, Result<Value, ReadAloudError>> {
        let frame_bytes = (SAMPLE_RATE * FRAME_MS / 1000) as usize * SAMPLE_BYTES;
        let length = text.encode_utf16().count();
        if length > MAX_CHARACTERS {
            let reason = format!(
                "Speech synthesis provider {} accepts at most {MAX_CHARACTERS} characters, got {length}",
                self.provider.provider_id
            );
            return futures::stream::once(async move { Err(ReadAloudError::synthesis(reason, None)) }).boxed();
        }
        if !VOICES.contains(&voice.as_str()) {
            let reason = format!("Speech synthesis provider {} offers no voice {voice}", self.provider.provider_id);
            return futures::stream::once(async move { Err(ReadAloudError::synthesis(reason, None)) }).boxed();
        }
        let audio = self.synthesizer.synthesize(text, voice);
        pcm_frames(audio, frame_bytes)
            .map(|frame| {
                frame
                    .map(|bytes| json!({ "pcm": base64::engine::general_purpose::STANDARD.encode(bytes) }))
                    .map_err(ReadAloudError::of_speech)
            })
            .boxed()
    }
}

/// Re-cut a PCM byte stream whose chunks split anywhere into frames that each decode on their own: frames of
/// `frame_bytes`, then one shorter frame of whole samples; a final odd byte is dropped.
fn pcm_frames(
    audio: BoxStream<'static, Result<bytes::Bytes, SpeechError>>,
    frame_bytes: usize,
) -> impl Stream<Item = Result<Vec<u8>, SpeechError>> + Send + 'static {
    async_stream::stream! {
        let mut audio = audio;
        let mut pending: Vec<u8> = Vec::new();
        while let Some(chunk) = audio.next().await {
            match chunk {
                Ok(chunk) => {
                    pending.extend_from_slice(&chunk);
                    let whole = pending.len() / frame_bytes * frame_bytes;
                    for frame in pending[..whole].chunks(frame_bytes) {
                        yield Ok(frame.to_vec());
                    }
                    pending.drain(..whole);
                }
                Err(error) => { yield Err(error); return; }
            }
        }
        let whole = pending.len() - pending.len() % 2;
        if whole > 0 {
            yield Ok(pending[..whole].to_vec());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use bytes::Bytes;

    use super::*;

    /// A synthesizer that records each request and answers from a script; it never reaches a network.
    struct Fake {
        calls: Mutex<Vec<(String, String)>>,
        availability: Mutex<Availability>,
        chunks: Vec<Result<Bytes, SpeechError>>,
    }

    impl Fake {
        fn new(chunks: Vec<Result<Bytes, SpeechError>>) -> Arc<Self> {
            Arc::new(Self { calls: Mutex::default(), availability: Mutex::new(Availability::SignInRequired), chunks })
        }

        fn calls(&self) -> Vec<(String, String)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Synthesizer for Fake {
        fn inspect(&self) -> futures::future::BoxFuture<'static, Availability> {
            let availability = self.availability.lock().unwrap().clone();
            Box::pin(async move { availability })
        }

        fn synthesize(&self, text: String, voice: String) -> BoxStream<'static, Result<Bytes, SpeechError>> {
            self.calls.lock().unwrap().push((text, voice));
            futures::stream::iter(self.chunks.clone()).boxed()
        }
    }

    fn profile(patch: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut bundles = crate::plugin_inventory::PROFILE_BUNDLES.to_vec();
        bundles.push(BUNDLE);
        std::fs::write(
            dir.path().join("package.json"),
            json!({"name": "dsh-profile-web", "private": true, "dsh": {"profile": {"bundles": bundles}}}).to_string(),
        )
        .unwrap();
        std::fs::write(dir.path().join("cordis.patch.yml"), patch).unwrap();
        dir
    }

    fn service(dir: &Path, fake: Arc<Fake>) -> Arc<ReadAloud> {
        let (pacing, provider) = of_profile(dir).unwrap().expect("bundle selected");
        let voice = VoicePreference::open(dir).unwrap().expect("text-to-speech row");
        ReadAloud::new(fake, voice, pacing, provider)
    }

    fn reply(seq: u64, id: &str, text: &str) -> EventEnvelope {
        serde_json::from_value(json!({
            "type": "assistant/message",
            "seq": seq,
            "time": 0,
            "data": {"turn": 1, "step": 1, "message": {"id": id, "role": "assistant", "source": "model",
                "content": [{"type": "thinking", "thinking": "hidden"}, {"type": "text", "text": text}]}},
        }))
        .unwrap()
    }

    fn target(message: &str) -> ReadingTarget {
        ReadingTarget { session_id: "s".into(), message_id: message.into() }
    }

    #[test]
    fn the_bundle_rows_configure_pacing_only_while_selected() {
        let off = tempfile::tempdir().unwrap();
        std::fs::write(
            off.path().join("package.json"),
            json!({"name": "dsh-profile-web", "dsh": {"profile": {"bundles": crate::plugin_inventory::PROFILE_BUNDLES}}})
                .to_string(),
        )
        .unwrap();
        assert_eq!(of_profile(off.path()), Ok(None));

        let defaults = profile("[]\n");
        assert_eq!(of_profile(defaults.path()), Ok(Some((Pacing::default(), ProviderOptions::default()))));

        let tuned = profile(
            "- id: read-aloud\n  config:\n    segmentSeconds: 10\n- id: text-to-speech-deepseek\n  config:\n    idleTimeoutMs: 500\n",
        );
        let (pacing, provider) = of_profile(tuned.path()).unwrap().unwrap();
        assert_eq!(pacing, Pacing { segment_seconds: 10.0, dispatch_below_seconds: 15.0 });
        assert_eq!(provider.idle, Duration::from_millis(500));

        let invalid = profile("- id: read-aloud\n  config:\n    segmentSeconds: 1\n");
        assert!(of_profile(invalid.path()).is_err());
    }

    #[tokio::test]
    async fn status_follows_credentials_and_the_saved_voice() {
        let dir = profile("[]\n");
        let fake = Fake::new(vec![]);
        let read_aloud = service(dir.path(), fake.clone());
        let mut follow = Box::pin(read_aloud.follow());
        let first = follow.next().await.unwrap();
        assert_eq!(
            first,
            json!({"state": "sign-in-required", "synthesis": {"voices": ["stella", "tide"], "voice": "stella", "sampleRate": 24000}})
        );

        *fake.availability.lock().unwrap() = Availability::Ready;
        read_aloud.refresh().await;
        assert_eq!(follow.next().await.unwrap()["state"], "ready");

        read_aloud.configure("tide").await.unwrap();
        assert_eq!(follow.next().await.unwrap()["synthesis"]["voice"], "tide");
        let saved = std::fs::read_to_string(dir.path().join("cordis.patch.yml")).unwrap();
        assert!(saved.contains("voice: tide"), "{saved}");
        assert_eq!(VoicePreference::open(dir.path()).unwrap().unwrap().current().voice.as_deref(), Some("tide"));

        let unknown = read_aloud.configure("nobody").await.unwrap_err();
        assert_eq!(unknown.code, "gateway/internal");

        *fake.availability.lock().unwrap() = Availability::Failed("broken".into());
        read_aloud.refresh().await;
        assert_eq!(follow.next().await.unwrap()["state"], "unavailable");
        read_aloud.close();
        assert!(follow.next().await.is_none());
        assert!(fake.calls().is_empty(), "status never synthesizes");
    }

    #[tokio::test]
    async fn another_default_provider_leaves_read_aloud_unavailable() {
        let dir = profile("- id: text-to-speech\n  config:\n    defaultProvider: elsewhere\n");
        let read_aloud = service(dir.path(), Fake::new(vec![]));
        assert_eq!(read_aloud.status(), Status { state: "unavailable", synthesis: None });
        let error = read_aloud.plan(&[reply(3, "m", "Hi.")], &target("m")).unwrap_err();
        assert_eq!(error.details["code"], "service-unavailable");
    }

    #[tokio::test]
    async fn planning_reads_the_stored_reply_and_sends_no_text() {
        let dir = profile("[]\n");
        let fake = Fake::new(vec![]);
        let read_aloud = service(dir.path(), fake.clone());
        let events = [reply(3, "old", "Old."), reply(7, "m", "**Hello** there. `code` stays out.")];
        let plan = read_aloud.plan(&events, &target("m")).unwrap();
        assert_eq!(plan.seq, 7);
        assert_eq!(plan.voice, "stella");
        assert_eq!(plan.sample_rate, 24_000);
        assert_eq!(plan.dispatch_below_ms, 15_000.0);
        assert_eq!(
            plan.segments,
            segment_speech(&speech_text("**Hello** there. `code` stays out."), read_aloud.rule())
        );
        assert_eq!(read_aloud.plan(&events, &target("missing")).unwrap_err().code, "readAloud/message-not-found");
        assert!(fake.calls().is_empty());
    }

    #[tokio::test]
    async fn only_a_planned_segment_in_an_offered_voice_is_spoken() {
        let dir = profile("[]\n");
        let fake = Fake::new(vec![
            Ok(Bytes::from(vec![1u8; 3])),
            Ok(Bytes::from(vec![2u8; 9600])),
            Ok(Bytes::from(vec![3u8; 402])),
        ]);
        let read_aloud = service(dir.path(), fake.clone());
        let events = [reply(7, "m", "First sentence here. Second one.")];
        let plan = read_aloud.plan(&events, &target("m")).unwrap();
        let segment = plan.segments[0];
        let request = |start, end, voice: &str, seq| SegmentRequest {
            session_id: "s".into(),
            message_id: "m".into(),
            seq,
            voice: voice.into(),
            start,
            end,
        };

        let shifted =
            read_aloud.synthesize(&events, &request(segment.start, segment.end + 1, "stella", 7)).err().unwrap();
        assert_eq!(shifted.code, "readAloud/stale-plan");
        assert_eq!(shifted.details["reason"], "range-mismatch");
        let voice = read_aloud.synthesize(&events, &request(segment.start, segment.end, "nobody", 7)).err().unwrap();
        assert_eq!(voice.details["reason"], "voice-not-offered");
        let moved = read_aloud.synthesize(&events, &request(segment.start, segment.end, "stella", 8)).err().unwrap();
        assert_eq!(moved.code, "readAloud/message-not-found");
        assert!(fake.calls().is_empty(), "a rejected request bills nothing");

        let frames: Vec<Value> = read_aloud
            .synthesize(&events, &request(segment.start, segment.end, "tide", 7))
            .unwrap()
            .map(|frame| frame.unwrap())
            .collect()
            .await;
        let decoded: Vec<Vec<u8>> = frames
            .iter()
            .map(|frame| base64::engine::general_purpose::STANDARD.decode(frame["pcm"].as_str().unwrap()).unwrap())
            .collect();
        assert_eq!(decoded.iter().map(Vec::len).collect::<Vec<_>>(), [9600, 404]);
        assert_eq!(decoded.concat()[..], [vec![1u8; 3], vec![2u8; 9600], vec![3u8; 401]].concat()[..]);
        let units: Vec<u16> = speech_text("First sentence here. Second one.").encode_utf16().collect();
        assert_eq!(
            fake.calls(),
            [(String::from_utf16(&units[segment.start..segment.end]).unwrap(), "tide".to_owned())]
        );
    }

    #[tokio::test]
    async fn a_provider_failure_keeps_its_code_and_earlier_audio() {
        let dir = profile("[]\n");
        let fake = Fake::new(vec![
            Ok(Bytes::from(vec![5u8; 9600])),
            Err(SpeechError::new(FailureCode::RateLimited, "Cloud synthesis failed: HTTP 429")),
        ]);
        let read_aloud = service(dir.path(), fake.clone());
        let items: Vec<_> = read_aloud
            .sample(&SampleRequest { voice: "stella".into(), language: "ja".into() })
            .unwrap()
            .collect()
            .await;
        assert!(items[0].is_ok());
        let error = items[1].clone().unwrap_err();
        assert_eq!(error.code, "readAloud/synthesis-failed");
        assert_eq!(error.details, json!({"reason": "Cloud synthesis failed: HTTP 429", "code": "rate-limited"}));
        assert_eq!(fake.calls(), [("こんにちは、読み上げの試聴です。".to_owned(), "stella".to_owned())]);
        assert_eq!(sample_text("de"), FALLBACK_SAMPLE);
    }
}
