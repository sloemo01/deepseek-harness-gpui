//! Runtime-loaded bindings for the sherpa-onnx C API, shared library v1.13.8.
//!
//! Every struct mirrors `sherpa-onnx/c-api/c-api.h` field for field in header
//! order, so the layout must match the library exactly. The `layout` test pins
//! the sizes that the C compiler reports for the header. Symbols resolve at
//! load time so a missing or incompatible library surfaces as an error instead
//! of a link failure.

#![allow(clippy::too_many_arguments)]

use std::ffi::{c_char, c_float, c_int, c_void};
use std::path::Path;

use libloading::Library;

/// `SherpaOnnxFeatureConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FeatureConfig {
    pub sample_rate: c_int,
    pub feature_dim: c_int,
}

/// `SherpaOnnxOfflineTransducerModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineTransducerModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub joiner: *const c_char,
}

/// `SherpaOnnxOfflineParaformerModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineModelOnly {
    pub model: *const c_char,
}

/// `SherpaOnnxOfflineWhisperModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineWhisperModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub language: *const c_char,
    pub task: *const c_char,
    pub tail_paddings: c_int,
    pub enable_token_timestamps: c_int,
    pub enable_segment_timestamps: c_int,
}

/// `SherpaOnnxOfflineSenseVoiceModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineSenseVoiceModelConfig {
    pub model: *const c_char,
    pub language: *const c_char,
    pub use_itn: c_int,
}

/// `SherpaOnnxOfflineMoonshineModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineMoonshineModelConfig {
    pub preprocessor: *const c_char,
    pub encoder: *const c_char,
    pub uncached_decoder: *const c_char,
    pub cached_decoder: *const c_char,
    pub merged_decoder: *const c_char,
}

/// `SherpaOnnxOfflineFireRedAsrModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineFireRedAsrModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
}

/// `SherpaOnnxOfflineCanaryModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineCanaryModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub src_lang: *const c_char,
    pub tgt_lang: *const c_char,
    pub use_pnc: c_int,
}

/// `SherpaOnnxOfflineFunASRNanoModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineFunAsrNanoModelConfig {
    pub encoder_adaptor: *const c_char,
    pub llm: *const c_char,
    pub embedding: *const c_char,
    pub tokenizer: *const c_char,
    pub system_prompt: *const c_char,
    pub user_prompt: *const c_char,
    pub max_new_tokens: c_int,
    pub temperature: c_float,
    pub top_p: c_float,
    pub seed: c_int,
    pub language: *const c_char,
    pub itn: c_int,
    pub hotwords: *const c_char,
}

/// `SherpaOnnxOfflineQwen3ASRModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineQwen3AsrModelConfig {
    pub conv_frontend: *const c_char,
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub tokenizer: *const c_char,
    pub max_total_len: c_int,
    pub max_new_tokens: c_int,
    pub temperature: c_float,
    pub top_p: c_float,
    pub seed: c_int,
    pub hotwords: *const c_char,
}

/// `SherpaOnnxOfflineCohereTranscribeModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineCohereTranscribeModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub language: *const c_char,
    pub use_punct: c_int,
    pub use_itn: c_int,
}

/// `SherpaOnnxOfflineModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineModelConfig {
    pub transducer: OfflineTransducerModelConfig,
    pub paraformer: OfflineModelOnly,
    pub nemo_ctc: OfflineModelOnly,
    pub whisper: OfflineWhisperModelConfig,
    pub tdnn: OfflineModelOnly,
    pub tokens: *const c_char,
    pub num_threads: c_int,
    pub debug: c_int,
    pub provider: *const c_char,
    pub model_type: *const c_char,
    pub modeling_unit: *const c_char,
    pub bpe_vocab: *const c_char,
    pub telespeech_ctc: *const c_char,
    pub sense_voice: OfflineSenseVoiceModelConfig,
    pub moonshine: OfflineMoonshineModelConfig,
    pub fire_red_asr: OfflineFireRedAsrModelConfig,
    pub dolphin: OfflineModelOnly,
    pub zipformer_ctc: OfflineModelOnly,
    pub canary: OfflineCanaryModelConfig,
    pub wenet_ctc: OfflineModelOnly,
    pub omnilingual: OfflineModelOnly,
    pub medasr: OfflineModelOnly,
    pub funasr_nano: OfflineFunAsrNanoModelConfig,
    pub fire_red_asr_ctc: OfflineModelOnly,
    pub qwen3_asr: OfflineQwen3AsrModelConfig,
    pub cohere_transcribe: OfflineCohereTranscribeModelConfig,
}

/// `SherpaOnnxOfflineLMConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineLmConfig {
    pub model: *const c_char,
    pub scale: c_float,
}

/// `SherpaOnnxHomophoneReplacerConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HomophoneReplacerConfig {
    pub dict_dir: *const c_char,
    pub lexicon: *const c_char,
    pub rule_fsts: *const c_char,
}

/// `SherpaOnnxOfflineRecognizerConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfflineRecognizerConfig {
    pub feat_config: FeatureConfig,
    pub model_config: OfflineModelConfig,
    pub lm_config: OfflineLmConfig,
    pub decoding_method: *const c_char,
    pub max_active_paths: c_int,
    pub hotwords_file: *const c_char,
    pub hotwords_score: c_float,
    pub rule_fsts: *const c_char,
    pub rule_fars: *const c_char,
    pub blank_penalty: c_float,
    pub hr: HomophoneReplacerConfig,
}

/// `SherpaOnnxSileroVadModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SileroVadModelConfig {
    pub model: *const c_char,
    pub threshold: c_float,
    pub min_silence_duration: c_float,
    pub min_speech_duration: c_float,
    pub window_size: c_int,
    pub max_speech_duration: c_float,
}

/// `SherpaOnnxTenVadModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TenVadModelConfig {
    pub model: *const c_char,
    pub threshold: c_float,
    pub min_silence_duration: c_float,
    pub min_speech_duration: c_float,
    pub window_size: c_int,
    pub max_speech_duration: c_float,
}

/// `SherpaOnnxVadModelConfig`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VadModelConfig {
    pub silero_vad: SileroVadModelConfig,
    pub sample_rate: c_int,
    pub num_threads: c_int,
    pub provider: *const c_char,
    pub debug: c_int,
    pub ten_vad: TenVadModelConfig,
}

/// `SherpaOnnxSpeechSegment`. Samples are owned by the detector until
/// `SherpaOnnxDestroySpeechSegment` is called.
#[repr(C)]
pub struct SpeechSegment {
    pub start: c_int,
    pub samples: *mut c_float,
    pub n: c_int,
}

type CreateRecognizer = unsafe extern "C" fn(*const OfflineRecognizerConfig) -> *const c_void;
type DestroyHandle = unsafe extern "C" fn(*const c_void);
type SetRecognizerConfig = unsafe extern "C" fn(*const c_void, *const OfflineRecognizerConfig);
type CreateStream = unsafe extern "C" fn(*const c_void) -> *const c_void;
type AcceptWaveform = unsafe extern "C" fn(*const c_void, c_int, *const c_float, c_int);
type DecodeStream = unsafe extern "C" fn(*const c_void, *const c_void);
type StreamSetOption = unsafe extern "C" fn(*const c_void, *const c_char, *const c_char);
type StreamResultJson = unsafe extern "C" fn(*const c_void) -> *const c_char;
type DestroyResultJson = unsafe extern "C" fn(*const c_char);
type CreateVad = unsafe extern "C" fn(*const VadModelConfig, c_float) -> *const c_void;
type VadAccept = unsafe extern "C" fn(*const c_void, *const c_float, c_int);
type VadEmpty = unsafe extern "C" fn(*const c_void) -> c_int;
type VadFront = unsafe extern "C" fn(*const c_void) -> *const SpeechSegment;
type VadPop = unsafe extern "C" fn(*const c_void);
type VadFlush = unsafe extern "C" fn(*const c_void);
type VadReset = unsafe extern "C" fn(*const c_void);
type DestroySegment = unsafe extern "C" fn(*const SpeechSegment);

/// Resolved sherpa-onnx C API. The libraries stay loaded for the life of the value.
pub struct SherpaApi {
    _onnxruntime: Library,
    _sherpa: Library,
    pub(crate) create_recognizer: CreateRecognizer,
    pub(crate) destroy_recognizer: DestroyHandle,
    pub(crate) set_recognizer_config: SetRecognizerConfig,
    pub(crate) create_stream: CreateStream,
    pub(crate) destroy_stream: DestroyHandle,
    pub(crate) accept_waveform: AcceptWaveform,
    pub(crate) decode_stream: DecodeStream,
    pub(crate) stream_set_option: StreamSetOption,
    pub(crate) stream_result_json: StreamResultJson,
    pub(crate) destroy_result_json: DestroyResultJson,
    pub(crate) create_vad: CreateVad,
    pub(crate) destroy_vad: DestroyHandle,
    pub(crate) vad_accept: VadAccept,
    pub(crate) vad_empty: VadEmpty,
    pub(crate) vad_front: VadFront,
    pub(crate) vad_pop: VadPop,
    pub(crate) vad_flush: VadFlush,
    pub(crate) vad_reset: VadReset,
    pub(crate) destroy_segment: DestroySegment,
}

/// Failure to load or resolve the native library.
#[derive(Debug, thiserror::Error)]
#[error("sherpa-onnx native library {path}: {message}")]
pub struct LoadError {
    pub path: String,
    pub message: String,
}

