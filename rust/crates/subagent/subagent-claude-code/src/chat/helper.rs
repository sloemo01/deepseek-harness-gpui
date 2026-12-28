//! The program that runs Claude chats through Anthropic's Agent SDK, which
//! exists only for JavaScript. All chats share one. It starts with the first
//! chat and ends with the last one, or with DSH.

use std::{
    collections::HashMap,
    ffi::OsString,
    io::Write as _,
    path::PathBuf,
    process::Stdio,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use dsh_prelude::serde_json::{self, Value, json};
use tempfile::TempPath;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    sync::mpsc,
};

const SCRIPT: &str = include_str!("helper.mjs");
const FORGET: &str = include_str!("forget.mjs");
/// How long the deletion of conversations may take.
const FORGET_WAIT: Duration = Duration::from_secs(60);
/// How much of its error output is kept.
const ERRORS: u64 = 4_000;

/// Knows how to start the program and shares the running one.
#[derive(Clone)]
pub struct Helper(Arc<Shared>);

struct Shared {
    node: PathBuf,
    /// The SDK's `sdk.mjs`.
    sdk: PathBuf,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Counts the starts, so that the end of an earlier program leaves a later one alone.
    run: u64,
    lines: Option<mpsc::UnboundedSender<Value>>,
    chats: HashMap<u64, mpsc::UnboundedSender<Value>>,
    last: u64,
}

/// One chat in the program. Dropping it ends the chat's Claude Code.
pub(super) struct Seat {
    helper: Helper,
    chat: u64,
    /// Weak, so that the program's input closes with the last chat.
    lines: mpsc::WeakUnboundedSender<Value>,
}

impl Helper {
    /// `sdk` is the SDK's `sdk.mjs`.
    pub fn new(node: PathBuf, sdk: PathBuf) -> Self {
        Self(Arc::new(Shared {
            node,
            sdk,
            state: Mutex::default(),
        }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().expect("the Claude helper poisoned")
    }

    /// Starts a chat. The receiver gets `{"line"}` for each message and
    /// `{"ended": {"error"}}` once the chat's Claude Code is gone, then closes.
    pub(super) fn open(
        &self,
        start: Value,
    ) -> std::io::Result<(Seat, mpsc::UnboundedReceiver<Value>)> {
        let mut state = self.state();
        let lines = match &state.lines {
            Some(lines) => lines.clone(),
            None => {
                let (child, script) = self.start()?;
                let (lines, outgoing) = mpsc::unbounded_channel();
                state.run += 1;
                state.lines = Some(lines.clone());
                tokio::spawn(self.clone().run(child, script, state.run, outgoing));
                lines
            }
        };
        state.last += 1;
        let chat = state.last;
        let (messages, receiver) = mpsc::unbounded_channel();
        state.chats.insert(chat, messages);
        let _ = lines.send(json!({ "chat": chat, "start": start }));
        let seat = Seat {
            helper: self.clone(),
            chat,
            lines: lines.downgrade(),
        };
        Ok((seat, receiver))
    }

    /// Deletes what Claude Code keeps of `conversations`, named by its own ids,
    /// in the configuration that `environment` leads to. One that is not there
    /// counts as deleted. None of them may run.
    pub async fn forget(
        &self,
        conversations: &[String],
        environment: Vec<(OsString, OsString)>,
    ) -> Result<(), String> {
        let output = Command::new(&self.0.node)
            .args(["--no-warnings", "--input-type=module", "--eval", FORGET])
            .arg(&self.0.sdk)
            .args(conversations)
            .env_clear()
            .envs(environment)
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(FORGET_WAIT, output)
            .await
            .map_err(|_| "It took longer than a minute.".to_owned())?
            .map_err(|error| error.to_string())?;
        let errors = String::from_utf8_lossy(&output.stderr);
        match output.status.success() {
            true => Ok(()),
            false => Err(errors.trim().chars().take(ERRORS as usize).collect()),
        }
    }

    /// The script is there until the program has read it.
    fn start(&self) -> std::io::Result<(Child, TempPath)> {
        // Claude Code gets its own environment with each chat.
        let kept = ["HOME", "PATH", "TMPDIR"].into_iter();
        let kept = kept.filter_map(|name| Some((name, std::env::var_os(name)?)));
        let mut script = tempfile::Builder::new()
            .prefix("dsh-claude-")
            .suffix(".mjs")
            .tempfile()?;
        script.write_all(SCRIPT.as_bytes())?;
        let child = Command::new(&self.0.node)
            .arg("--no-warnings")
            .arg(script.path())
            .arg(&self.0.sdk)
            .env_clear()
            .envs(kept)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // A stop of the terminal that started DSH is not for this program:
            // it ends the chats itself once its input closes.
            .process_group(0)
            .spawn()?;
        Ok((child, script.into_temp_path()))
    }

    /// Passes lines on until the program ends, which it does after the last chat.
    async fn run(
        self,
        mut child: Child,
        script: TempPath,
        run: u64,
        mut outgoing: mpsc::UnboundedReceiver<Value>,
    ) {
        let (input, output, errors) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(mut input), Some(output), Some(errors)) = (input, output, errors) else {
            return;
        };
        let errors = tokio::spawn(first_errors(errors));
        tokio::spawn(async move {
            while let Some(line) = outgoing.recv().await {
                let line = format!("{line}\n");
                if input.write_all(line.as_bytes()).await.is_err() || input.flush().await.is_err() {
                    return;
                }
            }
        });
        let mut output = BufReader::new(output).lines();
        let mut script = Some(script);
        while let Ok(Some(line)) = output.next_line().await {
            // DSH may end without cleaning up, so the script goes at once.
            script.take();
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let Some(chat) = message["chat"].as_u64() else {
                continue;
            };
            let ended = message.get("ended").is_some();
            let mut state = self.state();
            if let Some(messages) = state.chats.get(&chat) {
                let _ = messages.send(message);
            }
            if ended {
                state.chats.remove(&chat);
                if state.chats.is_empty() && state.run == run {
                    // Closes the program's input.
                    state.lines = None;
                }
            }
        }
        let _ = child.wait().await;
        drop(script);
        // Chats that are left were cut off.
        let chats = {
            let mut state = self.state();
            if state.run != run {
                return;
            }
            state.lines = None;
            std::mem::take(&mut state.chats)
        };
        if !chats.is_empty() {
            let error = errors.await.unwrap_or_default();
            for messages in chats.into_values() {
                let _ = messages.send(json!({ "ended": { "error": error } }));
            }
        }
    }
}

impl Seat {
    /// `false` means that the program has ended.
    pub(super) fn send(&self, line: Value) -> bool {
        let there = self.helper.state().chats.contains_key(&self.chat);
        there && self.write(json!({ "chat": self.chat, "line": line }))
    }

    pub(super) fn end(&self) {
        self.write(json!({ "chat": self.chat, "end": true }));
    }

    fn write(&self, line: Value) -> bool {
        let lines = self.lines.upgrade();
        lines.is_some_and(|lines| lines.send(line).is_ok())
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.end();
    }
}

async fn first_errors(errors: impl tokio::io::AsyncRead + Unpin) -> String {
    let mut errors = BufReader::new(errors);
    let mut kept = Vec::new();
    let _ = (&mut errors).take(ERRORS).read_to_end(&mut kept).await;
    // Unread output would stop the program.
    let _ = tokio::io::copy(&mut errors, &mut tokio::io::sink()).await;
    String::from_utf8_lossy(&kept).trim().to_owned()
}
