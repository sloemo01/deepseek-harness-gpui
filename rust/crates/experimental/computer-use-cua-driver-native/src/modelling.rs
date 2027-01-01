//! Modelling in Blender through its Python API.
//!
//! DSH opens a Blender of its own for a chat with `bridge.py`, which connects
//! back to a socket in DSH's folder. Only DSH can listen there: the sandbox of
//! the shell tools keeps them from writing to that folder, while a socket that
//! Blender listened on would take code from any program.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio;
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{UnixListener, UnixStream, unix::OwnedReadHalf, unix::OwnedWriteHalf};

/// The name Blender is found under.
pub const APPLICATION: &str = "Blender";
const BRIDGE: &str = concat!(
    include_str!("modelling/shapes.py"),
    "\n\n",
    include_str!("modelling/brushes.py"),
    "\n\n",
    include_str!("modelling/skin.py"),
    "\n\n",
    include_str!("modelling/bridge.py"),
);

/// Blender's first start on a Mac compiles its shaders.
const START: Duration = Duration::from_secs(60);
/// A Blender that DSH left running looks for DSH twice a second.
const RETURN: Duration = Duration::from_secs(3);
/// How long one piece of code may run.
const RUN: Duration = Duration::from_secs(5 * 60);
/// How long code may take to end once it was told to.
const END: Duration = Duration::from_secs(5);

const VIEWS: [&str; 9] =
    ["front", "back", "left", "right", "top", "bottom", "perspective", "back_perspective", "camera"];
const MOST_VIEWS: usize = 4;
/// Side of a single picture, and of each of several, in pixels.
const ONE: u32 = 960;
const EACH: u32 = 640;

/// Whether Blender is in one of the folders applications are kept in.
pub fn installed() -> bool {
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications"));
    [Some(PathBuf::from("/Applications")), home].into_iter().flatten().any(|folder| {
        std::fs::read_dir(folder).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.starts_with("Blender") && (name.ends_with(".app") || entry.path().join("Blender.app").exists())
            })
        })
    })
}

pub fn parameters() -> Value {
    json!({
        "title": { "type": "string", "required": true, "description": "What this step does, in a few words for the person." },
        "code": { "type": "string", "description": "Python to run. Without it, the call only looks." },
        "file": { "type": "string", "description": "Path of a .blend file to open first, in place of the scene." },
        "views": {
            "type": "array",
            "items": { "type": "string", "enum": VIEWS },
            "description": "Up to 4 pictures to return. Default perspective; [] for none. front looks along +Y, camera through the scene's camera.",
        },
        "focus": {
            "type": "array",
            "items": { "type": "string" },
            "description": "Names of the objects to fill the picture with, for a closer look. Default: everything.",
        },
        "around": {
            "type": "array",
            "items": { "type": "number" },
            "description": "x, y, z and a radius in meters: fill the picture with this place, for a close look at a part of an object.",
        },
        "ahead": { "type": "boolean", "description": "True: answer at once while the code runs, to write the next code meanwhile. Your next call waits for it, begins with how it went, and does not run if this failed." },
        "shading": { "type": "string", "enum": ["solid", "material"], "description": "solid (default) shows the form, material the materials in the scene's light." },
    })
}

/// What one call asks of Blender.
pub struct Request(Value);

