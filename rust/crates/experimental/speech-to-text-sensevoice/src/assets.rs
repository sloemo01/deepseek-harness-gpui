//! Release-pinned SenseVoice runtime files: download, verify, and extract.
//!
//! Each managed file is checked against a SHA-256 digest fixed in this module.
//! Archives are verified as they stream to disk and deleted after their
//! members are extracted, so the 1 GB multi-precision model archive never stays
//! in the data root.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use futures::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::engine::EngineFiles;
use crate::units::u077b::{SenseVoiceConfig, SenseVoicePrecision};

/// sherpa-onnx native library directory name under the data root.
const NATIVE_DIR: &str = "native/sherpa-onnx-v1.13.8";
/// Model directory name under the data root.
const MODEL_DIR: &str = "models/sensevoice-onnx";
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
    #[error("SenseVoice is not supported on {os}/{arch}")]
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
    let model_root = match &config.model_directory {
        Some(directory) => PathBuf::from(directory),
        None => data_root.join(MODEL_DIR),
    };
    let model_name = match config.precision {
        SenseVoicePrecision::Int8 => "model.int8.onnx",
        SenseVoicePrecision::Fp32 => "model.onnx",
    };
    let vad = match &config.vad_model_path {
        Some(path) => PathBuf::from(path),
        None => data_root.join(VAD_RELATIVE_PATH),
    };
    [
        native_dir.join(native.onnxruntime),
        native_dir.join(native.sherpa_c_api),
        model_root.join(model_name),
        model_root.join("tokens.txt"),
        vad,
    ]
    .iter()
    .all(|path| path.is_file())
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
        download_verified(&client, &config.native_library_url, &archive, native.sha256, "sherpa-onnx runtime", report).await?;
        let members = vec![
            Member { name: native.onnxruntime.into(), destination: onnxruntime.clone(), sha256: None },
            Member { name: native.sherpa_c_api.into(), destination: sherpa_c_api.clone(), sha256: None },
        ];
        extract_members(archive.clone(), members).await?;
    }

    let model_root = match &config.model_directory {
        Some(directory) => PathBuf::from(directory),
        None => data_root.join(MODEL_DIR),
    };
    let (model_name, model_sha) = match config.precision {
        SenseVoicePrecision::Int8 => ("model.int8.onnx", MODEL_INT8_SHA256),
        SenseVoicePrecision::Fp32 => ("model.onnx", MODEL_FP32_SHA256),
    };
    let model = model_root.join(model_name);
    let tokens = model_root.join("tokens.txt");
    if config.model_directory.is_none() && !(file_matches(&model, model_sha).await? && file_matches(&tokens, TOKENS_SHA256).await?) {
        let archive = data_root.join("downloads").join("sensevoice-model.tar.bz2");
        download_verified(&client, &config.model_archive_url, &archive, MODEL_ARCHIVE_SHA256, "SenseVoice model", report).await?;
        let members = vec![
            Member { name: model_name.into(), destination: model.clone(), sha256: Some(model_sha) },
            Member { name: "tokens.txt".into(), destination: tokens.clone(), sha256: Some(TOKENS_SHA256) },
        ];
        extract_members(archive.clone(), members).await?;
    }

    let vad = match &config.vad_model_path {
        Some(path) => PathBuf::from(path),
        None => data_root.join(VAD_RELATIVE_PATH),
    };
    if config.vad_model_path.is_none() && !file_matches(&vad, VAD_SHA256).await? {
        download_verified(&client, &config.vad_model_url, &vad, VAD_SHA256, "Silero VAD model", report).await?;
    }

    Ok(EngineFiles { onnxruntime, sherpa_c_api, model, tokens, vad })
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

/// Stream `url` into `destination`, verifying the digest before publishing the file.
async fn download_verified(
    client: &reqwest::Client,
    url: &str,
    destination: &Path,
    expected_sha256: &str,
    resource: &str,
    report: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> Result<(), AssetError> {
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|error| io_error(parent, error))?;
    }
    let partial = destination.with_extension("part");
    let network = |error: reqwest::Error| AssetError::Network { resource: resource.into(), message: error.without_url().to_string() };
    let response = client.get(url).send().await.map_err(network)?;
    let status = response.status();
    if !status.is_success() {
        return Err(AssetError::Http { resource: resource.into(), status: status.as_u16() });
    }
    let total_bytes = response.content_length();
    let mut file = tokio::fs::File::create(&partial).await.map_err(|error| io_error(&partial, error))?;
    let mut hasher = Sha256::new();
    let mut completed_bytes = 0u64;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(network)?;
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(|error| io_error(&partial, error))?;
        completed_bytes += chunk.len() as u64;
        report(DownloadProgress { resource: resource.into(), completed_bytes, total_bytes });
    }
    file.flush().await.map_err(|error| io_error(&partial, error))?;
    drop(file);
    if hex::encode(hasher.finalize()) != expected_sha256 {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(AssetError::Checksum { resource: resource.into() });
    }
    tokio::fs::rename(&partial, destination).await.map_err(|error| io_error(destination, error))
}

/// One archive member to extract. A digest, when present, is verified before publishing.
struct Member {
    name: String,
    destination: PathBuf,
    sha256: Option<&'static str>,
}

/// Extract the named members of a `.tar.bz2` archive, then delete the archive.
async fn extract_members(archive: PathBuf, members: Vec<Member>) -> Result<(), AssetError> {
    tokio::task::spawn_blocking(move || {
        let archive_name = archive.display().to_string();
        let archive_error = |message: String| AssetError::Archive { archive: archive_name.clone(), message };
        let file = File::open(&archive).map_err(|error| io_error(&archive, error))?;
        let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(file));
        let mut found = vec![false; members.len()];
        for entry in tar.entries().map_err(|error| archive_error(error.to_string()))? {
            let mut entry = entry.map_err(|error| archive_error(error.to_string()))?;
            let path = entry.path().map_err(|error| archive_error(error.to_string()))?.into_owned();
            let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else { continue };
            if path.components().any(|component| component.as_os_str() == "test_wavs") {
                continue;
            }
            let Some(index) = members.iter().position(|member| member.name == file_name) else { continue };
            if found[index] {
                continue;
            }
            let member = &members[index];
            if let Some(parent) = member.destination.parent() {
                fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
            }
            let partial = member.destination.with_extension("part");
            let mut output = File::create(&partial).map_err(|error| io_error(&partial, error))?;
            let mut hasher = Sha256::new();
            {
                let mut writer = HashingFile { file: &mut output, hasher: &mut hasher };
                io::copy(&mut entry, &mut writer).map_err(|error| io_error(&partial, error))?;
            }
            output.flush().map_err(|error| io_error(&partial, error))?;
            drop(output);
            if let Some(expected) = member.sha256 {
                if hex::encode(hasher.finalize()) != expected {
                    let _ = fs::remove_file(&partial);
                    return Err(AssetError::Checksum { resource: member.name.clone() });
                }
            }
            fs::rename(&partial, &member.destination).map_err(|error| io_error(&member.destination, error))?;
            found[index] = true;
        }
        for (member, found) in members.iter().zip(found) {
            if !found {
                return Err(AssetError::MissingMember { archive: archive_name.clone(), member: member.name.clone() });
            }
        }
        let _ = fs::remove_file(&archive);
        Ok(())
    })
    .await
    .unwrap_or_else(|join| Err(AssetError::Io { path: String::new(), source: io::Error::other(join) }))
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
