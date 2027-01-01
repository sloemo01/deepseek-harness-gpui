//! Release-pinned speech runtime files (SenseVoice or Qwen3-ASR): download,
//! verify, and extract.
//!
//! Each managed file is checked against a SHA-256 digest fixed in this module.
//! Archives are verified as they stream to disk and deleted after their
//! members are extracted, so the 1 GB multi-precision model archive never stays
//! in the data root.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}};

use futures::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::engine::{EngineFiles, ModelFiles};
use crate::units::u077b::{SenseVoiceConfig, SenseVoicePrecision, SpeechModel};

/// sherpa-onnx native library directory name under the data root.
const NATIVE_DIR: &str = "native/sherpa-onnx-v1.13.8";
/// Model directory name under the data root.
const MODEL_DIR: &str = "models/sensevoice-onnx";
/// Qwen3-ASR model directory name under the data root.
const QWEN3_MODEL_DIR: &str = "models/qwen3-asr-0.6b-int8-2026-03-25";
/// Qwen3-ASR int8 archive digest, as GitHub publishes it for the `asr-models` release asset.
const QWEN3_ARCHIVE_SHA256: &str = "393f8a14e2f5fb96746aaab342997a40641001fbd5bf9592a080a8329178ee96";
/// Qwen3-ASR model files, each with its digest inside the archive.
const QWEN3_ONNX_FILES: [(&str, Option<&str>); 3] = [
    ("conv_frontend.onnx", Some("d22dc4423e0940e49884e903d2ea2f7e5567c14fc1aed97e4e26d6b8f208ef9e")),
    ("encoder.int8.onnx", Some("60748d3e6744a57c9c91e1b17424a6c2990567e8adceb0783940c03ed98fa9d9")),
    ("decoder.int8.onnx", Some("4f6885be5959ae26af3089d38ee7972c5fafbeeb1cf8d5e76eab6d8b61ca5771")),
];
/// Files sherpa-onnx requires in the Qwen3-ASR `tokenizer/` directory.
const QWEN3_TOKENIZER_FILES: [(&str, Option<&str>); 3] = [
    ("vocab.json", Some("ca10d7e9fb3ed18575dd1e277a2579c16d108e32f27439684afa0e10b1440910")),
    ("merges.txt", Some("8831e4f1a044471340f7c0a83d7bd71306a5b867e95fd870f74d0c5308a904d5")),
    ("tokenizer_config.json", Some("4942d005604266809309cabc9f4e9cb89ce855d59b14681fdc0e1cc62ea26c4c")),
];
/// Written after a verified extraction; its content is the archive digest.
const QWEN3_COMPLETE_MARKER: &str = ".complete";
/// VAD model path under the data root.
const VAD_RELATIVE_PATH: &str = "models/silero/silero_vad.onnx";
/// SenseVoice model archive digest, pinned to the 2024-07-17 release.
const MODEL_ARCHIVE_SHA256: &str = "f6b2a72ebcb1ac7a764d4cfccd886e6bcb2a95c4657c2199d0ba95ed4b9ea71a";
const MODEL_INT8_SHA256: &str = "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51";
const MODEL_FP32_SHA256: &str = "977016bd9c79f9eb343430b5cc305e07ab64d5212dff41b0dcfa1694bee9a8cb";
const TOKENS_SHA256: &str = "f449eb28dc567533d7fa59be34e2abca8784f771850c78a47fb731a31429a1dc";
/// Silero VAD digest from the GitHub `asr-models` release.
const VAD_SHA256: &str = "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6";

pub(crate) struct NativeRelease {
    pub(crate) url: &'static str,
    sha256: &'static str,
    onnxruntime: &'static str,
    sherpa_c_api: &'static str,
}

pub(crate) const fn native_release() -> Option<NativeRelease> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(NativeRelease {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-linux-x64-shared-lib.tar.bz2",
            sha256: "3892d184be41027e18165e67f549cd4e4cdd8dcd73ac5579e97afd55e14e30b6",
            onnxruntime: "libonnxruntime.so",
            sherpa_c_api: "libsherpa-onnx-c-api.so",
        })
    } else if cfg!(all(target_os = "macos", any(target_arch = "aarch64", target_arch = "x86_64"))) {
        Some(NativeRelease {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-osx-universal2-shared-lib.tar.bz2",
            sha256: "c1cca5b4a1867543e27d42fbea513983e73f629d0aa53b43b51555a71d2108d9",
            onnxruntime: "libonnxruntime.dylib",
            sherpa_c_api: "libsherpa-onnx-c-api.dylib",
        })
    } else {
        None
    }
}

