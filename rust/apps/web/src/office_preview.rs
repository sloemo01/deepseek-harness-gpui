//! Word and PowerPoint files as PDFs for the client's file preview.
//!
//! The conversion runs in the LibreOffice helper of the
//! `@deepseek-ai/libreoffice-kit-<platform>` package, whose folder is looked
//! for beside the executable as [`ENGINE`].

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Mutex;

use crate::office_fonts::{self, Missing};

const ENGINE: &str = "dsh-web-office";
const MAX_INPUT_BYTES: u64 = 50 << 20;
const MAX_OUTPUT_BYTES: u64 = 100 << 20;
/// Resolution of images in the PDF, in dots per inch.
const MAX_IMAGE_RESOLUTION: u32 = 192;
const TIMEOUT: Duration = Duration::from_secs(60);
/// Converted documents kept for further pages.
const KEPT: usize = 8;
/// Limit of the helper's reply.
const MAX_REPLY: u64 = 64 << 10;
/// First bytes of a DOC or PPT.
const COMPOUND_FILE: &[u8] = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1";

/// Settings of the helper's own profile, with the replacements of fonts that are
/// not installed.
fn profile(missing: &[Missing]) -> String {
    let fonts: String = missing
        .iter()
        .filter_map(|font| {
            // The helper compares names in this form.
            let name: String = font
                .family
                .to_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || !c.is_ascii() || ";()".contains(*c))
                .collect();
            Some(format!(
                r#"<node oor:name="{}" oor:op="replace"><prop oor:name="SubstFonts" oor:op="fuse"><value>{}</value></prop></node>"#,
                quick_xml::escape::escape(&name),
                quick_xml::escape::escape(font.substitute.as_deref()?),
            ))
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><oor:items xmlns:oor="http://openoffice.org/2001/registry"><item oor:path="/org.openoffice.Office.Calc/Input"><prop oor:name="WarnActiveSheet" oor:op="fuse"><value>false</value></prop></item><item oor:path="/org.openoffice.VCL/FontSubstitutions/en">{fonts}</item></oor:items>
"#
    )
}

/// Why a document has no preview, as a reason the client has a text for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OfficeFailure {
    Unavailable,
    Invalid,
    TooLarge,
    Failed,
    Timeout,
}

impl OfficeFailure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::Invalid => "invalid",
            Self::TooLarge => "tooLarge",
            Self::Failed => "failed",
            Self::Timeout => "timeout",
        }
    }
}

/// One converted document. Its file is removed with it.
pub struct Converted {
    folder: tempfile::TempDir,
    /// Families the document asks for that are not installed.
    pub missing_fonts: Vec<String>,
}

impl Converted {
    pub fn pdf(&self) -> PathBuf {
        self.folder.path().join("document.pdf")
    }
}

#[derive(Clone, PartialEq)]
struct Source {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
}

/// The last conversions, newest last. Held during a conversion, so documents
/// are converted one at a time.
static CONVERTED: Mutex<VecDeque<(Source, Arc<Converted>)>> = Mutex::const_new(VecDeque::new());

/// The format of an Office document, from its name.
pub fn format(path: &Path) -> Option<&'static str> {
    let suffix = path.extension()?.to_str()?.to_ascii_lowercase();
    ["doc", "docx", "ppt", "pptx"]
        .into_iter()
        .find(|format| *format == suffix)
}

/// The document at `path` as a PDF.
pub async fn convert(path: &Path, format: &str) -> Result<Arc<Converted>, OfficeFailure> {
    let metadata = tokio::fs::metadata(path)
        .await
        .map_err(|_| OfficeFailure::Failed)?;
    if metadata.len() > MAX_INPUT_BYTES {
        return Err(OfficeFailure::TooLarge);
    }
    let source = Source {
        path: path.to_owned(),
        size: metadata.len(),
        modified: metadata.modified().ok(),
    };
    let mut converted = CONVERTED.lock().await;
    if let Some((_, document)) = converted.iter().find(|(known, _)| *known == source) {
        return Ok(document.clone());
    }
    let document = Arc::new(run(path, format).await?);
    converted.retain(|(known, _)| known.path != source.path);
    converted.push_back((source, document.clone()));
    if converted.len() > KEPT {
        converted.pop_front();
    }
    Ok(document)
}

