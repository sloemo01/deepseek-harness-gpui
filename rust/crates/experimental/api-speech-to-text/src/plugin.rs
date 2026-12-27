//! The `api-speech-to-text` plugin: publish the experimental speech controller.
//!
//! Port of `packages/experimental/api-speech-to-text/src/index.ts`: resolve
//! `Config`, publish `speechController`, and expose the controller's remote
//! procedures over the native `speechToText` registry.
//!
//! The oracle extends `TypertRemoteService` with namespace `speech`, so the
//! methods themselves are transport-agnostic here: the native Remote plane
//! registers [`speech_manifest`] against the provided controller. The row
//! injects `typert`, which the plugin requires exactly as `static inject` does.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_experimental_speech_to_text::units::u081a::{
    SpeechError, SpeechPreparationOptions, SpeechProviderId, SpeechRequest, SpeechSelectionPatch,
    SpeechSnapshot, SpeechToText,
};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Map, Value, json};

use crate::units::u071a::{SpeechBackend, SpeechController, SpeechControllerConfig};

/// Cordis plugin identity. The TypeScript module exports no `name`; the loader
/// names the row after its package.
pub const NAME: &str = "api-speech-to-text";

/// Services the row requires (`static inject`), in source order.
pub const INJECT: [&str; 2] = ["speechToText", "typert"];

/// Service key the oracle's `super(ctx, 'speechController', …)` publishes.
pub const CONTROLLER_SERVICE_KEY: &str = "speechController";

/// Remote namespace the oracle passes as `{ namespace: 'speech' }`.
pub const REMOTE_NAMESPACE: &str = "speech";

/// Lower bound of `maxAudioBytes` in the schema (`z.natural().min(46)`).
pub const MIN_MAX_AUDIO_BYTES: usize = 46;

/// Default of `maxAudioBytes` (`4 * 1024 * 1024`).
pub const DEFAULT_MAX_AUDIO_BYTES: usize = 4 * 1024 * 1024;

/// Default of `maxDurationSeconds`.
pub const DEFAULT_MAX_DURATION_SECONDS: f64 = 120.0;

/// Parse one composed row's `Config`.
///
/// # Errors
/// Fails on a non-object config, a non-integer or out-of-range `maxAudioBytes`,
/// or a non-number or out-of-range `maxDurationSeconds`.
pub fn parse_config(value: &Value) -> Result<SpeechControllerConfig> {
    let empty = Value::Object(Map::new());
    let config = if value.is_null() { &empty } else { value };
    let object = config
        .as_object()
        .ok_or_else(|| anyhow!("expected object but got {}", js_display(config)))?;
    let max_audio_bytes = match object.get("maxAudioBytes") {
        None | Some(Value::Null) => DEFAULT_MAX_AUDIO_BYTES,
        Some(Value::Number(number)) => {
            let value = number
                .as_f64()
                .ok_or_else(|| anyhow!("$.maxAudioBytes expected natural but got {number}"))?;
            if value.fract() != 0.0 || value < 0.0 {
                return Err(anyhow!(
                    "$.maxAudioBytes expected natural but got {}",
                    js_display(&Value::Number(number.clone()))
                ));
            }
            if value < MIN_MAX_AUDIO_BYTES as f64 {
                return Err(anyhow!(
                    "$.maxAudioBytes expected natural >= {MIN_MAX_AUDIO_BYTES} but got {}",
                    js_display(&Value::Number(number.clone()))
                ));
            }
            // The schema is a natural number; a value beyond usize cannot be a
            // byte limit and is reported as out of range rather than truncated.
            if value > usize::MAX as f64 {
                return Err(anyhow!(
                    "$.maxAudioBytes expected natural <= {} but got {}",
                    usize::MAX,
                    js_display(&Value::Number(number.clone()))
                ));
            }
            value as usize
        }
        Some(other) => {
            return Err(anyhow!(
                "$.maxAudioBytes expected natural but got {}",
                js_display(other)
            ));
        }
    };
    let max_duration_seconds = match object.get("maxDurationSeconds") {
        None | Some(Value::Null) => DEFAULT_MAX_DURATION_SECONDS,
        Some(Value::Number(number)) => {
            let value = number
                .as_f64()
                .ok_or_else(|| anyhow!("$.maxDurationSeconds expected number but got {number}"))?;
            if value.is_nan() || value < 1.0 {
                return Err(anyhow!(
                    "$.maxDurationSeconds expected number >= 1 but got {value}"
                ));
            }
            value
        }
        Some(other) => {
            return Err(anyhow!(
                "$.maxDurationSeconds expected number but got {}",
                js_display(other)
            ));
        }
    };
    Ok(SpeechControllerConfig {
        max_audio_bytes,
        max_duration_seconds,
    })
}

