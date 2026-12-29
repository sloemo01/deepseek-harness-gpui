//! Wire model and pure rules of the forge changes panel.
//!
//! Oracle: packages/experimental/client-ui-forge/src/client/{status,checkout,changes-address,commit-range,format}.ts
//! over the panel state packages/experimental/client-ui-forge/src/types.ts describes.

use std::collections::HashSet;

use dsh_ui_prelude::gpui::SharedString;
use serde::Deserialize;

use super::copy::ForgeCopy;

/// Lifecycle state of a change request.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ChangeRequestState {
    Open,
    Closed,
    Merged,
}

/// Normalized outcome of one status check.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum CheckState {
    Pending,
    Success,
    Failure,
    Neutral,
    Skipped,
    Cancelled,
}

/// Combined outcome of all checks on the head commit.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ChecksRollup {
    None,
    Pending,
    Success,
    Failure,
}

/// Aggregate review outcome required by the host's merge rules.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ReviewDecision {
    Approved,
    ChangesRequested,
    ReviewRequired,
    None,
}

/// Whether the change request can merge into its base without conflicts.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mergeability {
    Mergeable,
    Conflicting,
    Unknown,
}

/// Why a provider could not read a change request.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum FailureCode {
    NotFound,
    Unauthenticated,
    TooLarge,
    Stale,
    RateLimited,
    Unsupported,
    Unavailable,
}

/// Whether a provider can reach one host with the current credentials.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ReadinessState {
    Ready,
    Unauthenticated,
    Unavailable,
}

/// One repository on a code host.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Repository {
    pub(crate) forge: String,
    pub(crate) host: String,
    pub(crate) owner: String,
    pub(crate) name: String,
}

/// One change request on a code host.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChangeRequestRef {
    pub(crate) repository: Repository,
    pub(crate) number: u64,
}

/// What the hosts of a forge family call a change request.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ChangeRequestNoun {
    PullRequest,
    MergeRequest,
}

/// How readers name a forge family and its change requests.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ForgeDescription {
    pub(crate) forge: String,
    pub(crate) label: String,
    pub(crate) change_request_noun: ChangeRequestNoun,
}

/// One status check reported for the head commit of a change request.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Check {
    #[serde(default)]
    pub(crate) name: String,
    pub(crate) state: CheckState,
    #[serde(default)]
    pub(crate) url: Option<String>,
    #[serde(default)]
    pub(crate) workflow: Option<String>,
    #[serde(default)]
    pub(crate) started_at: Option<String>,
    #[serde(default)]
    pub(crate) completed_at: Option<String>,
    #[serde(default)]
    pub(crate) rerun: Option<String>,
}

/// Status of one change request at the time its provider read it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    #[serde(default, rename = "ref")]
    pub(crate) reference: Option<ChangeRequestRef>,
    #[serde(default)]
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) title: String,
    pub(crate) state: ChangeRequestState,
    #[serde(default)]
    pub(crate) draft: bool,
    #[serde(default)]
    pub(crate) author: Option<String>,
    #[serde(default)]
    pub(crate) head_branch: String,
    #[serde(default)]
    pub(crate) head_sha: String,
    #[serde(default)]
    pub(crate) base_branch: String,
    /// Commit the changes start from, when the code host names it.
    #[serde(default)]
    pub(crate) base_sha: Option<String>,
    #[serde(default)]
    pub(crate) additions: u64,
    #[serde(default)]
    pub(crate) deletions: u64,
    pub(crate) mergeability: Mergeability,
    #[serde(default)]
    pub(crate) merge_ready: bool,
    #[serde(default)]
    pub(crate) review_decision: Option<ReviewDecision>,
    #[serde(default)]
    pub(crate) checks: Vec<Check>,
    #[serde(default)]
    pub(crate) checks_rollup: Option<ChecksRollup>,
    #[serde(default)]
    pub(crate) checks_truncated: bool,
    #[serde(default)]
    pub(crate) unresolved_threads: u64,
    #[serde(default)]
    pub(crate) threads_truncated: bool,
    #[serde(default)]
    pub(crate) updated_at: String,
    #[serde(default)]
    pub(crate) closed_at: Option<String>,
}

impl Snapshot {
    /// Combined check outcome, with none before the host reported one.
    pub(crate) fn rollup(&self) -> ChecksRollup {
        self.checks_rollup.unwrap_or(ChecksRollup::None)
    }

    /// Review decision, with none before the host reported one.
    pub(crate) fn review(&self) -> ReviewDecision {
        self.review_decision.unwrap_or(ReviewDecision::None)
    }
}

/// Why a provider could not read a change request.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Failure {
    pub(crate) code: FailureCode,
    #[serde(default)]
    pub(crate) message: String,
}

/// Latest polling result delivered for one change request.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Update {
    #[serde(default)]
    pub(crate) fetched_at: f64,
    #[serde(default)]
    pub(crate) snapshot: Option<Snapshot>,
    #[serde(default)]
    pub(crate) failure: Option<Failure>,
}

/// One change request bound to the Session.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChangeRequest {
    #[serde(default)]
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) origin: Option<String>,
    #[serde(default, rename = "ref")]
    pub(crate) reference: Option<ChangeRequestRef>,
    #[serde(default)]
    pub(crate) update: Option<Update>,
    #[serde(default)]
    pub(crate) forge: Option<ForgeDescription>,
    #[serde(default)]
    pub(crate) snapshot: Option<Snapshot>,
    #[serde(default)]
    pub(crate) review_revision: u64,
}

impl ChangeRequest {
    /// The failure of the latest poll, when it failed.
    pub(crate) fn failure(&self) -> Option<&Failure> {
        self.update.as_ref().and_then(|update| update.failure.as_ref())
    }
}

/// Git facts for the checkout that contains the Session's current directory.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CheckoutFacts {
    pub(crate) root: String,
    #[serde(default)]
    pub(crate) branch: Option<String>,
    #[serde(default)]
    pub(crate) linked: bool,
    #[serde(default)]
    pub(crate) commit: Option<String>,
}

/// Inspection result for the Session's current directory.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "state", rename_all = "lowercase")]
pub(crate) enum Checkout {
    Pending,
    None,
    Failed {
        #[serde(default)]
        message: String,
    },
    Ready {
        checkout: CheckoutFacts,
    },
}

impl Default for Checkout {
    fn default() -> Self {
        Self::Pending
    }
}

/// The worktree the panel created and entered for a Session.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SessionWorktree {
    #[serde(default)]
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) branch: String,
    #[serde(default)]
    pub(crate) from: Option<String>,
    #[serde(default)]
    pub(crate) base_commit: String,
    #[serde(default)]
    pub(crate) repository_root: String,
}

/// The recorded worktree whose directory is missing.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MissingWorktree {
    #[serde(default)]
    pub(crate) branch_exists: Option<bool>,
}

/// One running restoration of a removed worktree.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Restoration {
    #[serde(default)]
    pub(crate) phase: String,
}

/// Worktree facts of one Session.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Worktree {
    #[serde(default)]
    pub(crate) editable: bool,
    #[serde(default)]
    pub(crate) blocker: Option<String>,
    #[serde(default)]
    pub(crate) name_prefix: String,
    #[serde(default)]
    pub(crate) request: Option<serde_json::Value>,
    #[serde(default)]
    pub(crate) created: Option<SessionWorktree>,
    #[serde(default)]
    pub(crate) creation: Option<serde_json::Value>,
    #[serde(default)]
    pub(crate) failure: Option<serde_json::Value>,
    #[serde(default)]
    pub(crate) missing: Option<MissingWorktree>,
    #[serde(default)]
    pub(crate) restoration: Option<Restoration>,
    #[serde(default)]
    pub(crate) waiting: Option<String>,
}

/// The command that signs the user in on the host.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignIn {
    pub(crate) command: String,
}

/// Whether a provider can reach one host with the current credentials.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Readiness {
    pub(crate) state: ReadinessState,
    #[serde(default)]
    pub(crate) message: Option<String>,
    #[serde(default)]
    pub(crate) sign_in: Option<SignIn>,
}