/// Byte progress of one download, reported at most once per chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadProgress {
    pub resource: String,
    pub completed_bytes: u64,
    pub total_bytes: Option<u64>,
}

/// Failure while acquiring or verifying a runtime file.
#[derive(Debug, thiserror::Error)]
pub enum AssetError {
    #[error("Local speech recognition is not supported on {os}/{arch}")]
    UnsupportedPlatform { os: &'static str, arch: &'static str },
    #[error("download of {resource} failed: {message}")]
    Network { resource: String, message: String },
    #[error("download of {resource} returned HTTP {status}")]
    Http { resource: String, status: u16 },
    #[error("{resource} failed SHA-256 verification")]
    Checksum { resource: String },
    #[error("archive {archive} does not contain {member}")]
    MissingMember { archive: String, member: String },
    #[error("archive {archive} is unreadable: {message}")]
    Archive { archive: String, message: String },
    #[error("I/O failed for {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
}

fn io_error(path: &Path, source: io::Error) -> AssetError {
    AssetError::Io { path: path.display().to_string(), source }
}

/// Whether every managed runtime and model file is already present, without
/// hashing them (oracle `inspectRuntime` at startup). `ensure_files` still
/// verifies each file before loading.
pub fn installed(config: &SenseVoiceConfig) -> bool {
    let Some(native) = native_release() else {
        return false;
    };
    let data_root = PathBuf::from(&config.data_root);
    let native_dir = data_root.join(NATIVE_DIR);
    let vad = match &config.vad_model_path {
        Some(path) => PathBuf::from(path),
        None => data_root.join(VAD_RELATIVE_PATH),
    };
    let model_ready = match model_files(config) {
        ModelFiles::SenseVoice { model, tokens } => model.is_file() && tokens.is_file(),
        files @ ModelFiles::Qwen3Asr { .. } => {
            qwen3_paths(&files).iter().all(|path| path.is_file())
                && (config.model_directory.is_some() || qwen3_marker_matches(&model_root(config)))
        }
    };
    model_ready
        && [native_dir.join(native.onnxruntime), native_dir.join(native.sherpa_c_api), vad]
            .iter()
            .all(|path| path.is_file())
}

/// Every model and VAD file the selected model loads, as absolute paths.
pub fn model_paths(config: &SenseVoiceConfig) -> Vec<PathBuf> {
    let mut paths = match model_files(config) {
        ModelFiles::SenseVoice { model, tokens } => vec![model, tokens],
        files @ ModelFiles::Qwen3Asr { .. } => qwen3_paths(&files),
    };
    paths.push(match &config.vad_model_path {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(&config.data_root).join(VAD_RELATIVE_PATH),
    });
    paths
}

/// Directory holding the selected model's files.
fn model_root(config: &SenseVoiceConfig) -> PathBuf {
    match &config.model_directory {
        Some(directory) => PathBuf::from(directory),
        None => PathBuf::from(&config.data_root).join(match config.model {
            SpeechModel::Qwen3Asr => QWEN3_MODEL_DIR,
            SpeechModel::SenseVoice => MODEL_DIR,
        }),
    }
}

/// Where the selected model's files live.
fn model_files(config: &SenseVoiceConfig) -> ModelFiles {
    let root = model_root(config);
    match config.model {
        SpeechModel::SenseVoice => ModelFiles::SenseVoice {
            model: root.join(match config.precision {
                SenseVoicePrecision::Int8 => "model.int8.onnx",
                SenseVoicePrecision::Fp32 => "model.onnx",
            }),
            tokens: root.join("tokens.txt"),
        },
        SpeechModel::Qwen3Asr => ModelFiles::Qwen3Asr {
            conv_frontend: root.join(QWEN3_ONNX_FILES[0].0),
            encoder: root.join(QWEN3_ONNX_FILES[1].0),
            decoder: root.join(QWEN3_ONNX_FILES[2].0),
            tokenizer: root.join("tokenizer"),
        },
    }
}

