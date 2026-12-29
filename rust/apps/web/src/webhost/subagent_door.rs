//! The door through which Claude Code outside DSH reaches the subagents of
//! `backend::subagent_desk`. It is a socket file that exists only while the
//! switch in the window is on; no network address leads to it. `dsh
//! mcp-server` is the program that talks to it.
//!
//! All subagents of one Claude Code session belong to one chat. The caller
//! names its session, never a chat, so only chats made here can be reached.
//!
//! A command of a chat runs in a sandbox that keeps it from writing files, not
//! from opening sockets, so callers in a sandbox are refused: a chat that may
//! only read could start a subagent here that may write.

use std::{
    io,
    os::fd::AsRawFd as _,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_util_atomic_write::units::u077b::{WriteFileAtomicOptions, write_file_atomic};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader},
    net::{UnixListener, UnixStream},
    sync::watch,
    task::JoinHandle,
};

use crate::backend::{
    BrowserBackend,
    subagent_desk::{Caller, SubagentDesk},
};

const FILE: &str = "claude-code-subagents.json";
/// Sessions whose chat is still known, the newest last.
const KEPT: usize = 200;
const REQUEST: u64 = 1024 * 1024;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Document {
    version: u32,
    on: bool,
    /// The chat of each session.
    #[serde(default)]
    chats: Vec<(String, String)>,
}

/// Closes the door once dropped.
struct Open {
    socket: PathBuf,
    task: JoinHandle<()>,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.socket);
    }
}

pub struct SubagentDoor {
    file: PathBuf,
    socket: PathBuf,
    state: Mutex<Document>,
    /// Held while the state is written or the door opens or closes.
    changing: tokio::sync::Mutex<Option<Open>>,
    desk: OnceLock<Arc<SubagentDesk>>,
    /// Held while the chat of a session is looked up or made: its first calls come together.
    opening: tokio::sync::Mutex<()>,
    /// `false` once the switch goes off, which ends every waiting request.
    on: watch::Sender<bool>,
}

/// `sockaddr_un` paths hold about 104 bytes; a longer one gets a name of its
/// own under `/tmp`.
fn socket_path(folder: &Path) -> PathBuf {
    use std::os::unix::ffi::OsStrExt as _;
    let preferred = folder.join("subagents.sock");
    if preferred.as_os_str().len() < 100 {
        return preferred;
    }
    let hash = folder
        .as_os_str()
        .as_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    // SAFETY: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
    PathBuf::from(format!("/tmp/dsh-subagents-{uid}-{hash:016x}.sock"))
}

/// Whether the program at the other end may start subagents: it belongs to the
/// same person and runs in no sandbox.
#[cfg(target_os = "macos")]
fn admits(stream: &UnixStream) -> bool {
    unsafe extern "C" {
        /// In libSystem. Without an operation it tells whether `pid` is sandboxed.
        fn sandbox_check(
            pid: libc::pid_t,
            operation: *const libc::c_char,
            filter: libc::c_int,
            ...
        ) -> libc::c_int;
    }
    let mut pid: libc::pid_t = 0;
    let mut size = size_of::<libc::pid_t>() as libc::socklen_t;
    // SAFETY: `pid` and `size` describe one writable pid_t for the whole call.
    let read = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            (&raw mut pid).cast(),
            &raw mut size,
        )
    };
    // SAFETY: getuid has no preconditions; sandbox_check takes a null operation.
    let (own, sandboxed) = unsafe { (libc::getuid(), sandbox_check(pid, std::ptr::null(), 0)) };
    read == 0 && pid > 0 && sandboxed == 0 && stream.peer_cred().is_ok_and(|peer| peer.uid() == own)
}

/// The sandbox of other systems cannot be told from outside.
#[cfg(not(target_os = "macos"))]
fn admits(_: &UnixStream) -> bool {
    false
}

