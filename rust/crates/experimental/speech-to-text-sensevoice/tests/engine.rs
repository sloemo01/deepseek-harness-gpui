//! Engine tests against the real sherpa-onnx runtime and the SenseVoice or
//! Qwen3-ASR model.
//!
//! `transcribes_model_test_wav` runs only when `DSH_SENSEVOICE_TEST_ASSETS`
//! names an extracted asset directory, and `qwen3_transcribes_test_wavs` only
//! when `DSH_QWEN3_ASR_TEST_ASSETS` does (see those tests). `prepares_from_mirror`
//! is ignored by default; it downloads from `DSH_SENSEVOICE_TEST_MIRROR_URL`.

use std::path::{Path, PathBuf};

use dsh_experimental_speech_to_text_sensevoice::assets;
use dsh_experimental_speech_to_text_sensevoice::engine::{EngineFiles, EngineSettings, ModelFiles, SenseVoiceEngine};
use dsh_experimental_speech_to_text_sensevoice::units::u077b::{
    SenseVoiceConfig, SpeechModel, pcm16_samples_from_canonical_wave,
};

fn settings() -> EngineSettings {
    EngineSettings {
        threads: 2,
        segment_seconds: 30.0,
        vad_threshold: 0.5,
        min_speech_seconds: 0.25,
        min_silence_seconds: 0.5,
        vad_onset_padding_seconds: 0.3,
    }
}

/// Directory layout expected by `DSH_SENSEVOICE_TEST_ASSETS`:
/// `lib/` with the two sherpa-onnx libraries, `model/` with `model.int8.onnx`
/// and `tokens.txt`, `silero_vad.onnx`, and `test_wavs/en.wav`.
fn assets_root() -> Option<PathBuf> {
    std::env::var_os("DSH_SENSEVOICE_TEST_ASSETS").map(PathBuf::from)
}

fn files_under(root: &Path) -> EngineFiles {
    let library = |name: &str| {
        root.join("lib").join(format!("lib{name}{}", std::env::consts::DLL_SUFFIX))
    };
    EngineFiles {
        onnxruntime: library("onnxruntime"),
        sherpa_c_api: library("sherpa-onnx-c-api"),
        model: ModelFiles::SenseVoice {
            model: root.join("model/model.int8.onnx"),
            tokens: root.join("model/tokens.txt"),
        },
        vad: root.join("silero_vad.onnx"),
    }
}

/// Directory layout expected by `DSH_QWEN3_ASR_TEST_ASSETS`: `lib/` with the
/// two sherpa-onnx libraries, `model/` with the extracted Qwen3-ASR archive
/// (`conv_frontend.onnx`, `encoder.int8.onnx`, `decoder.int8.onnx`,
/// `tokenizer/`, `test_wavs/`), and `silero_vad.onnx`.
#[test]
fn qwen3_transcribes_test_wavs() {
    let Some(root) = std::env::var_os("DSH_QWEN3_ASR_TEST_ASSETS").map(PathBuf::from) else {
        eprintln!("skipped: DSH_QWEN3_ASR_TEST_ASSETS is not set");
        return;
    };
    let library = |name: &str| root.join("lib").join(format!("lib{name}{}", std::env::consts::DLL_SUFFIX));
    let model = root.join("model");
    let files = EngineFiles {
        onnxruntime: library("onnxruntime"),
        sherpa_c_api: library("sherpa-onnx-c-api"),
        model: ModelFiles::Qwen3Asr {
            conv_frontend: model.join("conv_frontend.onnx"),
            encoder: model.join("encoder.int8.onnx"),
            decoder: model.join("decoder.int8.onnx"),
            tokenizer: model.join("tokenizer"),
        },
        vad: root.join("silero_vad.onnx"),
    };
    let started = std::time::Instant::now();
    let engine = SenseVoiceEngine::load(&files, settings()).expect("Qwen3-ASR loads");
    eprintln!("load: {:.2}s", started.elapsed().as_secs_f64());
    let mut wavs: Vec<PathBuf> = std::fs::read_dir(model.join("test_wavs"))
        .expect("test_wavs is readable")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "wav"))
        .collect();
    wavs.sort();
    assert!(!wavs.is_empty(), "no test WAVs");
    for wav_path in wavs {
        let wav = std::fs::read(&wav_path).expect("WAV is readable");
        let Ok((samples, seconds)) = pcm16_samples_from_canonical_wave(&wav, 16 * 1024 * 1024) else {
            eprintln!("{}: not a canonical 16 kHz mono WAV, skipped", wav_path.display());
            continue;
        };
        let started = std::time::Instant::now();
        let text = engine.transcribe(&samples, "auto").expect("transcription succeeds");
        let took = started.elapsed().as_secs_f64();
        eprintln!("{} ({seconds:.2}s audio, {took:.2}s): {text}", wav_path.file_name().unwrap().to_string_lossy());
        assert!(!text.is_empty(), "Qwen3-ASR returned no text for {}", wav_path.display());
        assert!(!text.contains("<asr_text>") && !text.starts_with("language "), "prompt leaked: {text}");
    }
    // A language hint reaches the model as a per-stream option.
    let ja = std::fs::read(model.join("test_wavs/ja1.wav")).expect("ja1.wav is readable");
    let (samples, _) = pcm16_samples_from_canonical_wave(&ja, 16 * 1024 * 1024).expect("canonical ja1.wav");
    let text = engine.transcribe(&samples, "ja").expect("hinted transcription succeeds");
    eprintln!("ja1.wav with the ja hint: {text}");
    assert!(text.contains("運動"), "unexpected Japanese transcript: {text}");
}