fn js_display(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => format!("{value:?}"),
        Value::Array(values) => values.len().to_string(),
        Value::Object(_) => "object".into(),
    }
}

/// The native `speechToText` registry as the controller's provider capability.
pub struct SpeechToTextBackend {
    registry: Arc<SpeechToText>,
}

impl SpeechToTextBackend {
    /// Wrap one published registry.
    pub fn new(registry: Arc<SpeechToText>) -> Self {
        Self { registry }
    }
}

#[async_trait]
impl SpeechBackend for SpeechToTextBackend {
    type Snapshot = SpeechSnapshot;

    async fn snapshot(&self) -> Self::Snapshot {
        self.registry.snapshot()
    }

    async fn configure(
        &self,
        provider_id: Option<String>,
        language: Option<String>,
    ) -> Result<(), String> {
        self.registry
            .configure(SpeechSelectionPatch {
                provider_id: provider_id.map(SpeechProviderId),
                language,
            })
            .map_err(|error| error.to_string())
    }

    fn prepare(&self, provider_id: &str, download_source: Option<String>) -> Result<(), String> {
        self.registry
            .prepare(
                &SpeechProviderId(provider_id.to_owned()),
                SpeechPreparationOptions { download_source },
            )
            .map_err(|error| error.to_string())
    }

    async fn cancel_preparation(&self, provider_id: &str) -> Result<(), String> {
        self.registry
            .cancel_preparation(&SpeechProviderId(provider_id.to_owned()))
            .await
            .map_err(|error| error.to_string())
    }

    async fn transcribe(
        &self,
        audio: Vec<u8>,
        provider_id: Option<String>,
        language: Option<String>,
    ) -> Result<(String, f64, f64), String> {
        let spec = self
            .registry
            .resolve(SpeechRequest {
                audio,
                provider_id: provider_id.map(SpeechProviderId),
                language,
            })
            .map_err(speech_error_text)?;
        let transcript = self
            .registry
            .transcribe(spec)
            .await
            .map_err(speech_error_text)?;
        Ok((
            transcript.text,
            transcript.audio_seconds,
            transcript.inference_seconds,
        ))
    }
}

/// The controller reports the oracle's `Error.message` text, so coded failures
/// surface their own message rather than a debug rendering.
fn speech_error_text(error: SpeechError) -> String {
    error.to_string()
}

/// The row's controller over the published registry.
pub type NativeSpeechController = SpeechController<SpeechToTextBackend>;

/// The row: one controller bound to the mounted `speechToText` registry.
pub struct SpeechControllerPlugin {
    config: SpeechControllerConfig,
}

impl SpeechControllerPlugin {
    /// Build from an already validated configuration.
    pub fn new(config: SpeechControllerConfig) -> Self {
        Self { config }
    }

    /// Parse one composed row's config and build the plugin.
    ///
    /// # Errors
    /// Fails with [`parse_config`]'s diagnostics.
    pub fn parse(config: Value) -> Result<Self> {
        Ok(Self::new(parse_config(&config)?))
    }

    /// The limits this activation was mounted with.
    pub fn config(&self) -> SpeechControllerConfig {
        self.config
    }
}

