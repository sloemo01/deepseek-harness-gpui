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

use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dsh_experimental_api_speech_to_text::units::u071a::{
    ControllerTranscript, decode_canonical_base64, validate_wave_header,
};
use dsh_experimental_client_ui_voice_input::units::u077a::types::{
    SpeechCatalog, SpeechPreparationPhase, SpeechPreparationState, SpeechProviderId,
    SpeechProviderLocation, SpeechProviderView, SpeechSelection, SpeechSelectionMode, SpeechSelectionPatch,
    SpeechSetupEstimate, TranscriptionRequest,
};
use dsh_experimental_speech_to_text_sensevoice::assets::{self, DownloadProgress};
use dsh_experimental_speech_to_text_sensevoice::engine::{EngineSettings, SenseVoiceEngine};
use dsh_experimental_speech_to_text_sensevoice::units::u077b::{SenseVoiceConfig, SpeechModel};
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

/// Mutable speech state shared by the `speech/*` handlers.
pub struct SpeechHost {
    // One source of truth for reads, subscriptions and preparation updates.
    catalog: watch::Sender<SpeechCatalog>,
    config: SenseVoiceConfig,
    engine: Mutex<Option<Arc<SenseVoiceEngine>>>,
    job: Mutex<Option<JoinHandle<()>>>,
    /// Transcriptions in flight; the engine is only released at zero.
    pending: AtomicUsize,
    /// Timer that releases the engine after `idle_timeout_ms` without use.
    idle: Mutex<Option<JoinHandle<()>>>,
}

impl SpeechHost {
    /// Start in automatic mode with the local recognizer in standby when its
    /// files are installed, otherwise unprepared. Preferences live for this host.
    ///
    /// `config.data_root` names the directory that stores the managed runtime and models.
    pub fn new(config: SenseVoiceConfig) -> Self {
        let selection = SpeechSelection {
            mode: SpeechSelectionMode::Auto,
            provider_id: SpeechProviderId::from(config.provider_id.clone()),
            language: AUTO.into(),
        };
        // Oracle `inspect()`: installed files start in standby, loaded on first prepare.
        let preparation = SpeechPreparationState::simple(if assets::installed(&config) {
            SpeechPreparationPhase::Standby
        } else {
            SpeechPreparationPhase::Unprepared
        });
        let (catalog, _) = watch::channel(build_catalog(&config, &selection, &preparation));
        Self {
            catalog,
            config,
            engine: Mutex::new(None),
            job: Mutex::new(None),
            pending: AtomicUsize::new(0),
            idle: Mutex::new(None),
        }
    }

    /// Oracle idle reclamation: once nothing has used the loaded engine for
    /// `idle_timeout_ms`, release it and return to `standby`; the next
    /// transcription loads it again. Zero keeps the engine loaded.
    fn arm_idle_release(self: &Arc<Self>) {
        let mut idle = self.idle.lock().unwrap_or_else(|poison| poison.into_inner());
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
        if let Some(timer) = self.idle.lock().unwrap_or_else(|poison| poison.into_inner()).take() {
            timer.abort();
        }
    }

