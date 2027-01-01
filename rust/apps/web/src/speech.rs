//! Host side of the experimental `speech` Remote namespace for the Rust web host.
//!
//! The namespace is served only while the profile selects the voice-input
//! bundle, matching the oracle where the `speech/*` endpoints exist only with
//! the bundle's plugins. `prepare` downloads and verifies the pinned sherpa-onnx
//! runtime, speech model, and Silero VAD in a background task, publishing byte
//! progress through the catalog. `transcribe` validates the recording as the
//! oracle does, then runs the model on a blocking thread.
//!
//! The model is Qwen3-ASR-0.6B; `DSH_SPEECH_MODEL=sensevoice` switches back to
//! SenseVoice-Small. The provider id and data root keep their SenseVoice names
//! so saved settings and the installed runtime carry over.
//!
//! Tiny ASR is the second choice: about 40 MB for a language instead of 1 GB,
//! and it recognizes while the user speaks (`hear`). One model is in memory at
//! a time; loading the other one releases it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dsh_experimental_api_speech_to_text::units::u071a::{
    ControllerTranscript, decode_canonical_base64, validate_wave_header,
};
use dsh_experimental_client_ui_voice_input::units::u077a::types::{
    SpeechCatalog, SpeechPreparationPhase, SpeechPreparationState, SpeechProviderId,
    SpeechProviderLocation, SpeechProviderView, SpeechSelection, SpeechSelectionMode, SpeechSelectionPatch,
    SpeechSetupEstimate, StreamedSpeech, StreamedWords, TranscriptionRequest,
};
use dsh_experimental_speech_to_text_sensevoice::assets::{self, DownloadProgress};
use dsh_experimental_speech_to_text_sensevoice::engine::{EngineSettings, SenseVoiceEngine};
use dsh_experimental_speech_to_text_sensevoice::units::u077b::{SenseVoiceConfig, SpeechModel};
use dsh_experimental_speech_to_text_tinyasr::engine::TinyEngine;
use dsh_experimental_speech_to_text_tinyasr::live::{LiveStream, Piece};
use dsh_experimental_speech_to_text_tinyasr::{assets as tiny, packs};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Bundle whose profile selection enables the speech namespace.
pub const VOICE_INPUT_BUNDLE: &str = "@deepseek-ai/dsh-experimental-voice-input-bundle";
/// Data root directory under the DSH home, matching the TypeScript `dshHomePath`.
pub const SPEECH_DATA_ROOT: &[&str] = &["speech-to-text", "sensevoice"];
const AUTO: &str = "auto";
const MAX_AUDIO_BYTES: usize = 4 * 1024 * 1024;
const MAX_DURATION_SECONDS: f64 = 120.0;
const LANGUAGES: [&str; 6] = ["auto", "zh", "en", "yue", "ja", "ko"];
/// Id, name and data root of the second recognizer.
pub const TINY: &str = "tinyasr-local";
const TINY_NAME: &str = "Tiny ASR";
const TINY_DATA_ROOT: &[&str] = &["speech-to-text", "tinyasr"];
/// What it holds in memory for one group of languages.
const TINY_MEMORY_BYTES: u64 = 200_000_000;
/// Dictations heard at the same time.
const MAX_STREAMS: usize = 8;
/// The chosen recognizer and language, kept in the data root.
const CHOICE_FILE: &str = "choice.json";
/// Minimum byte step between published download progress updates.
const PROGRESS_STEP_BYTES: u64 = 1024 * 1024;

/// Wire error code and message of a failed speech call.
#[derive(Debug)]
pub struct SpeechFailure {
    pub code: &'static str,
    pub message: String,
}

fn transcription_failed(message: impl Into<String>) -> SpeechFailure {
    SpeechFailure { code: "speech/transcription-failed", message: message.into() }
}

/// What the user chose. `None` leaves the recognizer to the Host.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Choice {
    provider_id: Option<String>,
    language: String,
}

/// Where Tiny ASR keeps its files and downloads them from, and the languages
/// that automatic recognition chooses between.
#[derive(Clone, Debug)]
pub struct TinyConfig {
    root: PathBuf,
    origin: String,
    languages: Vec<String>,
}

impl TinyConfig {
    /// The languages the user reads, as the system lists them, or else English:
    /// telling a few apart is more reliable than all.
    pub fn new(root: PathBuf, origin: &str, preferred: impl IntoIterator<Item = String>) -> Self {
        let mut languages: Vec<String> = Vec::new();
        for (_, code) in preferred.into_iter().filter_map(|language| tiny::recognizer_of(&language)) {
            if languages.len() < 4 && !languages.iter().any(|known| known == code) {
                languages.push(code.to_owned());
            }
        }
        if languages.is_empty() {
            languages.push("en".into());
        }
        Self { root, origin: origin.trim_end_matches('/').to_owned(), languages }
    }

    /// The languages to hear when `language` is chosen.
    fn heard(&self, language: &str) -> Vec<String> {
        if language == AUTO { self.languages.clone() } else { vec![language.to_owned()] }
    }

    fn installed(&self, language: &str) -> bool {
        self.heard(language).iter().all(|language| tiny::installed(&self.root, language))
    }
}

#[derive(Clone)]
enum Engine {
    Qwen(Arc<SenseVoiceEngine>),
    Tiny(Arc<TinyEngine>),
}

fn locked<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Mutable speech state shared by the `speech/*` handlers.
pub struct SpeechHost {
    // One source of truth for reads, subscriptions and preparation updates.
    catalog: watch::Sender<SpeechCatalog>,
    config: SenseVoiceConfig,
    tiny: TinyConfig,
    /// The one model in memory.
    engine: Mutex<Option<Engine>>,
    /// The preparation under way for each recognizer.
    jobs: Mutex<HashMap<String, JoinHandle<()>>>,
    /// Dictations that Tiny ASR hears as they go on.
    streams: Mutex<HashMap<String, Arc<LiveStream>>>,
    /// Transcriptions in flight; the engine is only released at zero.
    pending: AtomicUsize,
    /// Timer that releases the engine after `idle_timeout_ms` without use.
    idle: Mutex<Option<JoinHandle<()>>>,
}

