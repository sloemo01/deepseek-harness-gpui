//! The live Office preview: one LibreOffice engine process that keeps a document
//! open and draws parts of it. The file is only read.
//!
//! At most one engine exists. It ends when its document is closed, when another
//! takes its place, after [`IDLE`] without a request, and when DSH ends.

use std::path::Path;
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Map, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::{office_fonts, office_preview};

/// The optional bundle that switches the preview on.
pub(crate) const BUNDLE: &str = "@deepseek-ai/dsh-office-frame-forwarding-bundle";
/// Protocol of the engine this module speaks.
const PROTOCOL: u64 = 4;
const IDLE: Duration = Duration::from_secs(120);
const MAX_INPUT_BYTES: u64 = 50 << 20;
const MAX_REPLY_JSON: usize = 8 << 20;
const MAX_REQUEST_JSON: usize = 1 << 20;
/// Largest picture: a full Retina screen.
pub(crate) const MAX_PIXEL_BYTES: usize = 32 << 20;
/// Largest side of a picture.
pub(crate) const MAX_SIDE: u64 = 4096;
/// Callbacks of the engine that the window needs: selection, picture selection,
/// document size, cell cursor and pointer shape.
const EVENTS: [u64; 5] = [2, 6, 13, 17, 18];

/// Waits until DSH or the engine is gone. Outlives a crash of DSH.
#[cfg(unix)]
const WATCH: &str = r#"while kill -0 "$1" 2>/dev/null; do kill -0 "$2" 2>/dev/null || exit 0; sleep 1; done
sleep 2; kill -9 "$2" 2>/dev/null; rm -rf "$3""#;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Failure {
    /// No engine, or one that speaks another protocol.
    Unavailable,
    /// The engine does not open this document.
    Refused,
    /// The engine stopped answering.
    Failed,
    /// The document is no longer open.
    Gone,
}

#[derive(Debug)]
pub(crate) struct Answer {
    pub head: Map<String, Value>,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy)]
pub(crate) struct Limits {
    idle: Duration,
    /// How long the engine may take to end after its input is closed.
    grace: Duration,
    start: Duration,
    operation: Duration,
}

pub(crate) const LIMITS: Limits = Limits {
    idle: IDLE,
    grace: Duration::from_secs(2),
    start: Duration::from_secs(60),
    operation: Duration::from_secs(30),
};

/// An engine that is ready to be started.
pub(crate) struct Launch {
    command: tokio::process::Command,
    input: Vec<u8>,
    /// The engine's profile and scratch files; removed with it.
    folder: tempfile::TempDir,
}

struct Request {
    control: Map<String, Value>,
    answer: oneshot::Sender<Result<Answer, Failure>>,
}

struct Handle {
    id: u64,
    requests: mpsc::Sender<Request>,
    /// Dropping it ends the engine.
    stop: oneshot::Sender<()>,
    done: JoinHandle<()>,
}

/// The place for the one open document.
pub(crate) struct Slot {
    current: Mutex<Option<Handle>>,
    ids: AtomicU64,
}

/// The place of this process.
pub(crate) static SLOT: Slot = Slot::new();

impl Slot {
    pub(crate) const fn new() -> Self {
        Self {
            current: Mutex::new(None),
            ids: AtomicU64::new(0),
        }
    }

    /// Start an engine in place of the current one and wait for its document.
    pub(crate) async fn open(
        &self,
        launch: Launch,
        limits: Limits,
    ) -> Result<(u64, Answer), Failure> {
        let (stop, stopped) = oneshot::channel();
        let (requests, inbox) = mpsc::channel(32);
        let (ready, opened) = oneshot::channel();
        let id = self.ids.fetch_add(1, Ordering::Relaxed) + 1;
        {
            let mut current = self.current.lock().expect("poisoned");
            let previous = current.take();
            let done = tokio::spawn(run(previous, launch, limits, stopped, inbox, ready));
            *current = Some(Handle {
                id,
                requests,
                stop,
                done,
            });
        }
        let answer = opened.await.map_err(|_| Failure::Gone)??;
        Ok((id, answer))
    }

    pub(crate) async fn call(
        &self,
        id: u64,
        control: Map<String, Value>,
    ) -> Result<Answer, Failure> {
        let requests = self.requests(id).ok_or(Failure::Gone)?;
        let (answer, answered) = oneshot::channel();
        requests
            .send(Request { control, answer })
            .await
            .map_err(|_| Failure::Gone)?;
        answered.await.map_err(|_| Failure::Gone)?
    }

    fn requests(&self, id: u64) -> Option<mpsc::Sender<Request>> {
        let current = self.current.lock().expect("poisoned");
        let handle = current.as_ref().filter(|handle| handle.id == id)?;
        Some(handle.requests.clone())
    }

