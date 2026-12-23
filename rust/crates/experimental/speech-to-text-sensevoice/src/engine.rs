//! SenseVoice or Qwen3-ASR recognizer and Silero segmentation over the
//! sherpa-onnx C API.
//!
//! The decoding sequence follows the TypeScript `createTranscriber`: feed
//! 512-sample windows into the VAD, decode each completed segment as its own
//! stream, restore the dropped onset of the first segment from the recording,
//! and join the non-empty texts with single spaces.

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::ffi::{
    FeatureConfig, LoadError, OfflineQwen3AsrModelConfig, OfflineRecognizerConfig, OfflineSenseVoiceModelConfig,
    SherpaApi, SileroVadModelConfig, SpeechSegment, VadModelConfig,
};

const SAMPLE_RATE: i32 = 16_000;
const VAD_WINDOW_SAMPLES: usize = 512;
const FEATURE_DIM: i32 = 80;
/// Qwen3-ASR context limit (prompt, audio and generated tokens), the upstream default.
const QWEN3_MAX_TOTAL_LEN: i32 = 512;
/// Most tokens Qwen3-ASR may write for one segment.
const QWEN3_MAX_NEW_TOKENS: i32 = 200;
/// Longest segment handed to Qwen3-ASR. Its audio encoder emits about 12.5
/// tokens per second, so 20 s is about 250 tokens and leaves room in the
/// 512-token context for the prompt and up to 200 written tokens. A 30 s
/// segment would not fit and the model would drop the end of the audio.
const QWEN3_MAX_SEGMENT_SECONDS: f32 = 20.0;

/// Model and VAD files plus the native libraries that run them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineFiles {
    pub onnxruntime: PathBuf,
    pub sherpa_c_api: PathBuf,
    pub model: ModelFiles,
    pub vad: PathBuf,
}

/// The recognizer's own files, by model family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelFiles {
    SenseVoice {
        model: PathBuf,
        tokens: PathBuf,
    },
    /// `tokenizer` is a directory holding `vocab.json`, `merges.txt` and
    /// `tokenizer_config.json`.
    Qwen3Asr {
        conv_frontend: PathBuf,
        encoder: PathBuf,
        decoder: PathBuf,
        tokenizer: PathBuf,
    },
}

impl ModelFiles {
    fn label(&self) -> &'static str {
        match self {
            Self::SenseVoice { .. } => "SenseVoice",
            Self::Qwen3Asr { .. } => "Qwen3-ASR",
        }
    }
}

/// Explicit CPU and segmentation limits for one engine instance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineSettings {
    pub threads: u32,
    pub segment_seconds: f32,
    pub vad_threshold: f32,
    pub min_speech_seconds: f32,
    pub min_silence_seconds: f32,
    pub vad_onset_padding_seconds: f32,
}

/// Failure while loading the native runtime or running a recognition.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Load(#[from] LoadError),
    #[error("{0}")]
    Native(String),
    #[error("speech file path contains an interior NUL byte: {0}")]
    Path(String),
}

/// Native handles and the strings their configs point into. Accessed only under
/// the engine mutex.
struct Handles {
    recognizer: *const c_void,
    vad: *const c_void,
    model: ModelStrings,
    vad_model: CString,
    provider: CString,
}

/// C strings the recognizer config points into, by model family.
enum ModelStrings {
    SenseVoice { model: CString, tokens: CString },
    Qwen3Asr { conv_frontend: CString, encoder: CString, decoder: CString, tokenizer: CString, hotwords: CString },
}

// SAFETY: the handles are opaque pointers into sherpa-onnx objects that are not
// thread-affine. `SenseVoiceEngine` serializes every access through its mutex.
unsafe impl Send for Handles {}

/// One loaded recognizer (SenseVoice or Qwen3-ASR) with its VAD. Recognition
/// calls are serialized.
pub struct SenseVoiceEngine {
    api: SherpaApi,
    settings: EngineSettings,
    handles: Mutex<Handles>,
}