    fn release_idle_engine(&self) {
        if self.pending.load(Ordering::SeqCst) != 0 {
            return;
        }
        let released = self.engine.lock().unwrap_or_else(|poison| poison.into_inner()).take();
        if released.is_some() {
            self.set_preparation(SpeechPreparationState::simple(SpeechPreparationPhase::Standby));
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

    fn set_preparation(&self, preparation: SpeechPreparationState) {
        self.catalog.send_modify(|catalog| catalog.providers[0].preparation = preparation);
    }

    fn validate_language(&self, language: &str) -> Result<(), SpeechFailure> {
        if !LANGUAGES.contains(&language) {
            return Err(transcription_failed("Unsupported speech language"));
        }
        Ok(())
    }

    /// Validate the entire patch before publishing. Apply just its fields under
    /// the watch lock so concurrent preference and readiness changes compose.
    /// This host has one registered recognizer; `auto` never opts into cloud.
    pub fn configure(&self, patch: SpeechSelectionPatch) -> Result<(), SpeechFailure> {
        let mode = match patch.provider_id {
            None => None,
            Some(provider) if provider.0 == AUTO => Some(SpeechSelectionMode::Auto),
            Some(provider) => {
                self.validate_provider(&provider.0)?;
                Some(SpeechSelectionMode::Explicit)
            }
        };
        if let Some(language) = &patch.language {
            self.validate_language(language)?;
        }
        self.catalog.send_if_modified(|catalog| {
            let selection = &mut catalog.selection;
            let before = selection.clone();
            if let Some(mode) = mode {
                selection.mode = mode;
                selection.provider_id = catalog.providers[0].id.clone();
            }
            if let Some(language) = patch.language {
                selection.language = language;
            }
            *selection != before
        });
        Ok(())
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
        if download_source.as_ref().is_some_and(|source| !self.config.download_sources().contains(source)) {
            return Err(transcription_failed("Speech download source is unavailable"));
        }
        if self.engine_ready().is_some() {
            return Ok(());
        }
        let mut job = self.job.lock().unwrap_or_else(|poison| poison.into_inner());
        if job.as_ref().is_some_and(|handle| !handle.is_finished()) {
            return Ok(());
        }
        let config = match download_source.as_deref() {
            Some(source) => with_download_source(&self.config, source),
            None => self.config.clone(),
        };
        let host = Arc::clone(self);
        *job = Some(tokio::spawn(async move { host.run_preparation(config).await }));
        Ok(())
    }

    /// Abort provider-owned preparation and return to `unprepared` when no engine is loaded.
    ///
    /// # Errors
    /// Fails when `provider_id` is not this provider.
    pub fn cancel_preparation(&self, provider_id: &str) -> Result<(), SpeechFailure> {
        self.validate_provider(provider_id)?;
        if let Some(handle) = self.job.lock().unwrap_or_else(|poison| poison.into_inner()).take() {
            handle.abort();
        }
        if self.engine_ready().is_none() {
            self.set_preparation(SpeechPreparationState::simple(SpeechPreparationPhase::Unprepared));
        }
        Ok(())
    }

    /// Refuse a provider id this host does not own.
    fn validate_provider(&self, provider_id: &str) -> Result<(), SpeechFailure> {
        if provider_id != AUTO && provider_id == self.config.provider_id {
            Ok(())
        } else {
            Err(transcription_failed(format!(
                "Unknown speech provider {provider_id}"
            )))
        }
    }

    fn phase(&self) -> SpeechPreparationPhase {
        self.catalog.borrow().providers[0].preparation.phase.clone()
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
        *self.engine.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(Arc::clone(&engine));
        Ok(engine)
    }

    fn engine_ready(&self) -> Option<Arc<SenseVoiceEngine>> {
        self.engine.lock().unwrap_or_else(|poison| poison.into_inner()).clone()
    }

    async fn run_preparation(self: Arc<Self>, config: SenseVoiceConfig) {
        let started_at = now_millis();
        self.set_preparation(SpeechPreparationState {
            phase: SpeechPreparationPhase::Checking,
            started_at: Some(started_at),
            ..SpeechPreparationState::default()
        });
        let last_published = AtomicU64::new(0);
        let progress_host = Arc::clone(&self);
        let report = move |progress: DownloadProgress| {
            let previous = last_published.load(Ordering::Relaxed);
            let finished = progress.total_bytes.is_some_and(|total| progress.completed_bytes >= total);
            if !finished && progress.completed_bytes.saturating_sub(previous) < PROGRESS_STEP_BYTES {
                return;
            }
            last_published.store(progress.completed_bytes, Ordering::Relaxed);
            progress_host.set_preparation(SpeechPreparationState {
                phase: SpeechPreparationPhase::Downloading,
                resource: Some(progress.resource),
                completed_bytes: Some(progress.completed_bytes),
                total_bytes: progress.total_bytes,
                started_at: Some(started_at),
                ..SpeechPreparationState::default()
            });
        };
        let files = match assets::ensure_files(&config, &report).await {
            Ok(files) => files,
            Err(error) => return self.fail_preparation(error.to_string()),
        };
        self.set_preparation(SpeechPreparationState {
            phase: SpeechPreparationPhase::Loading,
            started_at: Some(started_at),
            ..SpeechPreparationState::default()
        });
        let settings = self.engine_settings();
        match tokio::task::spawn_blocking(move || SenseVoiceEngine::load(&files, settings)).await {
            Ok(Ok(engine)) => {
                *self.engine.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(Arc::new(engine));
                self.set_preparation(SpeechPreparationState::simple(SpeechPreparationPhase::Ready));
                if self.pending.load(Ordering::SeqCst) == 0 {
                    self.arm_idle_release();
                }
            }
            Ok(Err(error)) => self.fail_preparation(error.to_string()),
            Err(join) => self.fail_preparation(join.to_string()),
        }
    }

    fn fail_preparation(&self, message: String) {
        self.set_preparation(SpeechPreparationState {
            phase: SpeechPreparationPhase::Failed,
            message: Some(message),
            ..SpeechPreparationState::default()
        });
    }

    /// Validate the recording exactly as the oracle controller, then run SenseVoice
    /// on a blocking thread.
    ///
    /// # Errors
    /// `speech/invalid-audio` for encoding or size failures; `speech/transcription-failed`
    /// for WAV, language, unprepared-engine, or inference failures.
    pub async fn transcribe(
        self: &Arc<Self>,
        request: &TranscriptionRequest,
    ) -> Result<ControllerTranscript, SpeechFailure> {
        self.cancel_idle_release();
        self.pending.fetch_add(1, Ordering::SeqCst);
        let result = self.transcribe_now(request).await;
        if self.pending.fetch_sub(1, Ordering::SeqCst) == 1 && self.engine_ready().is_some() {
            self.arm_idle_release();
        }
        result
    }

    async fn transcribe_now(&self, request: &TranscriptionRequest) -> Result<ControllerTranscript, SpeechFailure> {
        if request.audio_base64.len() > MAX_AUDIO_BYTES.div_ceil(3) * 4 {
            return Err(SpeechFailure {
                code: "speech/invalid-audio",
                message: "Audio is invalid or exceeds the configured byte limit".into(),
            });
        }
        let audio = match decode_canonical_base64(&request.audio_base64) {
            Ok(audio) if audio.len() <= MAX_AUDIO_BYTES => audio,
            Ok(_) => return Err(transcription_failed("Audio exceeds the configured byte limit")),
            Err(reason) => return Err(transcription_failed(reason)),
        };
        validate_wave_header(&audio, MAX_DURATION_SECONDS).map_err(transcription_failed)?;
        // Resolve both fields from a single snapshot before loading anything.
        // `auto` is a preference, never a valid pinned provider in a recording.
        let selection = self.catalog.borrow().selection.clone();
        let provider = request.provider_id.as_ref().unwrap_or(&selection.provider_id);
        self.validate_provider(&provider.0)?;
        let language = request.language.clone().unwrap_or(selection.language);
        self.validate_language(&language)?;
        let (samples, audio_seconds) = dsh_experimental_speech_to_text_sensevoice::units::u077b::pcm16_samples_from_canonical_wave(
            &audio,
            MAX_AUDIO_BYTES,
        )
        .map_err(|error| transcription_failed(error.0))?;
        let engine = match self.engine_ready() {
            Some(engine) => engine,
            // Oracle `execute()`: installed files in standby start the recognizer on demand.
            None if self.phase() == SpeechPreparationPhase::Standby => self.load_installed().await?,
            None => {
                return Err(transcription_failed(
                    "Local speech recognition is not prepared; prepare the provider first",
                ));
            }
        };
        let (text, inference_seconds) = tokio::task::spawn_blocking(move || {
            let started = Instant::now();
            engine
                .transcribe(&samples, &language)
                .map(|text| (text, started.elapsed().as_secs_f64()))
        })
        .await
        .map_err(|join| transcription_failed(join.to_string()))?
        .map_err(|error| transcription_failed(error.to_string()))?;
        Ok(ControllerTranscript { text, audio_seconds, inference_seconds })
    }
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

fn build_catalog(config: &SenseVoiceConfig, selection: &SpeechSelection, preparation: &SpeechPreparationState) -> SpeechCatalog {
    let sources = config.download_sources();
    SpeechCatalog {
        providers: vec![SpeechProviderView {
            id: SpeechProviderId::from(config.provider_id.clone()),
            name: config.display_name(),
            location: SpeechProviderLocation::HostLocal,
            languages: LANGUAGES.map(str::to_owned).to_vec(),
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
            preparation: preparation.clone(),
        }],
        selection: selection.clone(),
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
        let config = SenseVoiceConfig::new(dir.path().display().to_string());
        (dir, Arc::new(SpeechHost::new(config)))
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
        assert_eq!(initial.providers.len(), 1);
        assert_eq!(initial.providers[0].location, SpeechProviderLocation::HostLocal);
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
        host.set_preparation(SpeechPreparationState::simple(SpeechPreparationPhase::Checking));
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
        assert!(host.job.lock().unwrap().is_none());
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
        assert!(host.engine_ready().is_none());
        assert_eq!(host.pending.load(Ordering::SeqCst), 0);
    }
}