/// One file the branch scope changes, without its hunks.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChangedFile {
    #[serde(default)]
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) additions: u64,
    #[serde(default)]
    pub(crate) deletions: u64,
    #[serde(default)]
    pub(crate) binary: bool,
}

/// Size of the branch scope, which the panel's local changes row shows.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LocalChanges {
    #[serde(default)]
    pub(crate) base: String,
    #[serde(default)]
    pub(crate) files: Vec<ChangedFile>,
}

impl LocalChanges {
    pub(super) fn counts(&self) -> (usize, u64, u64) {
        let (added, deleted) = self.files.iter().fold((0, 0), |(added, deleted), file| {
            (added + file.additions, deleted + file.deletions)
        });
        (self.files.len(), added, deleted)
    }
}

/// Everything the panel shows for one Session.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PanelState {
    #[serde(default)]
    pub(crate) directory: String,
    #[serde(default)]
    pub(crate) checkout: Checkout,
    #[serde(default)]
    pub(crate) repository: Option<Repository>,
    #[serde(default)]
    pub(crate) readiness: Option<Readiness>,
    #[serde(default)]
    pub(crate) change_requests: Vec<ChangeRequest>,
    #[serde(default)]
    pub(crate) worktree: Worktree,
    #[serde(default)]
    pub(crate) local: Option<LocalChanges>,
}

/// One commit of a change request or of a local branch.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Commit {
    #[serde(default)]
    pub(crate) sha: String,
    #[serde(default)]
    pub(crate) parent: Option<String>,
    #[serde(default)]
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) author: Option<String>,
    #[serde(default)]
    pub(crate) authored_at: String,
}

/// The commits of a change request or of the local branch scope at one head.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommitList {
    #[serde(default)]
    pub(crate) head_sha: String,
    #[serde(default)]
    pub(crate) commits: Vec<Commit>,
    #[serde(default)]
    pub(crate) truncated: bool,
}

/// What one changes view shows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Source {
    /// The changes of the Session's checkout in one scope.
    Local(Scope),
    /// One change request bound to the Session, by its binding URL.
    Change(String),
}

/// Which local changes a diff covers.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Scope {
    /// The working tree and untracked files against a fork point.
    #[default]
    Branch,
    /// The working tree and untracked files against HEAD.
    Uncommitted,
    /// The working tree and untracked files against the index.
    Unstaged,
    /// The index against HEAD.
    Staged,
}

impl Scope {
    pub(crate) const ALL: [Scope; 4] = [
        Scope::Branch,
        Scope::Uncommitted,
        Scope::Unstaged,
        Scope::Staged,
    ];

    /// Dictionary key of the scope's name.
    pub(crate) fn label_key(self) -> &'static str {
        match self {
            Scope::Branch => "diff.scope.branch",
            Scope::Uncommitted => "diff.scope.uncommitted",
            Scope::Unstaged => "diff.scope.unstaged",
            Scope::Staged => "diff.scope.staged",
        }
    }

    /// Dictionary key of the note beside the scope's name, when it has one.
    pub(crate) fn note_key(self) -> Option<&'static str> {
        match self {
            Scope::Branch => None,
            Scope::Uncommitted => Some("diff.scopeNote.uncommitted"),
            Scope::Unstaged => Some("diff.scopeNote.unstaged"),
            Scope::Staged => Some("diff.scopeNote.staged"),
        }
    }

    /// Identity of the scope on the wire: the branch scope always sends
    /// `base` and `commits`, as null when not chosen, and `head` only when a
    /// branch other than the Session's own checkout is shown.
    pub(crate) fn wire_with(
        self,
        head: Option<&str>,
        base: Option<&str>,
        commits: Option<&CommitRange>,
    ) -> serde_json::Value {
        let commits = commits.map(|range| serde_json::json!({
            "from": range.from,
            "to": range.to,
        }));
        let mut scope = match self {
            Scope::Branch => serde_json::json!({
                "kind": "branch",
                "base": base,
                "commits": commits,
            }),
            Scope::Uncommitted => serde_json::json!({"kind": "uncommitted"}),
            Scope::Unstaged => serde_json::json!({"kind": "unstaged"}),
            Scope::Staged => serde_json::json!({"kind": "staged"}),
        };
        if let Some(head) = head {
            scope["head"] = serde_json::json!(head);
        }
        scope
    }
}

/// Consecutive commits a changes view shows instead of its whole comparison.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CommitRange {
    pub(crate) from: String,
    pub(crate) to: String,
}

/// The glyph tone of a change request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Tone {
    Open,
    Blocked,
    Draft,
    Merged,
    Closed,
    Unknown,
}

/// Combined check outcome shown on a collapsed card.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Ci {
    None,
    Running,
    Passed,
    Failed(u64),
    Cancelled(u64),
}

/// The most urgent fact of an open change request that the collapsed card names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Flag {
    ChangesRequested,
    Conflicting,
    Draft,
}

impl Flag {
    /// Dictionary key of the flag's name.
    pub(crate) fn label_key(self) -> &'static str {
        match self {
            Flag::ChangesRequested => "change.flag.changesRequested",
            Flag::Conflicting => "change.flag.conflicting",
            Flag::Draft => "change.flag.draft",
        }
    }
}

/// Checks grouped by outcome; other holds neutral and skipped checks.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct CheckCounts {
    pub(crate) failed: u64,
    pub(crate) running: u64,
    pub(crate) passed: u64,
    pub(crate) cancelled: u64,
    pub(crate) other: u64,
}

/// Pick the glyph tone of a change request.
pub(crate) fn tone_of(snapshot: Option<&Snapshot>) -> Tone {
    let Some(snapshot) = snapshot else {
        return Tone::Unknown;
    };
    if snapshot.state != ChangeRequestState::Open {
        return match snapshot.state {
            ChangeRequestState::Merged => Tone::Merged,
            ChangeRequestState::Closed => Tone::Closed,
            ChangeRequestState::Open => Tone::Open,
        };
    }
    if snapshot.draft {
        return Tone::Draft;
    }
    if snapshot.rollup() == ChecksRollup::Failure
        || snapshot.review() == ReviewDecision::ChangesRequested
        || snapshot.mergeability == Mergeability::Conflicting
    {
        return Tone::Blocked;
    }
    Tone::Open
}

/// Count the listed checks by outcome.
pub(crate) fn check_counts(checks: &[Check]) -> CheckCounts {
    let mut counts = CheckCounts::default();
    for check in checks {
        match check.state {
            CheckState::Failure => counts.failed += 1,
            CheckState::Pending => counts.running += 1,
            CheckState::Success => counts.passed += 1,
            CheckState::Cancelled => counts.cancelled += 1,
            CheckState::Neutral | CheckState::Skipped => counts.other += 1,
        }
    }
    counts
}

/// Summarize the checks of a change request from the host's combined outcome.
pub(crate) fn ci_summary(snapshot: &Snapshot) -> Ci {
    match snapshot.rollup() {
        ChecksRollup::None => Ci::None,
        ChecksRollup::Pending => Ci::Running,
        ChecksRollup::Success => Ci::Passed,
        ChecksRollup::Failure if snapshot.checks_truncated => Ci::Failed(0),
        ChecksRollup::Failure => {
            let counts = check_counts(&snapshot.checks);
            if counts.failed == 0 && counts.cancelled > 0 {
                Ci::Cancelled(counts.cancelled)
            } else {
                Ci::Failed(counts.failed)
            }
        }
    }
}

/// Pick the flag a collapsed card names.
pub(crate) fn flag_of(snapshot: &Snapshot) -> Option<Flag> {
    if snapshot.state != ChangeRequestState::Open {
        return None;
    }
    match snapshot.review() {
        ReviewDecision::ChangesRequested => return Some(Flag::ChangesRequested),
        ReviewDecision::Approved | ReviewDecision::ReviewRequired | ReviewDecision::None => {}
    }
    if snapshot.mergeability == Mergeability::Conflicting {
        return Some(Flag::Conflicting);
    }
    snapshot.draft.then_some(Flag::Draft)
}

/// Read the change request number: the provider's reference, else the number at the end of the URL path.
pub(crate) fn number_of(entry: &ChangeRequest) -> Option<u64> {
    if let Some(reference) = entry.reference.as_ref() {
        return Some(reference.number);
    }
    trailing_number(&entry.url)
}