/// Every file a Qwen3-ASR load needs, including the tokenizer's.
fn qwen3_paths(files: &ModelFiles) -> Vec<PathBuf> {
    let ModelFiles::Qwen3Asr { conv_frontend, encoder, decoder, tokenizer } = files else {
        return Vec::new();
    };
    let mut paths = vec![conv_frontend.clone(), encoder.clone(), decoder.clone()];
    paths.extend(QWEN3_TOKENIZER_FILES.iter().map(|(name, _)| tokenizer.join(name)));
    paths
}

/// Whether the managed Qwen3-ASR directory came from the pinned archive.
fn qwen3_marker_matches(root: &Path) -> bool {
    fs::read_to_string(root.join(QWEN3_COMPLETE_MARKER)).is_ok_and(|text| text.trim() == QWEN3_ARCHIVE_SHA256)
}

async fn qwen3_files_match(root: &Path, tokenizer: &Path) -> Result<bool, AssetError> {
    let models = QWEN3_ONNX_FILES.map(|(name, digest)| (root.join(name), digest));
    let tokens = QWEN3_TOKENIZER_FILES.map(|(name, digest)| (tokenizer.join(name), digest));
    for (path, digest) in models.into_iter().chain(tokens) {
        if let Some(digest) = digest && !file_matches(&path, digest).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Make the native library, model, tokens, and VAD available under the configured
/// data root, downloading any missing or mismatched managed file.
///
/// # Errors
/// Returns the first download, verification, extraction, or filesystem failure.
pub async fn ensure_files(
    config: &SenseVoiceConfig,
    report: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> Result<EngineFiles, AssetError> {
    let native = native_release().ok_or(AssetError::UnsupportedPlatform {
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
    })?;
    let data_root = PathBuf::from(&config.data_root);
    let client = reqwest::Client::new();

    let native_dir = data_root.join(NATIVE_DIR);
    let onnxruntime = native_dir.join(native.onnxruntime);
    let sherpa_c_api = native_dir.join(native.sherpa_c_api);
    if !(onnxruntime.is_file() && sherpa_c_api.is_file()) {
        let archive = data_root.join("downloads").join("sherpa-onnx-native.tar.bz2");
        let archive = download_verified(&client, &config.native_library_url, &archive, native.sha256, "sherpa-onnx runtime", report).await?;
        let members = vec![
            Member { name: native.onnxruntime.into(), parent: None, destination: onnxruntime.clone(), sha256: None },
            Member { name: native.sherpa_c_api.into(), parent: None, destination: sherpa_c_api.clone(), sha256: None },
        ];
        extract_members(archive, members).await?;
    }

    let model = model_files(config);
    match &model {
        ModelFiles::SenseVoice { model, tokens } => {
            let model_sha = match config.precision {
                SenseVoicePrecision::Int8 => MODEL_INT8_SHA256,
                SenseVoicePrecision::Fp32 => MODEL_FP32_SHA256,
            };
            if config.model_directory.is_none()
                && !(file_matches(model, model_sha).await? && file_matches(tokens, TOKENS_SHA256).await?)
            {
                let archive = data_root.join("downloads").join("sensevoice-model.tar.bz2");
                let archive = download_verified(
                    &client,
                    &config.model_archive_url,
                    &archive,
                    MODEL_ARCHIVE_SHA256,
                    "SenseVoice model",
                    report,
                )
                .await?;
                let member = |path: &Path, sha256| Member {
                    name: file_name(path),
                    parent: None,
                    destination: path.to_path_buf(),
                    sha256: Some(sha256),
                };
                extract_members(archive, vec![member(model, model_sha), member(tokens, TOKENS_SHA256)]).await?;
            }
        }
        ModelFiles::Qwen3Asr { tokenizer, .. } => {
            let root = model_root(config);
            let present = qwen3_paths(&model).iter().all(|path| path.is_file());
            if config.model_directory.is_none()
                && !(present && qwen3_marker_matches(&root) && qwen3_files_match(&root, tokenizer).await?)
            {
                // A partial or older extraction is replaced as a whole.
                let _ = fs::remove_file(root.join(QWEN3_COMPLETE_MARKER));
                let archive = data_root.join("downloads").join("qwen3-asr-model.tar.bz2");
                let archive = download_verified(
                    &client,
                    &config.model_archive_url,
                    &archive,
                    QWEN3_ARCHIVE_SHA256,
                    "Qwen3-ASR model",
                    report,
                )
                .await?;
                let mut members: Vec<Member> = QWEN3_ONNX_FILES
                    .iter()
                    .map(|(name, sha256)| Member {
                        name: (*name).into(),
                        parent: None,
                        destination: root.join(name),
                        sha256: *sha256,
                    })
                    .collect();
                members.extend(QWEN3_TOKENIZER_FILES.iter().map(|(name, sha256)| Member {
                    name: (*name).into(),
                    parent: Some("tokenizer"),
                    destination: tokenizer.join(name),
                    sha256: *sha256,
                }));
                extract_members(archive, members).await?;
                let marker = root.join(QWEN3_COMPLETE_MARKER);
                tokio::fs::write(&marker, QWEN3_ARCHIVE_SHA256).await.map_err(|error| io_error(&marker, error))?;
            }
        }
    }

    let vad = match &config.vad_model_path {
        Some(path) => PathBuf::from(path),
        None => data_root.join(VAD_RELATIVE_PATH),
    };
    if config.vad_model_path.is_none() && !file_matches(&vad, VAD_SHA256).await? {
        let staged = download_verified(&client, &config.vad_model_url, &vad, VAD_SHA256, "Silero VAD model", report).await?;
        tokio::fs::rename(&staged.0, &vad).await.map_err(|error| io_error(&vad, error))?;
    }

    Ok(EngineFiles { onnxruntime, sherpa_c_api, model, vad })
}

/// Hash a file on a blocking thread. A missing file is a mismatch, not an error.
async fn file_matches(path: &Path, expected: &str) -> Result<bool, AssetError> {
    let path = path.to_path_buf();
    let expected = expected.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut file = match File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(io_error(&path, error)),
        };
        let mut hasher = Sha256::new();
        io::copy(&mut file, &mut HashWriter(&mut hasher)).map_err(|error| io_error(&path, error))?;
        Ok(hex::encode(hasher.finalize()) == expected)
    })
    .await
    .unwrap_or_else(|join| Err(AssetError::Io { path: String::new(), source: io::Error::other(join) }))
}