impl SpeechHost {
    /// Start with the saved choice, or in automatic mode. A recognizer is in
    /// standby when its files are installed, otherwise unprepared.
    ///
    /// `config.data_root` names the directory that stores the managed runtime and models.
    pub fn new(config: SenseVoiceConfig, tiny: TinyConfig) -> Self {
        let mut catalog = build_catalog(&config, &tiny);
        if let Some(choice) = saved_choice(&config)
            && hears(&catalog, &choice.language)
        {
            catalog.selection.language = choice.language;
            if let Some(view) = choice.provider_id.and_then(|id| catalog.providers.iter().find(|view| view.id.0 == id)) {
                catalog.selection.provider_id = view.id.clone();
                catalog.selection.mode = SpeechSelectionMode::Explicit;
            }
        }
        // Oracle `inspect()`: installed files start in standby, loaded on first prepare.
        catalog.providers[0].preparation = at_rest(assets::installed(&config));
        catalog.providers[1].preparation = at_rest(tiny.installed(&catalog.selection.language));
        resolve(&mut catalog);
        Self {
            catalog: watch::channel(catalog).0,
            config,
            tiny,
            engine: Mutex::new(None),
            jobs: Mutex::default(),
            streams: Mutex::default(),
            pending: AtomicUsize::new(0),
            idle: Mutex::new(None),
        }
    }

    /// Oracle idle reclamation: once nothing has used the loaded engine for
    /// `idle_timeout_ms`, release it and return to `standby`; the next
    /// transcription loads it again. Zero keeps the engine loaded.
    fn arm_idle_release(self: &Arc<Self>) {
        let mut idle = locked(&self.idle);
        if let Some(timer) = idle.take() {
            timer.abort();
        }
        if self.config.idle_timeout_ms == 0 {
            return;
        }
        let after = Duration::from_millis(self.config.idle_timeout_ms);
        let host = Arc::downgrade(self);
        *idle = Some(tokio::spawn(async move {
            tokio::time::sleep(after).await;
            if let Some(host) = host.upgrade() {
                host.release_idle_engine();
            }
        }));
    }

    fn cancel_idle_release(&self) {
        if let Some(timer) = locked(&self.idle).take() {
            timer.abort();
        }
    }

    fn release_idle_engine(&self) {
        if self.pending.load(Ordering::SeqCst) != 0 {
            return;
        }
        let released = locked(&self.engine).take();
        if let Some(engine) = released {
            self.rest(&engine);
        }
    }

    /// The recognizer of a released engine is in standby. One that is being
    /// prepared again says so itself.
    fn rest(&self, engine: &Engine) {
        let provider = self.owner(engine).to_owned();
        self.update(|catalog| {
            if let Some(view) = view_mut(catalog, &provider).filter(|view| !view.preparation.is_preparing()) {
                view.preparation = at_rest(true);
            }
        });
    }

    fn owner(&self, engine: &Engine) -> &str {
        match engine {
            Engine::Qwen(_) => &self.config.provider_id,
            Engine::Tiny(_) => TINY,
        }
    }

    /// Put `engine` in memory, in the place of the one before.
    fn keep(&self, engine: Engine) {
        let provider = self.owner(&engine).to_owned();
        let before = locked(&self.engine).replace(engine);
        if let Some(before) = before.filter(|before| self.owner(before) != provider) {
            self.rest(&before);
        }
    }

    /// Receiver that yields each new catalog; the current value is delivered first.
    pub fn follow(&self) -> watch::Receiver<SpeechCatalog> {
        self.catalog.subscribe()
    }

    /// A detached snapshot never prepares the provider or opens a recording.
    pub fn snapshot(&self) -> SpeechCatalog {
        self.catalog.borrow().clone()
    }

    fn set_preparation(&self, provider: &str, preparation: SpeechPreparationState) {
        self.update(|catalog| {
            if let Some(view) = view_mut(catalog, provider) {
                view.preparation = preparation;
            }
        });
    }

    /// Change the catalog, then what the automatic choice stands for.
    fn update(&self, change: impl FnOnce(&mut SpeechCatalog)) {
        self.catalog.send_if_modified(|catalog| {
            let before = catalog.clone();
            change(catalog);
            resolve(catalog);
            *catalog != before
        });
    }

    fn validate_language(&self, language: &str) -> Result<(), SpeechFailure> {
        if !hears(&self.catalog.borrow(), language) {
            return Err(transcription_failed("Unsupported speech language"));
        }
        Ok(())
    }

    /// Validate the entire patch before publishing. Apply just its fields under
    /// the watch lock so concurrent preference and readiness changes compose.
    /// Both recognizers are local; `auto` never opts into cloud.
    pub fn configure(&self, patch: SpeechSelectionPatch) -> Result<(), SpeechFailure> {
        let chosen = match patch.provider_id {
            None => None,
            Some(provider) if provider.0 == AUTO => Some(None),
            Some(provider) => {
                self.validate_provider(&provider.0)?;
                Some(Some(provider))
            }
        };
        if let Some(language) = &patch.language {
            self.validate_language(language)?;
        }
        self.update(|catalog| {
            match chosen {
                None => {}
                Some(None) => catalog.selection.mode = SpeechSelectionMode::Auto,
                Some(Some(provider)) => {
                    catalog.selection.mode = SpeechSelectionMode::Explicit;
                    catalog.selection.provider_id = provider;
                }
            }
            if let Some(language) = patch.language {
                catalog.selection.language = language;
            }
            // Tiny ASR has files of its own for each group of languages.
            let view = &mut catalog.providers[1];
            if !view.preparation.is_preparing() {
                view.preparation = self.tiny_state(&catalog.selection.language);
            }
        });
        self.save_choice();
        Ok(())
    }

    fn tiny_state(&self, language: &str) -> SpeechPreparationState {
        let installed = self.tiny.installed(language);
        if installed && matches!(&*locked(&self.engine), Some(Engine::Tiny(_))) {
            return SpeechPreparationState::simple(SpeechPreparationPhase::Ready);
        }
        at_rest(installed)
    }

