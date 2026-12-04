//! Host side of the experimental `speech` Remote namespace for the Rust web host.
//!
//! The namespace is served only while the profile selects the voice-input
//! bundle, matching the oracle where the `speech/*` endpoints exist only with
//! the bundle's plugins. `prepare` downloads and verifies the pinned sherpa-onnx
//! runtime, SenseVoice model, and Silero VAD in a background task, publishing
//! byte progress through the catalog. `transcribe` validates the recording as
//! the oracle does, then runs SenseVoice on a blocking thread.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use dsh_experimental_api_speech_to_text::units::u071a::{
    ControllerTranscript, decode_canonical_base64, validate_wave_header,
};
use dsh_experimental_client_ui_voice_input::units::u077a::types::{
    SpeechCatalog, SpeechPreparationPhase, SpeechPreparationState, SpeechProviderId,
    SpeechProviderLocation, SpeechProviderView, SpeechSelection, SpeechSelectionPatch,
    SpeechSetupEstimate, TranscriptionRequest,
};
use dsh_experimental_speech_to_text_sensevoice::assets::{self, DownloadProgress};
use dsh_experimental_speech_to_text_sensevoice::engine::{EngineSettings, SenseVoiceEngine};
use dsh_experimental_speech_to_text_sensevoice::units::u077b::{SenseVoiceConfig, SenseVoicePrecision};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Bundle whose profile selection enables the speech namespace.
pub const VOICE_INPUT_BUNDLE: &str = "@deepseek-ai/dsh-experimental-voice-input-bundle";
/// Data root directory under the DSH home, matching the TypeScript `dshHomePath`.
pub const SPEECH_DATA_ROOT: &[&str] = &["speech-to-text", "sensevoice"];
const PROVIDER_ID: &str = "sensevoice-local";
const MAX_AUDIO_BYTES: usize = 4 * 1024 * 1024;
const MAX_DURATION_SECONDS: f64 = 120.0;
const LANGUAGES: [&str; 6] = ["auto", "zh", "en", "yue", "ja", "ko"];
/// Minimum byte step between published download progress updates.
const PROGRESS_STEP_BYTES: u64 = 1024 * 1024;

/// Wire error code and message of a failed speech call.
pub struct SpeechFailure {
    pub code: &'static str,
    pub message: String,
}

fn transcription_failed(message: impl Into<String>) -> SpeechFailure {
    SpeechFailure { code: "speech/transcription-failed", message: message.into() }
}

/// Mutable speech state shared by the `speech/*` handlers.
pub struct SpeechHost {
    state: Mutex<(SpeechSelection, SpeechPreparationState)>,
    catalog: watch::Sender<SpeechCatalog>,
    config: SenseVoiceConfig,
    engine: Mutex<Option<Arc<SenseVoiceEngine>>>,
    job: Mutex<Option<JoinHandle<()>>>,
}

impl SpeechHost {
    /// Create the host with the SenseVoice provider in standby when its files are
    /// installed, otherwise unprepared, and `auto` language.
    ///
    /// `config.data_root` names the directory that stores the managed runtime and models.
    pub fn new(config: SenseVoiceConfig) -> Self {
        let selection = SpeechSelection {
            provider_id: SpeechProviderId::from(PROVIDER_ID),
            language: "auto".into(),
        };
        // Oracle `inspect()`: installed files start in standby, loaded on first prepare.
        let preparation = SpeechPreparationState::simple(if assets::installed(&config) {
            SpeechPreparationPhase::Standby
        } else {
            SpeechPreparationPhase::Unprepared
        });
        let (catalog, _) = watch::channel(build_catalog(&config, &selection, &preparation));
        Self {
            state: Mutex::new((selection, preparation)),
            catalog,
            config,
            engine: Mutex::new(None),
            job: Mutex::new(None),
        }
    }

    /// Receiver that yields each new catalog; the current value is delivered first.
    pub fn follow(&self) -> watch::Receiver<SpeechCatalog> {
        self.catalog.subscribe()
    }

    fn publish(&self) {
        let state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
        self.catalog.send_replace(build_catalog(&self.config, &state.0, &state.1));
    }

    fn set_preparation(&self, preparation: SpeechPreparationState) {
        {
            let mut state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
            state.1 = preparation;
        }
        self.publish();
    }

    /// Apply a partial selection update.
    pub fn configure(&self, patch: SpeechSelectionPatch) -> Result<(), SpeechFailure> {
        {
            let mut state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
            if let Some(provider) = patch.provider_id {
                if provider.0 != PROVIDER_ID {
                    return Err(transcription_failed(format!("Unknown speech provider {}", provider.0)));
                }
                state.0.provider_id = provider;
            }
            if let Some(language) = patch.language {
                state.0.language = language;
            }
        }
        self.publish();
        Ok(())
    }

