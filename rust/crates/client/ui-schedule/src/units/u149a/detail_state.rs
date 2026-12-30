//! What one task's detail allows at the moment: the derived values of the
//! oracle `TaskDetailView` (`TaskDetail.tsx`), without the drawing.

use crate::units::u148a::cron::parse_instant_ms;
use crate::units::u148a::model::{CatalogStatus, ScheduleCatalogEntry};

use super::task_editor::{
    TaskEditorDraft, reapply_task_draft, task_draft, task_draft_issue, task_draft_patch,
};
use super::wire::SchedulePatch;

/// The task changed at the Host after the edits began.
pub const CONFLICT: &str = "host.conflict";
/// The Host has no such task any more.
pub const MISSING: &str = "detail.missing";
/// A run was refused because the one before it has not ended.
pub const EXECUTION_PENDING: &str = "host.executionPending";

/// Unsaved edits of one task and the saved revision they started from.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskEdit {
    pub base: ScheduleCatalogEntry,
    pub draft: TaskEditorDraft,
}

impl TaskEdit {
    /// The edits as fields that differ from the revision they started from.
    pub fn changes(&self) -> SchedulePatch {
        task_draft_patch(&self.draft, &self.base, false)
    }

    /// Whether a save would change anything. Spaces around a text do not.
    pub fn dirty(&self) -> bool {
        self.changes() != SchedulePatch::default()
    }

    /// The same edits on top of the task's present revision.
    pub fn reapplied(&self, latest: &ScheduleCatalogEntry) -> Self {
        Self {
            draft: reapply_task_draft(&self.draft, latest, &self.changes()),
            base: latest.clone(),
        }
    }

    /// Whether these edits still say something about `task`: without a real
    /// change they do not outlive a newer revision.
    pub fn applies_to(&self, task: Option<&ScheduleCatalogEntry>) -> bool {
        self.dirty() || task.is_some_and(|task| task.updated_at == self.base.updated_at)
    }
}

/// A request of the detail that the Host has not answered yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailAction {
    Save,
    Toggle,
    Run,
    Delete,
}

/// What the detail knows when it is drawn.
#[derive(Clone, Copy)]
pub struct DetailInput<'a> {
    /// The task's row in the catalog; `None` once the Host has no such task.
    pub listed: Option<&'a ScheduleCatalogEntry>,
    pub edit: Option<&'a TaskEdit>,
    pub pending: Option<DetailAction>,
    /// Copy key of the last request's failure.
    pub failure: Option<&'static str>,
    /// The Session the task delivers to is archived.
    pub archived: bool,
    /// Epoch milliseconds.
    pub now: i64,
}

/// What the detail shows and which of its controls act.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailState {
    /// Something differs from the saved task.
    pub dirty: bool,
    pub executing: bool,
    /// Copy key of the failure to report.
    pub failure: Option<&'static str>,
    /// Copy key of what is wrong with the edited fields.
    pub issue: Option<&'static str>,
    /// The Host has no such task; only its edits are left.
    pub missing: bool,
    /// The fields take no input.
    pub locked: bool,
    /// The fields are locked for a moment only and stay as they look.
    pub held: bool,
    /// A save or deletion runs: the detail stays open for its answer.
    pub busy: bool,
    /// Pause and resume look available. A press while a request runs does
    /// nothing, so that the button does not flash.
    pub toggle: bool,
    pub run: bool,
    /// When Run now is available again, if only the interval holds it.
    pub run_at: Option<i64>,
    pub delete: bool,
    pub discard: bool,
    pub save: bool,
    /// The edits can be put on top of the newer revision.
    pub reapply: bool,
}