    fn save_choice(&self) {
        let selection = self.catalog.borrow().selection.clone();
        let explicit = selection.mode == SpeechSelectionMode::Explicit;
        let choice = Choice { provider_id: explicit.then_some(selection.provider_id.0), language: selection.language };
        let root = Path::new(&self.config.data_root);
        let saved = std::fs::create_dir_all(root).and_then(|()| {
            std::fs::write(root.join(CHOICE_FILE), serde_json::to_vec(&choice).unwrap_or_default())
        });
        if let Err(error) = saved {
            tracing::warn!("the speech choice was not saved: {error}");
        }
    }

    /// Start or join provider-owned preparation.
    ///
    /// `provider_id` is the exact registered provider identity; an unknown id is
    /// refused rather than silently preparing the selected provider.
    /// `download_source` is the task-local origin the client chose for this
    /// pass; omission keeps the provider's configured origins.
    ///
    /// # Errors
    /// Fails when the provider or the task-local source is not advertised.
    pub fn prepare(
        self: &Arc<Self>,
        provider_id: &str,
        download_source: Option<String>,
    ) -> Result<(), SpeechFailure> {
        self.validate_provider(provider_id)?;
        let sources = self.catalog.borrow().providers.iter().find(|view| view.id.0 == provider_id)
            .and_then(|view| view.download_sources.clone()).unwrap_or_default();
        if download_source.as_ref().is_some_and(|source| !sources.contains(source)) {
            return Err(transcription_failed("Speech download source is unavailable"));
        }
        let language = self.catalog.borrow().selection.language.clone();
        let loaded = self.engine_ready(provider_id).is_some();
        if loaded && (provider_id != TINY || self.tiny.installed(&language)) {
            return Ok(());
        }
        let mut jobs = locked(&self.jobs);
        if jobs.get(provider_id).is_some_and(|handle| !handle.is_finished()) {
            return Ok(());
        }
        let host = Arc::clone(self);
        let job = if provider_id == TINY {
            let origin = download_source.unwrap_or_else(|| self.tiny.origin.clone());
            tokio::spawn(async move { host.run_tiny_preparation(&origin, &language).await })
        } else {
            let config = match download_source.as_deref() {
                Some(source) => with_download_source(&self.config, source),
                None => self.config.clone(),
            };
            tokio::spawn(async move { host.run_preparation(config).await })
        };
        jobs.insert(provider_id.to_owned(), job);
        Ok(())
    }

    /// Abort provider-owned preparation and return to `unprepared` when no engine is loaded.
    ///
    /// # Errors
    /// Fails when `provider_id` is not this provider.
    pub fn cancel_preparation(&self, provider_id: &str) -> Result<(), SpeechFailure> {
        self.validate_provider(provider_id)?;
        if let Some(handle) = locked(&self.jobs).remove(provider_id) {
            handle.abort();
        }
        if provider_id == TINY {
            let language = self.catalog.borrow().selection.language.clone();
            self.set_preparation(TINY, self.tiny_state(&language));
        } else if self.engine_ready(provider_id).is_none() {
            self.set_preparation(provider_id, SpeechPreparationState::simple(SpeechPreparationPhase::Unprepared));
        }
        Ok(())
    }

    /// Refuse a provider id this host does not own.
    fn validate_provider(&self, provider_id: &str) -> Result<(), SpeechFailure> {
        if provider_id != AUTO && self.catalog.borrow().providers.iter().any(|view| view.id.0 == provider_id) {
            Ok(())
        } else {
            Err(transcription_failed(format!(
                "Unknown speech provider {provider_id}"
            )))
        }
    }

    fn phase(&self, provider_id: &str) -> Option<SpeechPreparationPhase> {
        let catalog = self.catalog.borrow();
        catalog.providers.iter().find(|view| view.id.0 == provider_id).map(|view| view.preparation.phase)
    }

    fn engine_settings(&self) -> EngineSettings {
        EngineSettings {
            threads: self.config.threads,
            segment_seconds: self.config.segment_seconds as f32,
            vad_threshold: self.config.vad_threshold as f32,
            min_speech_seconds: self.config.min_speech_seconds as f32,
            min_silence_seconds: self.config.min_silence_seconds as f32,
            vad_onset_padding_seconds: self.config.vad_onset_padding_seconds as f32,
        }
    }

    /// Load the engine from already-installed files without downloading; the
    /// provider stays in standby, as the oracle's on-demand worker does.
    async fn load_installed(&self) -> Result<Arc<SenseVoiceEngine>, SpeechFailure> {
        let files = assets::ensure_files(&self.config, &|_: DownloadProgress| {})
            .await
            .map_err(|error| transcription_failed(error.to_string()))?;
        let settings = self.engine_settings();
        let engine = tokio::task::spawn_blocking(move || SenseVoiceEngine::load(&files, settings))
            .await
            .map_err(|join| transcription_failed(join.to_string()))?
            .map_err(|error| transcription_failed(error.to_string()))?;
        let engine = Arc::new(engine);
        self.keep(Engine::Qwen(Arc::clone(&engine)));
        Ok(engine)
    }

    fn engine_ready(&self, provider_id: &str) -> Option<Engine> {
        locked(&self.engine).clone().filter(|engine| self.owner(engine) == provider_id)
    }

    /// Tiny ASR for `languages`, whose files must be installed.
    async fn tiny_engine(&self, languages: &[String]) -> Result<Arc<TinyEngine>, SpeechFailure> {
        if !languages.iter().all(|language| tiny::installed(&self.tiny.root, language)) {
            return Err(transcription_failed(
                "Local speech recognition is not prepared; prepare the provider first",
            ));
        }
        if let Some(Engine::Tiny(engine)) = self.engine_ready(TINY) {
            return Ok(engine);
        }
        let (root, first) = (self.tiny.root.clone(), languages.first().cloned().unwrap_or_default());
        let engine = tokio::task::spawn_blocking(move || TinyEngine::load(&root, &first))
            .await
            .map_err(|join| transcription_failed(join.to_string()))?
            .map_err(|error| transcription_failed(error.to_string()))?;
        let engine = Arc::new(engine);
        self.keep(Engine::Tiny(Arc::clone(&engine)));
        Ok(engine)
    }

