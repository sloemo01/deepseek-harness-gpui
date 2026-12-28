//! What Claude may do in a chat without a question: a permission mode of Claude
//! Code, and the limits that its settings add to that mode.

use std::path::{Path, PathBuf};

use dsh_prelude::serde_json::{Value, json};

/// The mode that asks nobody. Only a program started in it can use it.
pub const FULL_ACCESS: &str = "bypassPermissions";
/// The mode that changes files in the chat's folder without a question.
pub const EDITS: &str = "acceptEdits";
/// The mode that asks before every change.
pub const ASKS: &str = "default";
/// The mode in which Claude judges its own calls and asks when it is unsure.
pub const REVIEWS: &str = "auto";

/// Claude Code's tools that change files.
const EDITORS: [&str; 3] = ["Edit", "Write", "NotebookEdit"];

/// Where files may change without a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writes {
    Nowhere,
    /// In the chat's folder and in temporary folders.
    InFolder,
    /// Wherever the mode lets them.
    Anywhere,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permission {
    pub mode: String,
    /// Holds for commands too: Claude Code runs them in its sandbox, except
    /// with [`Writes::Anywhere`].
    pub writes: Writes,
    /// Whether anybody can be asked to run a command outside the sandbox.
    pub asks: bool,
}

/// The folders that the limits name.
#[derive(Debug, Default)]
pub struct Folders {
    /// The chat's folder.
    own: Vec<PathBuf>,
    /// Folders whose files Claude only reads.
    kept: Vec<PathBuf>,
    home: Option<PathBuf>,
}

impl Folders {
    pub fn new(own: &Path, kept: &[PathBuf], home: Option<PathBuf>) -> Self {
        Self {
            own: with_target(own),
            kept: kept.iter().flat_map(|folder| with_target(folder)).collect(),
            home,
        }
    }
}

/// `folder`, and the folder it stands for when it is a link: the sandbox does
/// not follow links.
fn with_target(folder: &Path) -> Vec<PathBuf> {
    let target = folder.canonicalize().ok();
    let target = target.filter(|target| target != folder);
    [folder.to_owned()].into_iter().chain(target).collect()
}

impl Permission {
    /// Claude Code's settings for the limits. A key without a limit is `null`,
    /// which takes back what an earlier request set.
    pub fn settings(&self, folders: &Folders) -> Value {
        let (closed, asks): (Vec<&PathBuf>, Vec<String>) = match self.writes {
            Writes::Anywhere => return json!({ "sandbox": null, "permissions": null }),
            // Outside these the sandbox lets commands change temporary files only.
            Writes::Nowhere => (
                folders
                    .own
                    .iter()
                    .chain(&folders.kept)
                    .chain(&folders.home)
                    .collect(),
                EDITORS.map(str::to_owned).to_vec(),
            ),
            Writes::InFolder => (
                folders.kept.iter().collect(),
                // A rule names a full path with a second slash.
                folders
                    .kept
                    .iter()
                    .map(|folder| format!("Edit(/{}/**)", folder.display()))
                    .collect(),
            ),
        };
        json!({
            "sandbox": {
                "enabled": true,
                "autoAllowBashIfSandboxed": true,
                "allowUnsandboxedCommands": self.asks,
                "filesystem": { "denyWrite": closed },
            },
            // Such a rule also counts when the person's own settings allow the call.
            "permissions": { "ask": asks },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(writes: Writes, asks: bool) -> Value {
        let folders = Folders::new(
            Path::new("/work"),
            &["/files".into()],
            Some("/home/me".into()),
        );
        let mode = ASKS.to_owned();
        Permission { mode, writes, asks }.settings(&folders)
    }

    #[test]
    fn a_chat_that_only_reads_asks_before_every_change() {
        let settings = settings(Writes::Nowhere, true);
        let closed = &settings["sandbox"]["filesystem"]["denyWrite"];
        assert_eq!(*closed, json!(["/work", "/files", "/home/me"]));
        assert_eq!(settings["permissions"]["ask"], json!(EDITORS));
        assert_eq!(settings["sandbox"]["allowUnsandboxedCommands"], true);
    }

    #[test]
    fn a_chat_that_changes_its_folder_asks_only_outside() {
        let changes = settings(Writes::InFolder, true);
        assert_eq!(changes["sandbox"]["enabled"], true);
        let closed = &changes["sandbox"]["filesystem"]["denyWrite"];
        assert_eq!(*closed, json!(["/files"]));
        assert_eq!(changes["permissions"]["ask"], json!(["Edit(//files/**)"]));

        // Nobody can be asked, so no command leaves the sandbox.
        let alone = settings(Writes::InFolder, false);
        assert_eq!(alone["sandbox"]["allowUnsandboxedCommands"], false);
    }

    #[test]
    fn a_chat_without_limits_takes_earlier_ones_back() {
        let none = json!({ "sandbox": null, "permissions": null });
        assert_eq!(settings(Writes::Anywhere, true), none);
    }

    #[test]
    fn a_linked_folder_is_closed_under_both_names() {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().canonicalize().unwrap().join("target");
        std::fs::create_dir(&target).unwrap();
        let link = target.with_file_name("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(with_target(&link), [link.clone(), target.clone()]);
        assert_eq!(with_target(&target), [target]);
    }
}