impl SubagentDoor {
    pub async fn open(folder: &Path) -> Arc<Self> {
        let file = folder.join(FILE);
        let state = match tokio::fs::read(&file).await {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                tracing::warn!("the switch for subagents of Claude Code was not read: {error}");
                Document::default()
            }),
            Err(_) => Document::default(),
        };
        Arc::new(Self {
            file,
            socket: socket_path(folder),
            state: Mutex::new(state),
            changing: tokio::sync::Mutex::default(),
            desk: OnceLock::new(),
            opening: tokio::sync::Mutex::default(),
            on: watch::Sender::new(false),
        })
    }

    fn state(&self) -> Document {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    async fn save(&self, change: impl FnOnce(&mut Document)) -> io::Result<()> {
        let mut document = self.state();
        document.version = 1;
        change(&mut document);
        let options = WriteFileAtomicOptions {
            mode: 0o600,
            dir_mode: Some(0o700),
        };
        write_file_atomic(&self.file, serde_json::to_vec_pretty(&document)?, options).await?;
        *self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = document;
        Ok(())
    }

    /// How much of its plan the account of Claude Code has used.
    pub async fn claude_usage(&self, fresh: bool, cached_only: bool) -> Option<serde_json::Value> {
        self.desk.get()?.claude_usage(fresh, cached_only).await
    }

    /// Claude Code was signed in or out, which changes the models it offers.
    pub fn models_changed(&self) {
        if let Some(desk) = self.desk.get() {
            desk.models_changed();
        }
    }

    /// Run subagents in `backend`, and open the door if the switch is on.
    pub async fn serve(self: &Arc<Self>, backend: &Arc<BrowserBackend>) {
        let _ = self.desk.set(backend.subagent_desk());
        let mut open = self.changing.lock().await;
        if self.state().on
            && let Err(error) = self.unlock(&mut open)
        {
            tracing::warn!("the door for subagents of Claude Code did not open: {error}");
        }
    }

    fn unlock(self: &Arc<Self>, open: &mut Option<Open>) -> io::Result<()> {
        if open.is_some() {
            return Ok(());
        }
        // One DSH owns a profile, so a file from before is a leftover.
        match std::fs::remove_file(&self.socket) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let listener = UnixListener::bind(&self.socket)?;
        std::fs::set_permissions(
            &self.socket,
            std::os::unix::fs::PermissionsExt::from_mode(0o600),
        )?;
        self.on.send_replace(true);
        let door = Arc::downgrade(self);
        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                let Some(door) = door.upgrade() else { return };
                tokio::spawn(async move { door.attend(stream).await });
            }
        });
        *open = Some(Open {
            socket: self.socket.clone(),
            task,
        });
        Ok(())
    }

    pub(super) async fn switch(self: &Arc<Self>, on: bool) -> io::Result<()> {
        let mut open = self.changing.lock().await;
        if on {
            self.unlock(&mut open)?;
        } else {
            self.on.send_replace(false);
            *open = None;
        }
        self.save(|document| document.on = on).await
    }

    /// Answer one request: a line of JSON each way. A caller that leaves ends
    /// its wait, not the subagents.
    async fn attend(self: Arc<Self>, mut stream: UnixStream) {
        let admitted = admits(&stream);
        let (read, mut write) = stream.split();
        let mut read = BufReader::new(read.take(REQUEST));
        let mut line = String::new();
        let mut on = self.on.subscribe();
        let answer = if admitted {
            let asked =
                tokio::time::timeout(Duration::from_secs(10), read.read_line(&mut line)).await;
            let request = matches!(asked, Ok(Ok(_)))
                .then(|| serde_json::from_str::<Value>(&line).ok())
                .flatten();
            let mut rest = [0; 1];
            tokio::select! {
                biased;
                answer = self.act(request.unwrap_or_default()) => answer,
                _ = read.read(&mut rest) => return,
                _ = on.wait_for(|on| !on) => Err("Subagents for Claude Code were switched off in DSH.".into()),
            }
        } else {
            Err("DSH starts no subagents for a program that runs in a sandbox.".into())
        };
        let answer = match answer {
            Ok(value) => json!({ "ok": true, "value": value }),
            Err(error) => json!({ "ok": false, "error": error }),
        };
        let _ = write.write_all(format!("{answer}\n").as_bytes()).await;
    }

    async fn act(self: &Arc<Self>, request: Value) -> Result<Value, String> {
        let text = |key: &str| request[key].as_str().unwrap_or_default().to_owned();
        const STARTING: &str = "DSH is still starting; try again in a few seconds.";
        let desk = self.desk.get().ok_or(STARTING)?.clone();
        let (tool, session) = (text("tool"), text("session"));
        if session.is_empty() {
            return Err("The request names no session.".into());
        }
        let (from, folder) = (name(&text("from")), text("folder"));
        // Runs to its end without the caller, so no chat exists that is not written down.
        let (door, seat) = (self.clone(), desk.clone());
        let makes = tool == "start_subagent";
        let chat =
            tokio::spawn(async move { door.chat(&seat, &session, makes, &from, &folder).await });
        let chat = chat
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.message)?;
        desk.call(&chat, Caller::Outside, &tool, &request["arguments"])
            .await
            .map_err(|error| error.message)
    }

    /// The chat that holds the subagents of `session`: empty while there is none
    /// and `makes` is off.
    async fn chat(
        &self,
        desk: &Arc<SubagentDesk>,
        session: &str,
        makes: bool,
        from: &str,
        folder: &str,
    ) -> Result<String, RemoteFailure> {
        let _opening = self.opening.lock().await;
        let known = self
            .state()
            .chats
            .into_iter()
            .find(|(known, _)| known == session);
        if let Some((_, chat)) = known
            && desk.has_chat(&chat).await?
        {
            desk.hold(&chat)?;
            return Ok(chat);
        }
        if !makes {
            return Ok(String::new());
        }
        let chat = desk.open_chat(from, folder).await?;
        self.remember(session, &chat).await;
        Ok(chat)
    }

    async fn remember(&self, session: &str, chat: &str) {
        let _changing = self.changing.lock().await;
        let kept = self.save(|document| {
            document.chats.retain(|(known, _)| known != session);
            document.chats.push((session.to_owned(), chat.to_owned()));
            let old = document.chats.len().saturating_sub(KEPT);
            document.chats.drain(..old);
        });
        if let Err(error) = kept.await {
            tracing::warn!("the chat for subagents of Claude Code was not written down: {error}");
        }
    }

    pub(super) fn is_on(&self) -> bool {
        self.state().on
    }

    /// The program that leads callers to the door, and where the door is.
    pub(super) fn entry(&self) -> (PathBuf, &Path) {
        let program = std::env::current_exe().unwrap_or_default();
        let packaged = program
            .parent()
            .and_then(Path::parent)
            .map(|contents| contents.join("Resources/dsh"));
        let program = packaged
            .filter(|program| program.is_file())
            .unwrap_or_else(|| program.with_file_name("dsh"));
        (program, &self.socket)
    }
}