    /// Whether the engine of document `id` still takes requests.
    pub(crate) fn alive(&self, id: u64) -> bool {
        self.requests(id)
            .is_some_and(|requests| !requests.is_closed())
    }

    /// End the engine of document `id`. The task returned ends with it.
    pub(crate) fn close(&self, id: u64) -> Option<JoinHandle<()>> {
        let mut current = self.current.lock().expect("poisoned");
        let handle = current.take_if(|handle| handle.id == id)?;
        Some(handle.done)
    }
}

async fn run(
    previous: Option<Handle>,
    launch: Launch,
    limits: Limits,
    mut stopped: oneshot::Receiver<()>,
    inbox: mpsc::Receiver<Request>,
    ready: oneshot::Sender<Result<Answer, Failure>>,
) {
    if let Some(previous) = previous {
        drop(previous.stop);
        let _ = previous.done.await;
    }
    if matches!(
        stopped.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    ) {
        return;
    }
    let Launch {
        mut command,
        input,
        folder,
    } = launch;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let spawned = command.spawn().ok().and_then(|mut child| {
        let pipes = (child.stdin.take()?, child.stdout.take()?);
        Some((child, pipes))
    });
    let Some((mut child, (mut stdin, mut stdout))) = spawned else {
        let _ = ready.send(Err(Failure::Unavailable));
        return;
    };
    let watch = child
        .id()
        .and_then(|engine| watch(std::process::id(), engine, folder.path()));
    tokio::select! {
        _ = &mut stopped => {}
        () = serve(&mut stdin, &mut stdout, input, inbox, ready, limits) => {}
    }
    drop((stdin, stdout));
    if tokio::time::timeout(limits.grace, child.wait())
        .await
        .is_err()
    {
        let _ = child.kill().await;
    }
    if let Some(mut watch) = watch {
        let _ = watch.kill().await;
    }
    drop(folder);
}

#[cfg(unix)]
fn watch(host: u32, engine: u32, folder: &Path) -> Option<tokio::process::Child> {
    use std::os::unix::process::CommandExt;

    let mut command = std::process::Command::new("/bin/sh");
    command
        .args(["-c", WATCH, "dsh-office-watch"])
        .arg(host.to_string())
        .arg(engine.to_string())
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // A signal to DSH's process group must leave it running.
        .process_group(0);
    tokio::process::Command::from(command).spawn().ok()
}

#[cfg(not(unix))]
fn watch(_: u32, _: u32, _: &Path) -> Option<tokio::process::Child> {
    None
}

/// Open the document, then answer one request after the other until none comes
/// for a while or the engine fails.
async fn serve(
    stdin: &mut (impl AsyncWrite + Unpin),
    stdout: &mut (impl AsyncRead + Unpin),
    input: Vec<u8>,
    mut inbox: mpsc::Receiver<Request>,
    ready: oneshot::Sender<Result<Answer, Failure>>,
    limits: Limits,
) {
    let opened = tokio::time::timeout(limits.start, start(stdin, stdout, input))
        .await
        .unwrap_or(Err(Failure::Failed));
    let failed = opened.is_err();
    if ready.send(opened).is_err() || failed {
        return;
    }
    let mut id = 0;
    while let Ok(Some(Request { control, answer })) =
        tokio::time::timeout(limits.idle, inbox.recv()).await
    {
        id += 1;
        let answered = tokio::time::timeout(limits.operation, ask(stdin, stdout, control, id))
            .await
            .unwrap_or(Err(Failure::Failed));
        let broken = answered.is_err();
        let _ = answer.send(answered);
        if broken {
            return;
        }
    }
}

/// Send the document and wait until the engine has it open.
async fn start(
    stdin: &mut (impl AsyncWrite + Unpin),
    stdout: &mut (impl AsyncRead + Unpin),
    input: Vec<u8>,
) -> Result<Answer, Failure> {
    let send = async {
        // An engine that refuses the document closes its input early.
        let _ = stdin.write_all(&input).await;
        let _ = stdin.flush().await;
    };
    let receive = async {
        loop {
            let frame = read_frame(stdout).await.map_err(|_| Failure::Refused)?;
            match frame.head.get("kind").and_then(Value::as_str) {
                Some("ready") => break Ok(frame),
                Some("reply") if frame.head.get("ok") == Some(&Value::Bool(false)) => {
                    break Err(Failure::Refused);
                }
                _ => {}
            }
        }
    };
    let ((), ready) = tokio::join!(send, receive);
    let ready = ready?;
    if ready.head.get("protocol").and_then(Value::as_u64) != Some(PROTOCOL) {
        return Err(Failure::Unavailable);
    }
    Ok(ready)
}

