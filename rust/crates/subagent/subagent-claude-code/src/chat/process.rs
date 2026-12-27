//! A running Claude Code that answers one chat. It stays between messages and
//! ends with its handle, together with every program it started.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use dsh_prelude::serde_json::{Map, Value, json};
use tokio::sync::{mpsc, watch};

use super::{
    helper::{Helper, Seat},
    wire::{self, Received},
};

/// The mode that asks nobody. Only a program started in it can use it.
pub const FULL_ACCESS: &str = "bypassPermissions";
/// The permission mode of a chat that changes files in its folders and asks
/// nobody. Its commands run in Claude Code's own sandbox.
pub const IN_FOLDERS: &str = "acceptEdits";
/// Claude Code names every move to the background after the user.
const MOVED: &str = "\"Manually backgrounded by user\" means that DSH moved the call to deliver a message, not the user.";

/// The tool servers that an administrator set up for everybody.
const MANAGED_TOOLS: &str = "/Library/Application Support/ClaudeCode/managed-mcp.json";
/// Keeps Claude Code from the tool servers of the account and from editors.
const ALONE: [(&str, &str); 3] = [
    ("ENABLE_CLAUDEAI_MCP_SERVERS", "false"),
    ("CLAUDE_CODE_AUTO_CONNECT_IDE", "0"),
    ("CLAUDE_CODE_IDE_SKIP_AUTO_INSTALL", "1"),
];

/// Which conversation of Claude Code a chat continues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conversation {
    /// None: Claude Code only tells what it offers. It keeps nothing of that and
    /// starts no hook and no tool server of the person's.
    None,
    /// None either: Claude answers one message, without tools.
    Once,
    /// A new one with this id.
    New(String),
    Resume(String),
    /// A copy of `from` under a new id, up to and including the message `until`
    /// when given. The conversation it comes from stays as it is.
    Fork {
        from: String,
        until: Option<String>,
        id: String,
    },
}

#[derive(Clone)]
pub struct Start {
    pub helper: Helper,
    /// The person's own Claude Code.
    pub program: PathBuf,
    /// The whole environment. Nothing else of DSH's own reaches the program.
    pub environment: Vec<(OsString, OsString)>,
    pub folder: PathBuf,
    /// The chat's title. Without one Claude makes its own.
    pub title: Option<String>,
    /// More folders Claude may read and change files in.
    pub folders: Vec<PathBuf>,
    /// Added to Claude Code's own instructions.
    pub instructions: Option<String>,
    pub conversation: Conversation,
    pub model: String,
    pub effort: Option<String>,
    pub permission_mode: String,
    /// The name of a tool server of the host. Its messages arrive as
    /// [`Received::ToolServer`], and its tools run without a question.
    pub tool_server: Option<String>,
}

impl Start {
    /// What the helper gets: options of the SDK's `query`, except for the tool server.
    fn request(&self) -> Value {
        let environment = self.environment.iter().filter_map(|(name, value)| {
            // JSON holds no other text.
            Some((name.to_str()?.to_owned(), value.to_str()?.into()))
        });
        let mut options = json!({
            "pathToClaudeCodeExecutable": self.program,
            "cwd": self.folder,
            "env": environment.collect::<Map<_, _>>(),
            "model": self.model,
            "permissionMode": self.permission_mode,
            "additionalDirectories": self.folders,
        });
        if let Some(title) = &self.title {
            options["title"] = json!(title);
        }
        if let Some(effort) = &self.effort {
            options["effort"] = json!(effort);
        }
        match &self.conversation {
            Conversation::None | Conversation::Once => {
                options["persistSession"] = json!(false);
                options["settings"] = json!({ "disableAllHooks": true });
                options["mcpServers"] = json!({});
                // Claude Code refuses to start with both.
                options["strictMcpConfig"] = json!(!Path::new(MANAGED_TOOLS).exists());
                for (name, value) in ALONE {
                    options["env"][name] = json!(value);
                }
                if self.conversation == Conversation::Once {
                    options["tools"] = json!([]);
                    options["maxTurns"] = json!(1);
                    // Without tools no skill can run, and their list costs tokens.
                    options["extraArgs"] = json!({ "disable-slash-commands": null });
                }
            }
            Conversation::New(id) => options["sessionId"] = json!(id),
            Conversation::Resume(id) => options["resume"] = json!(id),
            Conversation::Fork { from, until, id } => {
                options["resume"] = json!(from);
                if let Some(until) = until {
                    options["resumeSessionAt"] = json!(until);
                }
                options["sessionId"] = json!(id);
                options["forkSession"] = json!(true);
            }
        }
        if let Some(name) = &self.tool_server {
            options["allowedTools"] = json!([format!("mcp__{name}__*")]);
        }
        if self.permission_mode == FULL_ACCESS {
            options["allowDangerouslySkipPermissions"] = json!(true);
        }
        if self.permission_mode == IN_FOLDERS {
            options["sandbox"] = json!({
                "enabled": true,
                "autoAllowBashIfSandboxed": true,
                "allowUnsandboxedCommands": false,
            });
        }
        let mut start = json!({ "options": options, "toolServer": self.tool_server });
        let instructions = self.instructions.iter().map(String::as_str);
        let moved = (self.conversation != Conversation::Once).then_some(MOVED);
        let instructions: Vec<_> = moved.into_iter().chain(instructions).collect();
        start["systemPrompt"] = json!({ "append": instructions.join("\n\n") });
        start
    }
}

/// The sending half. Dropping it ends Claude Code.
pub struct Process {
    seat: Seat,
    /// `true` once Claude Code and the programs it started have ended.
    gone: watch::Receiver<bool>,
}

impl Process {
    /// Starts Claude Code. The receiver closes after its last message.
    pub fn start(start: &Start) -> std::io::Result<(Self, mpsc::UnboundedReceiver<Received>)> {
        let (seat, mut messages) = start.helper.open(start.request())?;
        let (received, receiver) = mpsc::unbounded_channel();
        let (end, gone) = watch::channel(false);
        tokio::spawn(async move {
            let mut answered = false;
            while let Some(message) = messages.recv().await {
                let message = match message.get("ended") {
                    // A start that fails says why only here.
                    Some(ended) => match ended["error"].as_str() {
                        Some(error) if !answered && !error.is_empty() => Received::Failed {
                            kind: "start_failed".to_owned(),
                            text: error.to_owned(),
                        },
                        _ => continue,
                    },
                    None => wire::read(&message["line"]),
                };
                answered |= matches!(message, Received::Ended(_));
                if message != Received::Other {
                    let _ = received.send(message);
                }
            }
            end.send_replace(true);
        });
        Ok((Self { seat, gone }, receiver))
    }

    /// Sends one message. `false` means that Claude Code has ended.
    pub fn send(&self, message: Value) -> bool {
        self.seat.send(message)
    }

    /// Ends Claude Code and waits until it is gone.
    pub async fn finish(&self) {
        self.seat.end();
        let _ = self.gone.clone().wait_for(|gone| *gone).await;
    }
}

#[cfg(test)]
#[path = "process_tests.rs"]
pub(super) mod tests;