impl DetailState {
    pub fn of(input: DetailInput<'_>) -> Self {
        let DetailInput {
            listed, pending, ..
        } = input;
        let edit = input.edit.filter(|edit| edit.applies_to(listed));
        let changes = edit.map(TaskEdit::changes);
        let dirty = changes
            .as_ref()
            .is_some_and(|changes| *changes != SchedulePatch::default());
        let issue = edit
            .filter(|_| dirty)
            .and_then(|edit| task_draft_issue(&edit.draft, changes.as_ref()));
        let busy = pending.is_some();
        let held = matches!(pending, Some(DetailAction::Toggle | DetailAction::Run));
        let conflict = !busy
            && dirty
            && edit
                .zip(listed)
                .is_some_and(|(edit, task)| edit.base.updated_at != task.updated_at);
        let failure = if conflict {
            Some(CONFLICT)
        } else {
            input.failure
        };
        let executing = listed.is_some_and(|task| task.execution_active == Some(true));
        let idle = listed.is_some() && !dirty && !executing;
        let floor = listed
            .and_then(|task| parse_instant_ms(task.delivery_floor_ends_at.as_deref()?))
            .filter(|ends| *ends > input.now);
        let run = idle && !busy && !input.archived;
        Self {
            dirty,
            executing,
            failure,
            issue: issue
                .filter(|_| failure.is_none())
                .and_then(|issue| issue.key()),
            missing: listed.is_none(),
            locked: busy || executing,
            held,
            busy: busy && !held,
            toggle: idle && listed.is_some_and(|task| task.status != CatalogStatus::Ended),
            run: run && floor.is_none(),
            run_at: floor.filter(|_| run),
            delete: idle && !busy,
            discard: (!busy || held) && (dirty || failure.is_some()),
            save: !busy
                && dirty
                && issue.is_none()
                && failure != Some(CONFLICT)
                && listed.is_some()
                && !executing,
            reapply: !busy && dirty && failure == Some(CONFLICT) && listed.is_some(),
        }
    }
}

/// The fields to show: the edits, or the saved task without them.
pub fn shown_draft(edit: Option<&TaskEdit>, task: &ScheduleCatalogEntry) -> TaskEditorDraft {
    edit.filter(|edit| edit.applies_to(Some(task)))
        .map_or_else(|| task_draft(task), |edit| edit.draft.clone())
}

