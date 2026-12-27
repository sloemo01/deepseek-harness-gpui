//! Cordis plugin half of `packages/experimental/speech-to-text-sensevoice`.
//!
//! The row is an optional local recognizer that performs no download and loads no
//! model at activation: `inspect()` only looks at disk caches, so a missing model
//! publishes `unprepared` and a later transcription is refused with the oracle's
//! `Prepare the local speech provider before recording`. Downloads happen only in
//! an explicit `prepare()`.
//!
//! Configuration is the row's own schema (`config.ts`), not the worker's: the
//! schemastery bounds, defaults and `$.field …` messages are reproduced here so a
//! misconfigured row fails at mount with the oracle text.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dsh_cordis::{Context, Plugin};
use dsh_experimental_speech_to_text::units::u081a::{
    SpeechDownloadFailure, SpeechDownloadFailureReason, SpeechError, SpeechInput,
    SpeechPreparation, SpeechPreparationOptions, SpeechPreparationPhase, SpeechPreparationState,
    SpeechPreparationStep, SpeechPreparationStepKind, SpeechPreparationStepStatus, SpeechProvider,
    SpeechProviderId, SpeechProviderInfo, SpeechProviderLocation, SpeechSetupEstimate,
    SpeechToText, Transcript,
};
use dsh_prelude::{
    anyhow::{Result, anyhow, bail},
    async_trait,
    serde_json::Value,
    tokio,
};

use crate::engine::{EngineFiles, EngineSettings, SenseVoiceEngine};
use crate::units::u077b::{
    PreparationPhase, PreparationStateMachine, PreparationStepKind, PreparationStepStatus,
    SenseVoiceConfig, SenseVoicePrecision, SenseVoicePreparationState, SpeechModel,
};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "experimental-speech-to-text-sensevoice";

/// Services the row injects: the provider registry and the subprocess owner.
pub const INJECT: [&str; 2] = ["speechToText", "subprocess"];

/// Service key of the speech registry the row registers into.
pub const SERVICE_KEY: &str = "speechToText";

/// Language hints accepted by provider metadata and native inference.
pub const LANGUAGES: [&str; 6] = ["auto", "zh", "en", "yue", "ja", "ko"];

/// Largest Node timer delay; every deadline field is bounded by it.
pub const MAX_TIMER_DELAY_MS: u64 = 2_147_483_647;

/// The oracle's refusal while no verified model is ready.
pub const NOT_PREPARED: &str = "Prepare the local speech provider before recording";
/// The oracle's failure after a preparation pass still finds bad model files.
pub const VERIFICATION_FAILED: &str =
    "Speech model verification failed: missing or corrupted model files";

/// Deployment configuration of the managed local SenseVoice recognizer.
#[derive(Clone, Debug, PartialEq)]
pub struct SenseVoicePluginConfig {
    pub provider_id: String,
    /// Absolute directory for verified ONNX models.
    pub data_root: String,
    /// Existing model directory; omission downloads verified files.
    pub model_directory: Option<String>,
    /// Existing Silero VAD file; omission downloads the verified model.
    pub vad_model_path: Option<String>,
    pub precision: SenseVoicePrecision,
    /// Explicit Hugging Face-compatible origin overriding automatic selection.
    pub model_origin: Option<String>,
    /// Origins compared before downloading each missing asset.
    pub model_origins: Vec<String>,
    pub model_probe_timeout_ms: u64,
    pub threads: u32,
    pub segment_seconds: f64,
    pub vad_threshold: f64,
    pub min_speech_seconds: f64,
    pub min_silence_seconds: f64,
    pub vad_onset_padding_seconds: f64,
    pub max_audio_bytes: usize,
    pub prepare_timeout_ms: u64,
    pub inference_timeout_ms: u64,
    pub idle_timeout_ms: u64,
    pub max_pending: u32,
    pub grace_ms: u64,
    pub max_log_bytes: usize,
    pub max_response_bytes: usize,
    pub progress_interval_ms: u64,
}

impl Default for SenseVoicePluginConfig {
    fn default() -> Self {
        Self {
            provider_id: "sensevoice-local".into(),
            data_root: String::new(),
            model_directory: None,
            vad_model_path: None,
            precision: SenseVoicePrecision::Int8,
            model_origin: None,
            model_origins: vec![
                "https://huggingface.co".into(),
                "https://hf-mirror.com".into(),
            ],
            model_probe_timeout_ms: 3_000,
            threads: 2,
            segment_seconds: 30.0,
            vad_threshold: 0.5,
            min_speech_seconds: 0.25,
            min_silence_seconds: 0.5,
            vad_onset_padding_seconds: 0.3,
            max_audio_bytes: 4 * 1024 * 1024,
            prepare_timeout_ms: 3_600_000,
            inference_timeout_ms: 120_000,
            idle_timeout_ms: 300_000,
            max_pending: 4,
            grace_ms: 1_000,
            max_log_bytes: 64 * 1024,
            max_response_bytes: 128 * 1024,
            progress_interval_ms: 100,
        }
    }
}