    /// Start background preparation unless the engine is ready or preparation is running.
    pub fn prepare(self: &Arc<Self>) {
        if self.engine_ready().is_some() {
            return;
        }
        let mut job = self.job.lock().unwrap_or_else(|poison| poison.into_inner());
        if job.as_ref().is_some_and(|handle| !handle.is_finished()) {
            return;
        }
        let host = Arc::clone(self);
        *job = Some(tokio::spawn(async move { host.run_preparation().await }));
    }

    /// Abort background preparation and return to `unprepared` when no engine is loaded.
    pub fn cancel_preparation(&self) {
        if let Some(handle) = self.job.lock().unwrap_or_else(|poison| poison.into_inner()).take() {
            handle.abort();
        }
        if self.engine_ready().is_none() {
            self.set_preparation(SpeechPreparationState::simple(SpeechPreparationPhase::Unprepared));
        }
    }

    fn phase(&self) -> SpeechPreparationPhase {
        self.state.lock().unwrap_or_else(|poison| poison.into_inner()).1.phase.clone()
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

    async fn run_preparation(self: Arc<Self>) {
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
        let files = match assets::ensure_files(&self.config, &report).await {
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
    pub async fn transcribe(&self, request: &TranscriptionRequest) -> Result<ControllerTranscript, SpeechFailure> {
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
        let language = match &request.language {
            Some(language) => language.clone(),
            None => self.state.lock().unwrap_or_else(|poison| poison.into_inner()).0.language.clone(),
        };
        if !LANGUAGES.contains(&language.as_str()) {
            return Err(transcription_failed("Unsupported SenseVoice language"));
        }
        let (samples, audio_seconds) = dsh_experimental_speech_to_text_sensevoice::units::u077b::pcm16_samples_from_canonical_wave(
            &audio,
            MAX_AUDIO_BYTES,
        )
        .map_err(|error| transcription_failed(error.0))?;
        let engine = match self.engine_ready() {
            Some(engine) => engine,
            // Oracle `execute()`: installed files in standby start the recognizer on demand.
            None if self.phase() == SpeechPreparationPhase::Standby => self.load_installed().await?,
            None => return Err(transcription_failed("SenseVoice is not prepared; prepare the provider first")),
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

/// SenseVoice configuration rooted at the DSH home's `speech-to-text/sensevoice`
/// directory. A profile mirror takes precedence over environment overrides.
/// Each replacement must serve the same pinned file.
pub fn sensevoice_config(state_root: &Path, profile_dir: &Path) -> Result<SenseVoiceConfig, String> {
    let data_root = SPEECH_DATA_ROOT
        .iter()
        .fold(state_root.to_path_buf(), |path, part| path.join(part));
    let mut config = SenseVoiceConfig::new(data_root.display().to_string());
    let override_url = |name: &str, target: &mut String| {
        if let Ok(url) = std::env::var(name) {
            if !url.trim().is_empty() {
                *target = url.trim().to_owned();
            }
        }
    };
    override_url("DSH_SENSEVOICE_NATIVE_LIBRARY_URL", &mut config.native_library_url);
    override_url("DSH_SENSEVOICE_MODEL_ARCHIVE_URL", &mut config.model_archive_url);
    override_url("DSH_SENSEVOICE_VAD_MODEL_URL", &mut config.vad_model_url);
    if let Some(url) = crate::plugin_inventory::sensevoice_model_archive_url(profile_dir)? {
        config.model_archive_url = url;
    }
    config.validate().map_err(|error| format!("SenseVoice configuration: {error}"))?;
    Ok(config)
}

fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as u64)
}

fn build_catalog(config: &SenseVoiceConfig, selection: &SpeechSelection, preparation: &SpeechPreparationState) -> SpeechCatalog {
    let sources = config.download_sources();
    SpeechCatalog {
        providers: vec![SpeechProviderView {
            id: SpeechProviderId::from(PROVIDER_ID),
            name: format!("SenseVoiceSmall ({})", match config.precision {
                SenseVoicePrecision::Int8 => "INT8",
                SenseVoicePrecision::Fp32 => "FP32",
            }),
            location: SpeechProviderLocation::HostLocal,
            languages: LANGUAGES.map(str::to_owned).to_vec(),
            // Oracle sensevoice `setupEstimate`: one size for disk and memory by precision.
            setup_estimate: Some({
                let bytes = match config.precision {
                    SenseVoicePrecision::Int8 => 1_000_000_000,
                    SenseVoicePrecision::Fp32 => 2_000_000_000,
                };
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