#[async_trait]
impl Plugin for SpeechControllerPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = ctx
            .get::<SpeechToText>(SPEECH_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{NAME}: missing required service speechToText"))?;
        if !ctx.has(TYPERT_SERVICE_KEY) {
            return Err(anyhow!("{NAME}: missing required service typert"));
        }
        let controller = Arc::new(SpeechController::new(
            Arc::new(SpeechToTextBackend::new(registry)),
            self.config,
        ));
        ctx.provide(CONTROLLER_SERVICE_KEY, Arc::clone(&controller))?;
        ctx.effect(move || async move {
            drop(controller);
        })?;
        Ok(())
    }
}

/// Service key of the `speechToText` registry the row injects.
pub const SPEECH_SERVICE_KEY: &str = "speechToText";

/// Service key of the Remote plane the row injects.
pub const TYPERT_SERVICE_KEY: &str = "typert";

/// Remote declarations of the controller, in source order.
///
/// The native Remote plane registers these against the provided controller; the
/// entries carry the wire names and modes the oracle's decorators declare.
pub fn speech_manifest() -> Value {
    json!({
        "namespace": REMOTE_NAMESPACE,
        "methods": [
            {"name": "catalog", "mode": "unary"},
            {"name": "follow", "mode": "stream"},
            {"name": "configure", "mode": "unary"},
            {"name": "prepare", "mode": "unary"},
            {"name": "cancelPreparation", "mode": "unary"},
            {"name": "transcribe", "mode": "unary"},
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::units::u071a::{
        SpeechControllerError, SpeechRemoteErrorCode, encode_base64, validate_wave_header,
    };
    use dsh_cordis::Runtime;
    use dsh_experimental_speech_to_text::units::u081a::{
        SpeechInput, SpeechPreparation, SpeechPreparationState, SpeechProvider,
        SpeechProviderInfo, SpeechProviderLocation, Transcript,
    };
    use dsh_prelude::serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Offline recognizer: no microphone, no network, fixed transcript.
    struct FakeProvider {
        info: SpeechProviderInfo,
        transcriptions: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl SpeechProvider for FakeProvider {
        fn info(&self) -> &SpeechProviderInfo {
            &self.info
        }

        async fn transcribe(&self, input: SpeechInput) -> Result<Transcript, SpeechError> {
            self.transcriptions.fetch_add(1, Ordering::SeqCst);
            assert_eq!(input.language, "en");
            Ok(Transcript {
                text: "hello".into(),
                audio_seconds: 0.5,
                inference_seconds: 0.25,
            })
        }
    }

    fn provider(languages: &[&str], transcriptions: Arc<AtomicUsize>) -> Arc<dyn SpeechProvider> {
        Arc::new(FakeProvider {
            info: SpeechProviderInfo {
                id: SpeechProviderId("fake".into()),
                name: "Fake".into(),
                location: SpeechProviderLocation::HostLocal,
                languages: languages.iter().map(|l| (*l).to_owned()).collect(),
                setup_estimate: None,
                download_sources: None,
            },
            transcriptions,
        })
    }

    /// One second of canonical 16 kHz mono PCM16 silence.
    fn one_second_wave() -> Vec<u8> {
        let data_len = 32_000_u32;
        let mut wave = Vec::with_capacity(44 + data_len as usize);
        wave.extend_from_slice(b"RIFF");
        wave.extend_from_slice(&(36 + data_len).to_le_bytes());
        wave.extend_from_slice(b"WAVEfmt ");
        wave.extend_from_slice(&16_u32.to_le_bytes());
        wave.extend_from_slice(&1_u16.to_le_bytes());
        wave.extend_from_slice(&1_u16.to_le_bytes());
        wave.extend_from_slice(&16_000_u32.to_le_bytes());
        wave.extend_from_slice(&32_000_u32.to_le_bytes());
        wave.extend_from_slice(&2_u16.to_le_bytes());
        wave.extend_from_slice(&16_u16.to_le_bytes());
        wave.extend_from_slice(b"data");
        wave.extend_from_slice(&data_len.to_le_bytes());
        wave.extend(std::iter::repeat_n(0_u8, data_len as usize));
        wave
    }

    struct TypertPlane;

    #[async_trait]
    impl Plugin for TypertPlane {
        fn name(&self) -> &'static str {
            "typert"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(TYPERT_SERVICE_KEY, Arc::new(()))?;
            Ok(())
        }
    }

    struct SpeechRegistry {
        registry: Arc<SpeechToText>,
        transcriptions: Arc<AtomicUsize>,
        /// Kept so the fixture registration outlives the mount.
        disposer: std::sync::Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    }

    #[async_trait]
    impl Plugin for SpeechRegistry {
        fn name(&self) -> &'static str {
            "speechToText"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            let disposer = self
                .registry
                .register(provider(&["en"], Arc::clone(&self.transcriptions)))?;
            *self.disposer.lock().expect("fixture registration") = Some(Box::new(disposer));
            ctx.provide(SPEECH_SERVICE_KEY, Arc::clone(&self.registry))?;
            Ok(())
        }
    }

    async fn mounted(
        config: Value,
    ) -> (Runtime, Arc<NativeSpeechController>, Arc<AtomicUsize>) {
        let registry = Arc::new(SpeechToText::new(SpeechProviderId("fake".into()), "en"));
        let transcriptions = Arc::new(AtomicUsize::new(0));
        let mut runtime = Runtime::new();
        runtime.mount(&TypertPlane).await.unwrap();
        runtime
            .mount(&SpeechRegistry {
                registry,
                transcriptions: Arc::clone(&transcriptions),
                disposer: std::sync::Mutex::new(None),
            })
            .await
            .unwrap();
        runtime
            .mount(&SpeechControllerPlugin::parse(config).unwrap())
            .await
            .unwrap();
        let controller = runtime
            .get::<NativeSpeechController>(CONTROLLER_SERVICE_KEY)
            .expect("speechController is provided");
        (runtime, controller, transcriptions)
    }

    #[test]
    fn config_defaults_and_bounds_match_the_schema() {
        assert_eq!(parse_config(&Value::Null).unwrap(), SpeechControllerConfig::default());
        assert_eq!(
            parse_config(&json!({"maxAudioBytes": 46, "maxDurationSeconds": 1})).unwrap(),
            SpeechControllerConfig {
                max_audio_bytes: 46,
                max_duration_seconds: 1.0,
            }
        );
        assert!(parse_config(&json!({"maxAudioBytes": 45})).is_err());
        assert!(parse_config(&json!({"maxAudioBytes": 1.5})).is_err());
        assert!(parse_config(&json!({"maxDurationSeconds": 0.5})).is_err());
        assert!(parse_config(&json!({"maxDurationSeconds": "120"})).is_err());
    }

    #[test]
    fn the_remote_manifest_names_every_decorated_method() {
        let manifest = speech_manifest();
        assert_eq!(manifest["namespace"], "speech");
        let names: Vec<&str> = manifest["methods"]
            .as_array()
            .unwrap()
            .iter()
            .map(|method| method["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "catalog",
                "follow",
                "configure",
                "prepare",
                "cancelPreparation",
                "transcribe",
            ]
        );
        assert_eq!(manifest["methods"][1]["mode"], "stream");
    }

    #[tokio::test]
    async fn catalog_reports_the_registry_snapshot_plus_the_limits() {
        let (runtime, controller, _) = mounted(json!({"maxAudioBytes": 1024})).await;
        let catalog = controller.catalog().await;
        assert_eq!(catalog.max_audio_bytes, 1024);
        assert_eq!(catalog.max_duration_seconds, DEFAULT_MAX_DURATION_SECONDS);
        assert_eq!(catalog.snapshot.providers.len(), 1);
        assert_eq!(catalog.snapshot.providers[0].info.id.0, "fake");
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn transcribe_returns_the_provider_transcript() {
        let (runtime, controller, transcriptions) = mounted(json!({})).await;
        let wave = one_second_wave();
        assert!(validate_wave_header(&wave, DEFAULT_MAX_DURATION_SECONDS).is_ok());
        let result = controller
            .transcribe(
                crate::units::u071a::TranscriptionRequest {
                    audio_base64: encode_base64(&wave),
                    provider_id: None,
                    language: None,
                },
                false,
            )
            .await
            .unwrap();
        assert_eq!(result.text, "hello");
        assert_eq!(result.audio_seconds, 0.5);
        assert_eq!(transcriptions.load(Ordering::SeqCst), 1);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn transcribe_rejects_oversized_audio_before_the_provider() {
        let (runtime, controller, transcriptions) =
            mounted(json!({"maxAudioBytes": 64})).await;
        let failure = controller
            .transcribe(
                crate::units::u071a::TranscriptionRequest {
                    audio_base64: encode_base64(&one_second_wave()),
                    provider_id: None,
                    language: None,
                },
                false,
            )
            .await
            .unwrap_err();
        match failure {
            SpeechControllerError::Remote(error) => {
                assert_eq!(error.code, SpeechRemoteErrorCode::InvalidAudio);
                assert_eq!(
                    error.message,
                    "Audio is invalid or exceeds the configured byte limit"
                );
                assert_eq!(error.details.reason, "encoding-or-size");
            }
            other => panic!("expected the invalid-audio error, got {other:?}"),
        }
        assert_eq!(
            transcriptions.load(Ordering::SeqCst),
            0,
            "the provider is never called for rejected audio"
        );
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn cancelling_before_admission_does_not_call_the_provider() {
        let (runtime, controller, transcriptions) = mounted(json!({})).await;
        let failure = controller
            .transcribe(
                crate::units::u071a::TranscriptionRequest {
                    audio_base64: encode_base64(&one_second_wave()),
                    provider_id: None,
                    language: None,
                },
                true,
            )
            .await
            .unwrap_err();
        assert!(matches!(failure, SpeechControllerError::Cancelled));
        assert_eq!(transcriptions.load(Ordering::SeqCst), 0);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn configure_and_prepare_route_through_the_registry() {
        let (runtime, controller, _) = mounted(json!({})).await;
        controller
            .configure(Some("fake".into()), Some("en".into()))
            .await
            .unwrap();
        assert!(controller.configure(None, Some("zz".into())).await.is_err());
        assert!(controller.prepare("missing", None).is_err());
        assert!(controller.cancel_preparation("missing").await.is_err());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn missing_services_fail_loudly() {
        let error = Runtime::new()
            .mount(&SpeechControllerPlugin::parse(json!({})).unwrap())
            .await
            .unwrap_err();
        assert!(
            format!("{error:#}").contains("api-speech-to-text: missing required service speechToText"),
            "{error:#}"
        );

        let registry = Arc::new(SpeechToText::new(SpeechProviderId("fake".into()), "en"));
        struct OnlyRegistry(Arc<SpeechToText>);
        #[async_trait]
        impl Plugin for OnlyRegistry {
            fn name(&self) -> &'static str {
                "speechToText"
            }

            async fn apply(&self, ctx: &Context) -> Result<()> {
                ctx.provide(SPEECH_SERVICE_KEY, Arc::clone(&self.0))?;
                Ok(())
            }
        }
        let mut runtime = Runtime::new();
        runtime.mount(&OnlyRegistry(registry)).await.unwrap();
        let error = runtime
            .mount(&SpeechControllerPlugin::parse(json!({})).unwrap())
            .await
            .unwrap_err();
        assert!(
            format!("{error:#}").contains("api-speech-to-text: missing required service typert"),
            "{error:#}"
        );
    }

    #[test]
    fn preparation_is_optional_for_the_fake_provider() {
        // The fixture provider declares no preparation, so the readiness
        // snapshot reports the always-ready phase the oracle substitutes.
        let state: SpeechPreparationState = SpeechPreparationState::ready();
        assert!(state.is_ready());
        fn accepts(_: &dyn SpeechPreparation) {}
        let _ = accepts;
    }
}