impl SenseVoicePluginConfig {
    /// Parse one row's `config` object with the schemastery defaults and bounds.
    ///
    /// # Errors
    /// `$.<field> <schemastery message>` for a wrong type, a missing required
    /// value, or a bound violation.
    pub fn from_value(value: &Value) -> Result<Self> {
        let default = Self::default();
        let precision = match optional_string(value, "precision")? {
            None => default.precision,
            Some(text) if text == "int8" => SenseVoicePrecision::Int8,
            Some(text) if text == "fp32" => SenseVoicePrecision::Fp32,
            Some(text) => {
                bail!("$.precision expected \"int8\" or \"fp32\" but got {text:?}");
            }
        };
        let model_origins = match value.get("modelOrigins") {
            None | Some(Value::Null) => default.model_origins.clone(),
            Some(Value::Array(items)) => {
                if items.is_empty() {
                    bail!("$.modelOrigins expected array >= 1 but got 0");
                }
                let mut origins = Vec::with_capacity(items.len());
                for (index, item) in items.iter().enumerate() {
                    let Some(origin) = item.as_str() else {
                        bail!(
                            "$.modelOrigins[{index}] expected string but got {}",
                            display_json(item)
                        );
                    };
                    validate_origin(origin, &format!("$.modelOrigins[{index}]"))?;
                    origins.push(origin.to_owned());
                }
                origins
            }
            Some(other) => bail!(
                "$.modelOrigins expected array but got {}",
                display_json(other)
            ),
        };
        let model_origin = optional_string(value, "modelOrigin")?;
        if let Some(origin) = &model_origin {
            validate_origin(origin, "$.modelOrigin")?;
        }
        let data_root = required_string(value, "dataRoot")?
            .ok_or_else(|| anyhow!("$.dataRoot missing required value"))?;
        Ok(Self {
            provider_id: required_string(value, "providerId")?
                .unwrap_or_else(|| default.provider_id.clone()),
            data_root,
            model_directory: optional_string(value, "modelDirectory")?,
            vad_model_path: optional_string(value, "vadModelPath")?,
            precision,
            model_origin,
            model_origins,
            model_probe_timeout_ms: natural(
                value,
                "modelProbeTimeoutMs",
                default.model_probe_timeout_ms,
                1,
                MAX_TIMER_DELAY_MS,
            )?,
            threads: u64_to_u32(natural(
                value,
                "threads",
                default.threads.into(),
                1,
                u64::MAX,
            )?)?,
            segment_seconds: bounded_number(
                value,
                "segmentSeconds",
                default.segment_seconds,
                1.0,
                120.0,
            )?,
            vad_threshold: bounded_number(value, "vadThreshold", default.vad_threshold, 0.0, 1.0)?,
            min_speech_seconds: bounded_number(
                value,
                "minSpeechSeconds",
                default.min_speech_seconds,
                0.0,
                f64::INFINITY,
            )?,
            min_silence_seconds: bounded_number(
                value,
                "minSilenceSeconds",
                default.min_silence_seconds,
                0.01,
                f64::INFINITY,
            )?,
            vad_onset_padding_seconds: bounded_number(
                value,
                "vadOnsetPaddingSeconds",
                default.vad_onset_padding_seconds,
                0.0,
                1.0,
            )?,
            max_audio_bytes: usize_from_natural(natural(
                value,
                "maxAudioBytes",
                default.max_audio_bytes as u64,
                46,
                u64::MAX,
            )?)?,
            prepare_timeout_ms: natural(
                value,
                "prepareTimeoutMs",
                default.prepare_timeout_ms,
                1,
                MAX_TIMER_DELAY_MS,
            )?,
            inference_timeout_ms: natural(
                value,
                "inferenceTimeoutMs",
                default.inference_timeout_ms,
                1,
                MAX_TIMER_DELAY_MS,
            )?,
            idle_timeout_ms: natural(
                value,
                "idleTimeoutMs",
                default.idle_timeout_ms,
                0,
                MAX_TIMER_DELAY_MS,
            )?,
            max_pending: u64_to_u32(natural(
                value,
                "maxPending",
                default.max_pending.into(),
                1,
                u64::MAX,
            )?)?,
            grace_ms: natural(value, "graceMs", default.grace_ms, 1, MAX_TIMER_DELAY_MS)?,
            max_log_bytes: usize_from_natural(natural(
                value,
                "maxLogBytes",
                default.max_log_bytes as u64,
                1,
                u64::MAX,
            )?)?,
            max_response_bytes: usize_from_natural(natural(
                value,
                "maxResponseBytes",
                default.max_response_bytes as u64,
                1,
                u64::MAX,
            )?)?,
            progress_interval_ms: natural(
                value,
                "progressIntervalMs",
                default.progress_interval_ms,
                1,
                MAX_TIMER_DELAY_MS,
            )?,
        })
    }

    /// Provider display name: `Qwen3-ASR-0.6B (INT8)`, or `SenseVoiceSmall (INT8)` /
    /// `(FP32)` with `DSH_SPEECH_MODEL=sensevoice`.
    pub fn display_name(&self) -> String {
        self.worker_config().display_name()
    }

    /// Planning estimate of the selected model's download and resident size.
    pub fn setup_estimate(&self) -> SpeechSetupEstimate {
        let bytes = self.worker_config().estimated_model_bytes();
        SpeechSetupEstimate {
            recommended_disk_bytes: bytes,
            expected_memory_bytes: bytes,
            minimum_minutes: 1,
            maximum_minutes: 10,
        }
    }

