//! Engine tests against the real sherpa-onnx runtime and SenseVoice model.
//!
//! `transcribes_model_test_wav` runs only when `DSH_SENSEVOICE_TEST_ASSETS`
//! names an extracted asset directory (see that test). `prepares_from_mirror`
//! is ignored by default; it downloads from `DSH_SENSEVOICE_TEST_MIRROR_URL`.

use std::path::{Path, PathBuf};

use dsh_experimental_speech_to_text_sensevoice::assets;
use dsh_experimental_speech_to_text_sensevoice::engine::{EngineFiles, EngineSettings, SenseVoiceEngine};
use dsh_experimental_speech_to_text_sensevoice::units::u077b::{SenseVoiceConfig, pcm16_samples_from_canonical_wave};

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
        model: root.join("model/model.int8.onnx"),
        tokens: root.join("model/tokens.txt"),
        vad: root.join("silero_vad.onnx"),
    }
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
    let config = SenseVoiceConfig::new(data_root.display().to_string());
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
    let mut config = SenseVoiceConfig::new(data_root.display().to_string());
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