    /// Progress of a download as preparation states of `provider_id`.
    fn reporter(self: &Arc<Self>, provider_id: &str, started_at: u64) -> impl Fn(DownloadProgress) + Send + Sync + 'static {
        let (host, provider) = (Arc::clone(self), provider_id.to_owned());
        let last_published = AtomicU64::new(0);
        move |progress: DownloadProgress| {
            let previous = last_published.load(Ordering::Relaxed);
            let finished = progress.total_bytes.is_some_and(|total| progress.completed_bytes >= total);
            // A file after the first one starts below the last figure.
            let next = progress.completed_bytes < previous;
            if !finished && !next && progress.completed_bytes - previous < PROGRESS_STEP_BYTES {
                return;
            }
            last_published.store(progress.completed_bytes, Ordering::Relaxed);
            host.set_preparation(&provider, SpeechPreparationState {
                phase: SpeechPreparationPhase::Downloading,
                resource: Some(progress.resource),
                completed_bytes: Some(progress.completed_bytes),
                total_bytes: progress.total_bytes,
                started_at: Some(started_at),
                ..SpeechPreparationState::default()
            });
        }
    }

    async fn run_tiny_preparation(self: Arc<Self>, origin: &str, language: &str) {
        let started_at = now_millis();
        self.set_preparation(TINY, SpeechPreparationState::timed(SpeechPreparationPhase::Checking, started_at));
        let languages = self.tiny.heard(language);
        let report = self.reporter(TINY, started_at);
        for language in &languages {
            if let Err(error) = tiny::ensure(&self.tiny.root, origin, language, &report).await {
                return self.fail_preparation(TINY, error.to_string());
            }
        }
        self.set_preparation(TINY, SpeechPreparationState::timed(SpeechPreparationPhase::Loading, started_at));
        if let Err(error) = self.tiny_engine(&languages).await {
            return self.fail_preparation(TINY, error.message);
        }
        // Another language may have been chosen meanwhile.
        let chosen = self.catalog.borrow().selection.language.clone();
        self.set_preparation(TINY, self.tiny_state(&chosen));
        if self.pending.load(Ordering::SeqCst) == 0 {
            self.arm_idle_release();
        }
    }

    async fn run_preparation(self: Arc<Self>, config: SenseVoiceConfig) {
        let provider = self.config.provider_id.clone();
        let started_at = now_millis();
        self.set_preparation(&provider, SpeechPreparationState::timed(SpeechPreparationPhase::Checking, started_at));
        let report = self.reporter(&provider, started_at);
        let files = match assets::ensure_files(&config, &report).await {
            Ok(files) => files,
            Err(error) => return self.fail_preparation(&provider, error.to_string()),
        };
        self.set_preparation(&provider, SpeechPreparationState::timed(SpeechPreparationPhase::Loading, started_at));
        let settings = self.engine_settings();
        match tokio::task::spawn_blocking(move || SenseVoiceEngine::load(&files, settings)).await {
            Ok(Ok(engine)) => {
                self.keep(Engine::Qwen(Arc::new(engine)));
                self.set_preparation(&provider, SpeechPreparationState::simple(SpeechPreparationPhase::Ready));
                if self.pending.load(Ordering::SeqCst) == 0 {
                    self.arm_idle_release();
                }
            }
            Ok(Err(error)) => self.fail_preparation(&provider, error.to_string()),
            Err(join) => self.fail_preparation(&provider, join.to_string()),
        }
    }

    fn fail_preparation(&self, provider: &str, message: String) {
        self.set_preparation(provider, SpeechPreparationState::failed(message, None));
    }

    /// Validate the recording exactly as the oracle controller, then run the
    /// recognizer on a blocking thread.
    ///
    /// # Errors
    /// `speech/invalid-audio` for encoding or size failures; `speech/transcription-failed`
    /// for WAV, language, unprepared-engine, or inference failures.
    pub async fn transcribe(
        self: &Arc<Self>,
        request: &TranscriptionRequest,
    ) -> Result<ControllerTranscript, SpeechFailure> {
        self.in_use(self.transcribe_now(request)).await
    }

    /// The next piece of a dictation that goes on. Only Tiny ASR hears one, and
    /// its words come back as the user speaks.
    ///
    /// # Errors
    /// As [`Self::transcribe`]; also when the Host does not have the stream any
    /// more, and the client starts another one with the audio it still holds.
    pub async fn hear(self: &Arc<Self>, request: &StreamedSpeech) -> Result<StreamedWords, SpeechFailure> {
        self.in_use(self.hear_now(request)).await
    }

    /// Run `work` with the engine held in memory.
    async fn in_use<T>(self: &Arc<Self>, work: impl Future<Output = T>) -> T {
        self.cancel_idle_release();
        self.pending.fetch_add(1, Ordering::SeqCst);
        let result = work.await;
        if self.pending.fetch_sub(1, Ordering::SeqCst) == 1 && locked(&self.engine).is_some() {
            self.arm_idle_release();
        }
        result
    }

    async fn hear_now(&self, request: &StreamedSpeech) -> Result<StreamedWords, SpeechFailure> {
        // The end of a recording may bring no new audio.
        let samples = if request.audio_base64.is_empty() { Vec::new() } else { recording(&request.audio_base64)?.0 };
        if request.provider_id.0 != TINY {
            return Err(transcription_failed("This recognizer does not hear a dictation as it goes on"));
        }
        self.validate_language(&request.language)?;
        let known = locked(&self.streams).get(&request.stream).cloned();
        let stream = match known {
            Some(stream) => stream,
            None if request.start == request.from => {
                let languages = self.tiny.heard(&request.language);
                let engine = self.tiny_engine(&languages).await?;
                let mut streams = locked(&self.streams);
                streams.retain(|_, stream| !stream.ended());
                if streams.len() >= MAX_STREAMS {
                    return Err(transcription_failed("Too many dictations at the same time"));
                }
                let stream = LiveStream::start(engine, languages, request.from)
                    .map_err(|error| transcription_failed(error.to_string()))?;
                let stream = Arc::new(stream);
                streams.insert(request.stream.clone(), Arc::clone(&stream));
                stream
            }
            None => return Err(transcription_failed("The dictation is not heard any more")),
        };
        let piece = Piece { start: request.start, samples, seen: request.seen, last: request.last };
        let heard = stream.hear(piece).await;
        if request.last || heard.is_err() {
            locked(&self.streams).remove(&request.stream);
        }
        let heard = heard.map_err(|error| transcription_failed(error.to_string()))?;
        Ok(StreamedWords { settled: heard.settled, count: heard.count, open: heard.open, from: heard.from })
    }

    async fn transcribe_now(&self, request: &TranscriptionRequest) -> Result<ControllerTranscript, SpeechFailure> {
        let (samples, audio_seconds) = recording(&request.audio_base64)?;
        // Resolve both fields from a single snapshot before loading anything.
        // `auto` is a preference, never a valid pinned provider in a recording.
        let selection = self.catalog.borrow().selection.clone();
        let provider = request.provider_id.as_ref().unwrap_or(&selection.provider_id);
        self.validate_provider(&provider.0)?;
        let language = request.language.clone().unwrap_or(selection.language);
        self.validate_language(&language)?;
        if provider.0 == TINY {
            let languages = self.tiny.heard(&language);
            let engine = self.tiny_engine(&languages).await?;
            return timed(audio_seconds, move || {
                engine.transcribe(&samples, &languages).map_err(|error| error.to_string())
            })
            .await;
        }
        // The settings say that it detects a language it does not know by name.
        let language = if LANGUAGES.contains(&&*language) { language } else { AUTO.into() };
        let engine = match self.engine_ready(&provider.0) {
            Some(Engine::Qwen(engine)) => engine,
            // Oracle `execute()`: installed files in standby start the recognizer on demand.
            _ if self.phase(&provider.0) == Some(SpeechPreparationPhase::Standby) => self.load_installed().await?,
            _ => {
                return Err(transcription_failed(
                    "Local speech recognition is not prepared; prepare the provider first",
                ));
            }
        };
        timed(audio_seconds, move || engine.transcribe(&samples, &language).map_err(|error| error.to_string())).await
    }
}