/// The number at the end of a change request URL's path.
pub(crate) fn trailing_number(url: &str) -> Option<u64> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let trimmed = path.trim_end_matches('/');
    let digits = trimmed.rsplit('/').next()?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Name a changes view: the local changes, or the change request by number.
pub(crate) fn changes_title(source: &Source, copy: ForgeCopy) -> SharedString {
    match source {
        Source::Local(_) => copy.t("changes.local.title"),
        Source::Change(url) => match trailing_number(url) {
            Some(number) => copy.t_with("diff.tabNumbered", &[("number", &number.to_string())]),
            None => copy.t("diff.tab"),
        },
    }
}

/// One row of the Session panel's Environment section.
///
/// The oracle registers `conversation.session.panel.environment.row` entries for
/// the checkout, the local changes and the forge connection; the mapping from
/// the streamed `PanelState` is pure so the row set is unit-testable.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EnvironmentRow {
    /// Stable element id, `forge-checkout`, `forge-local`, `forge-connection`.
    pub(crate) key: &'static str,
    pub(crate) glyph: &'static str,
    /// Warning tone for a missing worktree or a stopped connection.
    pub(crate) warning: bool,
    pub(crate) text: String,
    pub(crate) tooltip: Option<SharedString>,
    /// Unabbreviated directory and its localized menu label.
    pub(crate) directory: Option<(String, SharedString)>,
    /// Trailing mute note: the checkout kind, or the connection detail.
    pub(crate) note: Option<String>,
    /// Local-changes totals.
    pub(crate) additions: Option<u64>,
    pub(crate) deletions: Option<u64>,
    /// The removed worktree can be restored.
    pub(crate) restore: bool,
    /// The stream stopped and can be reopened.
    pub(crate) retry: bool,
}

pub(crate) fn has_local_row(state: &PanelState) -> bool {
    state.local.is_some() || matches!(state.checkout, Checkout::Ready { .. })
}

pub(crate) fn can_create(state: &PanelState) -> bool {
    state.repository.is_some() && open_change_request_of(state).is_none()
}

/// Map the streamed state to the Session panel's environment rows.
pub(crate) fn session_environment_rows(
    state: Option<&PanelState>,
    copy: ForgeCopy,
    disconnected: bool,
    home: Option<&str>,
) -> Vec<EnvironmentRow> {
    let mut rows = Vec::new();
    if let Some(state) = state {
        if let Some(label) = checkout_label(state, copy, home) {
            let text = if !label.detached {
                label.name
            } else if label.name.is_empty() {
                copy.t("checkout.detached").to_string()
            } else {
                format!("{} · {}", copy.t("checkout.detached"), label.name)
            };
            rows.push(EnvironmentRow {
                key: "forge-checkout",
                glyph: if label.missing {
                    "warning-triangle-outline"
                } else {
                    "branch-outline"
                },
                tooltip: Some(label.tooltip),
                directory: Some((
                    label.path,
                    copy.t(if label.worktree {
                        "checkout.worktreeActions"
                    } else {
                        "checkout.projectActions"
                    }),
                )),
                warning: label.missing,
                text,
                note: Some(label.kind.to_string()),
                additions: None,
                deletions: None,
                restore: label.missing,
                retry: false,
            });
        } else if let Checkout::Failed { message } = &state.checkout {
            rows.push(EnvironmentRow {
                key: "forge-checkout",
                glyph: "warning-triangle-outline",
                warning: true,
                text: copy.t("checkout.failed").to_string(),
                directory: None,
                tooltip: Some(message.clone().into()),
                note: None,
                additions: None,
                deletions: None,
                restore: false,
                retry: false,
            });
        }
        // A ready checkout without a fork point has no branch counts but
        // still offers staging scopes and an explicit base.
        if has_local_row(state) {
            let local = state.local.as_ref().map(LocalChanges::counts);
            let count = local.map_or(0, |(count, _, _)| count);
            let title = if count == 0 {
                copy.t("changes.local.title")
            } else {
                copy.t_with("changes.local.summary", &[("count", &count.to_string())])
            };
            rows.push(EnvironmentRow {
                key: "forge-local",
                glyph: "files-diff-outline",
                warning: false,
                text: title.to_string(),
                directory: None,
                tooltip: None,
                note: None,
                additions: local.map(|(_, additions, _)| additions),
                deletions: local.map(|(_, _, deletions)| deletions),
                restore: false,
                retry: false,
            });
        }
    }
    if disconnected {
        rows.push(EnvironmentRow {
            key: "forge-connection",
            glyph: "warning-triangle-outline",
            warning: true,
            text: copy.t("connection.title").to_string(),
            directory: None,
            tooltip: None,
            note: Some(copy.t("connection.detail").to_string()),
            additions: None,
            deletions: None,
            restore: false,
            retry: true,
        });
    }
    rows
}

/// Facts the checkout row shows.
pub(crate) struct CheckoutLabel {
    pub(crate) name: String,
    pub(crate) detached: bool,
    pub(crate) kind: SharedString,
    pub(crate) missing: bool,
    pub(crate) path: String,
    pub(crate) worktree: bool,
    pub(crate) tooltip: SharedString,
}

/// Read the final name of a full ref: refs/heads/main and refs/remotes/origin/main become main and origin/main.
pub(crate) fn branch_label(reference: &str) -> &str {
    for prefix in ["refs/heads/", "refs/remotes/"] {
        if let Some(rest) = reference.strip_prefix(prefix)
            && !rest.is_empty()
        {
            return rest;
        }
    }
    reference
}

/// Describe the checkout of a Session.
pub(crate) fn checkout_label(
    state: &PanelState,
    copy: ForgeCopy,
    home: Option<&str>,
) -> Option<CheckoutLabel> {
    use dsh_client_ui_session_panel::units::u126b::rows::abbreviate_home_path;
    if state.worktree.missing.is_some()
        && let Some(created) = state.worktree.created.as_ref()
    {
        return Some(CheckoutLabel {
            name: created.branch.clone(),
            detached: false,
            kind: copy.t("missing.title"),
            path: created.path.clone(),
            worktree: true,
            tooltip: copy.t_with(
                "branch.missing",
                &[("path", &abbreviate_home_path(&created.path, home))],
            ),
            missing: true,
        });
    }
    let Checkout::Ready { checkout } = &state.checkout else {
        return None;
    };
    let path = abbreviate_home_path(&checkout.root, home);
    if let Some(created) = state.worktree.created.as_ref()
        && created.path == checkout.root
    {
        let base = match created.from.as_deref() {
            Some(from) => branch_label(from).to_owned(),
            None => created.base_commit.chars().take(7).collect(),
        };
        return Some(CheckoutLabel {
            name: checkout
                .branch
                .clone()
                .or_else(|| checkout.commit.clone())
                .unwrap_or_default(),
            detached: checkout.branch.is_none(),
            kind: copy.t_with("checkout.worktreeFrom", &[("base", &base)]),
            path: checkout.root.clone(),
            worktree: true,
            tooltip: copy.t_with("branch.worktree", &[("base", &base), ("path", &path)]),
            missing: false,
        });
    }
    Some(CheckoutLabel {
        name: checkout
            .branch
            .clone()
            .or_else(|| checkout.commit.clone())
            .unwrap_or_default(),
        detached: checkout.branch.is_none(),
        path: checkout.root.clone(),
        worktree: checkout.linked,
        tooltip: copy.t_with(
            if checkout.linked {
                "branch.linked"
            } else {
                "branch.project"
            },
            &[("path", &path)],
        ),
        kind: copy.t(if checkout.linked {
            "checkout.worktree"
        } else {
            "checkout.project"
        }),
        missing: false,
    })
}

/// The host the Session's repository needs sign-in on.
pub(crate) struct SignInNeed<'a> {
    pub(crate) host: &'a str,
    pub(crate) readiness: &'a Readiness,
}