#[derive(Deserialize)]
struct Manifest {
    engine: Engine,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Engine {
    executable: PathBuf,
    program_directory: PathBuf,
}

/// The installed helper, with absolute paths.
fn engine() -> Option<Engine> {
    let folder = std::env::current_exe().ok()?.parent()?.join(ENGINE);
    let folder = folder.canonicalize().ok()?;
    let manifest = std::fs::read(folder.join("prebuilds.json")).ok()?;
    let Manifest { engine } = serde_json::from_slice(&manifest).ok()?;
    Some(Engine {
        executable: folder.join(engine.executable),
        program_directory: folder.join(engine.program_directory),
    })
}

/// The font files the helper may use.
fn fonts() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut folders: Vec<PathBuf> = if cfg!(target_os = "macos") {
        ["/System/Library/Fonts", "/Library/Fonts"]
            .map(PathBuf::from)
            .into()
    } else {
        ["/usr/local/share/fonts", "/usr/share/fonts"]
            .map(PathBuf::from)
            .into()
    };
    if let Some(home) = home {
        let own: &[&str] = if cfg!(target_os = "macos") {
            &["Library/Fonts"]
        } else {
            &[".fonts", ".local/share/fonts"]
        };
        folders.extend(own.iter().map(|folder| home.join(folder)));
    }
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .and_then(|suffix| suffix.to_str())
                .is_some_and(|suffix| {
                    ["ttf", "ttc", "otf", "otc"]
                        .iter()
                        .any(|font| suffix.eq_ignore_ascii_case(font))
                })
            {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Reply {
    ok: bool,
    code: String,
    error: String,
}

async fn run(path: &Path, format: &str) -> Result<Converted, OfficeFailure> {
    let found = tokio::task::spawn_blocking(|| engine().map(|engine| (engine, fonts()))).await;
    let Some((engine, fonts)) = found.ok().flatten() else {
        return Err(OfficeFailure::Unavailable);
    };
    let failed = |error: std::io::Error| {
        tracing::warn!(%error, "office conversion");
        OfficeFailure::Failed
    };
    let input = tokio::fs::read(path).await.map_err(failed)?;
    let wanted = match format {
        "docx" | "pptx" => office_fonts::families(&input, format).ok_or(OfficeFailure::Invalid)?,
        _ if input.starts_with(COMPOUND_FILE) => Default::default(),
        _ => return Err(OfficeFailure::Invalid),
    };
    let (fonts, missing) = tokio::task::spawn_blocking(move || {
        let missing = office_fonts::missing(&wanted, &fonts);
        (fonts, missing)
    })
    .await
    .map_err(|_| OfficeFailure::Failed)?;
    let folder = tempfile::Builder::new()
        .prefix("dsh-office-")
        .tempdir()
        .map_err(failed)?;
    let user = folder.path().join("user");
    tokio::fs::create_dir(&user).await.map_err(failed)?;
    tokio::fs::write(user.join("registrymodifications.xcu"), profile(&missing))
        .await
        .map_err(failed)?;
    let document = Converted {
        folder,
        missing_fonts: missing.into_iter().map(|font| font.family).collect(),
    };
    let profile = document.folder.path();
    let mut command = tokio::process::Command::new(&engine.executable);
    command
        .env_clear()
        .envs(
            ["PATH", "LANG", "LC_ALL", "TZ"]
                .into_iter()
                .filter_map(|name| Some((name, std::env::var_os(name)?))),
        )
        .env("HOME", profile)
        .env("TMPDIR", profile)
        .env("SAL_DISABLE_PRINTERLIST", "1")
        .env("SAL_DISABLE_DEFAULTPRINTER", "1")
        .arg("--program-directory")
        .arg(&engine.program_directory)
        .args(["--input-bytes", &input.len().to_string()])
        .args(["--input-format", format])
        .arg("--output-path")
        .arg(document.pdf())
        .arg("--profile-directory")
        .arg(profile)
        .args(["--max-output-bytes", &MAX_OUTPUT_BYTES.to_string()])
        .args(["--max-image-resolution", &MAX_IMAGE_RESOLUTION.to_string()])
        .args(["--format", "pdf", "--recalculate", "false"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if cfg!(target_os = "linux") {
        command.env("LD_LIBRARY_PATH", &engine.program_directory);
    }
    for font in &fonts {
        command.arg("--font-file").arg(font);
    }
    let mut helper = command.spawn().map_err(failed)?;
    let (stdin, stdout) = (helper.stdin.take(), helper.stdout.take());
    let exchange = async {
        let send = async {
            if let Some(mut stdin) = stdin {
                // A helper that refuses the document closes its input early.
                let _ = stdin.write_all(&input).await;
            }
        };
        let receive = async {
            let mut reply = Vec::new();
            if let Some(stdout) = stdout {
                stdout.take(MAX_REPLY).read_to_end(&mut reply).await?;
            }
            Ok::<_, std::io::Error>(reply)
        };
        let ((), reply) = tokio::join!(send, receive);
        helper.wait().await?;
        reply
    };
    let reply = tokio::time::timeout(TIMEOUT, exchange)
        .await
        .map_err(|_| OfficeFailure::Timeout)?
        .map_err(failed)?;
    let reply: Reply = serde_json::from_slice(&reply).unwrap_or_default();
    if !reply.ok {
        tracing::warn!(code = reply.code, error = reply.error, "office conversion");
        return Err(match reply.code.as_str() {
            "invalid-document" | "unsupported-format" => OfficeFailure::Invalid,
            "output-too-large" | "input-too-large" => OfficeFailure::TooLarge,
            _ => OfficeFailure::Failed,
        });
    }
    Ok(document)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_format_comes_from_the_suffix() {
        assert_eq!(format(Path::new("/a/Plan.DOCX")), Some("docx"));
        assert_eq!(format(Path::new("/a/deck.ppt")), Some("ppt"));
        assert_eq!(format(Path::new("/a/book.xlsx")), None);
        assert_eq!(format(Path::new("/a/docx")), None);
    }

    #[tokio::test]
    async fn without_the_engine_the_preview_is_unavailable() {
        let file = tempfile::Builder::new().suffix(".docx").tempfile().unwrap();
        let failure = convert(file.path(), "docx").await.err();
        assert_eq!(failure, Some(OfficeFailure::Unavailable));
    }
}