    /// Advertised download origins; an offline deployment that supplies every
    /// local file exposes no choices.
    pub fn download_sources(&self) -> Vec<String> {
        if self.model_directory.is_some() && self.vad_model_path.is_some() {
            return Vec::new();
        }
        let sources = match &self.model_origin {
            Some(origin) => vec![origin.clone()],
            None => self.model_origins.clone(),
        };
        sources
            .iter()
            .filter_map(|origin| origin_of(origin))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Absolute paths the row validates before touching disk, in oracle order.
    pub fn absolute_paths(&self) -> Vec<&str> {
        let mut paths = vec![self.data_root.as_str()];
        if let Some(path) = &self.model_directory {
            paths.push(path);
        }
        if let Some(path) = &self.vad_model_path {
            paths.push(path);
        }
        paths
    }

    /// Origins the schemastery pattern admits.
    pub fn urls(&self) -> Vec<&str> {
        match &self.model_origin {
            Some(origin) => vec![origin.as_str()],
            None => self.model_origins.iter().map(String::as_str).collect(),
        }
    }

    /// The worker/asset configuration for this deployment.
    pub fn worker_config(&self) -> SenseVoiceConfig {
        let mut config = SenseVoiceConfig::new(self.data_root.clone()).with_model(SpeechModel::from_env());
        config.provider_id = self.provider_id.clone();
        config.model_directory = self.model_directory.clone();
        config.vad_model_path = self.vad_model_path.clone();
        config.precision = self.precision;
        config.threads = self.threads;
        config.segment_seconds = self.segment_seconds;
        config.vad_threshold = self.vad_threshold;
        config.min_speech_seconds = self.min_speech_seconds;
        config.min_silence_seconds = self.min_silence_seconds;
        config.vad_onset_padding_seconds = self.vad_onset_padding_seconds;
        config.max_audio_bytes = self.max_audio_bytes;
        config.prepare_timeout_ms = self.prepare_timeout_ms;
        config.inference_timeout_ms = self.inference_timeout_ms;
        config.idle_timeout_ms = self.idle_timeout_ms;
        config.max_pending = self.max_pending;
        config.grace_ms = self.grace_ms;
        config.max_log_bytes = self.max_log_bytes;
        config.max_response_bytes = self.max_response_bytes;
        config.progress_interval_ms = self.progress_interval_ms;
        config
    }

    /// Every model file this deployment needs, as absolute paths.
    pub fn model_paths(&self) -> Vec<PathBuf> {
        crate::assets::model_paths(&self.worker_config())
    }

    /// Whether every configured model file exists; no hashing, no download.
    pub fn model_present(&self) -> bool {
        self.model_paths().iter().all(|path| path.is_file())
    }

    fn engine_settings(&self) -> EngineSettings {
        EngineSettings {
            threads: self.threads,
            segment_seconds: self.segment_seconds as f32,
            vad_threshold: self.vad_threshold as f32,
            min_speech_seconds: self.min_speech_seconds as f32,
            min_silence_seconds: self.min_silence_seconds as f32,
            vad_onset_padding_seconds: self.vad_onset_padding_seconds as f32,
        }
    }
}

fn required_string(value: &Value, field: &str) -> Result<Option<String>> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            if text.is_empty() {
                bail!(
                    "$.{field} expected string >= 1 but got {}",
                    display_json(&Value::String(text.clone()))
                );
            }
            Ok(Some(text.clone()))
        }
        Some(other) => bail!("$.{field} expected string but got {}", display_json(other)),
    }
}

fn optional_string(value: &Value, field: &str) -> Result<Option<String>> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            if text.is_empty() {
                bail!("$.{field} expected string >= 1 but got \"\"");
            }
            Ok(Some(text.clone()))
        }
        Some(other) => bail!("$.{field} expected string but got {}", display_json(other)),
    }
}

fn natural(value: &Value, field: &str, default: u64, min: u64, max: u64) -> Result<u64> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(number)) => {
            let Some(number) = number.as_f64() else {
                bail!("$.{field} expected natural but got {number}");
            };
            if number.fract() != 0.0 {
                bail!("$.{field} expected natural multiple of 1 but got {number}");
            }
            let number = number as u64;
            if number < min {
                bail!("$.{field} expected natural >= {min} but got {number}");
            }
            if max != u64::MAX && number > max {
                bail!("$.{field} expected natural <= {max} but got {number}");
            }
            Ok(number)
        }
        Some(other) => bail!("$.{field} expected natural but got {}", display_json(other)),
    }
}

fn bounded_number(value: &Value, field: &str, default: f64, min: f64, max: f64) -> Result<f64> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(number)) => {
            let Some(number) = number.as_f64() else {
                bail!("$.{field} expected number but got {number}");
            };
            if number < min {
                bail!("$.{field} expected number >= {min} but got {number}");
            }
            if max.is_finite() && number > max {
                bail!("$.{field} expected number <= {max} but got {number}");
            }
            Ok(number)
        }
        Some(other) => bail!("$.{field} expected number but got {}", display_json(other)),
    }
}

fn u64_to_u32(value: u64) -> Result<u32> {
    u32::try_from(value).map_err(|_| anyhow!("value does not fit in 32 bits: {value}"))
}

fn usize_from_natural(value: u64) -> Result<usize> {
    usize::try_from(value).map_err(|_| anyhow!("value does not fit in a pointer width: {value}"))
}