// SAFETY: `handles` is the only mutable native state and is guarded by the mutex.
// `SherpaApi` holds function pointers and immutable library handles.
unsafe impl Sync for SenseVoiceEngine {}
unsafe impl Send for SenseVoiceEngine {}

fn c_string(value: &PathBuf) -> Result<CString, EngineError> {
    CString::new(value.to_string_lossy().as_bytes()).map_err(|_| EngineError::Path(value.display().to_string()))
}

impl SenseVoiceEngine {
    /// Load the native runtime and create the recognizer and VAD.
    ///
    /// # Errors
    /// Returns [`EngineError::Load`] when a native library or symbol is missing,
    /// and [`EngineError::Native`] when sherpa-onnx rejects a model file.
    pub fn load(files: &EngineFiles, settings: EngineSettings) -> Result<Self, EngineError> {
        // SAFETY: the files are the pinned sherpa-onnx v1.13.8 release, verified by `assets`.
        let api = unsafe { SherpaApi::load(&files.onnxruntime, &files.sherpa_c_api) }?;
        let model = match &files.model {
            ModelFiles::SenseVoice { model, tokens } => {
                ModelStrings::SenseVoice { model: c_string(model)?, tokens: c_string(tokens)? }
            }
            ModelFiles::Qwen3Asr { conv_frontend, encoder, decoder, tokenizer } => ModelStrings::Qwen3Asr {
                conv_frontend: c_string(conv_frontend)?,
                encoder: c_string(encoder)?,
                decoder: c_string(decoder)?,
                tokenizer: c_string(tokenizer)?,
                hotwords: CString::default(),
            },
        };
        let mut handles = Handles {
            recognizer: std::ptr::null(),
            vad: std::ptr::null(),
            model,
            vad_model: c_string(&files.vad)?,
            provider: CString::new("cpu").expect("static provider name has no NUL"),
        };
        let language = CString::new("auto").expect("static language has no NUL");
        let recognizer_config = recognizer_config(&handles, &language, settings);
        // SAFETY: the config and the strings it points at outlive this call.
        handles.recognizer = unsafe { (api.create_recognizer)(&recognizer_config) };
        if handles.recognizer.is_null() {
            return Err(EngineError::Native(format!("sherpa-onnx rejected the {} model files", files.model.label())));
        }
        let vad_config = vad_config(&handles, settings);
        let buffer_seconds = settings.segment_seconds + settings.min_silence_seconds + 1.0;
        // SAFETY: as above; the detector copies the configuration it needs.
        handles.vad = unsafe { (api.create_vad)(&vad_config, buffer_seconds) };
        if handles.vad.is_null() {
            // SAFETY: the recognizer was created above and is not used again.
            unsafe { (api.destroy_recognizer)(handles.recognizer) };
            return Err(EngineError::Native("sherpa-onnx rejected the Silero VAD model".into()));
        }
        Ok(Self { api, settings, handles: Mutex::new(handles) })
    }