/// An owned temporary file; cancellation or error removes only this attempt's data.
struct StagedFile(PathBuf);

impl StagedFile {
    fn create(destination: &Path) -> io::Result<(File, Self)> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = destination.with_file_name(format!(".dsh-speech-{}-{id}.part", std::process::id()));
            match OpenOptions::new().create_new(true).write(true).open(&path) {
                Ok(file) => return Ok((file, Self(path))),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Download next to the destination and verify before handing the file to the caller.
async fn download_verified(
    client: &reqwest::Client,
    url: &str,
    destination: &Path,
    expected_sha256: &str,
    resource: &str,
    report: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> Result<StagedFile, AssetError> {
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|error| io_error(parent, error))?;
    }
    let network = |error: reqwest::Error| AssetError::Network { resource: resource.into(), message: error.without_url().to_string() };
    let response = client.get(url).send().await.map_err(network)?;
    let status = response.status();
    if !status.is_success() {
        return Err(AssetError::Http { resource: resource.into(), status: status.as_u16() });
    }
    let total_bytes = response.content_length();
    let dest = destination.to_path_buf();
    let (file, partial) = tokio::task::spawn_blocking(move || StagedFile::create(&dest)).await
        .map_err(|join| io_error(destination, io::Error::other(join)))?
        .map_err(|error| io_error(destination, error))?;
    let mut file = tokio::fs::File::from_std(file);
    let mut hasher = Sha256::new();
    let mut completed_bytes = 0u64;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(network)?;
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(|error| io_error(&partial.0, error))?;
        completed_bytes += chunk.len() as u64;
        report(DownloadProgress { resource: resource.into(), completed_bytes, total_bytes });
    }
    file.flush().await.map_err(|error| io_error(&partial.0, error))?;
    drop(file);
    if hex::encode(hasher.finalize()) != expected_sha256 {
        return Err(AssetError::Checksum { resource: resource.into() });
    }
    Ok(partial)
}