/// One request and its reply, with the callbacks that came in between.
async fn ask(
    stdin: &mut (impl AsyncWrite + Unpin),
    stdout: &mut (impl AsyncRead + Unpin),
    mut control: Map<String, Value>,
    id: u64,
) -> Result<Answer, Failure> {
    control.insert("id".into(), id.into());
    let json = serde_json::to_vec(&control).map_err(|_| Failure::Failed)?;
    if json.len() > MAX_REQUEST_JSON {
        return Err(Failure::Failed);
    }
    let mut message = Vec::with_capacity(8 + json.len());
    message.extend((json.len() as u32).to_be_bytes());
    message.extend(0_u32.to_be_bytes());
    message.extend(json);
    stdin
        .write_all(&message)
        .await
        .map_err(|_| Failure::Failed)?;
    stdin.flush().await.map_err(|_| Failure::Failed)?;
    let mut events = Map::new();
    loop {
        let mut frame = read_frame(stdout).await?;
        match frame.head.get("kind").and_then(Value::as_str) {
            Some("reply") if frame.head.get("id").and_then(Value::as_u64) == Some(id) => {
                frame.head.insert("events".into(), events.into());
                return Ok(frame);
            }
            Some("event") => {
                let kind = frame.head.get("type").and_then(Value::as_u64);
                if let Some(kind) = kind.filter(|kind| EVENTS.contains(kind))
                    && let Some(payload) = frame.head.remove("payload")
                {
                    events.insert(kind.to_string(), payload);
                }
            }
            _ => {}
        }
    }
}

/// Two lengths, a JSON object and the pixels.
async fn read_frame(stdout: &mut (impl AsyncRead + Unpin)) -> Result<Answer, Failure> {
    let failed = |_| Failure::Failed;
    let json = stdout.read_u32().await.map_err(failed)? as usize;
    let pixels = stdout.read_u32().await.map_err(failed)? as usize;
    if json > MAX_REPLY_JSON || pixels > MAX_PIXEL_BYTES {
        return Err(Failure::Failed);
    }
    let mut head = vec![0; json];
    stdout.read_exact(&mut head).await.map_err(failed)?;
    let head = serde_json::from_slice(&head).map_err(|_| Failure::Failed)?;
    let mut picture = vec![0; pixels];
    stdout.read_exact(&mut picture).await.map_err(failed)?;
    Ok(Answer {
        head,
        pixels: picture,
    })
}

/// The format the engine reads, from the file's name.
pub(crate) fn format(path: &Path) -> Option<&'static str> {
    let suffix = path.extension()?.to_str()?;
    ["docx", "xlsx", "pptx"]
        .into_iter()
        .find(|format| suffix.eq_ignore_ascii_case(format))
}

/// Read the document and set up its engine. The second value names the fonts it
/// asks for that are not installed.
pub(crate) async fn prepare(
    path: &Path,
    format: &'static str,
) -> Result<(Launch, Vec<String>), Failure> {
    let refused = |_| Failure::Refused;
    let size = tokio::fs::metadata(path).await.map_err(refused)?.len();
    if size > MAX_INPUT_BYTES {
        return Err(Failure::Refused);
    }
    let input = tokio::fs::read(path).await.map_err(refused)?;
    let (engine, input, fonts, missing) = tokio::task::spawn_blocking(move || {
        let engine = office_preview::engine().map_err(|_| Failure::Unavailable)?;
        let installed = office_preview::fonts();
        let wanted = office_fonts::named(&input, format).ok_or(Failure::Refused)?;
        let missing = office_fonts::missing(&wanted, &installed);
        let fonts = office_fonts::needed(&input, &wanted, installed);
        Ok::<_, Failure>((engine, input, fonts, missing))
    })
    .await
    .map_err(|_| Failure::Failed)??;
    let failed = |error: std::io::Error| {
        tracing::warn!(%error, "office preview");
        Failure::Failed
    };
    let folder = tempfile::Builder::new()
        .prefix("dsh-office-live-")
        .tempdir()
        .map_err(failed)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o700))
            .map_err(failed)?;
    }
    let profile = folder.path().join("profile");
    let scratch = folder.path().join("scratch");
    tokio::fs::create_dir_all(profile.join("user"))
        .await
        .map_err(failed)?;
    tokio::fs::create_dir(&scratch).await.map_err(failed)?;
    tokio::fs::write(
        profile.join("user/registrymodifications.xcu"),
        office_preview::profile(&missing),
    )
    .await
    .map_err(failed)?;
    let mut command = tokio::process::Command::new(&engine.executable);
    command
        .env_clear()
        .envs(
            ["PATH", "LANG", "LC_ALL", "TZ"]
                .into_iter()
                .filter_map(|name| Some((name, std::env::var_os(name)?))),
        )
        .envs(["HOME", "TMPDIR", "TMP", "TEMP"].map(|name| (name, &profile)))
        .env("SAL_DISABLE_PRINTERLIST", "1")
        .env("SAL_DISABLE_DEFAULTPRINTER", "1")
        .current_dir(&scratch)
        .args(["--operation", "edit", "--program-directory"])
        .arg(&engine.program_directory)
        .args([
            "--render-backend",
            "auto",
            "--graphite-cache-bytes",
            "134217728",
        ])
        .args(["--input-bytes", &input.len().to_string()])
        .args(["--input-format", format])
        .arg("--scratch-directory")
        .arg(&scratch)
        .arg("--profile-directory")
        .arg(&profile)
        .args(["--writable", "false", "--max-output-bytes", "33554432"])
        .args(["--max-image-resolution", "144"]);
    if cfg!(target_os = "linux") {
        command.env("LD_LIBRARY_PATH", &engine.program_directory);
    }
    for font in &fonts {
        command.arg("--font-file").arg(font);
    }
    let missing = missing.into_iter().map(|font| font.family).collect();
    Ok((
        Launch {
            command,
            input,
            folder,
        },
        missing,
    ))
}