impl SherpaApi {
    /// Load `libonnxruntime` by its full path, then the C API library, so the
    /// C API's `DT_NEEDED` entry resolves to the already loaded runtime.
    ///
    /// # Safety
    /// The libraries run native initializers. They must be the sherpa-onnx
    /// v1.13.8 release files for this platform.
    pub unsafe fn load(onnxruntime: &Path, sherpa_c_api: &Path) -> Result<Self, LoadError> {
        let open = |path: &Path| {
            // SAFETY: the caller guarantees the file is the matching release library.
            unsafe { Library::new(path) }.map_err(|error| LoadError {
                path: path.display().to_string(),
                message: error.to_string(),
            })
        };
        let onnxruntime_lib = open(onnxruntime)?;
        let sherpa = open(sherpa_c_api)?;
        macro_rules! symbol {
            ($lib:expr, $name:literal, $ty:ty) => {{
                // SAFETY: the symbol type matches the header prototype named by `$name`.
                let symbol: libloading::Symbol<$ty> = unsafe { $lib.get($name) }.map_err(|error| LoadError {
                    path: sherpa_c_api.display().to_string(),
                    message: error.to_string(),
                })?;
                *symbol
            }};
        }
        Ok(Self {
            create_recognizer: symbol!(sherpa, b"SherpaOnnxCreateOfflineRecognizer\0", CreateRecognizer),
            destroy_recognizer: symbol!(sherpa, b"SherpaOnnxDestroyOfflineRecognizer\0", DestroyHandle),
            set_recognizer_config: symbol!(sherpa, b"SherpaOnnxOfflineRecognizerSetConfig\0", SetRecognizerConfig),
            create_stream: symbol!(sherpa, b"SherpaOnnxCreateOfflineStream\0", CreateStream),
            destroy_stream: symbol!(sherpa, b"SherpaOnnxDestroyOfflineStream\0", DestroyHandle),
            accept_waveform: symbol!(sherpa, b"SherpaOnnxAcceptWaveformOffline\0", AcceptWaveform),
            decode_stream: symbol!(sherpa, b"SherpaOnnxDecodeOfflineStream\0", DecodeStream),
            stream_set_option: symbol!(sherpa, b"SherpaOnnxOfflineStreamSetOption\0", StreamSetOption),
            stream_result_json: symbol!(sherpa, b"SherpaOnnxGetOfflineStreamResultAsJson\0", StreamResultJson),
            destroy_result_json: symbol!(sherpa, b"SherpaOnnxDestroyOfflineStreamResultJson\0", DestroyResultJson),
            create_vad: symbol!(sherpa, b"SherpaOnnxCreateVoiceActivityDetector\0", CreateVad),
            destroy_vad: symbol!(sherpa, b"SherpaOnnxDestroyVoiceActivityDetector\0", DestroyHandle),
            vad_accept: symbol!(sherpa, b"SherpaOnnxVoiceActivityDetectorAcceptWaveform\0", VadAccept),
            vad_empty: symbol!(sherpa, b"SherpaOnnxVoiceActivityDetectorEmpty\0", VadEmpty),
            vad_front: symbol!(sherpa, b"SherpaOnnxVoiceActivityDetectorFront\0", VadFront),
            vad_pop: symbol!(sherpa, b"SherpaOnnxVoiceActivityDetectorPop\0", VadPop),
            vad_flush: symbol!(sherpa, b"SherpaOnnxVoiceActivityDetectorFlush\0", VadFlush),
            vad_reset: symbol!(sherpa, b"SherpaOnnxVoiceActivityDetectorReset\0", VadReset),
            destroy_segment: symbol!(sherpa, b"SherpaOnnxDestroySpeechSegment\0", DestroySegment),
            _onnxruntime: onnxruntime_lib,
            _sherpa: sherpa,
        })
    }
}

#[cfg(test)]
mod layout {
    use super::*;
    use std::mem::size_of;

    // Sizes reported by the C compiler for sherpa-onnx v1.13.8 c-api.h on LP64.
    #[test]
    fn struct_sizes_match_c_header() {
        assert_eq!(size_of::<OfflineModelConfig>(), C_MODEL_CONFIG_SIZE);
        assert_eq!(size_of::<OfflineRecognizerConfig>(), C_RECOGNIZER_CONFIG_SIZE);
        assert_eq!(size_of::<VadModelConfig>(), C_VAD_CONFIG_SIZE);
        assert_eq!(size_of::<SpeechSegment>(), C_SPEECH_SEGMENT_SIZE);
    }

    const C_MODEL_CONFIG_SIZE: usize = 504;
    const C_RECOGNIZER_CONFIG_SIZE: usize = 608;
    const C_VAD_CONFIG_SIZE: usize = 88;
    const C_SPEECH_SEGMENT_SIZE: usize = 24;
}