/// Samples and length of an encoded recording.
fn recording(audio_base64: &str) -> Result<(Vec<f32>, f64), SpeechFailure> {
    if audio_base64.len() > MAX_AUDIO_BYTES.div_ceil(3) * 4 {
        return Err(SpeechFailure {
            code: "speech/invalid-audio",
            message: "Audio is invalid or exceeds the configured byte limit".into(),
        });
    }
    let audio = match decode_canonical_base64(audio_base64) {
        Ok(audio) if audio.len() <= MAX_AUDIO_BYTES => audio,
        Ok(_) => return Err(transcription_failed("Audio exceeds the configured byte limit")),
        Err(reason) => return Err(transcription_failed(reason)),
    };
    validate_wave_header(&audio, MAX_DURATION_SECONDS).map_err(transcription_failed)?;
    dsh_experimental_speech_to_text_sensevoice::units::u077b::pcm16_samples_from_canonical_wave(&audio, MAX_AUDIO_BYTES)
        .map_err(|error| transcription_failed(error.0))
}

/// Recognize on a blocking thread and measure how long it takes.
async fn timed(
    audio_seconds: f64,
    recognize: impl FnOnce() -> Result<String, String> + Send + 'static,
) -> Result<ControllerTranscript, SpeechFailure> {
    let started = Instant::now();
    let text = tokio::task::spawn_blocking(recognize)
        .await
        .map_err(|join| transcription_failed(join.to_string()))?
        .map_err(transcription_failed)?;
    Ok(ControllerTranscript { text, audio_seconds, inference_seconds: started.elapsed().as_secs_f64() })
}

fn at_rest(installed: bool) -> SpeechPreparationState {
    SpeechPreparationState::simple(if installed {
        SpeechPreparationPhase::Standby
    } else {
        SpeechPreparationPhase::Unprepared
    })
}

fn view_mut<'a>(catalog: &'a mut SpeechCatalog, provider: &str) -> Option<&'a mut SpeechProviderView> {
    catalog.providers.iter_mut().find(|view| view.id.0 == provider)
}

fn takes(view: &SpeechProviderView, language: &str) -> bool {
    view.languages.iter().any(|known| known == language)
}

/// Whether any recognizer takes `language`.
fn hears(catalog: &SpeechCatalog, language: &str) -> bool {
    catalog.providers.iter().any(|view| takes(view, language))
}

/// What the automatic choice stands for: the first recognizer that is ready and
/// takes the language, or else one that is ready, or is being prepared.
fn resolve(catalog: &mut SpeechCatalog) {
    if catalog.selection.mode != SpeechSelectionMode::Auto {
        return;
    }
    let (providers, language) = (&catalog.providers, &catalog.selection.language);
    let ready = |view: &&SpeechProviderView| view.preparation.is_ready_or_standby();
    let chosen = providers
        .iter()
        .find(|view| ready(view) && takes(view, language))
        .or_else(|| providers.iter().find(ready))
        .or_else(|| providers.iter().find(|view| view.preparation.is_preparing()))
        .or_else(|| providers.iter().find(|view| takes(view, language)))
        .or(providers.first())
        .map(|view| view.id.clone());
    if let Some(id) = chosen {
        catalog.selection.provider_id = id;
    }
}

fn saved_choice(config: &SenseVoiceConfig) -> Option<Choice> {
    serde_json::from_slice(&std::fs::read(Path::new(&config.data_root).join(CHOICE_FILE)).ok()?).ok()
}

/// Tiny ASR's files in the DSH home. `DSH_TINYASR_ORIGIN` names a mirror of
/// Hugging Face.
pub fn tiny_config(state_root: &Path) -> TinyConfig {
    let root = TINY_DATA_ROOT.iter().fold(state_root.to_path_buf(), |path, part| path.join(part));
    let mirror = std::env::var("DSH_TINYASR_ORIGIN").ok().filter(|origin| !origin.trim().is_empty());
    TinyConfig::new(root, mirror.as_deref().unwrap_or(tiny::ORIGIN).trim(), sys_locale::get_locales())
}

/// Speech configuration rooted at the DSH home's `speech-to-text/sensevoice`
/// directory. A profile mirror takes precedence over environment overrides.
/// Each replacement must serve the same pinned file.
pub fn sensevoice_config(state_root: &Path, profile_dir: &Path) -> Result<SenseVoiceConfig, String> {
    sensevoice_config_for(state_root, profile_dir, SpeechModel::from_env())
}