    /// Transcribe normalized 16 kHz mono samples with a language hint:
    /// `auto`, `zh`, `en`, `yue`, `ja` or `ko`.
    ///
    /// # Errors
    /// Returns [`EngineError::Native`] when sherpa-onnx fails to create a stream
    /// or returns an unreadable result.
    pub fn transcribe(&self, samples: &[f32], language: &str) -> Result<String, EngineError> {
        let hint = CString::new(language).map_err(|_| EngineError::Native("language hint contains NUL".into()))?;
        let handles = self.handles.lock().unwrap_or_else(|poison| poison.into_inner());
        let stream_language = match handles.model {
            ModelStrings::SenseVoice { .. } => {
                let config = recognizer_config(&handles, &hint, self.settings);
                // SAFETY: the recognizer is live; the config strings outlive the call.
                unsafe { (self.api.set_recognizer_config)(handles.recognizer, &config) };
                None
            }
            // Qwen3-ASR takes the hint per stream, as a language name.
            ModelStrings::Qwen3Asr { .. } => {
                qwen3_language(language).map(|name| CString::new(name).expect("static language name has no NUL"))
            }
        };
        // SAFETY: the VAD is live for the life of `self`.
        unsafe { (self.api.vad_reset)(handles.vad) };
        let onset_padding = (f64::from(self.settings.vad_onset_padding_seconds) * f64::from(SAMPLE_RATE)).round() as usize;
        let mut texts = Vec::new();
        let mut first_segment = true;
        for window in samples.chunks(VAD_WINDOW_SAMPLES) {
            // SAFETY: `window` is valid for `len` floats for the duration of the call.
            unsafe { (self.api.vad_accept)(handles.vad, window.as_ptr(), window.len() as i32) };
            self.drain(&handles, samples, stream_language.as_deref(), onset_padding, &mut first_segment, &mut texts)?;
        }
        // SAFETY: the detector is live.
        unsafe { (self.api.vad_flush)(handles.vad) };
        self.drain(&handles, samples, stream_language.as_deref(), onset_padding, &mut first_segment, &mut texts)?;
        Ok(texts.into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" ").trim().to_owned())
    }

    fn drain(
        &self,
        handles: &Handles,
        samples: &[f32],
        language: Option<&CStr>,
        onset_padding: usize,
        first_segment: &mut bool,
        texts: &mut Vec<String>,
    ) -> Result<(), EngineError> {
        // SAFETY: `handles.vad` is live; each segment is destroyed after its samples are copied.
        while unsafe { (self.api.vad_empty)(handles.vad) } == 0 {
            let segment_ptr = unsafe { (self.api.vad_front)(handles.vad) };
            if segment_ptr.is_null() {
                return Err(EngineError::Native("sherpa-onnx returned no speech segment".into()));
            }
            // SAFETY: the pointer is a valid segment until `destroy_segment` below.
            let (start, mut speech) = unsafe {
                let segment: &SpeechSegment = &*segment_ptr;
                let length = usize::try_from(segment.n).unwrap_or(0);
                let copied = if length == 0 || segment.samples.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(segment.samples, length).to_vec()
                };
                let start = usize::try_from(segment.start).unwrap_or(0);
                (self.api.destroy_segment)(segment_ptr);
                (start, copied)
            };
            let start = start.min(samples.len());
            if std::mem::replace(first_segment, false) {
                let from = start.saturating_sub(onset_padding);
                if from < start {
                    let mut restored = samples[from..start].to_vec();
                    restored.append(&mut speech);
                    speech = restored;
                }
            }
            texts.push(self.decode_segment(handles, &speech, language)?);
            // SAFETY: the front segment has been consumed.
            unsafe { (self.api.vad_pop)(handles.vad) };
        }
        Ok(())
    }

    fn decode_segment(
        &self,
        handles: &Handles,
        speech: &[f32],
        language: Option<&CStr>,
    ) -> Result<String, EngineError> {
        // SAFETY: the recognizer is live; the stream is destroyed before returning.
        let stream = unsafe { (self.api.create_stream)(handles.recognizer) };
        if stream.is_null() {
            return Err(EngineError::Native("sherpa-onnx could not create a recognition stream".into()));
        }
        if let Some(language) = language {
            const KEY: &CStr = c"language";
            // SAFETY: the stream is live and both strings outlive the call, which copies them.
            unsafe { (self.api.stream_set_option)(stream, KEY.as_ptr(), language.as_ptr()) };
        }
        // SAFETY: `speech` is valid for its length during these calls.
        let result = unsafe {
            (self.api.accept_waveform)(stream, SAMPLE_RATE, speech.as_ptr(), speech.len() as i32);
            (self.api.decode_stream)(handles.recognizer, stream);
            let json = (self.api.stream_result_json)(stream);
            let raw = if json.is_null() {
                None
            } else {
                let text = CStr::from_ptr(json).to_string_lossy().into_owned();
                (self.api.destroy_result_json)(json);
                Some(text)
            };
            (self.api.destroy_stream)(stream);
            raw
        };
        let raw = result.ok_or_else(|| EngineError::Native("sherpa-onnx returned no recognition result".into()))?;
        let value: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|error| EngineError::Native(format!("unreadable recognition result: {error}")))?;
        Ok(value.get("text").and_then(serde_json::Value::as_str).unwrap_or_default().trim().to_owned())
    }
}

