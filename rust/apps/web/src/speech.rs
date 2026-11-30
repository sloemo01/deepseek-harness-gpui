//! Host side of the experimental `speech` Remote namespace for the Rust web host.
//!
//! The namespace is served only while the profile selects the voice-input
//! bundle, matching the oracle where the `speech/*` endpoints exist only with
//! the bundle's plugins. The Rust host has no SenseVoice inference engine, so
//! the catalog reports the host-local provider as unprepared, `prepare` ends in
//! a visible `failed` state, and `transcribe` fails with
//! `speech/transcription-failed` after the same audio validation as the oracle.

use std::sync::Mutex;

use dsh_experimental_api_speech_to_text::units::u071a::{decode_canonical_base64, validate_wave_header};
use dsh_experimental_client_ui_voice_input::units::u077a::types::{
    SpeechCatalog, SpeechPreparationPhase, SpeechPreparationState, SpeechProviderId,
    SpeechProviderLocation, SpeechProviderView, SpeechSelection, SpeechSelectionPatch,
    SpeechSetupEstimate, TranscriptionRequest,
};
use dsh_experimental_speech_to_text_sensevoice::units::u077b::SenseVoiceConfig;
use tokio::sync::watch;

/// Bundle whose profile selection enables the speech namespace.
pub const VOICE_INPUT_BUNDLE: &str = "@deepseek-ai/dsh-experimental-voice-input-bundle";
const PROVIDER_ID: &str = "sensevoice-local";
const MAX_AUDIO_BYTES: usize = 4 * 1024 * 1024;
const MAX_DURATION_SECONDS: f64 = 120.0;
const UNAVAILABLE: &str = "SenseVoice inference is not available in this Host";

/// Wire error code and message of a failed speech call.
pub struct SpeechFailure {
    pub code: &'static str,
    pub message: String,
}

/// Mutable speech state shared by the `speech/*` handlers.
pub struct SpeechHost {
    state: Mutex<(SpeechSelection, SpeechPreparationState)>,
    catalog: watch::Sender<SpeechCatalog>,
}

impl SpeechHost {
    /// Create the host with the SenseVoice provider unprepared and `auto` language.
    pub fn new() -> Self {
        let selection = SpeechSelection {
            provider_id: SpeechProviderId::from(PROVIDER_ID),
            language: "auto".into(),
        };
        let preparation = SpeechPreparationState::simple(SpeechPreparationPhase::Unprepared);
        let (catalog, _) = watch::channel(build_catalog(&selection, &preparation));
        Self {
            state: Mutex::new((selection, preparation)),
            catalog,
        }
    }

    /// Receiver that yields each new catalog; the current value is delivered first.
    pub fn follow(&self) -> watch::Receiver<SpeechCatalog> {
        self.catalog.subscribe()
    }

    fn publish(&self) {
        let state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
        self.catalog.send_replace(build_catalog(&state.0, &state.1));
    }

    /// Apply a partial selection update.
    pub fn configure(&self, patch: SpeechSelectionPatch) -> Result<(), SpeechFailure> {
        {
            let mut state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
            if let Some(provider) = patch.provider_id {
                if provider.0 != PROVIDER_ID {
                    return Err(SpeechFailure {
                        code: "speech/transcription-failed",
                        message: format!("Unknown speech provider {}", provider.0),
                    });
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

    /// Record that preparation cannot run without an inference engine.
    pub fn prepare(&self) {
        {
            let mut state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
            state.1 = SpeechPreparationState {
                phase: SpeechPreparationPhase::Failed,
                message: Some(UNAVAILABLE.into()),
                ..SpeechPreparationState::default()
            };
        }
        self.publish();
    }

    /// Return a failed or cancelled preparation to `unprepared`.
    pub fn cancel_preparation(&self) {
        {
            let mut state = self.state.lock().unwrap_or_else(|poison| poison.into_inner());
            state.1 = SpeechPreparationState::simple(SpeechPreparationPhase::Unprepared);
        }
        self.publish();
    }

    /// Validate the recording exactly as the oracle controller, then report
    /// that no provider can run.
    pub fn transcribe(&self, request: &TranscriptionRequest) -> SpeechFailure {
        let invalid = |reason: &str| SpeechFailure {
            code: "speech/transcription-failed",
            message: reason.to_owned(),
        };
        if request.audio_base64.len() > MAX_AUDIO_BYTES.div_ceil(3) * 4 {
            return SpeechFailure {
                code: "speech/invalid-audio",
                message: "Audio is invalid or exceeds the configured byte limit".into(),
            };
        }
        let audio = match decode_canonical_base64(&request.audio_base64) {
            Ok(audio) if audio.len() <= MAX_AUDIO_BYTES => audio,
            Ok(_) => return invalid("Audio exceeds the configured byte limit"),
            Err(reason) => return invalid(&reason),
        };
        if let Err(message) = validate_wave_header(&audio, MAX_DURATION_SECONDS) {
            return invalid(&message);
        }
        invalid(UNAVAILABLE)
    }
}

fn build_catalog(selection: &SpeechSelection, preparation: &SpeechPreparationState) -> SpeechCatalog {
    let sources = SenseVoiceConfig::new(String::new()).download_sources();
    SpeechCatalog {
        providers: vec![SpeechProviderView {
            id: SpeechProviderId::from(PROVIDER_ID),
            name: "SenseVoice".into(),
            location: SpeechProviderLocation::HostLocal,
            languages: ["auto", "zh", "en", "yue", "ja", "ko"].map(str::to_owned).to_vec(),
            setup_estimate: Some(SpeechSetupEstimate {
                recommended_disk_bytes: 1_000_000_000,
                expected_memory_bytes: 1_500_000_000,
                minimum_minutes: 2,
                maximum_minutes: 20,
            }),
            download_sources: (!sources.is_empty()).then_some(sources),
            preparation: preparation.clone(),
        }],
        selection: selection.clone(),
        max_audio_bytes: MAX_AUDIO_BYTES,
        max_duration_seconds: MAX_DURATION_SECONDS,
    }
}