pub(crate) fn sensevoice_config_for(
    state_root: &Path,
    profile_dir: &Path,
    model: SpeechModel,
) -> Result<SenseVoiceConfig, String> {
    let data_root = SPEECH_DATA_ROOT
        .iter()
        .fold(state_root.to_path_buf(), |path, part| path.join(part));
    let mut config = SenseVoiceConfig::new(data_root.display().to_string()).with_model(model);
    let override_url = |name: &str, target: &mut String| {
        if let Ok(url) = std::env::var(name) {
            if !url.trim().is_empty() {
                *target = url.trim().to_owned();
            }
        }
    };
    override_url("DSH_SENSEVOICE_NATIVE_LIBRARY_URL", &mut config.native_library_url);
    override_url("DSH_SENSEVOICE_VAD_MODEL_URL", &mut config.vad_model_url);
    // A model archive override names one model's archive, so it applies only to
    // that model: the profile's `modelArchiveUrl` and the SenseVoice variable
    // serve SenseVoice, and Qwen3-ASR has its own variable.
    match model {
        SpeechModel::SenseVoice => {
            override_url("DSH_SENSEVOICE_MODEL_ARCHIVE_URL", &mut config.model_archive_url);
            if let Some(url) = crate::plugin_inventory::sensevoice_model_archive_url(profile_dir)? {
                config.model_archive_url = url;
            }
        }
        SpeechModel::Qwen3Asr => override_url("DSH_QWEN3_ASR_MODEL_ARCHIVE_URL", &mut config.model_archive_url),
    }
    config.validate().map_err(|error| format!("SenseVoice configuration: {error}"))?;
    Ok(config)
}

fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// One preparation pass with the task-local download origin applied to the
/// assets a mirror carries (the model archive and the VAD model). The pinned
/// native library URL is release-pinned, so it keeps its own origin.
fn with_download_source(config: &SenseVoiceConfig, source: &str) -> SenseVoiceConfig {
    let mut config = config.clone();
    config.model_archive_url = with_origin(&config.model_archive_url, source);
    config.vad_model_url = with_origin(&config.vad_model_url, source);
    config
}

/// Replace a URL's scheme and authority, keeping its path and query.
fn with_origin(url: &str, origin: &str) -> String {
    let origin = origin.trim_end_matches('/');
    let Some(scheme) = url.find("://") else {
        return url.to_owned();
    };
    let authority_start = scheme + 3;
    match url[authority_start..].find('/') {
        Some(path) => format!("{origin}{}", &url[authority_start + path..]),
        None => origin.to_owned(),
    }
}