impl SignInNeed<'_> {
    /// The command that signs the user in, when the provider names one.
    pub(crate) fn command(&self) -> Option<&str> {
        if self.readiness.state == ReadinessState::Unavailable {
            return None;
        }
        self.readiness.sign_in.as_ref().map(|sign_in| sign_in.command.as_str())
    }

    /// Whether the host cannot serve change requests at all.
    pub(crate) fn unavailable(&self) -> bool {
        self.readiness.state == ReadinessState::Unavailable
    }

    /// The reason the provider gave, when it is not blank.
    pub(crate) fn reason(&self) -> Option<&str> {
        self.readiness
            .message
            .as_deref()
            .filter(|message| !message.is_empty())
    }

    /// The row's title.
    pub(crate) fn title(&self, copy: ForgeCopy) -> SharedString {
        copy.t_with(
            if self.unavailable() {
                "signin.unavailable"
            } else {
                "signin.title"
            },
            &[("host", self.host)],
        )
    }
}

/// The sign-in the repository's host still needs before its change requests show.
pub(crate) fn sign_in_need(state: &PanelState) -> Option<SignInNeed<'_>> {
    let repository = state.repository.as_ref()?;
    let readiness = state.readiness.as_ref()?;
    if readiness.state == ReadinessState::Ready {
        return None;
    }
    Some(SignInNeed {
        host: &repository.host,
        readiness,
    })
}

/// Whether the change requests section shows: a bound change request or a sign-in to complete.
pub(crate) fn section_visible(state: &PanelState) -> bool {
    sign_in_need(state).is_some() || !state.change_requests.is_empty()
}

/// Find the open change request whose head is the checked-out branch.
pub(crate) fn open_change_request_of(state: &PanelState) -> Option<&ChangeRequest> {
    let Checkout::Ready { checkout } = &state.checkout else {
        return None;
    };
    let branch = checkout.branch.as_deref()?;
    state.change_requests.iter().find(|entry| {
        entry.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.state == ChangeRequestState::Open && snapshot.head_branch == branch
        })
    })
}

/// Pick the cards the panel opens before the user expands or collapses one.
pub(crate) fn default_expanded(entries: &[ChangeRequest]) -> HashSet<String> {
    if entries.len() == 1 {
        entries.iter().map(|entry| entry.url.clone()).collect()
    } else {
        HashSet::new()
    }
}

/// The notice a card shows in place of its status.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CardNotice {
    /// No provider serves the URL, so the card only opens it.
    Unserved,
    /// The read failed; Retry reads again.
    Retry(&'static str),
}

/// Dictionary key of a read failure.
pub(crate) fn failure_key(code: FailureCode) -> &'static str {
    match code {
        FailureCode::NotFound => "change.failure.notFound",
        FailureCode::Unauthenticated => "change.failure.unauthenticated",
        FailureCode::RateLimited => "change.failure.rateLimited",
        FailureCode::TooLarge
        | FailureCode::Stale
        | FailureCode::Unsupported
        | FailureCode::Unavailable => "change.failure.unavailable",
    }
}

/// The notice of one card, or none while its status shows.
pub(crate) fn card_notice(entry: &ChangeRequest) -> Option<CardNotice> {
    if entry.reference.is_none() {
        return Some(CardNotice::Unserved);
    }
    entry
        .failure()
        .map(|failure| CardNotice::Retry(failure_key(failure.code)))
}

/// The merged or closed fact with its time, such as Merged into main with a relative time after it.
pub(crate) fn finished_text(snapshot: &Snapshot, now_ms: f64, copy: ForgeCopy) -> SharedString {
    let state = if snapshot.state == ChangeRequestState::Merged {
        copy.t_with("change.mergedTo", &[("base", &snapshot.base_branch)])
    } else {
        copy.t("change.state.closed")
    };
    match snapshot
        .closed_at
        .as_deref()
        .and_then(|at| format_ago(at, now_ms, copy))
    {
        Some(ago) => copy.t_with("time.finished", &[("state", &state), ("time", &ago)]),
        None => state,
    }
}

/// The status of a change request in words.
pub(crate) fn status_text(snapshot: &Snapshot, now_ms: f64, copy: ForgeCopy) -> SharedString {
    if snapshot.state != ChangeRequestState::Open {
        return finished_text(snapshot, now_ms, copy);
    }
    let checks = match ci_summary(snapshot) {
        Ci::Failed(0) => copy.t("change.ci.failedUnlisted"),
        Ci::Failed(count) => copy.t_with("change.ci.failed", &[("count", &count.to_string())]),
        Ci::Cancelled(count) => copy.t_with("change.ci.cancelled", &[("count", &count.to_string())]),
        Ci::None => copy.t("change.ci.none"),
        Ci::Running => copy.t("change.ci.running"),
        Ci::Passed => copy.t("change.ci.passed"),
    };
    match flag_of(snapshot) {
        Some(flag) => format!("{} · {}", checks, copy.t(flag.label_key())).into(),
        None => checks,
    }
}

/// How a card names a change request: its number, else its title, else its URL.
pub(crate) fn name_of(entry: &ChangeRequest, copy: ForgeCopy) -> String {
    match number_of(entry) {
        Some(number) => copy
            .t_with("change.number", &[("number", &number.to_string())])
            .to_string(),
        None => entry
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.title.clone())
            .unwrap_or_else(|| entry.url.clone()),
    }
}

/// The unresolved thread count, with a plus when the provider counted only some threads.
pub(crate) fn thread_count(snapshot: &Snapshot) -> Option<String> {
    if snapshot.unresolved_threads == 0 && !snapshot.threads_truncated {
        return None;
    }
    let count = snapshot.unresolved_threads.to_string();
    Some(if snapshot.threads_truncated {
        format!("{count}+")
    } else {
        count
    })
}

/// A relative time, as relative-time.ts rounds it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Ago {
    Now,
    Minutes(u64),
    Hours(u64),
    Days(u64),
    Months(u64),
    Years(u64),
}

impl Ago {
    /// The unit's dictionary key suffix.
    fn unit(self) -> &'static str {
        match self {
            Ago::Now => "now",
            Ago::Minutes(_) => "minutes",
            Ago::Hours(_) => "hours",
            Ago::Days(_) => "days",
            Ago::Months(_) => "months",
            Ago::Years(_) => "years",
        }
    }

    /// The count the unit names.
    fn count(self) -> u64 {
        match self {
            Ago::Now => 0,
            Ago::Minutes(n) | Ago::Hours(n) | Ago::Days(n) | Ago::Months(n) | Ago::Years(n) => n,
        }
    }
}

/// How long before now the given epoch milliseconds were.
pub(crate) fn relative_time(at_ms: f64, now_ms: f64) -> Ago {
    const MINUTE: f64 = 60_000.0;
    const HOUR: f64 = 3_600_000.0;
    const DAY: f64 = 86_400_000.0;
    let diff = (now_ms - at_ms).max(0.0);
    if diff < MINUTE {
        Ago::Now
    } else if diff < HOUR {
        Ago::Minutes((diff / MINUTE).floor() as u64)
    } else if diff < DAY {
        Ago::Hours((diff / HOUR).floor() as u64)
    } else if diff < 30.0 * DAY {
        Ago::Days((diff / DAY).floor() as u64)
    } else if diff < 365.0 * DAY {
        Ago::Months((diff / (30.0 * DAY)).floor() as u64)
    } else {
        Ago::Years((diff / (365.0 * DAY)).floor() as u64)
    }
}

/// Format how long ago an ISO 8601 time was.
pub(crate) fn format_ago(iso: &str, now_ms: f64, copy: ForgeCopy) -> Option<SharedString> {
    let at: jiff::Timestamp = iso.parse().ok()?;
    let ago = relative_time(at.as_millisecond() as f64, now_ms);
    let key = format!("time.{}", ago.unit());
    Some(match ago {
        Ago::Now => copy.t(&key),
        _ => copy.t_with(&key, &[("n", &ago.count().to_string())]),
    })
}

/// What a chosen run of commits names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RangeStart {
    /// Index of the first chosen commit in the list.
    Start(usize),
    /// An end is not listed, or the last is listed before the first.
    Missing,
    /// A commit of the run does not have the commit listed before it as its first parent.
    NotLinear,
}