/// The width and height of a picture within the limits.
fn picture_size(asked: &Value) -> Option<(u64, u64)> {
    let side = |name: &str| {
        asked
            .get(name)?
            .as_u64()
            .filter(|side| (1..=MAX_SIDE).contains(side))
    };
    let (width, height) = (side("pixelWidth")?, side("pixelHeight")?);
    (width * height * 4 <= MAX_PIXEL_BYTES as u64).then_some((width, height))
}

/// The engine request for `asked`, built from the fields a read-only preview may
/// use. `None` for everything else.
pub(crate) fn control(asked: &Value) -> Option<Map<String, Value>> {
    let number = |name: &str, most: u64| asked.get(name)?.as_u64().filter(|value| *value <= most);
    let mut control = Map::new();
    let mut take = |name: &str, value: Value| {
        control.insert(name.to_owned(), value);
    };
    const TWIPS: u64 = 1 << 31;
    let op = asked.get("op")?.as_str()?;
    take("op", op.into());
    match op {
        "paint" => {
            for name in ["x", "y", "width", "height"] {
                take(name, number(name, TWIPS)?.into());
            }
            if asked.get("part").is_some() {
                take("part", number("part", 10_000)?.into());
            }
            let (width, height) = picture_size(asked)?;
            take("pixelWidth", width.into());
            take("pixelHeight", height.into());
        }
        "part" => take("part", number("part", 10_000)?.into()),
        "mouse" => {
            for (name, most) in [
                ("type", 2),
                ("x", TWIPS),
                ("y", TWIPS),
                ("count", 3),
                ("buttons", 7),
            ] {
                take(name, number(name, most)?.into());
            }
            // Shift, Command and Option.
            take(
                "modifiers",
                number("modifiers", 4096 | 8192 | 16384)?.into(),
            );
        }
        "key" => {
            take("type", number("type", 1)?.into());
            // Only keys that move: a character would be typing.
            if number("character", 0).is_none() {
                return None;
            }
            take("character", 0.into());
            let key = number("key", 0x7fff)?;
            if !matches!(key & 4095, 1024..=1031 | 1281 | 1282) {
                return None;
            }
            take("key", key.into());
        }
        "command" => {
            let command = asked.get("command")?.as_str()?;
            let read = [
                ".uno:SelectAll",
                ".uno:GoToStartOfDoc",
                ".uno:GoToEndOfDoc",
                ".uno:GoToCell",
            ];
            if !read.contains(&command) {
                return None;
            }
            take("command", command.into());
            // The engine reads the arguments as a text of JSON.
            take("arguments", asked.get("arguments")?.as_str()?.into());
        }
        "selection" => {
            let mime = asked.get("mime")?.as_str()?;
            if mime != "text/plain;charset=utf-8" {
                return None;
            }
            take("mime", mime.into());
        }
        "values" => {
            let command = asked.get("command")?.as_str()?;
            if command != ".uno:ViewRowColumnHeaders" {
                return None;
            }
            take("command", command.into());
            for name in ["x", "y", "width", "height"] {
                take(name, number(name, TWIPS)?.into());
            }
        }
        "info" => {}
        "presentation" => {
            let action = asked.get("action")?.as_str()?;
            match action {
                "start" | "resize" => {
                    let (width, height) = picture_size(asked)?;
                    take("pixelWidth", width.into());
                    take("pixelHeight", height.into());
                    if action == "start" {
                        take("part", number("part", 10_000)?.into());
                    }
                }
                "pause" => take("paused", asked.get("paused")?.as_bool()?.into()),
                "next" | "previous" | "frame" | "stop" => {}
                _ => return None,
            }
            take("action", action.into());
        }
        _ => return None,
    }
    Some(control)
}

#[cfg(all(test, unix))]
mod tests;