/// Copy key for a refused save, creation or run. A rule the Host rejects names
/// its reason; `other` is what the request reports for everything else.
pub fn refusal_key(code: Option<&str>, reason: Option<&str>, other: &'static str) -> &'static str {
    if code != Some("schedule/input-invalid") {
        return other;
    }
    match reason {
        Some("not_future") => "host.notFuture",
        Some("invalid_rule" | "frequency_too_high" | "invalid_time_zone" | "time_out_of_range") => {
            "host.invalidRule"
        }
        _ => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u148a::model::{
        RRuleScheduleRecord, ScheduleRecord, ScheduleSessionCreateSpec, ScheduleTarget,
    };

    const NOW: i64 = 1_800_000_000_000;

    /// A task an agent made, before its first run.
    fn task() -> ScheduleCatalogEntry {
        ScheduleCatalogEntry {
            record: ScheduleRecord::RRule(RRuleScheduleRecord {
                id: "task-1".into(),
                title: "Morning summary".into(),
                prompt: "Summarize the news".into(),
                rrule: "DTSTART;TZID=Asia/Calcutta:20990105T090000\nRRULE:FREQ=DAILY".into(),
                scheduled_at: "2099-01-05T03:30:00.000Z".into(),
            }),
            target: ScheduleTarget::NewOnce {
                session_id: "session-later".into(),
                create: ScheduleSessionCreateSpec {
                    cwd: Some("/work".into()),
                    workspace_id: None,
                    agent_preset: Some("standard".into()),
                },
            },
            involved_session_ids: vec!["session-now".into(), "session-later".into()],
            status: CatalogStatus::Active,
            created_at: Some("2098-01-01T00:00:00.000Z".into()),
            updated_at: Some("2098-01-01T00:00:01.000Z".into()),
            execution_active: None,
            delivery_floor_ends_at: None,
            last_delivery: None,
            ended_reason: None,
        }
    }

    fn edit(task: &ScheduleCatalogEntry, change: impl FnOnce(&mut TaskEditorDraft)) -> TaskEdit {
        let mut draft = task_draft(task);
        change(&mut draft);
        TaskEdit {
            base: task.clone(),
            draft,
        }
    }

    fn input<'a>(
        listed: Option<&'a ScheduleCatalogEntry>,
        edit: Option<&'a TaskEdit>,
    ) -> DetailInput<'a> {
        DetailInput {
            listed,
            edit,
            pending: None,
            failure: None,
            archived: false,
            now: NOW,
        }
    }

    /// The controls that act, by name.
    fn acts(state: &DetailState) -> Vec<&'static str> {
        [
            (state.toggle, "toggle"),
            (state.run, "run"),
            (state.delete, "delete"),
            (state.discard, "discard"),
            (state.save, "save"),
            (state.reapply, "reapply"),
        ]
        .into_iter()
        .filter_map(|(acts, name)| acts.then_some(name))
        .collect()
    }

    #[test]
    fn a_task_before_its_first_run_can_be_paused_run_and_deleted() {
        let task = task();
        let state = DetailState::of(input(Some(&task), None));
        assert_eq!(acts(&state), ["toggle", "run", "delete"]);
        assert!(!state.dirty && !state.locked && !state.missing);
    }

    #[test]
    fn a_changed_field_can_be_discarded_and_saved_until_it_is_changed_back() {
        let task = task();
        let changed = edit(&task, |draft| draft.title = "Evening summary".into());
        let state = DetailState::of(input(Some(&task), Some(&changed)));
        assert_eq!(acts(&state), ["discard", "save"]);
        // Typed back, with a space left at the end: nothing to save, and the
        // field keeps what was typed.
        let back = edit(&task, |draft| draft.title = "Morning summary ".into());
        let state = DetailState::of(input(Some(&task), Some(&back)));
        assert_eq!(acts(&state), ["toggle", "run", "delete"]);
        assert_eq!(shown_draft(Some(&back), &task).title, "Morning summary ");
    }

    #[test]
    fn a_run_in_progress_holds_everything_but_discard() {
        let mut task = task();
        task.execution_active = Some(true);
        assert_eq!(acts(&DetailState::of(input(Some(&task), None))), [""; 0]);
        let changed = edit(&task, |draft| draft.prompt.push('!'));
        let state = DetailState::of(input(Some(&task), Some(&changed)));
        assert_eq!(acts(&state), ["discard"]);
        assert!(state.locked && !state.held);
    }

    #[test]
    fn a_failure_can_be_discarded_without_an_edit() {
        let task = task();
        let failed = DetailInput {
            failure: Some("host.runError"),
            ..input(Some(&task), None)
        };
        let state = DetailState::of(failed);
        assert_eq!(acts(&state), ["toggle", "run", "delete", "discard"]);
        assert_eq!(state.failure, Some("host.runError"));
    }

    #[test]
    fn run_now_waits_for_the_interval_and_says_until_when() {
        let mut task = task();
        task.delivery_floor_ends_at = Some("2027-01-15T08:00:30.000Z".into());
        let state = DetailState::of(input(Some(&task), None));
        assert_eq!(acts(&state), ["toggle", "delete"]);
        assert_eq!(state.run_at, Some(NOW + 30_000));
        let later = DetailState::of(DetailInput {
            now: NOW + 30_000,
            ..input(Some(&task), None)
        });
        assert!(later.run && later.run_at.is_none());
        // Something else holds it too: the interval is not the reason to give.
        let archived = DetailState::of(DetailInput {
            archived: true,
            ..input(Some(&task), None)
        });
        assert!(!archived.run && archived.run_at.is_none());
    }

    #[test]
    fn a_newer_revision_asks_before_the_edits_go_on_top_of_it() {
        let before = task();
        let changed = edit(&before, |draft| draft.title = "Evening summary".into());
        let mut latest = before.clone();
        latest.updated_at = Some("2098-01-02T00:00:00.000Z".into());
        if let ScheduleRecord::RRule(record) = &mut latest.record {
            record.prompt = "Changed by the agent".into();
        }
        let state = DetailState::of(input(Some(&latest), Some(&changed)));
        assert_eq!(
            (acts(&state), state.failure),
            (vec!["discard", "reapply"], Some(CONFLICT))
        );

        let again = changed.reapplied(&latest);
        assert_eq!(again.draft.title, "Evening summary");
        assert_eq!(again.draft.prompt, "Changed by the agent");
        let state = DetailState::of(input(Some(&latest), Some(&again)));
        assert_eq!(
            (acts(&state), state.failure),
            (vec!["discard", "save"], None)
        );

        // Without a real change there is nothing to ask about.
        let same = edit(&before, |draft| draft.title.push(' '));
        let state = DetailState::of(input(Some(&latest), Some(&same)));
        assert_eq!(acts(&state), ["toggle", "run", "delete"]);
        assert_eq!(
            shown_draft(Some(&same), &latest).prompt,
            "Changed by the agent"
        );
    }

    #[test]
    fn edits_of_a_task_that_is_gone_can_only_be_discarded() {
        let gone = task();
        let changed = edit(&gone, |draft| draft.title = "Evening summary".into());
        let state = DetailState::of(input(None, Some(&changed)));
        assert_eq!(acts(&state), ["discard"]);
        assert!(state.missing);
    }

    #[test]
    fn a_pause_holds_the_controls_without_greying_the_fields() {
        let task = task();
        let of = |pending| {
            DetailState::of(DetailInput {
                pending: Some(pending),
                ..input(Some(&task), None)
            })
        };
        for pending in [DetailAction::Toggle, DetailAction::Run] {
            let state = of(pending);
            assert!(state.toggle && state.locked && state.held);
            assert!(!state.run && !state.delete);
        }
        let changed = edit(&task, |draft| draft.title = "Evening summary".into());
        let saving = DetailInput {
            pending: Some(DetailAction::Save),
            ..input(Some(&task), Some(&changed))
        };
        let state = DetailState::of(saving);
        assert_eq!(acts(&state), [""; 0]);
        assert!(state.locked && !state.held);
    }

    #[test]
    fn only_changed_timing_is_checked_and_a_failure_comes_first() {
        let task = task();
        let empty = edit(&task, |draft| draft.title.clear());
        let state = DetailState::of(input(Some(&task), Some(&empty)));
        assert_eq!((acts(&state), state.issue), (vec!["discard"], None));

        let long = edit(&task, |draft| draft.title = "x".repeat(121));
        let state = DetailState::of(input(Some(&task), Some(&long)));
        assert_eq!(
            (acts(&state), state.issue),
            (vec!["discard"], Some("rule.invalidTitle"))
        );
        let failed = DetailInput {
            failure: Some("host.saveError"),
            ..input(Some(&task), Some(&long))
        };
        assert_eq!(DetailState::of(failed).issue, None);
    }

    #[test]
    fn refusals_name_what_the_host_rejected() {
        let key = |code, reason| refusal_key(code, reason, "host.saveError");
        let input = Some("schedule/input-invalid");
        assert_eq!(key(input, Some("not_future")), "host.notFuture");
        for reason in [
            "invalid_rule",
            "frequency_too_high",
            "invalid_time_zone",
            "time_out_of_range",
        ] {
            assert_eq!(key(input, Some(reason)), "host.invalidRule");
        }
        assert_eq!(key(input, Some("invalid_prompt")), "host.saveError");
        assert_eq!(
            key(Some("gateway/internal"), Some("not_future")),
            "host.saveError"
        );
        assert_eq!(key(None, None), "host.saveError");
    }
}