/// Find the first commit of a chosen run in a commit list.
pub(crate) fn range_start(commits: &[Commit], from: &str, to: &str) -> RangeStart {
    let first = commits.iter().position(|commit| commit.sha == from);
    let last = commits.iter().position(|commit| commit.sha == to);
    let (Some(first), Some(last)) = (first, last) else {
        return RangeStart::Missing;
    };
    if last < first {
        return RangeStart::Missing;
    }
    for index in first + 1..=last {
        if commits[index].parent.as_deref() != Some(commits[index - 1].sha.as_str()) {
            return RangeStart::NotLinear;
        }
    }
    RangeStart::Start(first)
}

/// What one press on a commit does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Pick {
    /// The run leaves the first-parent line, so the menu says why and stays open.
    NotLinear,
    /// Show these commits.
    Range(CommitRange),
    /// The press changed nothing.
    Unchanged,
}

/// Pick one commit, or with Shift the commits from the anchor to it.
pub(crate) fn pick_commits(
    commits: &[Commit],
    anchor: Option<&str>,
    chosen: Option<&CommitRange>,
    sha: &str,
    shift: bool,
) -> Pick {
    let order = commits
        .iter()
        .map(|commit| commit.sha.as_str())
        .collect::<Vec<_>>();
    let anchor = anchor.filter(|anchor| shift && order.contains(anchor));
    let start = anchor.unwrap_or(sha);
    let (Some(start_ix), Some(pressed_ix)) = (
        order.iter().position(|candidate| *candidate == start),
        order.iter().position(|candidate| *candidate == sha),
    ) else {
        return Pick::Unchanged;
    };
    let (from, to) = if start_ix <= pressed_ix {
        (start, sha)
    } else {
        (sha, start)
    };
    if range_start(commits, from, to) == RangeStart::NotLinear {
        return Pick::NotLinear;
    }
    if chosen.is_some_and(|chosen| chosen.from == from && chosen.to == to) {
        return Pick::Unchanged;
    }
    Pick::Range(CommitRange {
        from: from.to_owned(),
        to: to.to_owned(),
    })
}

/// Why a changes view could not read its files.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ChangesFailure {
    NotCheckout,
    NoForkPoint,
    BaseMissing,
    HeadMissing,
    NoWorkingTree,
    TooLarge,
    FilterConfig,
    CommitsMissing,
    CommitsNotLinear,
    Other,
}

impl ChangesFailure {
    /// Dictionary key of the failure's text.
    pub(crate) fn key(self) -> &'static str {
        match self {
            ChangesFailure::NotCheckout => "checkout.none",
            ChangesFailure::NoForkPoint => "diff.noForkPoint",
            ChangesFailure::BaseMissing | ChangesFailure::HeadMissing
            | ChangesFailure::NoWorkingTree | ChangesFailure::Other => "diff.error",
            ChangesFailure::TooLarge => "diff.tooLarge",
            ChangesFailure::FilterConfig => "diff.filterConfigFailed",
            ChangesFailure::CommitsMissing => "commits.missing",
            ChangesFailure::CommitsNotLinear => "commits.notLinear",
        }
    }

    /// Whether reading again can succeed without changing anything.
    pub(crate) fn retry(self) -> bool {
        !matches!(
            self,
            ChangesFailure::NotCheckout
                | ChangesFailure::TooLarge
                | ChangesFailure::BaseMissing
                | ChangesFailure::HeadMissing
                | ChangesFailure::NoWorkingTree
        )
    }

    /// Whether showing every commit avoids the failure.
    pub(crate) fn show_all_commits(self) -> bool {
        matches!(
            self,
            ChangesFailure::CommitsMissing | ChangesFailure::CommitsNotLinear
        )
    }
}

/// Read the panel failure code of a changes read.
pub(crate) fn changes_failure(code: Option<&str>) -> ChangesFailure {
    match code.unwrap_or_default() {
        "forgePanel/not-a-checkout" => ChangesFailure::NotCheckout,
        "forgePanel/no-fork-point" => ChangesFailure::NoForkPoint,
        "forgePanel/base-missing" => ChangesFailure::BaseMissing,
        "forgePanel/head-missing" => ChangesFailure::HeadMissing,
        "forgePanel/no-working-tree" => ChangesFailure::NoWorkingTree,
        "forgePanel/diff-too-large" => ChangesFailure::TooLarge,
        "forgePanel/filter-config-failed" => ChangesFailure::FilterConfig,
        "forgePanel/commits-missing" => ChangesFailure::CommitsMissing,
        "forgePanel/commits-not-linear" => ChangesFailure::CommitsNotLinear,
        _ => ChangesFailure::Other,
    }
}

impl Source {
    /// Identity of the tab that shows the source. All local changes share one,
    /// whose scope is a choice inside it.
    pub(crate) fn tab(&self) -> String {
        match self {
            Source::Local(_) => "local".to_owned(),
            Source::Change(url) => format!("change:{url}"),
        }
    }

    /// The stored form of a source, for the sidebar layout.
    pub(crate) fn encode(&self) -> String {
        match self {
            Source::Local(scope) => format!("local:{}", scope.encode()),
            Source::Change(url) => format!("change:{url}"),
        }
    }

    /// Read a stored source back; None for a form this client did not write.
    pub(crate) fn decode(text: &str) -> Option<Self> {
        if let Some(scope) = text.strip_prefix("local:") {
            return Some(Source::Local(Scope::decode(scope)?));
        }
        let url = text.strip_prefix("change:")?;
        (!url.is_empty()).then(|| Source::Change(url.to_owned()))
    }
}