impl Drop for SenseVoiceEngine {
    fn drop(&mut self) {
        let handles = self.handles.get_mut().unwrap_or_else(|poison| poison.into_inner());
        // SAFETY: both handles were created by `load` and are destroyed once, here.
        unsafe {
            (self.api.destroy_vad)(handles.vad);
            (self.api.destroy_recognizer)(handles.recognizer);
        }
    }
}

/// Qwen3-ASR's name for a DSH language code; `auto` (or anything else) lets it detect.
fn qwen3_language(code: &str) -> Option<&'static str> {
    match code {
        "zh" => Some("Chinese"),
        "en" => Some("English"),
        "yue" => Some("Cantonese"),
        "ja" => Some("Japanese"),
        "ko" => Some("Korean"),
        _ => None,
    }
}

fn recognizer_config(handles: &Handles, language: &CString, settings: EngineSettings) -> OfflineRecognizerConfig {
    // SAFETY: every field of the C config is a pointer or a number, so all-zero
    // is a valid value for the unused model families.
    let mut config: OfflineRecognizerConfig = unsafe { std::mem::zeroed() };
    config.feat_config = FeatureConfig { sample_rate: SAMPLE_RATE, feature_dim: FEATURE_DIM };
    match &handles.model {
        ModelStrings::SenseVoice { model, tokens } => {
            config.model_config.sense_voice =
                OfflineSenseVoiceModelConfig { model: model.as_ptr(), language: language.as_ptr(), use_itn: 1 };
            config.model_config.tokens = tokens.as_ptr();
        }
        ModelStrings::Qwen3Asr { conv_frontend, encoder, decoder, tokenizer, hotwords } => {
            // Values from the upstream C example: near-greedy decoding with a fixed seed.
            config.model_config.qwen3_asr = OfflineQwen3AsrModelConfig {
                conv_frontend: conv_frontend.as_ptr(),
                encoder: encoder.as_ptr(),
                decoder: decoder.as_ptr(),
                tokenizer: tokenizer.as_ptr(),
                max_total_len: QWEN3_MAX_TOTAL_LEN,
                max_new_tokens: QWEN3_MAX_NEW_TOKENS,
                temperature: 1e-6,
                top_p: 0.8,
                seed: 42,
                hotwords: hotwords.as_ptr() as *const c_char,
            };
            config.decoding_method = c"greedy_search".as_ptr();
        }
    }
    config.model_config.num_threads = settings.threads as i32;
    config.model_config.debug = 0;
    config.model_config.provider = handles.provider.as_ptr();
    config
}

fn vad_config(handles: &Handles, settings: EngineSettings) -> VadModelConfig {
    // SAFETY: the C config is pointers and numbers; zero is valid for the Ten VAD fields.
    let mut config: VadModelConfig = unsafe { std::mem::zeroed() };
    config.silero_vad = SileroVadModelConfig {
        model: handles.vad_model.as_ptr(),
        threshold: settings.vad_threshold,
        min_silence_duration: settings.min_silence_seconds,
        min_speech_duration: settings.min_speech_seconds,
        window_size: VAD_WINDOW_SAMPLES as i32,
        max_speech_duration: match handles.model {
            ModelStrings::SenseVoice { .. } => settings.segment_seconds,
            ModelStrings::Qwen3Asr { .. } => settings.segment_seconds.min(QWEN3_MAX_SEGMENT_SECONDS),
        },
    };
    config.sample_rate = SAMPLE_RATE;
    config.num_threads = settings.threads as i32;
    config.provider = handles.provider.as_ptr();
    config.debug = 0;
    config
}
