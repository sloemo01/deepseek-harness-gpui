//! Checkpoint export/import review and tree deletion transfer state.

use crate::units::u053b::checkpoint::{CHECKPOINT_BYTES, Checkpoint};
use crate::units::u053b::error::{TimelineError, TimelineResult};
use crate::units::u053b::records::{Annotation, Tree};
use crate::units::u053b::tasks::measure_all;
use crate::units::u057b::actions::ImportRequest;
use crate::units::u057c::copy;

#[derive(Debug, Clone, PartialEq)]
pub struct ExportedTreeFile {
    pub filename: String,
    pub content: String,
    pub mime: &'static str,
}

fn utf16_prefix(text: &str, limit: usize) -> String {
    let mut result = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let width = ch.len_utf16();
        if used + width > limit {
            break;
        }
        result.push(ch);
        used += width;
    }
    result
}

fn js_slice_utf16(text: &str, units: usize) -> String {
    String::from_utf16_lossy(&text.encode_utf16().take(units).collect::<Vec<_>>())
}

/// Download payload for the acknowledged plan. The browser oracle writes no host file; native
/// integration hands this payload to the platform save dialog.
pub fn export_tree(
    tree: &Tree,
    annotations: &[Annotation],
    session_id: &str,
    now_ms: f64,
    client_version: Option<&str>,
) -> TimelineResult<ExportedTreeFile> {
    let checkpoint = Checkpoint::from_tree(tree, annotations, now_ms, session_id, client_version);
    let content = checkpoint.to_string()?;
    let mut sanitized = String::new();
    for ch in tree.title.chars() {
        if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || ch <= '\u{1f}' {
            sanitized.push('-');
        } else {
            sanitized.push(ch);
        }
    }
    let filename = format!("{}.timeline.json", js_slice_utf16(&sanitized, 80));
    Ok(ExportedTreeFile {
        filename,
        content,
        mime: "application/json",
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeTransferMode {
    Import,
    Remove,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SelectedCheckpoint {
    pub name: String,
    pub content: String,
    pub checkpoint: Checkpoint,
}

/// Modal state, including request identity regeneration when either checkbox changes.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeTransferState {
    pub mode: TreeTransferMode,
    pub file: Option<SelectedCheckpoint>,
    pub proceed: bool,
    pub copy: bool,
    pub busy: bool,
    pub error: Option<String>,
    pub request_id: String,
    saving: bool,
    version: u64,
}

impl TreeTransferState {
    pub fn new(mode: TreeTransferMode) -> Self {
        Self {
            mode,
            file: None,
            proceed: false,
            copy: false,
            busy: false,
            error: None,
            request_id: uuid::Uuid::new_v4().to_string(),
            saving: false,
            version: 0,
        }
    }

    pub fn regenerate_request_id(&mut self) {
        self.request_id = uuid::Uuid::new_v4().to_string();
    }

    pub fn set_proceed(&mut self, value: bool) {
        self.proceed = value;
        self.regenerate_request_id();
    }

    pub fn set_copy(&mut self, value: bool) {
        self.copy = value;
        self.regenerate_request_id();
    }

    /// Allocate the version before opening the chooser, never on completion.
    /// Keep the previous selection until the user actually chooses a replacement.
    pub fn begin_read(&mut self) -> Option<u64> {
        if self.mode != TreeTransferMode::Import || self.saving {
            return None;
        }
        self.version += 1;
        self.busy = true;
        Some(self.version)
    }

    fn reading(&self, version: u64) -> bool {
        self.busy && !self.saving && self.version == version
    }

    /// Cancellation preserves the last valid checkpoint. A failed replacement
    /// must not leave the old file eligible for import.
    pub fn finish_read_error(&mut self, version: u64, error: Option<String>) {
        if !self.reading(version) {
            return;
        }
        self.busy = false;
        if let Some(error) = error {
            self.file = None;
            self.error = Some(utf16_prefix(&error, 1000));
        }
    }

    /// Read a selected JSON checkpoint. Oversize, malformed JSON, schema, and bound errors are
    /// retained in the modal; stale asynchronous versions are rejected by `read_version`.
    pub fn read_checkpoint(
        &mut self,
        name: impl Into<String>,
        content: String,
        size: usize,
        read_version: u64,
    ) -> TimelineResult<()> {
        if !self.reading(read_version) {
            return Ok(());
        }
        self.file = None;
        self.error = None;
        let result = (|| {
            if size > CHECKPOINT_BYTES {
                return Err(TimelineError::new("Timeline checkpoint exceeds 2 MiB"));
            }
            Checkpoint::from_string(&content)
        })();
        match result {
            Ok(checkpoint) => {
                self.file = Some(SelectedCheckpoint {
                    name: name.into(),
                    content,
                    checkpoint,
                });
                self.regenerate_request_id();
            }
            Err(error) => {
                self.error = Some(utf16_prefix(&error.to_string(), 1000));
            }
        }
        self.busy = false;
        Ok(())
    }

    fn can_submit(&self, tree: Option<&Tree>) -> bool {
        !self.busy
            && !self.saving
            && match self.mode {
                TreeTransferMode::Import => self.file.is_some(),
                TreeTransferMode::Remove => tree.is_some_and(|tree| !tree.id.is_empty()),
            }
    }

    fn begin_submit(&mut self, tree: Option<&Tree>) -> Option<TreeTransferSubmission> {
        if !self.can_submit(tree) {
            return None;
        }
        let submission = match self.mode {
            TreeTransferMode::Remove => TreeTransferSubmission::Remove(tree?.id.clone()),
            TreeTransferMode::Import => TreeTransferSubmission::Import(ImportRequest {
                id: self.request_id.clone(),
                content: self.file.as_ref()?.content.clone(),
                copy: self.copy,
                continue_work: self.proceed,
            }),
        };
        self.saving = true;
        self.busy = true;
        self.error = None;
        Some(submission)
    }

    pub fn finish_submit(&mut self, result: Result<(), String>, language: &str) -> bool {
        self.saving = false;
        self.busy = false;
        match result {
            Ok(()) => true,
            Err(error) => {
                self.error = Some(if error.is_empty() {
                    copy::translate(language, "treeTransferFailed", &[])
                } else {
                    utf16_prefix(&error, 1000)
                });
                false
            }
        }
    }

    pub fn import_progress(&self, segmented: bool) -> f64 {
        self.file
            .as_ref()
            .and_then(|file| {
                measure_all(&file.checkpoint.tasks, segmented)
                    .get(&None)
                    .map(|m| m.progress)
            })
            .unwrap_or(0.0)
    }
}

/// Warning decision after deletion: a committed removal without confirmed agent notification
/// warns unless this was only the draft import-removal path.
pub fn removal_warning(removed: bool, notified: bool, draft: bool) -> bool {
    removed && !notified && !draft
}

/// Warning decision after import when the user asked the agent to continue.
pub fn import_warning(continue_work: bool, notified: bool) -> bool {
    continue_work && !notified
}

/// Perform the modal submit operation against caller-owned RPC closures. State locking,
/// error clipping, modal close-on-success, and warning outcomes mirror the oracle.
pub async fn perform_tree_transfer<ImportFut, RemoveFut>(
    state: &mut TreeTransferState,
    tree: Option<&Tree>,
    language: &str,
    import: impl FnOnce(ImportRequest) -> ImportFut,
    remove: impl FnOnce(String) -> RemoveFut,
) -> Option<Result<TreeTransferOutcome, String>>
where
    ImportFut: std::future::Future<Output = Result<(String, bool, bool), String>>,
    RemoveFut: std::future::Future<Output = Result<(bool, bool, bool), String>>,
{
    let outcome = match state.begin_submit(tree)? {
        TreeTransferSubmission::Remove(id) => {
            remove(id)
                .await
                .map(|(removed, notified, draft)| TreeTransferOutcome::Removed {
                    warning: removal_warning(removed, notified, draft),
                })
        }
        TreeTransferSubmission::Import(request) => {
            let proceed = request.continue_work;
            import(request)
                .await
                .map(|(tree, _reused, notified)| TreeTransferOutcome::Imported {
                    tree,
                    warning: import_warning(proceed, notified),
                })
        }
    };
    let success = outcome.is_ok();
    let close = state.finish_submit(outcome.clone().map(|_| ()), language);
    debug_assert_eq!(success, close);
    Some(outcome)
}

/// The confirmed operation, detached from the UI while its request is pending.
#[derive(Debug, Clone, PartialEq)]
pub enum TreeTransferSubmission {
    Import(ImportRequest),
    Remove(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeTransferOutcome {
    Imported { tree: String, warning: bool },
    Removed { warning: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeTransferEvent {
    ChooseFile,
    Cancel,
    Export,
    Submit,
    Close,
}

/// Checkpoint review and deletion dialog. The host shell draws it, picks files and sends the
/// requests these events ask for; validation and state transitions stay in this unit.
pub struct TreeTransferView {
    pub state: TreeTransferState,
    pub tree: Option<Tree>,
    pub running: bool,
    pub decimals: u32,
    pub segmented: bool,
    pub language: String,
    pub events: Vec<TreeTransferEvent>,
}

impl TreeTransferView {
    pub fn new(mode: TreeTransferMode, tree: Option<Tree>, language: impl Into<String>) -> Self {
        Self {
            state: TreeTransferState::new(mode),
            tree,
            running: false,
            decimals: 2,
            segmented: true,
            language: language.into(),
            events: vec![],
        }
    }

    pub fn can_submit(&self) -> bool {
        !self.running && self.state.can_submit(self.tree.as_ref())
    }

    /// Recheck the active turn when consuming Submit. The click only signals
    /// intent: the observer takes the lock exactly once, before spawning I/O.
    pub fn begin_submission(&mut self) -> Option<TreeTransferSubmission> {
        if self.running {
            return None;
        }
        self.state.begin_submit(self.tree.as_ref())
    }

    pub fn take_events(&mut self) -> Vec<TreeTransferEvent> {
        std::mem::take(&mut self.events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u053b::records::Tree;

    const PLAN: &str = r#"{"format":"dsh-timeline-tree","version":1,"title":"Plan","tasks":[]}"#;

    fn select(state: &mut TreeTransferState) {
        let version = state.begin_read().unwrap();
        state
            .read_checkpoint("plan.json", PLAN.into(), PLAN.len(), version)
            .unwrap();
        assert!(state.file.is_some());
    }

    #[test]
    fn only_current_read_can_replace_a_checkpoint_or_clear_busy() {
        let mut state = TreeTransferState::new(TreeTransferMode::Import);
        let old = state.begin_read().unwrap();
        let current = state.begin_read().unwrap();
        state
            .read_checkpoint("old", PLAN.into(), PLAN.len(), old)
            .unwrap();
        state.finish_read_error(old, Some("stale".into()));
        assert!(state.busy && state.file.is_none() && state.error.is_none());
        state
            .read_checkpoint("new", PLAN.into(), PLAN.len(), current)
            .unwrap();
        let selected = state.clone();
        state.finish_read_error(current, Some("duplicate".into()));
        state.read_checkpoint("old", String::new(), 0, old).unwrap();
        assert_eq!(state, selected);
        let cancel = state.begin_read().unwrap();
        assert!(state.begin_submit(None).is_none());
        state.finish_read_error(cancel, None);
        assert_eq!(state.file, selected.file);
        assert_eq!(state.request_id, selected.request_id);
        assert!(!state.busy);
    }

    #[test]
    fn failed_replacement_never_submits_previous_file() {
        let mut view = TreeTransferView::new(TreeTransferMode::Import, None, "en");
        for (text, size) in [("{}", 2), (PLAN, CHECKPOINT_BYTES + 1)] {
            select(&mut view.state);
            let version = view.state.begin_read().unwrap();
            view.state
                .read_checkpoint("invalid", text.into(), size, version)
                .unwrap();
            assert!(view.state.error.is_some() && !view.state.busy);
            assert!(view.begin_submission().is_none());
        }
        select(&mut view.state);
        let version = view.state.begin_read().unwrap();
        view.state
            .finish_read_error(version, Some("😀".repeat(600)));
        assert_eq!(
            view.state.error.as_ref().unwrap().encode_utf16().count(),
            1000
        );
        assert!(view.begin_submission().is_none());
    }

    #[test]
    fn import_identity_is_stable_on_retry_but_not_options_or_file_change() {
        let mut view = TreeTransferView::new(TreeTransferMode::Import, None, "en");
        select(&mut view.state);
        let original = view.state.request_id.clone();
        view.state.set_copy(true);
        assert_ne!(view.state.request_id, original);
        let copied = view.state.request_id.clone();
        view.state.set_proceed(true);
        assert_ne!(view.state.request_id, copied);
        let expected = TreeTransferSubmission::Import(ImportRequest {
            id: view.state.request_id.clone(),
            content: PLAN.into(),
            copy: true,
            continue_work: true,
        });
        assert_eq!(view.begin_submission(), Some(expected.clone()));
        assert!(view.begin_submission().is_none() && view.state.begin_read().is_none());
        assert!(!view.state.finish_submit(Err("retry".into()), "en"));
        assert_eq!(view.begin_submission(), Some(expected));
        assert!(view.state.error.is_none());
        assert!(view.state.finish_submit(Ok(()), "en"));
        let submitted = view.state.request_id.clone();
        select(&mut view.state);
        assert_ne!(view.state.request_id, submitted);
    }

    #[test]
    fn removal_requires_idle_captured_tree_and_single_submit() {
        let mut view = TreeTransferView::new(TreeTransferMode::Remove, None, "en");
        assert!(view.begin_submission().is_none() && view.state.begin_read().is_none());
        view.tree = Some(tree());
        view.running = true;
        assert!(view.begin_submission().is_none());
        view.running = false;
        assert_eq!(
            view.begin_submission(),
            Some(TreeTransferSubmission::Remove("tree".into()))
        );
        assert!(view.begin_submission().is_none());
        assert!(removal_warning(true, false, false));
        assert!(!removal_warning(true, false, true));
        assert!(!removal_warning(false, false, false));
        assert!(import_warning(true, false));
        assert!(!import_warning(false, false));
    }

    fn tree() -> Tree {
        Tree {
            id: "tree".into(),
            title: "a/b\\c:d*e?f\"g<h>i|".into(),
            description: String::new(),
            tasks: vec![],
            created_at: 0.0,
            last_task_update: None,
        }
    }

    #[test]
    fn filename_sanitizes_and_uses_eighty_utf16_units() {
        assert_eq!(js_slice_utf16("ab😀cd", 4), "ab😀");
        let exported = export_tree(&tree(), &[], "session", 0.0, None).unwrap();
        assert!(
            exported
                .filename
                .starts_with("a-b-c-d-e-f-g-h-i-.timeline.json")
        );
    }
}