impl Scope {
    /// The stored name of one scope.
    pub(crate) fn encode(self) -> &'static str {
        match self {
            Scope::Branch => "branch",
            Scope::Uncommitted => "uncommitted",
            Scope::Unstaged => "unstaged",
            Scope::Staged => "staged",
        }
    }

    /// Read a stored scope name.
    pub(crate) fn decode(text: &str) -> Option<Self> {
        Scope::ALL.into_iter().find(|scope| scope.encode() == text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_ui_prelude::Locale;

    fn copy() -> ForgeCopy {
        ForgeCopy::new(Locale::En)
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            reference: None,
            url: "https://github.com/o/r/pull/7".to_owned(),
            title: "Add the panel".to_owned(),
            state: ChangeRequestState::Open,
            draft: false,
            author: Some("octocat".to_owned()),
            head_branch: "feature".to_owned(),
            head_sha: "abc123".to_owned(),
            base_branch: "main".to_owned(),
            base_sha: None,
            additions: 12,
            deletions: 3,
            mergeability: Mergeability::Mergeable,
            merge_ready: true,
            review_decision: Some(ReviewDecision::ReviewRequired),
            checks: vec![Check {
                name: "ci".to_owned(),
                state: CheckState::Success,
                url: None,
                workflow: None,
                started_at: None,
                completed_at: None,
                rerun: None,
            }],
            checks_rollup: Some(ChecksRollup::Success),
            checks_truncated: false,
            unresolved_threads: 0,
            threads_truncated: false,
            updated_at: "2026-01-01T00:00:00Z".to_owned(),
            closed_at: None,
        }
    }

    fn entry() -> ChangeRequest {
        ChangeRequest {
            url: "https://github.com/o/r/pull/7".to_owned(),
            origin: None,
            reference: Some(ChangeRequestRef {
                repository: Repository {
                    forge: "github".to_owned(),
                    host: "github.com".to_owned(),
                    owner: "o".to_owned(),
                    name: "r".to_owned(),
                },
                number: 7,
            }),
            update: None,
            forge: None,
            snapshot: Some(snapshot()),
            review_revision: 0,
        }
    }

    fn commit(sha: &str, parent: Option<&str>) -> Commit {
        Commit {
            sha: sha.to_owned(),
            parent: parent.map(str::to_owned),
            title: sha.to_owned(),
            author: None,
            authored_at: "2026-01-01T00:00:00Z".to_owned(),
        }
    }

    #[test]
    fn tone_follows_state_draft_checks_review_and_conflict() {
        assert_eq!(tone_of(None), Tone::Unknown);
        let mut snapshot = snapshot();
        assert_eq!(tone_of(Some(&snapshot)), Tone::Open);
        snapshot.draft = true;
        assert_eq!(tone_of(Some(&snapshot)), Tone::Draft);
        snapshot.draft = false;
        snapshot.checks_rollup = Some(ChecksRollup::Failure);
        assert_eq!(tone_of(Some(&snapshot)), Tone::Blocked);
        snapshot.checks_rollup = Some(ChecksRollup::Pending);
        snapshot.review_decision = Some(ReviewDecision::ChangesRequested);
        assert_eq!(tone_of(Some(&snapshot)), Tone::Blocked);
        snapshot.review_decision = Some(ReviewDecision::ReviewRequired);
        snapshot.mergeability = Mergeability::Conflicting;
        assert_eq!(tone_of(Some(&snapshot)), Tone::Blocked);
        snapshot.mergeability = Mergeability::Mergeable;
        assert_eq!(tone_of(Some(&snapshot)), Tone::Open);
        snapshot.state = ChangeRequestState::Merged;
        assert_eq!(tone_of(Some(&snapshot)), Tone::Merged);
        snapshot.state = ChangeRequestState::Closed;
        assert_eq!(tone_of(Some(&snapshot)), Tone::Closed);
    }

    #[test]
    fn ci_summary_reads_rollup_counts_and_truncation() {
        let mut snapshot = snapshot();
        snapshot.checks_rollup = Some(ChecksRollup::None);
        assert_eq!(ci_summary(&snapshot), Ci::None);
        snapshot.checks_rollup = Some(ChecksRollup::Pending);
        assert_eq!(ci_summary(&snapshot), Ci::Running);
        snapshot.checks_rollup = Some(ChecksRollup::Success);
        assert_eq!(ci_summary(&snapshot), Ci::Passed);
        snapshot.checks_rollup = Some(ChecksRollup::Failure);
        snapshot.checks = vec![
            Check {
                state: CheckState::Failure,
                ..snapshot.checks[0].clone()
            },
            Check {
                state: CheckState::Cancelled,
                ..snapshot.checks[0].clone()
            },
        ];
        assert_eq!(ci_summary(&snapshot), Ci::Failed(1));
        snapshot.checks = vec![Check {
            state: CheckState::Cancelled,
            ..snapshot.checks[0].clone()
        }];
        assert_eq!(ci_summary(&snapshot), Ci::Cancelled(1));
        snapshot.checks_truncated = true;
        assert_eq!(ci_summary(&snapshot), Ci::Failed(0));
    }

    #[test]
    fn check_counts_group_every_outcome() {
        let checks = vec![
            Check {
                state: CheckState::Failure,
                ..snapshot().checks[0].clone()
            },
            Check {
                state: CheckState::Pending,
                ..snapshot().checks[0].clone()
            },
            Check {
                state: CheckState::Success,
                ..snapshot().checks[0].clone()
            },
            Check {
                state: CheckState::Cancelled,
                ..snapshot().checks[0].clone()
            },
            Check {
                state: CheckState::Skipped,
                ..snapshot().checks[0].clone()
            },
        ];
        let counts = check_counts(&checks);
        assert_eq!(
            counts,
            CheckCounts {
                failed: 1,
                running: 1,
                passed: 1,
                cancelled: 1,
                other: 1
            }
        );
    }

    #[test]
    fn flag_prefers_changes_requested_then_conflict_then_draft() {
        let mut snapshot = snapshot();
        assert_eq!(flag_of(&snapshot), None);
        snapshot.draft = true;
        assert_eq!(flag_of(&snapshot), Some(Flag::Draft));
        snapshot.mergeability = Mergeability::Conflicting;
        assert_eq!(flag_of(&snapshot), Some(Flag::Conflicting));
        snapshot.review_decision = Some(ReviewDecision::ChangesRequested);
        assert_eq!(flag_of(&snapshot), Some(Flag::ChangesRequested));
        snapshot.state = ChangeRequestState::Closed;
        assert_eq!(flag_of(&snapshot), None);
    }

    #[test]
    fn number_falls_back_to_the_url_tail() {
        assert_eq!(number_of(&entry()), Some(7));
        let mut unserved = entry();
        unserved.reference = None;
        assert_eq!(number_of(&unserved), Some(7));
        let mut numbered = entry();
        numbered.reference = Some(ChangeRequestRef {
            repository: Repository {
                forge: "github".to_owned(),
                host: "github.com".to_owned(),
                owner: "o".to_owned(),
                name: "r".to_owned(),
            },
            number: 42,
        });
        assert_eq!(number_of(&numbered), Some(42));
        numbered.url = "https://gitlab.com/g/p/-/merge_requests/9?x=1".to_owned();
        numbered.reference = None;
        assert_eq!(number_of(&numbered), Some(9));
        numbered.url = "https://example.com/not-a-change".to_owned();
        assert_eq!(number_of(&numbered), None);
    }

    #[test]
    fn changes_title_names_local_and_numbered_views() {
        assert_eq!(
            changes_title(&Source::Local(Scope::Branch), copy()),
            "Local changes"
        );
        assert_eq!(
            changes_title(
                &Source::Change("https://github.com/o/r/pull/12".to_owned()),
                copy()
            ),
            "Changes in #12"
        );
        assert_eq!(
            changes_title(&Source::Change("https://example.com/x".to_owned()), copy()),
            "Changes"
        );
    }

    #[test]
    fn checkout_label_names_created_worktree_missing_worktree_and_project() {
        let mut state = PanelState {
            checkout: Checkout::Ready {
                checkout: CheckoutFacts {
                    root: "/Users/dev/code/repo".to_owned(),
                    branch: Some("feature".to_owned()),
                    linked: false,
                    commit: None,
                },
            },
            ..PanelState::default()
        };
        let label = checkout_label(&state, copy(), Some("/Users/dev")).expect("label");
        assert!(!label.missing);
        assert_eq!(label.kind, "Project directory");
        assert_eq!(label.name, "feature");

        state.worktree.created = Some(SessionWorktree {
            path: "/Users/dev/code/repo".to_owned(),
            branch: "feature".to_owned(),
            from: Some("refs/heads/main".to_owned()),
            base_commit: "abcdef1234567".to_owned(),
            repository_root: "/Users/dev/code/repo".to_owned(),
        });
        let label = checkout_label(&state, copy(), Some("/Users/dev")).expect("label");
        assert_eq!(label.kind, "Worktree · from main");
        assert_eq!(label.tooltip, "Worktree (from main): ~/code/repo");
        assert_eq!(label.path, "/Users/dev/code/repo");

        state.worktree.created.as_mut().expect("created").from = None;
        let label = checkout_label(&state, copy(), Some("/Users/dev")).expect("label");
        assert_eq!(label.kind, "Worktree · from abcdef1");

        state.worktree.missing = Some(MissingWorktree {
            branch_exists: Some(true),
        });
        let label = checkout_label(&state, copy(), Some("/Users/dev")).expect("label");
        assert!(label.missing);
        assert_eq!(label.kind, "The worktree is unavailable");

        state.checkout = Checkout::Pending;
        state.worktree.missing = None;
        assert!(checkout_label(&state, copy(), Some("/Users/dev")).is_none());
    }

    #[test]
    fn checkout_label_names_a_linked_worktree() {
        let state = PanelState {
            checkout: Checkout::Ready {
                checkout: CheckoutFacts {
                    root: "/Users/dev/wt/repo".to_owned(),
                    branch: None,
                    linked: true,
                    commit: Some("abc1234".to_owned()),
                },
            },
            ..PanelState::default()
        };
        let label = checkout_label(&state, copy(), Some("/Users/dev")).expect("label");
        assert_eq!(label.tooltip, "Worktree: ~/wt/repo");
        assert!(label.detached);
        assert_eq!(label.name, "abc1234");
        assert_eq!(label.kind, "Worktree");
    }

    #[test]
    fn section_shows_for_bindings_or_a_sign_in() {
        let mut state = PanelState::default();
        assert!(!section_visible(&state));
        state.repository = Some(Repository {
            forge: "github".to_owned(),
            host: "github.com".to_owned(),
            owner: "o".to_owned(),
            name: "r".to_owned(),
        });
        assert!(!section_visible(&state));
        state.readiness = Some(Readiness {
            state: ReadinessState::Unauthenticated,
            message: Some("gh auth login".to_owned()),
            sign_in: Some(SignIn {
                command: "gh auth login".to_owned(),
            }),
        });
        assert!(section_visible(&state));
        let need = sign_in_need(&state).expect("sign-in need");
        assert_eq!(need.host, "github.com");
        assert_eq!(need.command(), Some("gh auth login"));
        assert!(!need.unavailable());
        assert_eq!(need.title(copy()), "Sign in to github.com");
        state.readiness.as_mut().expect("readiness").state = ReadinessState::Ready;
        assert!(!section_visible(&state));

        state.readiness = Some(Readiness {
            state: ReadinessState::Unavailable,
            message: None,
            sign_in: Some(SignIn {
                command: "gh auth login".to_owned(),
            }),
        });
        let need = sign_in_need(&state).expect("sign-in need");
        assert!(need.unavailable());
        assert_eq!(need.command(), None);
        assert_eq!(need.reason(), None);
        assert_eq!(
            need.title(copy()),
            "Can't read change requests on github.com"
        );

        state.readiness = None;
        state.change_requests.push(entry());
        assert!(section_visible(&state));
    }

    #[test]
    fn single_binding_starts_expanded() {
        assert!(default_expanded(&[]).is_empty());
        assert_eq!(
            default_expanded(&[entry()])
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["https://github.com/o/r/pull/7".to_owned()]
        );
        assert!(default_expanded(&[entry(), entry()]).is_empty());
    }

    #[test]
    fn commit_range_needs_one_first_parent_line() {
        let commits = vec![
            commit("a", None),
            commit("b", Some("a")),
            commit("c", Some("b")),
        ];
        assert_eq!(range_start(&commits, "a", "c"), RangeStart::Start(0));
        assert_eq!(range_start(&commits, "b", "c"), RangeStart::Start(1));
        assert_eq!(range_start(&commits, "c", "a"), RangeStart::Missing);
        assert_eq!(range_start(&commits, "a", "z"), RangeStart::Missing);
        let forked = vec![
            commit("a", None),
            commit("b", Some("a")),
            commit("c", Some("a")),
        ];
        assert_eq!(range_start(&forked, "b", "c"), RangeStart::NotLinear);
    }

    #[test]
    fn pick_commits_extends_from_the_anchor_only_with_shift() {
        let commits = vec![
            commit("a", None),
            commit("b", Some("a")),
            commit("c", Some("b")),
            commit("d", Some("c")),
        ];
        assert_eq!(
            pick_commits(&commits, Some("a"), None, "c", false),
            Pick::Range(CommitRange {
                from: "c".to_owned(),
                to: "c".to_owned()
            })
        );
        assert_eq!(
            pick_commits(&commits, Some("a"), None, "c", true),
            Pick::Range(CommitRange {
                from: "a".to_owned(),
                to: "c".to_owned()
            })
        );
        assert_eq!(
            pick_commits(&commits, Some("c"), None, "a", true),
            Pick::Range(CommitRange {
                from: "a".to_owned(),
                to: "c".to_owned()
            })
        );
        let chosen = CommitRange {
            from: "a".to_owned(),
            to: "c".to_owned(),
        };
        assert_eq!(
            pick_commits(&commits, Some("a"), Some(&chosen), "c", true),
            Pick::Unchanged
        );
        let forked = vec![
            commit("a", None),
            commit("b", Some("a")),
            commit("c", Some("a")),
        ];
        assert_eq!(
            pick_commits(&forked, Some("b"), None, "c", true),
            Pick::NotLinear
        );
    }

    #[test]
    fn relative_time_rounds_like_the_primitives() {
        let now = 1_000_000_000_000.0;
        assert_eq!(relative_time(now - 1_000.0, now), Ago::Now);
        assert_eq!(relative_time(now - 90_000.0, now), Ago::Minutes(1));
        assert_eq!(relative_time(now - 3_600_000.0, now), Ago::Hours(1));
        assert_eq!(relative_time(now - 86_400_000.0, now), Ago::Days(1));
        assert_eq!(relative_time(now - 31.0 * 86_400_000.0, now), Ago::Months(1));
        assert_eq!(relative_time(now - 366.0 * 86_400_000.0, now), Ago::Years(1));
        assert_eq!(relative_time(now + 5_000.0, now), Ago::Now);
        assert_eq!(
            format_ago("2001-09-08T23:46:40Z", now, copy()).expect("time"),
            "2 h ago"
        );
        assert!(format_ago("not a time", now, copy()).is_none());
    }

    #[test]
    fn status_text_names_checks_and_the_most_urgent_flag() {
        let mut snapshot = snapshot();
        assert_eq!(status_text(&snapshot, 0.0, copy()), "Checks passed");
        snapshot.checks_rollup = Some(ChecksRollup::Failure);
        snapshot.checks = vec![Check {
            state: CheckState::Failure,
            ..snapshot.checks[0].clone()
        }];
        snapshot.review_decision = Some(ReviewDecision::ChangesRequested);
        assert_eq!(
            status_text(&snapshot, 0.0, copy()),
            "1 checks failed · Changes requested"
        );
        snapshot.state = ChangeRequestState::Merged;
        snapshot.closed_at = Some("2001-09-08T23:46:40Z".to_owned());
        assert_eq!(
            finished_text(&snapshot, 1_000_000_000_000.0, copy()),
            "Merged into main · 2 h ago"
        );
    }

    #[test]
    fn card_notice_prefers_unserved_then_read_failures() {
        let mut entry = entry();
        assert!(card_notice(&entry).is_none());
        entry.update = Some(Update {
            fetched_at: 0.0,
            snapshot: None,
            failure: Some(Failure {
                code: FailureCode::RateLimited,
                message: "slow down".to_owned(),
            }),
        });
        assert_eq!(
            card_notice(&entry),
            Some(CardNotice::Retry("change.failure.rateLimited"))
        );
        entry.reference = None;
        assert_eq!(card_notice(&entry), Some(CardNotice::Unserved));
        assert_eq!(name_of(&entry, copy()), "#7");
        assert_eq!(thread_count(&snapshot()), None);
        let mut truncated = snapshot();
        truncated.threads_truncated = true;
        assert_eq!(thread_count(&truncated), Some("0+".to_owned()));
        truncated.unresolved_threads = 3;
        assert_eq!(thread_count(&truncated), Some("3+".to_owned()));
    }

    #[test]
    fn scope_copy_names_every_local_comparison() {
        for scope in Scope::ALL {
            assert!(!copy().t(scope.label_key()).is_empty());
            if let Some(note) = scope.note_key() {
                assert!(copy().has(note));
            }
        }
        assert_eq!(
            Scope::Staged.note_key(),
            Some("diff.scopeNote.staged")
        );
        assert_eq!(
            Scope::Branch.wire_with(None, None, None),
            serde_json::json!({"kind": "branch", "base": null, "commits": null})
        );
        let range = CommitRange {
            from: "a".to_owned(),
            to: "b".to_owned(),
        };
        assert_eq!(
            Scope::Branch.wire_with(
                Some("refs/heads/topic"),
                Some("refs/remotes/origin/main"),
                Some(&range)
            ),
            serde_json::json!({
                "kind": "branch",
                "head": "refs/heads/topic",
                "base": "refs/remotes/origin/main",
                "commits": {"from": "a", "to": "b"},
            })
        );
        assert_eq!(
            Scope::Unstaged.wire_with(Some("refs/heads/topic"), Some("ignored"), Some(&range)),
            serde_json::json!({"kind": "unstaged", "head": "refs/heads/topic"})
        );
        assert_eq!(
            Source::Change("https://github.com/o/r/pull/7".to_owned()).encode(),
            "change:https://github.com/o/r/pull/7"
        );
        assert_eq!(
            Source::decode("local:staged"),
            Some(Source::Local(Scope::Staged))
        );
        assert_eq!(Source::decode("other"), None);
        // The scope is a choice inside the one tab of the local changes.
        for scope in Scope::ALL {
            assert_eq!(Source::Local(scope).tab(), "local");
        }
    }

    #[test]
    fn changes_failures_name_their_copy_and_recovery() {
        assert_eq!(
            changes_failure(Some("forgePanel/not-a-checkout")),
            ChangesFailure::NotCheckout
        );
        assert_eq!(ChangesFailure::NotCheckout.key(), "checkout.none");
        assert!(!ChangesFailure::NotCheckout.retry());
        assert_eq!(ChangesFailure::TooLarge.key(), "diff.tooLarge");
        assert!(!ChangesFailure::TooLarge.retry());
        assert!(ChangesFailure::FilterConfig.retry());
        assert_eq!(ChangesFailure::FilterConfig.key(), "diff.filterConfigFailed");
        assert!(ChangesFailure::CommitsMissing.show_all_commits());
        assert_eq!(ChangesFailure::CommitsMissing.key(), "commits.missing");
        assert!(ChangesFailure::CommitsNotLinear.show_all_commits());
        assert_eq!(
            changes_failure(Some("forgePanel/diff-failed")),
            ChangesFailure::Other
        );
        assert_eq!(changes_failure(None).key(), "diff.error");
        assert!(changes_failure(None).retry());
        assert_eq!(
            changes_failure(Some("forgePanel/no-fork-point")).key(),
            "diff.noForkPoint"
        );
        assert_eq!(
            changes_failure(Some("forgePanel/base-missing")),
            ChangesFailure::BaseMissing
        );
        assert!(!ChangesFailure::BaseMissing.retry());
        assert_eq!(
            changes_failure(Some("forgePanel/head-missing")),
            ChangesFailure::HeadMissing
        );
        assert!(!ChangesFailure::HeadMissing.retry());
        assert_eq!(
            changes_failure(Some("forgePanel/no-working-tree")),
            ChangesFailure::NoWorkingTree
        );
        assert!(!ChangesFailure::NoWorkingTree.retry());
    }

    #[test]
    fn open_change_request_follows_the_checked_out_branch() {
        let mut state = PanelState::default();
        assert!(open_change_request_of(&state).is_none());
        state.checkout = Checkout::Ready {
            checkout: CheckoutFacts {
                root: "/repo".to_owned(),
                branch: Some("feature".to_owned()),
                linked: false,
                commit: None,
            },
        };
        assert!(open_change_request_of(&state).is_none());
        state.change_requests.push(entry());
        assert!(open_change_request_of(&state).is_some());
        state.checkout = Checkout::Ready {
            checkout: CheckoutFacts {
                root: "/repo".to_owned(),
                branch: Some("other".to_owned()),
                linked: false,
                commit: None,
            },
        };
        assert!(open_change_request_of(&state).is_none());
    }
    fn checkout_facts(branch: Option<&str>) -> CheckoutFacts {
        CheckoutFacts {
            root: "/repo".to_owned(),
            branch: branch.map(str::to_owned),
            linked: false,
            commit: None,
        }
    }

    fn state(checkout: Checkout) -> PanelState {
        PanelState {
            directory: "/repo".to_owned(),
            checkout,
            repository: None,
            readiness: None,
            change_requests: Vec::new(),
            worktree: Worktree::default(),
            local: None,
        }
    }

    /// Without a fork point the local row has no counts.
    #[test]
    fn a_project_checkout_without_a_fork_point_still_opens_changes() {
        let copy = ForgeCopy::new(Locale::En);
        let state = state(Checkout::Ready {
            checkout: checkout_facts(Some("main")),
        });
        let rows = session_environment_rows(Some(&state), copy, false, None);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].key, "forge-local");
        assert_eq!(rows[1].additions, None);
        assert_eq!(rows[0].key, "forge-checkout");
        assert_eq!(rows[0].text, "main");
        assert_eq!(rows[0].note.as_deref(), Some("Project directory"));
        assert!(!rows[0].warning && !rows[0].restore && !rows[0].retry);
    }

    #[test]
    fn checkout_absence_failure_and_unborn_head() {
        let copy = ForgeCopy::new(Locale::En);
        for checkout in [Checkout::None, Checkout::Pending] {
            assert!(session_environment_rows(Some(&state(checkout)), copy, false, None).is_empty());
        }
        let failed = state(Checkout::Failed {
            message: "inspection refused".into(),
        });
        let rows = session_environment_rows(Some(&failed), copy, false, None);
        assert!(rows[0].directory.is_none());
        assert_eq!(rows[0].tooltip.as_ref().unwrap(), "inspection refused");
        let detached = state(Checkout::Ready {
            checkout: checkout_facts(None),
        });
        let rows = session_environment_rows(Some(&detached), copy, false, None);
        assert_eq!(rows[0].text, "Not on a branch");
        assert_eq!(rows[0].directory.as_ref().unwrap().0, "/repo");
    }

    /// A detached checkout keeps the oracle's "Not on a branch" prefix.
    #[test]
    fn a_detached_checkout_is_named_as_such() {
        let copy = ForgeCopy::new(Locale::En);
        let mut facts = checkout_facts(None);
        facts.commit = Some("0123456".to_owned());
        let state = state(Checkout::Ready { checkout: facts });
        let rows = session_environment_rows(Some(&state), copy, false, None);
        assert_eq!(rows[0].text, "Not on a branch · 0123456");
    }

    /// A removed worktree row is a warning and can be restored.
    #[test]
    fn a_missing_worktree_offers_a_restore() {
        let copy = ForgeCopy::new(Locale::En);
        let mut state = state(Checkout::Ready {
            checkout: checkout_facts(Some("feat")),
        });
        state.worktree.created = Some(SessionWorktree {
            path: "/worktrees/feat".to_owned(),
            branch: "feat".to_owned(),
            from: Some("refs/heads/main".to_owned()),
            base_commit: "0123456".to_owned(),
            repository_root: "/repo".to_owned(),
        });
        state.checkout = Checkout::None;
        state.worktree.missing = Some(MissingWorktree {
            branch_exists: Some(true),
        });
        let rows = session_environment_rows(Some(&state), copy, false, None);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].warning && rows[0].restore);
        assert_eq!(rows[0].text, "feat");
        assert_eq!(rows[0].note.as_deref(), Some("The worktree is unavailable"));
    }

    /// Empty diffs have explicit zeroes, unlike an unknown branch size.
    #[test]
    fn local_changes_sum_their_lines() {
        let copy = ForgeCopy::new(Locale::En);
        let mut state = state(Checkout::Ready {
            checkout: checkout_facts(Some("main")),
        });
        state.local = Some(LocalChanges {
            base: "HEAD".to_owned(),
            files: vec![
                ChangedFile {
                    path: "a.rs".to_owned(),
                    additions: 3,
                    deletions: 1,
                    binary: false,
                },
                ChangedFile {
                    path: "b.rs".to_owned(),
                    additions: 4,
                    deletions: 2,
                    binary: false,
                },
            ],
        });
        let rows = session_environment_rows(Some(&state), copy, false, None);
        let local = rows
            .iter()
            .find(|row| row.key == "forge-local")
            .expect("local row");
        assert_eq!((local.additions, local.deletions), (Some(7), Some(3)));
        assert_eq!(local.text, "Local changes · 2 files");
        state.local = Some(LocalChanges {
            base: "HEAD".to_owned(),
            files: Vec::new(),
        });
        let rows = session_environment_rows(Some(&state), copy, false, None);
        assert_eq!((rows[1].additions, rows[1].deletions), (Some(0), Some(0)));
        assert_eq!(rows[1].text, copy.t("changes.local.title").as_ref());
        state.checkout = Checkout::Pending;
        let rows = session_environment_rows(Some(&state), copy, true, None);
        assert_eq!(rows[0].key, "forge-local");
        assert!(rows[1].retry);
    }

    /// A stopped stream is the last row and asks to reconnect.
    #[test]
    fn a_stopped_connection_is_the_last_row() {
        let copy = ForgeCopy::new(Locale::En);
        let rows = session_environment_rows(None, copy, true, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].key, "forge-connection");
        assert!(rows[0].retry && rows[0].warning);
        assert_eq!(
            rows[0].note.as_deref(),
            Some(copy.t("connection.detail").as_ref())
        );
        assert_eq!(rows[0].text, "Status updates stopped");
        let rows = session_environment_rows(None, copy, false, None);
        assert!(rows.is_empty());
    }
}