fn display_json(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => format!("{text:?}"),
        Value::Array(_) => "[object Array]".into(),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `$.<field>` prefix with the schemastery message for a bad origin.
fn validate_origin(origin: &str, field: &str) -> Result<()> {
    let pattern = "/^https?:\\/\\/[^/\\s?#@]+\\/?$/";
    let Some(rest) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        bail!("{field} expected string matching {pattern} but got {origin:?}");
    };
    let host = rest.strip_suffix('/').unwrap_or(rest);
    if host.is_empty()
        || host.contains('/')
        || host
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '?' | '#' | '@'))
    {
        bail!("{field} expected string matching {pattern} but got {origin:?}");
    }
    Ok(())
}

/// Origin of one accepted URL, without a trailing slash.
fn origin_of(origin: &str) -> Option<String> {
    validate_origin(origin, "$").ok()?;
    Some(origin.trim_end_matches('/').to_owned())
}

fn map_step_kind(kind: PreparationStepKind) -> SpeechPreparationStepKind {
    match kind {
        PreparationStepKind::Check => SpeechPreparationStepKind::Check,
        PreparationStepKind::Model => SpeechPreparationStepKind::Model,
        PreparationStepKind::Vad => SpeechPreparationStepKind::Vad,
        PreparationStepKind::Verify => SpeechPreparationStepKind::Verify,
        PreparationStepKind::Load => SpeechPreparationStepKind::Load,
    }
}

fn map_step_status(status: PreparationStepStatus) -> SpeechPreparationStepStatus {
    match status {
        PreparationStepStatus::Pending => SpeechPreparationStepStatus::Pending,
        PreparationStepStatus::Running => SpeechPreparationStepStatus::Running,
        PreparationStepStatus::Complete => SpeechPreparationStepStatus::Complete,
        PreparationStepStatus::Failed => SpeechPreparationStepStatus::Failed,
        PreparationStepStatus::Cancelled => SpeechPreparationStepStatus::Cancelled,
    }
}

/// Public phase for one worker phase.
fn public_phase(phase: &PreparationPhase) -> SpeechPreparationPhase {
    match phase {
        PreparationPhase::Unprepared => SpeechPreparationPhase::Unprepared,
        PreparationPhase::Ready => SpeechPreparationPhase::Ready,
        PreparationPhase::Standby => SpeechPreparationPhase::Standby,
        PreparationPhase::Cancelled => SpeechPreparationPhase::Cancelled,
        PreparationPhase::Checking { started_at } => SpeechPreparationPhase::Checking {
            started_at: *started_at,
        },
        PreparationPhase::Loading { started_at } => SpeechPreparationPhase::Loading {
            started_at: *started_at,
        },
        PreparationPhase::Waking { started_at } => SpeechPreparationPhase::Waking {
            started_at: *started_at,
        },
        PreparationPhase::Cancelling { started_at } => SpeechPreparationPhase::Cancelling {
            started_at: *started_at,
        },
        PreparationPhase::Downloading {
            resource,
            completed_bytes,
            total_bytes,
        } => SpeechPreparationPhase::Downloading {
            resource: resource.clone(),
            completed_bytes: *completed_bytes,
            total_bytes: *total_bytes,
        },
        PreparationPhase::Failed { message, download } => SpeechPreparationPhase::Failed {
            message: message.clone(),
            download: download.as_ref().map(|failure| SpeechDownloadFailure {
                resource: failure.resource.clone(),
                source: failure.source.clone(),
                reason: match failure.reason {
                    crate::units::u077b::DownloadFailureReason::Network => {
                        SpeechDownloadFailureReason::Network
                    }
                    crate::units::u077b::DownloadFailureReason::Dns => {
                        SpeechDownloadFailureReason::Dns
                    }
                    crate::units::u077b::DownloadFailureReason::Timeout => {
                        SpeechDownloadFailureReason::Timeout
                    }
                    crate::units::u077b::DownloadFailureReason::Certificate => {
                        SpeechDownloadFailureReason::Certificate
                    }
                    crate::units::u077b::DownloadFailureReason::Http => {
                        SpeechDownloadFailureReason::Http
                    }
                    crate::units::u077b::DownloadFailureReason::Integrity => {
                        SpeechDownloadFailureReason::Integrity
                    }
                    crate::units::u077b::DownloadFailureReason::Storage => {
                        SpeechDownloadFailureReason::Storage
                    }
                    crate::units::u077b::DownloadFailureReason::Unknown => {
                        SpeechDownloadFailureReason::Unknown
                    }
                },
                code: failure.code.clone(),
                status: failure.status,
            }),
        },
    }
}