/// Both recognizers, unprepared, with the automatic choice.
fn build_catalog(config: &SenseVoiceConfig, tiny: &TinyConfig) -> SpeechCatalog {
    let sources = config.download_sources();
    SpeechCatalog {
        providers: vec![
            SpeechProviderView {
                id: SpeechProviderId::from(config.provider_id.clone()),
                name: config.display_name(),
                location: SpeechProviderLocation::HostLocal,
                languages: LANGUAGES.map(str::to_owned).to_vec(),
                streams: false,
                // Oracle sensevoice `setupEstimate`: one size for disk and memory.
                setup_estimate: Some({
                    let bytes = config.estimated_model_bytes();
                    SpeechSetupEstimate {
                        recommended_disk_bytes: bytes,
                        expected_memory_bytes: bytes,
                        minimum_minutes: 1,
                        maximum_minutes: 10,
                    }
                }),
                download_sources: (!sources.is_empty()).then_some(sources),
                preparation: SpeechPreparationState::default(),
            },
            SpeechProviderView {
                id: TINY.into(),
                name: TINY_NAME.into(),
                location: SpeechProviderLocation::HostLocal,
                languages: [AUTO].iter().chain(packs::LANGUAGES).map(|code| (*code).to_owned()).collect(),
                streams: true,
                setup_estimate: Some(SpeechSetupEstimate {
                    // Download and unpacked files, rounded up to a tenth of a GB.
                    recommended_disk_bytes: (tiny::download_bytes(&tiny.languages) * 2).next_multiple_of(100_000_000),
                    expected_memory_bytes: TINY_MEMORY_BYTES,
                    minimum_minutes: 1,
                    maximum_minutes: 2,
                }),
                download_sources: Some(vec![tiny.origin.clone()]),
                preparation: SpeechPreparationState::default(),
            },
        ],
        selection: SpeechSelection {
            mode: SpeechSelectionMode::Auto,
            provider_id: SpeechProviderId::from(config.provider_id.clone()),
            language: AUTO.into(),
        },
        max_audio_bytes: MAX_AUDIO_BYTES,
        max_duration_seconds: MAX_DURATION_SECONDS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A task-local origin replaces scheme and authority but keeps the path.
    #[test]
    fn a_download_source_rewrites_only_the_origin() {
        assert_eq!(
            with_origin("https://huggingface.co/org/model.tar.bz2", "https://hf-mirror.com"),
            "https://hf-mirror.com/org/model.tar.bz2"
        );
        assert_eq!(
            with_origin("https://huggingface.co/a/b?x=1", "https://hf-mirror.com/"),
            "https://hf-mirror.com/a/b?x=1"
        );
        assert_eq!(with_origin("not-a-url", "https://hf-mirror.com"), "not-a-url");
    }

    /// The mirror applies to the assets it carries; the pinned native library
    /// keeps its release origin.
    #[test]
    fn a_download_source_keeps_the_pinned_native_library() {
        let mut config = SenseVoiceConfig::new("/tmp/dsh-speech-test");
        config.native_library_url = "https://github.com/r/onnx.tar.bz2".to_owned();
        config.model_archive_url = "https://huggingface.co/models/sensevoice.tar.bz2".to_owned();
        config.vad_model_url = "https://huggingface.co/models/vad.onnx".to_owned();
        let mirror = with_download_source(&config, "https://hf-mirror.com");
        assert_eq!(
            mirror.native_library_url,
            "https://github.com/r/onnx.tar.bz2"
        );
        assert_eq!(
            mirror.model_archive_url,
            "https://hf-mirror.com/models/sensevoice.tar.bz2"
        );
        assert_eq!(
            mirror.vad_model_url,
            "https://hf-mirror.com/models/vad.onnx"
        );
    }

    fn fixture() -> (tempfile::TempDir, Arc<SpeechHost>) {
        let dir = tempfile::tempdir().unwrap();
        let host = host_in(dir.path());
        (dir, host)
    }

    /// A host over the files in `dir`, on a Mac set to English and French.
    fn host_in(dir: &Path) -> Arc<SpeechHost> {
        let config = SenseVoiceConfig::new(dir.join("qwen").display().to_string());
        let languages = ["en-IN", "fr-FR", "tlh"].map(str::to_owned);
        Arc::new(SpeechHost::new(config, TinyConfig::new(dir.join("tiny"), tiny::ORIGIN, languages)))
    }

    /// Put an empty file where each of Tiny ASR's files for `language` belongs.
    fn install_tiny(dir: &Path, language: &str) {
        for pack in [&packs::VOICE, &packs::LANGUAGE, tiny::recognizer_of(language).unwrap().0] {
            let folder = dir.join("tiny").join(&packs::REVISION[..12]);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(pack.file), b"").unwrap();
        }
    }

    fn choose(host: &SpeechHost, provider: Option<&str>, language: Option<&str>) {
        host.configure(SpeechSelectionPatch { provider_id: provider.map(Into::into), language: language.map(Into::into) })
            .unwrap();
    }

    #[test]
    fn automatic_choice_keeps_the_first_recognizer_that_is_ready() {
        let (dir, host) = fixture();
        let (qwen, standby) = ("sensevoice-local", SpeechPreparationState::simple(SpeechPreparationPhase::Standby));
        let chosen = |host: &SpeechHost| host.snapshot().selection.provider_id.0;
        assert_eq!(chosen(&host), qwen);
        install_tiny(dir.path(), "en");
        assert_eq!(chosen(&host_in(dir.path())), qwen, "French is missing");
        install_tiny(dir.path(), "fr");
        let host = host_in(dir.path());
        assert_eq!(chosen(&host), TINY, "the only one that is ready");
        host.set_preparation(qwen, standby);
        assert_eq!(chosen(&host), qwen, "both are ready");
        choose(&host, None, Some("fr"));
        assert_eq!(chosen(&host), TINY, "only Tiny ASR takes French by name");
        choose(&host, None, Some("it"));
        assert_eq!(chosen(&host), qwen, "the files for Italian are missing");
    }

    #[test]
    fn the_choice_is_kept_for_the_next_start() {
        let (dir, host) = fixture();
        install_tiny(dir.path(), "en");
        choose(&host, Some(TINY), Some("en"));
        assert_eq!(host.snapshot().providers[1].preparation.phase, SpeechPreparationPhase::Standby);
        let next = host_in(dir.path()).snapshot();
        assert_eq!(next.selection, host.snapshot().selection);
        assert_eq!((next.selection.mode, next.selection.provider_id.0.as_str()), (SpeechSelectionMode::Explicit, TINY));
        choose(&host, None, Some("hu"));
        assert_eq!(host.snapshot().providers[1].preparation.phase, SpeechPreparationPhase::Unprepared);
        choose(&host, Some("auto"), None);
        let next = host_in(dir.path()).snapshot();
        assert_eq!((next.selection.mode, next.selection.language.as_str()), (SpeechSelectionMode::Auto, "hu"));
        std::fs::write(dir.path().join("qwen").join(CHOICE_FILE), b"{\"providerId\":\"gone\",\"language\":\"en\"}").unwrap();
        assert_eq!(host_in(dir.path()).snapshot().selection.mode, SpeechSelectionMode::Auto);
    }

    #[test]
    fn automatic_language_stands_for_a_few_languages_of_the_system() {
        let tiny = |languages: &[&str]| TinyConfig::new("".into(), "", languages.iter().map(|code| (*code).to_owned()));
        assert_eq!(tiny(&["en-IN", "en-GB", "pt-BR", "tlh"]).heard(AUTO), ["en", "pt"]);
        assert_eq!(tiny(&[]).heard(AUTO), ["en"]);
        assert_eq!(tiny(&["de", "fr", "it", "es", "pl"]).heard(AUTO).len(), 4);
        assert_eq!(tiny(&["de"]).heard("zh-Hant"), ["zh-Hant"]);
    }

    fn piece(stream: &str, from: usize, start: usize) -> StreamedSpeech {
        StreamedSpeech {
            stream: stream.into(), from, start, seen: 0, last: false,
            audio_base64: String::new(), provider_id: TINY.into(), language: "en".into(),
        }
    }

    #[tokio::test]
    async fn only_a_prepared_tiny_asr_hears_a_dictation_from_its_beginning() {
        let (_dir, host) = fixture();
        let refused = async |request: StreamedSpeech| host.hear(&request).await.expect_err("refused").message;
        assert!(refused(piece("a", 0, 0)).await.contains("not prepared"));
        assert!(refused(piece("a", 0, 4800)).await.contains("not heard any more"));
        assert!(refused(StreamedSpeech { provider_id: "sensevoice-local".into(), ..piece("a", 0, 0) }).await.contains("as it goes on"));
        assert!(refused(StreamedSpeech { language: "xx".into(), ..piece("a", 0, 0) }).await.contains("Unsupported"));
        assert!(locked(&host.streams).is_empty() && host.pending.load(Ordering::SeqCst) == 0);
    }

    /// `DSH_TINYASR_ROOT` names a data root that DSH downloaded the English
    /// files to, and `DSH_TINYASR_WAVES` recordings with `:` between them.
    #[tokio::test]
    #[ignore = "needs the downloaded files and recordings"]
    async fn a_dictation_is_heard_as_it_goes_on_and_the_model_is_released() {
        use dsh_experimental_api_speech_to_text::units::u071a::encode_base64;
        let dir = tempfile::tempdir().unwrap();
        let root = PathBuf::from(std::env::var("DSH_TINYASR_ROOT").expect("DSH_TINYASR_ROOT"));
        let mut config = SenseVoiceConfig::new(dir.path().display().to_string());
        config.idle_timeout_ms = 400;
        let host = Arc::new(SpeechHost::new(config, TinyConfig::new(root, tiny::ORIGIN, ["en".to_owned()])));
        choose(&host, Some(TINY), None);
        let phase = || host.phase(TINY).unwrap();
        assert_eq!(phase(), SpeechPreparationPhase::Standby);
        let wave = std::env::var("DSH_TINYASR_WAVES").expect("DSH_TINYASR_WAVES").split(':').next().unwrap().to_owned();
        let bytes = std::fs::read(wave).unwrap();
        let samples = &bytes[bytes.windows(4).position(|name| name == b"data").unwrap() + 8..];
        let encoded = |samples: &[u8]| {
            let mut wave = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data\x02\0\0\0".to_vec();
            wave[4..8].copy_from_slice(&(samples.len() as u32 + 36).to_le_bytes());
            wave[40..44].copy_from_slice(&(samples.len() as u32).to_le_bytes());
            wave.extend_from_slice(samples);
            encode_base64(&wave)
        };
        let request = TranscriptionRequest {
            audio_base64: encoded(samples), provider_id: Some(TINY.into()), language: Some(AUTO.into()),
        };
        let whole = host.transcribe(&request).await.unwrap().text;
        let (mut said, mut seen) = (String::new(), 0);
        let pieces: Vec<&[u8]> = samples.chunks(9600).collect();
        for (index, samples) in pieces.iter().enumerate() {
            let last = index + 1 == pieces.len();
            let words = host
                .hear(&StreamedSpeech { seen, last, audio_base64: encoded(samples), language: AUTO.into(), ..piece("a", 0, index * 4800) })
                .await
                .unwrap();
            said = format!("{said} {}", words.settled).trim().to_owned();
            seen = words.count;
        }
        println!("whole {whole}\nlive  {said}");
        let letters = |text: &str| text.to_lowercase().replace(|ch: char| !ch.is_alphanumeric(), "");
        assert_eq!(letters(&whole), letters(&said));
        assert!(locked(&host.streams).is_empty() && phase() == SpeechPreparationPhase::Standby);
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert!(locked(&host.engine).is_none(), "released after its idle time");
        host.prepare(TINY, None).unwrap();
        while phase() != SpeechPreparationPhase::Ready {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(locked(&host.engine).is_some());
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert!(locked(&host.engine).is_none() && phase() == SpeechPreparationPhase::Standby);
    }

    #[test]
    fn only_the_owned_provider_id_is_accepted() {
        let (_dir, host) = fixture();
        assert!(host.validate_provider("sensevoice-local").is_ok());
        let error = host.validate_provider("other-provider").expect_err("unknown id");
        assert_eq!(error.message, "Unknown speech provider other-provider");
    }

    #[test]
    fn speech_follow_refreshes_mode_and_keeps_the_resolved_local_id() {
        let (_dir, host) = fixture();
        let mut watch = host.follow();
        let initial = watch.borrow_and_update().clone();
        assert_eq!(initial.selection.mode, SpeechSelectionMode::Auto);
        assert_eq!(initial.selection.provider_id.0, "sensevoice-local");
        assert_eq!(initial.providers.iter().map(|view| (view.id.0.as_str(), view.streams)).collect::<Vec<_>>(), [("sensevoice-local", false), (TINY, true)]);
        assert!(initial.providers.iter().all(|view| view.location == SpeechProviderLocation::HostLocal));
        host.configure(SpeechSelectionPatch {
            provider_id: Some("sensevoice-local".into()),
            language: Some("ja".into()),
        }).unwrap();
        assert!(watch.has_changed().unwrap());
        let explicit = watch.borrow_and_update().clone();
        assert_eq!(explicit.selection.mode, SpeechSelectionMode::Explicit);
        assert_eq!(explicit.selection.language, "ja");
        assert_eq!(explicit, host.snapshot());
        assert_eq!(*host.follow().borrow(), explicit);
        host.set_preparation("sensevoice-local", SpeechPreparationState::simple(SpeechPreparationPhase::Checking));
        host.configure(SpeechSelectionPatch { provider_id: Some("auto".into()), language: None }).unwrap();
        let latest = watch.borrow_and_update().clone();
        assert_eq!(latest.selection.mode, SpeechSelectionMode::Auto);
        assert_eq!(latest.selection.provider_id, initial.selection.provider_id);
        assert_eq!(latest.selection.language, "ja");
        assert_eq!(latest.providers[0].preparation.phase, SpeechPreparationPhase::Checking);
        assert_eq!(host.snapshot(), latest);
    }

    #[test]
    fn speech_invalid_choices_do_not_publish_partial_changes_or_start_preparation() {
        let (_dir, host) = fixture();
        let watch = host.follow();
        let before = host.snapshot();
        for (provider, language) in [("deepseek-asr", "en"), ("sensevoice-local", "unknown")] {
            assert!(host.configure(SpeechSelectionPatch {
                provider_id: Some(provider.into()), language: Some(language.into()),
            }).is_err());
        }
        for id in ["auto", "other-provider", "deepseek-asr"] {
            assert!(host.prepare(id, None).is_err());
            assert!(host.cancel_preparation(id).is_err());
        }
        assert!(host.prepare("sensevoice-local", Some("https://invalid.example".into())).is_err());
        assert!(!watch.has_changed().unwrap());
        assert_eq!(host.snapshot(), before);
        assert!(host.prepare(TINY, Some("https://invalid.example".into())).is_err());
        assert!(locked(&host.jobs).is_empty());
    }

    #[tokio::test]
    async fn speech_transcribe_refuses_unregistered_pins_before_model_access() {
        use dsh_experimental_api_speech_to_text::units::u071a::encode_base64;
        let (_dir, host) = fixture();
        // One silent PCM16 sample; no microphone, engine, model or network.
        let wave = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data\x02\0\0\0\0\0";
        for (id, language, message) in [
            ("deepseek-asr", "en", "Unknown speech provider deepseek-asr"),
            ("auto", "en", "Unknown speech provider auto"),
            ("sensevoice-local", "xx", "Unsupported speech language"),
        ] {
            let request = TranscriptionRequest {
                audio_base64: encode_base64(wave), provider_id: Some(id.into()), language: Some(language.into()),
            };
            let error = host.transcribe(&request).await.err().expect("invalid recording choice");
            assert_eq!(error.code, "speech/transcription-failed");
            assert_eq!(error.message, message);
        }
        assert!(locked(&host.engine).is_none());
        assert_eq!(host.pending.load(Ordering::SeqCst), 0);
    }
}