#[test]
fn transcribes_model_test_wav() {
    let Some(root) = assets_root() else {
        eprintln!("skipped: DSH_SENSEVOICE_TEST_ASSETS is not set");
        return;
    };
    let engine = SenseVoiceEngine::load(&files_under(&root), settings()).expect("engine loads");
    let wav = std::fs::read(root.join("test_wavs/en.wav")).expect("en.wav is readable");
    let (samples, seconds) = pcm16_samples_from_canonical_wave(&wav, 4 * 1024 * 1024).expect("canonical 16 kHz WAV");
    let text = engine.transcribe(&samples, "en").expect("transcription succeeds");
    eprintln!("en.wav ({seconds:.2}s): {text}");
    assert!(!text.is_empty(), "SenseVoice returned no text for en.wav");
    assert!(text.to_lowercase().contains("the"), "unexpected transcript: {text}");
}

#[tokio::test]
#[ignore = "downloads the pinned release archives (over 1 GB)"]
async fn prepares_from_default_release() {
    let data_root = std::env::temp_dir().join(format!("sensevoice-release-{}", std::process::id()));
    let config = SenseVoiceConfig::new(data_root.display().to_string()).with_model(SpeechModel::SenseVoice);
    let reported = std::sync::atomic::AtomicU64::new(0);
    let files = assets::ensure_files(&config, &|progress| {
        if progress.resource == "SenseVoice model" {
            use std::sync::atomic::Ordering::Relaxed;
            let previous = reported.load(Relaxed);
            if progress.completed_bytes - previous >= 64 * 1024 * 1024
                || progress.total_bytes == Some(progress.completed_bytes)
            {
                reported.store(progress.completed_bytes, Relaxed);
                eprintln!("SenseVoice model: {} / {:?} bytes", progress.completed_bytes, progress.total_bytes);
            }
        }
    }).await.expect("default assets are fetched and verified");
    assert!(reported.into_inner() > 0, "the model download reports byte progress");
    if let Some(wav_path) = std::env::var_os("DSH_SENSEVOICE_TEST_WAV") {
        let engine = SenseVoiceEngine::load(&files, settings()).expect("engine loads");
        let wav = std::fs::read(wav_path).expect("test WAV is readable");
        let (samples, seconds) = pcm16_samples_from_canonical_wave(&wav, 4 * 1024 * 1024).expect("canonical 16 kHz WAV");
        let text = engine.transcribe(&samples, "en").expect("transcription succeeds");
        eprintln!("en.wav ({seconds:.2}s): {text}");
        assert!(text.to_lowercase().contains("the"), "unexpected transcript: {text}");
    }
    std::fs::remove_dir_all(data_root).expect("remove test assets");
}

#[tokio::test]
#[ignore = "downloads the release archives from DSH_SENSEVOICE_TEST_MIRROR_URL"]
async fn prepares_from_mirror() {
    let mirror = std::env::var("DSH_SENSEVOICE_TEST_MIRROR_URL").expect("mirror base URL");
    let data_root = std::env::temp_dir().join(format!("sensevoice-mirror-{}", std::process::id()));
    let mut config = SenseVoiceConfig::new(data_root.display().to_string()).with_model(SpeechModel::SenseVoice);
    config.native_library_url = format!("{mirror}/sherpa-onnx-native.tar.bz2");
    config.model_archive_url = format!("{mirror}/sensevoice-model.tar.bz2");
    config.vad_model_url = format!("{mirror}/silero_vad.onnx");
    let files = assets::ensure_files(&config, &|_| {}).await.expect("assets are fetched and verified");
    let engine = tokio::task::spawn_blocking(move || SenseVoiceEngine::load(&files, settings()))
        .await
        .expect("loader joins")
        .expect("engine loads");
    if let Some(wav_path) = std::env::var_os("DSH_SENSEVOICE_TEST_WAV") {
        let wav = std::fs::read(wav_path).expect("test WAV is readable");
        let (samples, _) = pcm16_samples_from_canonical_wave(&wav, 4 * 1024 * 1024).expect("canonical 16 kHz WAV");
        let text = engine.transcribe(&samples, "auto").expect("transcription succeeds");
        assert!(!text.is_empty(), "SenseVoice returned no text");
    }
    std::fs::remove_dir_all(&data_root).ok();
}