/// Public observation of one worker state, including the provider step tables.
fn public_state(state: &SenseVoicePreparationState) -> SpeechPreparationState {
    SpeechPreparationState {
        phase: public_phase(&state.phase),
        step: state.step.map(map_step_kind),
        steps: Some(
            state
                .steps
                .iter()
                .map(|step| SpeechPreparationStep {
                    kind: map_step_kind(step.kind),
                    status: map_step_status(step.status),
                    started_at: step.started_at,
                })
                .collect(),
        ),
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

struct PreparationInner {
    state: SenseVoicePreparationState,
    listeners: Vec<(u64, Arc<dyn Fn() + Send + Sync>)>,
    next_listener: u64,
    preparing: bool,
}

/// Shared preparation state: the local provider owns one, and the registry
/// observes it through [`SpeechPreparation`].
pub struct SenseVoicePreparation {
    config: SenseVoicePluginConfig,
    engine: Arc<Mutex<Option<Arc<SenseVoiceEngine>>>>,
    inner: Arc<Mutex<PreparationInner>>,
}

/// Apply the oracle's step transitions and notify subscribers.
fn publish_state(
    inner: &Arc<Mutex<PreparationInner>>,
    phase: PreparationPhase,
    step: Option<PreparationStepKind>,
) {
    let mut guard = inner.lock().expect("SenseVoice preparation poisoned");
    let mut steps = guard.state.steps.clone();
    let now = now_ms();
    for item in &mut steps {
        if matches!(phase, PreparationPhase::Ready) {
            item.status = PreparationStepStatus::Complete;
        } else if step == Some(PreparationStepKind::Check)
            && item.kind != PreparationStepKind::Check
        {
            item.status = PreparationStepStatus::Pending;
        } else if step == Some(item.kind) {
            if item.status != PreparationStepStatus::Running {
                item.status = PreparationStepStatus::Running;
                item.started_at = Some(now);
            }
        } else if item.status == PreparationStepStatus::Running {
            if matches!(phase, PreparationPhase::Standby) {
                item.status = PreparationStepStatus::Cancelled;
            } else if matches!(phase, PreparationPhase::Failed { .. }) {
                item.status = PreparationStepStatus::Failed;
            } else if matches!(phase, PreparationPhase::Cancelled) {
                item.status = PreparationStepStatus::Cancelled;
            } else if step.is_some() {
                item.status = PreparationStepStatus::Complete;
            }
        }
    }
    guard.state = SenseVoicePreparationState { phase, step, steps };
    let listeners: Vec<_> = guard
        .listeners
        .iter()
        .map(|(_, item)| item.clone())
        .collect();
    drop(guard);
    for listener in listeners {
        listener();
    }
}

impl SenseVoicePreparation {
    fn new(
        config: SenseVoicePluginConfig,
        engine: Arc<Mutex<Option<Arc<SenseVoiceEngine>>>>,
    ) -> Self {
        let machine = PreparationStateMachine::new(&config.worker_config());
        Self {
            config,
            engine,
            inner: Arc::new(Mutex::new(PreparationInner {
                state: machine.snapshot(),
                listeners: Vec::new(),
                next_listener: 1,
                preparing: false,
            })),
        }
    }

    /// Inspect disk caches without downloading, writing files, or starting a worker.
    fn inspect(&self) {
        publish_state(
            &self.inner,
            PreparationPhase::Checking {
                started_at: now_ms(),
            },
            Some(PreparationStepKind::Check),
        );
        let ready = crate::assets::installed(&self.config.worker_config());
        publish_state(
            &self.inner,
            if ready {
                PreparationPhase::Standby
            } else {
                PreparationPhase::Unprepared
            },
            None,
        );
    }

    fn is_prepared(&self) -> bool {
        let loaded = self
            .engine
            .lock()
            .expect("SenseVoice engine poisoned")
            .is_some();
        loaded
            && matches!(
                self.snapshot().phase,
                SpeechPreparationPhase::Ready | SpeechPreparationPhase::Standby
            )
    }

    fn begin_preparation(&self) -> bool {
        let mut inner = self.inner.lock().expect("SenseVoice preparation poisoned");
        if inner.preparing {
            return false;
        }
        inner.preparing = true;
        true
    }

    fn finish_preparation(&self) {
        self.inner
            .lock()
            .expect("SenseVoice preparation poisoned")
            .preparing = false;
    }
}

#[async_trait]
impl SpeechPreparation for SenseVoicePreparation {
    fn snapshot(&self) -> SpeechPreparationState {
        let inner = self.inner.lock().expect("SenseVoice preparation poisoned");
        public_state(&inner.state)
    }

    fn subscribe(&self, listener: Box<dyn Fn() + Send + Sync>) -> Box<dyn Fn() + Send + Sync> {
        let (id, registry) = {
            let mut inner = self.inner.lock().expect("SenseVoice preparation poisoned");
            let id = inner.next_listener;
            inner.next_listener += 1;
            inner.listeners.push((id, Arc::from(listener)));
            (id, Arc::clone(&self.inner))
        };
        Box::new(move || {
            let mut inner = registry.lock().expect("SenseVoice preparation poisoned");
            inner.listeners.retain(|(existing, _)| *existing != id);
        })
    }

    /// Start or join one Host-owned preparation task.
    ///
    /// A deployment that supplies every local file only verifies them, and a
    /// missing local model fails with the worker's verification text; otherwise
    /// the pinned release files are fetched before the model is loaded.
    fn prepare(&self, _options: SpeechPreparationOptions) -> Result<(), SpeechError> {
        if self.is_prepared() || !self.begin_preparation() {
            return Ok(());
        }
        let local_only =
            self.config.model_directory.is_some() && self.config.vad_model_path.is_some();
        if local_only && !self.config.model_present() {
            self.finish_preparation();
            publish_state(
                &self.inner,
                PreparationPhase::Failed {
                    message: VERIFICATION_FAILED.into(),
                    download: None,
                },
                None,
            );
            return Err(SpeechError::Provider(VERIFICATION_FAILED.into()));
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            self.finish_preparation();
            return Err(SpeechError::Provider(
                "Speech preparation requires the Host runtime".into(),
            ));
        };
        let config = self.config.clone();
        let engine = Arc::clone(&self.engine);
        let registry = Arc::clone(&self.inner);
        handle.spawn(async move {
            let reporter = {
                let registry = Arc::clone(&registry);
                move |progress: crate::assets::DownloadProgress| {
                    publish_state(
                        &registry,
                        PreparationPhase::Downloading {
                            resource: progress.resource,
                            completed_bytes: progress.completed_bytes,
                            total_bytes: progress.total_bytes,
                        },
                        None,
                    );
                }
            };
            let files: Result<EngineFiles, _> =
                crate::assets::ensure_files(&config.worker_config(), &reporter).await;
            let settings = config.engine_settings();
            let loaded = match files {
                Ok(files) => {
                    tokio::task::spawn_blocking(move || SenseVoiceEngine::load(&files, settings))
                        .await
                        .unwrap_or_else(|error| {
                            Err(crate::engine::EngineError::Native(error.to_string()))
                        })
                }
                Err(error) => Err(crate::engine::EngineError::Native(error.to_string())),
            };
            {
                let mut inner = registry.lock().expect("SenseVoice preparation poisoned");
                inner.preparing = false;
            }
            match loaded {
                Ok(loaded) => {
                    *engine.lock().expect("SenseVoice engine poisoned") = Some(Arc::new(loaded));
                    publish_state(&registry, PreparationPhase::Ready, None);
                }
                Err(error) => {
                    publish_state(
                        &registry,
                        PreparationPhase::Failed {
                            message: error.to_string(),
                            download: None,
                        },
                        None,
                    );
                }
            }
        });
        publish_state(
            &self.inner,
            PreparationPhase::Loading {
                started_at: now_ms(),
            },
            Some(PreparationStepKind::Load),
        );
        Ok(())
    }

    async fn cancel(&self) -> Result<(), SpeechError> {
        let mut inner = self.inner.lock().expect("SenseVoice preparation poisoned");
        if !inner.preparing {
            return Ok(());
        }
        inner.preparing = false;
        drop(inner);
        publish_state(&self.inner, PreparationPhase::Cancelled, None);
        Ok(())
    }
}

/// The registered recognizer: provider facts, preparation state, and inference.
pub struct SenseVoiceProvider {
    config: SenseVoicePluginConfig,
    info: SpeechProviderInfo,
    preparation: SenseVoicePreparation,
    engine: Arc<Mutex<Option<Arc<SenseVoiceEngine>>>>,
}

impl SenseVoiceProvider {
    pub fn new(config: SenseVoicePluginConfig) -> Self {
        let info = SpeechProviderInfo {
            id: SpeechProviderId::from(config.provider_id.as_str()),
            name: config.display_name(),
            location: SpeechProviderLocation::HostLocal,
            languages: LANGUAGES.iter().map(|name| (*name).to_owned()).collect(),
            setup_estimate: Some(config.setup_estimate()),
            download_sources: Some(config.download_sources()),
        };
        let engine: Arc<Mutex<Option<Arc<SenseVoiceEngine>>>> = Arc::new(Mutex::new(None));
        let preparation = SenseVoicePreparation::new(config.clone(), Arc::clone(&engine));
        Self {
            config,
            info,
            preparation,
            engine,
        }
    }

    /// The provider's preparation observation, for the plugin's activation step.
    pub fn preparation_state(&self) -> &SenseVoicePreparation {
        &self.preparation
    }

    /// Language support accepted before native inference touches the audio.
    pub fn validate_language(&self, language: &str) -> Result<(), SpeechError> {
        if LANGUAGES.contains(&language) {
            Ok(())
        } else {
            Err(SpeechError::UnsupportedLanguage {
                provider: self.info.id.clone(),
                language: language.to_owned(),
            })
        }
    }
}

#[async_trait]
impl SpeechProvider for SenseVoiceProvider {
    fn info(&self) -> &SpeechProviderInfo {
        &self.info
    }

    fn preparation(&self) -> Option<&dyn SpeechPreparation> {
        Some(&self.preparation)
    }

    async fn transcribe(&self, input: SpeechInput) -> Result<Transcript, SpeechError> {
        self.validate_language(&input.language)?;
        if !self.preparation.is_prepared() {
            return Err(SpeechError::Provider(NOT_PREPARED.into()));
        }
        let engine = self
            .engine
            .lock()
            .expect("SenseVoice engine poisoned")
            .clone()
            .ok_or_else(|| SpeechError::Provider(NOT_PREPARED.into()))?;
        let (samples, audio_seconds) = crate::units::u077b::pcm16_samples_from_canonical_wave(
            &input.audio,
            self.config.max_audio_bytes,
        )
        .map_err(|error| SpeechError::InvalidAudio(error.0))?;
        let language = input.language;
        let started = std::time::Instant::now();
        let text = tokio::task::spawn_blocking(move || engine.transcribe(&samples, &language))
            .await
            .map_err(|error| SpeechError::Provider(error.to_string()))?
            .map_err(|error| SpeechError::Provider(error.to_string()))?;
        Ok(Transcript {
            text,
            audio_seconds,
            inference_seconds: started.elapsed().as_secs_f64(),
        })
    }
}

/// The optional local SenseVoice provider row.
pub struct SenseVoicePlugin {
    config: SenseVoicePluginConfig,
}

impl SenseVoicePlugin {
    pub fn new(config: SenseVoicePluginConfig) -> Self {
        Self { config }
    }
}

#[async_trait]
impl Plugin for SenseVoicePlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        // Exactly `apply` in `index.ts`: reject relative paths, then parse every
        // origin, before any registration happens.
        for path in self.config.absolute_paths() {
            if !Path::new(path).is_absolute() {
                bail!("SenseVoice paths must be absolute: {path}");
            }
        }
        for origin in self.config.urls() {
            validate_origin(origin, "$")?;
        }
        let Some(service) = ctx.get::<SpeechToText>(SERVICE_KEY) else {
            bail!("{NAME} requires the speechToText service");
        };
        let provider = Arc::new(SenseVoiceProvider::new(self.config.clone()));
        provider.preparation_state().inspect();
        let dispose_registration = service
            .register(provider)
            .map_err(|error| anyhow!("{error}"))?;
        ctx.effect(move || async move {
            dispose_registration();
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    fn data_root(name: &str) -> String {
        let mut path = std::env::temp_dir();
        path.push(format!("dsh-sensevoice-test-{}-{name}", std::process::id()));
        let text = path.display().to_string();
        std::fs::create_dir_all(&path).expect("temp dir");
        text
    }

    struct SpeechSeam;

    #[async_trait]
    impl Plugin for SpeechSeam {
        fn name(&self) -> &'static str {
            "test-speech-seam"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(
                SERVICE_KEY,
                Arc::new(SpeechToText::new(
                    SpeechProviderId::from("sensevoice-local"),
                    "auto",
                )),
            )?;
            Ok(())
        }
    }

    #[test]
    fn config_fills_every_defaulted_field() {
        let config = SenseVoicePluginConfig::from_value(&json!({"dataRoot": "/tmp/models"}))
            .expect("defaults");
        assert_eq!(config.provider_id, "sensevoice-local");
        assert_eq!(config.data_root, "/tmp/models");
        assert_eq!(config.model_directory, None);
        assert_eq!(config.precision, SenseVoicePrecision::Int8);
        assert_eq!(config.model_probe_timeout_ms, 3_000);
        assert_eq!(config.threads, 2);
        assert_eq!(config.segment_seconds, 30.0);
        assert_eq!(config.vad_threshold, 0.5);
        assert_eq!(config.max_audio_bytes, 4 * 1024 * 1024);
        assert_eq!(config.prepare_timeout_ms, 3_600_000);
        assert_eq!(config.progress_interval_ms, 100);
        assert_eq!(config.display_name(), "Qwen3-ASR-0.6B (INT8)");
        let fp32 = SenseVoicePluginConfig::from_value(&json!({
            "dataRoot": "/m", "precision": "fp32",
        }))
        .expect("fp32");
        // Qwen3-ASR ships int8 only, so the precision setting does not change it.
        assert_eq!(fp32.display_name(), "Qwen3-ASR-0.6B (INT8)");
        assert_eq!(
            fp32.model_paths()[0],
            PathBuf::from("/m/models/qwen3-asr-0.6b-int8-2026-03-25/conv_frontend.onnx")
        );
        let sensevoice = fp32.worker_config().with_model(SpeechModel::SenseVoice);
        assert_eq!(sensevoice.display_name(), "SenseVoiceSmall (FP32)");
        assert_eq!(
            crate::assets::model_paths(&sensevoice)[0],
            PathBuf::from("/m/models/sensevoice-onnx/model.onnx")
        );
    }

    #[test]
    fn config_reports_the_schemastery_messages() {
        assert_eq!(
            SenseVoicePluginConfig::from_value(&json!({}))
                .unwrap_err()
                .to_string(),
            "$.dataRoot missing required value"
        );
        assert_eq!(
            SenseVoicePluginConfig::from_value(&json!({"dataRoot": "/m", "threads": 0}))
                .unwrap_err()
                .to_string(),
            "$.threads expected natural >= 1 but got 0"
        );
        assert_eq!(
            SenseVoicePluginConfig::from_value(&json!({"dataRoot": "/m", "segmentSeconds": 121}))
                .unwrap_err()
                .to_string(),
            "$.segmentSeconds expected number <= 120 but got 121"
        );
        assert_eq!(
            SenseVoicePluginConfig::from_value(&json!({"dataRoot": "/m", "precision": "fp16"}))
                .unwrap_err()
                .to_string(),
            "$.precision expected \"int8\" or \"fp32\" but got \"fp16\""
        );
        assert_eq!(
            SenseVoicePluginConfig::from_value(&json!({"dataRoot": "/m", "modelOrigins": []}))
                .unwrap_err()
                .to_string(),
            "$.modelOrigins expected array >= 1 but got 0"
        );
        let origin_error = SenseVoicePluginConfig::from_value(
            &json!({"dataRoot": "/m", "modelOrigin": "ftp://example.com"}),
        )
        .unwrap_err()
        .to_string();
        assert!(
            origin_error.starts_with("$.modelOrigin expected string matching"),
            "{origin_error}"
        );
    }

    #[test]
    fn estimate_and_download_sources_follow_precision_and_local_files() {
        let int8 = SenseVoicePluginConfig::from_value(&json!({"dataRoot": "/m"})).expect("config");
        assert_eq!(int8.setup_estimate().recommended_disk_bytes, 1_000_000_000);
        assert_eq!(
            int8.download_sources(),
            vec!["https://hf-mirror.com", "https://huggingface.co"]
        );
        let fp32 = SenseVoicePluginConfig::from_value(&json!({
            "dataRoot": "/m", "precision": "fp32", "modelOrigin": "https://example.com/",
        }))
        .expect("config");
        // Qwen3-ASR ships int8 only, so fp32 keeps the int8 estimate; SenseVoice doubles it.
        assert_eq!(fp32.setup_estimate().expected_memory_bytes, 1_000_000_000);
        assert_eq!(fp32.worker_config().with_model(SpeechModel::SenseVoice).estimated_model_bytes(), 2_000_000_000);
        assert_eq!(fp32.download_sources(), vec!["https://example.com"]);
        let offline = SenseVoicePluginConfig::from_value(&json!({
            "dataRoot": "/m", "modelDirectory": "/m/models", "vadModelPath": "/m/vad.onnx",
        }))
        .expect("config");
        assert!(offline.download_sources().is_empty());
    }

    #[test]
    fn activation_refuses_relative_paths_with_the_oracle_text() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&SpeechSeam).await.expect("seam");
            let config = SenseVoicePluginConfig::from_value(&json!({
                "dataRoot": "models", "modelDirectory": "/m/models",
            }))
            .expect("config");
            let error = runtime
                .mount(&SenseVoicePlugin::new(config))
                .await
                .expect_err("relative dataRoot");
            let chain = format!("{error:#}");
            assert!(
                chain.ends_with("SenseVoice paths must be absolute: models"),
                "{chain}"
            );
            runtime.shutdown().await;
        });
    }

    #[test]
    fn activation_registers_the_provider_without_loading_a_model() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&SpeechSeam).await.expect("seam");
            let root = data_root("register");
            let config =
                SenseVoicePluginConfig::from_value(&json!({"dataRoot": root})).expect("config");
            runtime
                .mount(&SenseVoicePlugin::new(config))
                .await
                .expect("mount");
            let service = runtime.get::<SpeechToText>(SERVICE_KEY).expect("service");
            let view = service.snapshot();
            assert_eq!(view.providers.len(), 1);
            let provider = &view.providers[0];
            assert_eq!(provider.info.id.0.as_str(), "sensevoice-local");
            assert_eq!(provider.info.name, "Qwen3-ASR-0.6B (INT8)");
            assert_eq!(provider.info.location, SpeechProviderLocation::HostLocal);
            assert_eq!(
                provider.info.languages,
                vec!["auto", "zh", "en", "yue", "ja", "ko"]
            );
            assert_eq!(
                provider.preparation.phase,
                SpeechPreparationPhase::Unprepared
            );
            let estimate = provider.info.setup_estimate.as_ref().expect("estimate");
            assert_eq!(estimate.recommended_disk_bytes, 1_000_000_000);
            assert_eq!(estimate.expected_memory_bytes, 1_000_000_000);
            assert_eq!(estimate.minimum_minutes, 1);
            assert_eq!(estimate.maximum_minutes, 10);
            runtime.shutdown().await;
        });
    }

    #[test]
    fn missing_model_is_reported_as_upstream_and_never_panics() {
        block_on(async {
            let root = data_root("missing");
            let config = SenseVoicePluginConfig::from_value(&json!({
                "dataRoot": root, "modelDirectory": root.clone(), "vadModelPath": format!("{root}/vad.onnx"),
            }))
            .expect("config");
            let provider = SenseVoiceProvider::new(config);
            provider.preparation_state().inspect();
            assert_eq!(
                provider.preparation.snapshot().phase,
                SpeechPreparationPhase::Unprepared
            );
            let error = provider
                .transcribe(SpeechInput {
                    audio: vec![0; 64],
                    language: "auto".into(),
                })
                .await
                .expect_err("unprepared provider refuses");
            assert_eq!(error.to_string(), NOT_PREPARED);
            let error = provider
                .preparation
                .prepare(SpeechPreparationOptions::default())
                .expect_err("missing local files");
            assert_eq!(error.to_string(), VERIFICATION_FAILED);
            assert!(matches!(
                provider.preparation.snapshot().phase,
                SpeechPreparationPhase::Failed { .. }
            ));
        });
    }

    #[test]
    fn unsupported_language_is_rejected_before_inference() {
        let config =
            SenseVoicePluginConfig::from_value(&json!({"dataRoot": "/tmp/none"})).expect("config");
        let provider = SenseVoiceProvider::new(config);
        let error = block_on(provider.transcribe(SpeechInput {
            audio: vec![0; 64],
            language: "de".into(),
        }))
        .expect_err("unsupported language");
        assert_eq!(
            error.to_string(),
            "speech provider sensevoice-local does not support language: de"
        );
    }

    #[test]
    fn provider_disappears_with_the_plugin() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&SpeechSeam).await.expect("seam");
            let root = data_root("dispose");
            let config =
                SenseVoicePluginConfig::from_value(&json!({"dataRoot": root})).expect("config");
            runtime
                .mount(&SenseVoicePlugin::new(config))
                .await
                .expect("mount");
            let service = runtime.get::<SpeechToText>(SERVICE_KEY).expect("service");
            assert_eq!(service.snapshot().providers.len(), 1);
            runtime.shutdown().await;
            assert!(service.snapshot().providers.is_empty());
        });
    }
}