/// Download the gzip file at `url`, check it against `sha256`, and put its
/// content at `destination`.
///
/// # Errors
/// Returns the first download, verification, extraction, or filesystem failure.
pub async fn fetch_gzip(
    client: &reqwest::Client,
    url: &str,
    destination: &Path,
    sha256: &str,
    resource: &str,
    report: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> Result<(), AssetError> {
    let archive = download_verified(client, url, destination, sha256, resource, report).await?;
    let (file, name) = (destination.to_path_buf(), resource.to_owned());
    tokio::task::spawn_blocking(move || {
        let packed = File::open(&archive.0).map_err(|error| io_error(&archive.0, error))?;
        let (mut unpacked, staged) = StagedFile::create(&file).map_err(|error| io_error(&file, error))?;
        io::copy(&mut flate2::read::GzDecoder::new(packed), &mut unpacked)
            .map_err(|error| AssetError::Archive { archive: name, message: error.to_string() })?;
        fs::rename(&staged.0, &file).map_err(|error| io_error(&file, error))
    })
    .await
    .unwrap_or_else(|join| Err(io_error(destination, io::Error::other(join))))
}

/// One archive member to extract. A digest, when present, is verified before publishing.
struct Member {
    name: String,
    /// Name of the directory the member must sit in, when the file name alone is ambiguous.
    parent: Option<&'static str>,
    destination: PathBuf,
    sha256: Option<&'static str>,
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Dropping the preparation stops new reads by the blocking archive worker.
struct StopExtraction(Arc<AtomicBool>);

impl Drop for StopExtraction {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

struct ArchiveRead<'a> {
    file: File,
    stopped: &'a AtomicBool,
}

impl Read for ArchiveRead<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.stopped.load(Ordering::Relaxed) {
            Err(io::Error::other("speech preparation cancelled"))
        } else {
            self.file.read(buf)
        }
    }
}

/// Extract the named members, publishing only complete files next to their staging files.
async fn extract_members(archive: StagedFile, members: Vec<Member>) -> Result<(), AssetError> {
    let stop = StopExtraction(Arc::default());
    let stopped = Arc::clone(&stop.0);
    let result = tokio::task::spawn_blocking(move || {
        let archive = archive;
        let archive_name = archive.0.display().to_string();
        let archive_error = |message: String| AssetError::Archive { archive: archive_name.clone(), message };
        let file = File::open(&archive.0).map_err(|error| io_error(&archive.0, error))?;
        let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(ArchiveRead { file, stopped: &stopped }));
        let mut found = vec![false; members.len()];
        for entry in tar.entries().map_err(|error| archive_error(error.to_string()))? {
            let mut entry = entry.map_err(|error| archive_error(error.to_string()))?;
            let path = entry.path().map_err(|error| archive_error(error.to_string()))?.into_owned();
            let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else { continue };
            if path.components().any(|component| component.as_os_str() == "test_wavs") {
                continue;
            }
            let parent = path.parent().and_then(Path::file_name).and_then(|name| name.to_str());
            let Some(index) = members.iter().position(|member| {
                member.name == file_name && member.parent.is_none_or(|expected| parent == Some(expected))
            }) else {
                continue;
            };
            if found[index] {
                continue;
            }
            let member = &members[index];
            if let Some(parent) = member.destination.parent() {
                fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
            }
            let (output, partial) = StagedFile::create(&member.destination)
                .map_err(|error| io_error(&member.destination, error))?;
            let mut output = output;
            let mut hasher = Sha256::new();
            {
                let mut writer = HashingFile { file: &mut output, hasher: &mut hasher };
                io::copy(&mut entry, &mut writer).map_err(|error| io_error(&partial.0, error))?;
            }
            output.flush().map_err(|error| io_error(&partial.0, error))?;
            drop(output);
            if let Some(expected) = member.sha256 {
                if hex::encode(hasher.finalize()) != expected {
                    return Err(AssetError::Checksum { resource: member.name.clone() });
                }
            }
            if stopped.load(Ordering::Relaxed) {
                return Err(archive_error("speech preparation cancelled".into()));
            }
            fs::rename(&partial.0, &member.destination).map_err(|error| io_error(&member.destination, error))?;
            found[index] = true;
        }
        for (member, found) in members.iter().zip(found) {
            if !found {
                return Err(AssetError::MissingMember { archive: archive_name.clone(), member: member.name.clone() });
            }
        }
        Ok(())
    })
    .await
    .unwrap_or_else(|join| Err(AssetError::Io { path: String::new(), source: io::Error::other(join) }));
    drop(stop);
    result
}