impl Request {
    /// # Errors
    /// What the model got wrong.
    pub fn new(arguments: &Value) -> Result<Self, String> {
        let views = match arguments["views"].as_array() {
            Some(views) => views.iter().filter_map(Value::as_str).collect(),
            None => vec!["perspective"],
        };
        if let Some(unknown) = views.iter().find(|view| !VIEWS.contains(view)) {
            return Err(format!("unknown view {unknown:?}; use {}", VIEWS.join(", ")));
        }
        if views.len() > MOST_VIEWS {
            return Err(format!("at most {MOST_VIEWS} views in one call"));
        }
        let around = arguments["around"].as_array().filter(|around| !around.is_empty());
        if around.is_some_and(|around| around.len() != 4 || around[3].as_f64().is_none_or(|radius| radius <= 0.0)) {
            return Err("around needs four numbers: x, y, z and a radius above 0".into());
        }
        if let Some(file) = arguments["file"].as_str()
            && !(Path::new(file).is_absolute() && file.ends_with(".blend"))
        {
            return Err("file needs the full path of a .blend file".into());
        }
        Ok(Self(json!({
            "title": arguments["title"],
            "code": arguments["code"],
            "file": arguments["file"],
            "views": views,
            "focus": arguments["focus"].as_array().cloned().unwrap_or_default(),
            "around": around,
            "shading": arguments["shading"].as_str().unwrap_or("solid"),
            "size": if views.len() > 1 { EACH } else { ONE },
        })))
    }
}

/// Blender's answer, with its picture as JPEG.
#[derive(Debug)]
pub struct Answer {
    pub pid: Option<i64>,
    /// Blender was opened for this call, so nothing of an earlier one is there.
    pub opened: bool,
    pub text: String,
    /// The code ended with an error.
    pub failed: bool,
    pub picture: Option<Vec<u8>>,
}

struct Line {
    read: BufReader<OwnedReadHalf>,
    /// The beginning of an answer whose end has not come yet.
    begun: Vec<u8>,
    write: OwnedWriteHalf,
}

/// The Blender of one chat.
pub struct Blender {
    /// The socket; the files beside it have the same name with an ending.
    socket: PathBuf,
    listener: Option<UnixListener>,
    line: Option<Line>,
    asked: u64,
}

impl Blender {
    /// The Blender of the chat `session`, in `folder`.
    pub fn new(folder: &Path, session: &str) -> Self {
        let name: String = Sha256::digest(session).iter().take(4).map(|byte| format!("{byte:02x}")).collect();
        Self { socket: folder.join(format!("b{name}")), listener: None, line: None, asked: 0 }
    }

    /// Run `request`, in a Blender that `launch` opens with the arguments it is
    /// given unless one is there. `launch` answers with the process ID.
    ///
    /// # Errors
    /// Blender did not open, closed, or did not answer.
    pub async fn ask<L>(&mut self, request: Request, launch: impl FnOnce(Vec<String>) -> L) -> Result<Answer, String>
    where
        L: Future<Output = Result<Option<i64>, String>>,
    {
        let opened = self.connect(launch).await?;
        self.asked += 1;
        let (id, picture) = (self.asked, self.beside("png"));
        let mut request = request.0;
        request["id"] = json!(id);
        request["path"] = json!(picture);
        let answer = self.send(&request, id).await;
        let shot = tokio::fs::read(&picture).await.ok();
        _ = tokio::fs::remove_file(&picture).await;
        let answer = answer?;
        let pictured = answer["picture"].is_string().then_some(shot).flatten();
        let encoded = match pictured {
            Some(data) => tokio::task::spawn_blocking(move || jpeg(&data)).await.ok().flatten(),
            None => None,
        };
        Ok(Answer { pid: answer["pid"].as_i64(), opened, text: told(&answer, opened), failed: answer["error"].is_string(), picture: encoded })
    }

    fn beside(&self, ending: &str) -> PathBuf {
        self.socket.with_extension(ending)
    }