/// The caller's name as a chat shows it.
fn name(from: &str) -> String {
    if from == "claude-code" {
        return "Claude Agent".into();
    }
    let name: String = from
        .chars()
        .filter(|letter| !letter.is_control())
        .take(40)
        .collect();
    if name.trim().is_empty() {
        "Another program".into()
    } else {
        name.trim().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn ask(door: &SubagentDoor, request: Value) -> Value {
        let mut stream = UnixStream::connect(&door.socket).await.unwrap();
        stream
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).await.unwrap();
        serde_json::from_str(&line).unwrap()
    }

    #[tokio::test]
    async fn the_door_is_there_only_while_the_switch_is_on() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir().unwrap();
        let door = SubagentDoor::open(folder.path()).await;
        assert!(!door.socket.exists());
        door.switch(true).await.unwrap();
        assert_eq!(
            std::fs::metadata(&door.socket)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(&door.file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(SubagentDoor::open(folder.path()).await.state().on);
        assert!(
            ask(&door, json!({ "tool": "check_subagents" })).await["error"]
                .as_str()
                .unwrap()
                .contains("starting")
        );
        door.switch(false).await.unwrap();
        assert!(!door.socket.exists());
        assert!(!SubagentDoor::open(folder.path()).await.state().on);
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_program_in_a_sandbox_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let door = SubagentDoor::open(folder.path()).await;
        door.switch(true).await.unwrap();
        let said = |sandboxed: bool| {
            let socket = door.socket.clone();
            async move {
                let mut command = tokio::process::Command::new(if sandboxed {
                    "/usr/bin/sandbox-exec"
                } else {
                    "/usr/bin/env"
                });
                if sandboxed {
                    command.args(["-p", "(version 1) (allow default) (deny file-write*)"]);
                }
                let command = command
                    .args(["/bin/sh", "-c", "echo '{}' | /usr/bin/nc -U \"$0\""])
                    .arg(socket);
                String::from_utf8(command.output().await.unwrap().stdout).unwrap()
            }
        };
        assert!(said(false).await.contains("starting"));
        assert!(said(true).await.contains("sandbox"));
    }

    #[tokio::test]
    async fn a_session_keeps_its_latest_chat_and_the_oldest_sessions_are_forgotten() {
        let folder = tempfile::tempdir().unwrap();
        let door = SubagentDoor::open(folder.path()).await;
        for session in 0..=KEPT {
            door.remember(&session.to_string(), "old").await;
        }
        door.remember("7", "new").await;
        let chats = SubagentDoor::open(folder.path()).await.state().chats;
        let of = |session: &str| {
            chats
                .iter()
                .find(|(known, _)| known == session)
                .map(|(_, chat)| chat.as_str())
        };
        assert_eq!(
            (chats.len(), of("0"), of("1"), of("7")),
            (KEPT, None, Some("old"), Some("new"))
        );
    }

    #[test]
    fn a_long_folder_gets_a_short_socket_and_a_caller_a_short_name() {
        let long = PathBuf::from("/".to_owned() + &"a".repeat(200));
        assert!(socket_path(&long).as_os_str().len() < 100);
        assert_ne!(socket_path(&long), socket_path(&long.join("b")));
        assert_eq!(name("claude-code"), "Claude Agent");
        assert_eq!(name("\n"), "Another program");
        assert_eq!(name(&"x".repeat(100)).len(), 40);
    }
}