/// Digest sink for `io::copy` over an in-memory or blocking reader.
struct HashWriter<'a>(&'a mut Sha256);

impl Write for HashWriter<'_> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0.update(buffer);
        Ok(buffer.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Writes to a file while updating a digest, so one pass both stores and verifies.
struct HashingFile<'a> {
    file: &'a mut File,
    hasher: &'a mut Sha256,
}

impl Write for HashingFile<'_> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.hasher.update(buffer);
        self.file.write_all(buffer)?;
        Ok(buffer.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn cancelling_a_staged_download_does_not_leave_or_remove_a_retrys_file() {
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let fixture = Fixture(std::env::temp_dir().join(format!("dsh-speech-staging-{}-{unique}", std::process::id())));
        fs::create_dir(&fixture.0).unwrap();
        let target = fixture.0.join("model.tar.bz2");
        let first = target.clone();
        let (ready, started) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            let (file, staged) = StagedFile::create(&first).unwrap();
            drop(file);
            ready.send(staged.0.clone()).unwrap();
            std::future::pending::<()>().await;
            drop(staged);
        });
        let cancelled_file = started.await.unwrap();
        let (file, retry) = StagedFile::create(&target).unwrap();
        drop(file);
        assert_ne!(cancelled_file, retry.0);
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert!(!cancelled_file.exists());
        assert!(retry.0.exists());
    }

    #[tokio::test]
    async fn a_compressed_file_is_checked_and_unpacked() {
        use std::io::{BufRead, BufReader, Write};
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let fixture = Fixture(std::env::temp_dir().join(format!("dsh-gzip-{}-{unique}", std::process::id())));
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        packed.write_all(b"the model").unwrap();
        let packed = packed.finish().unwrap();
        let digest = hex::encode(Sha256::digest(&packed));
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.gz", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for connection in server.incoming().take(2) {
                let mut connection = connection.unwrap();
                let mut head = BufReader::new(connection.try_clone().unwrap()).lines();
                while head.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                write!(connection, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", packed.len()).unwrap();
                connection.write_all(&packed).unwrap();
            }
        });
        let (client, file) = (reqwest::Client::new(), fixture.0.join("model"));
        let wrong = fetch_gzip(&client, &url, &file, "0", "model", &|_| {}).await;
        assert!(matches!(wrong, Err(AssetError::Checksum { resource }) if resource == "model") && !file.exists());
        fetch_gzip(&client, &url, &file, &digest, "model", &|_| {}).await.unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"the model");
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 1, "nothing is left beside it");
    }

    #[tokio::test]
    async fn a_managed_qwen_marker_does_not_hide_damaged_model_files() {
        let Some(native) = native_release() else { return };
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = temp.join(format!("dsh-qwen-cache-{}-{unique}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let fixture = Fixture(path);
        let mut config = SenseVoiceConfig::new(fixture.0.to_str().unwrap());
        config.model_archive_url = "invalid fixture URL".into();
        let native_dir = fixture.0.join(NATIVE_DIR);
        fs::create_dir_all(&native_dir).unwrap();
        for library in [native.onnxruntime, native.sherpa_c_api] {
            fs::write(native_dir.join(library), b"fixture").unwrap();
        }
        let vad = fixture.0.join("vad.onnx");
        fs::write(&vad, b"fixture").unwrap();
        config.vad_model_path = Some(vad.to_str().unwrap().into());
        for path in qwen3_paths(&model_files(&config)) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"damaged fixture").unwrap();
        }
        let root = model_root(&config);
        let marker = root.join(QWEN3_COMPLETE_MARKER);
        fs::write(&marker, QWEN3_ARCHIVE_SHA256).unwrap();
        assert!(installed(&config), "the startup presence check stays cheap");

        let attempt = ensure_files(&config, &|_| {}).await;
        assert!(matches!(attempt, Err(AssetError::Network { resource, .. }) if resource == "Qwen3-ASR model"),
            "preparation must attempt repair instead of returning the damaged files");
        assert!(!marker.exists(), "an unsuccessful repair must not leave a completion marker");

        config.model_directory = Some(root.to_str().unwrap().into());
        assert!(ensure_files(&config, &|_| {}).await.is_ok(), "configured directories are not repaired");
    }
}