    /// A line to Blender. Whether Blender had to be opened.
    async fn connect<L>(&mut self, launch: impl FnOnce(Vec<String>) -> L) -> Result<bool, String>
    where
        L: Future<Output = Result<Option<i64>, String>>,
    {
        if self.line.as_ref().is_some_and(closed) {
            self.line = None;
        }
        if self.line.is_some() {
            return Ok(false);
        }
        if self.listener.is_none() {
            self.listener = Some(self.listen().map_err(|error| format!("DSH cannot be reached by Blender: {error}"))?);
        }
        let known = std::fs::read_to_string(self.beside("pid")).ok().and_then(|pid| pid.trim().parse().ok());
        if known.is_some_and(runs) && self.accept(RETURN).await.is_ok() {
            return Ok(false);
        }
        let bridge = self.beside("py");
        std::fs::write(&bridge, BRIDGE).map_err(|error| error.to_string())?;
        let arguments = ["--python".into(), bridge.display().to_string(), "--".into(), "--dsh-socket".into(), self.socket.display().to_string()];
        let pid = launch(arguments.into()).await?;
        if let Some(pid) = pid {
            _ = std::fs::write(self.beside("pid"), pid.to_string());
        }
        self.accept(START).await?;
        Ok(true)
    }

    fn listen(&self) -> std::io::Result<UnixListener> {
        use std::os::unix::fs::PermissionsExt as _;
        if let Some(folder) = self.socket.parent() {
            std::fs::create_dir_all(folder)?;
        }
        match std::fs::remove_file(&self.socket) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let listener = in_folder_of(&self.socket, |name| std::os::unix::net::UnixListener::bind(name))?;
        listener.set_nonblocking(true)?;
        let listener = UnixListener::from_std(listener)?;
        std::fs::set_permissions(&self.socket, std::fs::Permissions::from_mode(0o600))?;
        Ok(listener)
    }

    async fn accept(&mut self, wait: Duration) -> Result<(), String> {
        let listener = self.listener.as_ref().expect("listening");
        let met = tokio::time::timeout(wait, async {
            loop {
                let (stream, _) = listener.accept().await.map_err(|error| error.to_string())?;
                // One that ended before DSH looked may still be in the queue.
                if let Some(line) = greeted(stream).await {
                    return Ok::<_, String>(line);
                }
            }
        });
        let line = met.await.map_err(|_| "Blender did not answer DSH after it was opened.".to_owned())??;
        self.line = Some(line);
        Ok(())
    }

    async fn send(&mut self, request: &Value, id: u64) -> Result<Value, String> {
        let closed = || "Blender closed while it worked, and what was not saved is lost. The next call opens it again.".to_owned();
        let mut line = self.line.take().expect("connected");
        let request = format!("{request}\n");
        // Without the line if this call ends here: half a request cannot be taken back.
        line.write.write_all(request.as_bytes()).await.map_err(|_| closed())?;
        let mut working = Working { place: &mut self.line, line: Some(line) };
        let deadline = Instant::now() + RUN;
        let answer = tokio::time::timeout_at(deadline.into(), working.answer(id)).await;
        let (answer, late) = match answer {
            Ok(answer) => (answer, false),
            Err(_) => {
                working.stop();
                let ended = tokio::time::timeout(END, working.answer(id)).await;
                (ended.unwrap_or_else(|_| Ok(json!({ "error": "It still runs: Blender is in a step that cannot be interrupted." }))), true)
            }
        };
        let Some(mut answer) = answer.ok() else {
            working.line = None;
            return Err(closed());
        };
        working.finish();
        if late {
            answer["error"] = json!(format!(
                "Stopped after {} minutes. {}", RUN.as_secs() / 60, answer["error"].as_str().unwrap_or_default()
            ));
        }
        Ok(answer)
    }
}

/// A request that Blender works on. Dropped before the answer, which is how a
/// call ends when the person presses Stop, it ends the code too.
struct Working<'a> {
    place: &'a mut Option<Line>,
    line: Option<Line>,
}

impl Working<'_> {
    async fn answer(&mut self, id: u64) -> std::io::Result<Value> {
        let line = self.line.as_mut().expect("held until it is finished");
        loop {
            if line.read.read_until(b'\n', &mut line.begun).await? == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            let text = std::mem::take(&mut line.begun);
            // A call that was stopped may still get its answer.
            if let Ok(answer) = serde_json::from_slice::<Value>(&text)
                && answer["id"] == id
            {
                return Ok(answer);
            }
        }
    }

    fn stop(&self) {
        if let Some(line) = &self.line {
            _ = line.write.try_write(b"{\"stop\":true}\n");
        }
    }

    fn finish(&mut self) {
        *self.place = self.line.take();
    }
}

impl Drop for Working<'_> {
    fn drop(&mut self) {
        self.stop();
        if let Some(line) = self.line.take() {
            *self.place = Some(line);
        }
    }
}

async fn greeted(stream: UnixStream) -> Option<Line> {
    let (read, write) = stream.into_split();
    let mut line = Line { read: BufReader::new(read), begun: Vec::new(), write };
    let mut hello = String::new();
    line.read.read_line(&mut hello).await.ok()?;
    serde_json::from_str::<Value>(&hello).ok()?["blender"].is_string().then_some(line)
}

fn closed(line: &Line) -> bool {
    let mut byte = [0];
    // What is there to read is a late answer.
    line.read.buffer().is_empty() && matches!(line.read.get_ref().try_read(&mut byte), Ok(0))
}

/// Use the socket `path` by its name alone. The path of a socket may have at
/// most 103 bytes on macOS, and DSH's folder is longer than that on many Macs.
/// `work` runs on a thread of its own, whose folder is the socket's.
#[cfg(target_os = "macos")]
fn in_folder_of<T: Send>(path: &Path, work: impl FnOnce(&Path) -> std::io::Result<T> + Send) -> std::io::Result<T> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(std::io::ErrorKind::InvalidInput.into());
    };
    std::thread::scope(|scope| {
        let within = scope.spawn(|| {
            enter(folder)?;
            work(Path::new(name))
        });
        within.join().unwrap_or_else(|_| Err(std::io::Error::other("the socket could not be opened")))
    })
}

#[cfg(not(target_os = "macos"))]
fn in_folder_of<T: Send>(path: &Path, work: impl FnOnce(&Path) -> std::io::Result<T> + Send) -> std::io::Result<T> {
    work(path)
}

/// Make `folder` the working folder of this thread only.
#[cfg(target_os = "macos")]
fn enter(folder: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;
    unsafe extern "C" {
        fn pthread_chdir_np(path: *const std::ffi::c_char) -> std::ffi::c_int;
    }
    let folder = std::ffi::CString::new(folder.as_os_str().as_bytes())?;
    // SAFETY: the string ends with NUL and outlives the call.
    match unsafe { pthread_chdir_np(folder.as_ptr()) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

fn runs(pid: i32) -> bool {
    std::process::Command::new("/bin/kill").args(["-0", &pid.to_string()]).output().is_ok_and(|done| done.status.success())
}

/// What the model reads.
fn told(answer: &Value, opened: bool) -> String {
    let mut parts = Vec::new();
    if opened {
        parts.push("Blender was opened for this call, with a scene of its own.".to_owned());
    }
    match answer["error"].as_str() {
        Some(error) => parts.push(format!("The code failed. What it did before that stays.\n{error}")),
        None => parts.push("Done.".to_owned()),
    }
    if let Some(output) = answer["output"].as_str().map(str::trim_end).filter(|output| !output.is_empty()) {
        parts.push(format!("Printed:\n{output}"));
    }
    if let Some(error) = answer["picture_error"].as_str() {
        parts.push(format!("No picture: {error}"));
    }
    if let Some(missing) = answer["not_found"].as_array() {
        parts.push(format!("No object of the scene has these names: {}", json!(missing)));
    }
    if answer["scene"].is_object() {
        parts.push(format!("Scene: {}", answer["scene"]));
    }
    parts.join("\n")
}

fn jpeg(data: &[u8]) -> Option<Vec<u8>> {
    let picture = image::load_from_memory(data).ok()?.to_rgb8();
    let mut out = Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&picture).ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
pub(crate) mod tests;
