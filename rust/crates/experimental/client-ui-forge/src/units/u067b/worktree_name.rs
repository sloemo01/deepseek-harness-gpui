//! State machine of the worktree branch naming dialog.

use crate::units::u044::branch_name::{BranchNameProblem, branch_label, branch_name_problem};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorktreeRequestResult {
    Accepted,
    InvalidName,
    BranchExists,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorktreeNameMode {
    Name,
    Retry,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeNameDialogState {
    pub mode: WorktreeNameMode,
    pub value: String,
    pub prefix: String,
    pub from: Option<String>,
    pub named: bool,
    pub refusal: Option<(String, String)>,
    pub busy: bool,
}

impl WorktreeNameDialogState {
    pub fn new(
        mode: WorktreeNameMode,
        initial: impl Into<String>,
        prefix: impl Into<String>,
        from: Option<String>,
        named: bool,
    ) -> Self {
        Self {
            mode,
            value: initial.into(),
            prefix: prefix.into(),
            from,
            named,
            refusal: None,
            busy: false,
        }
    }

    /// The field names no branch yet: it is empty or holds only the prefix.
    pub fn blank(&self) -> bool {
        self.value.is_empty() || self.value == self.prefix
    }

    /// Whether the field starts with a prefix, which the dialog's checkbox shows.
    pub fn prefixed(&self) -> bool {
        !self.prefix.is_empty() && self.value.starts_with(&self.prefix)
    }

    /// The field after the prefix checkbox was set to `next`.
    pub fn with_prefix(&self, next: bool) -> String {
        if next {
            format!("{}{}", self.prefix, self.value)
        } else {
            self.value.strip_prefix(&self.prefix).unwrap_or(&self.value).to_owned()
        }
    }

    pub fn problem(&self) -> Option<BranchNameProblem> {
        if self.blank() {
            None
        } else {
            branch_name_problem(&self.value)
        }
    }

    /// Key/text source of the error line. Host refusals count only while the refused text is unchanged.
    pub fn error_key(&self) -> Option<String> {
        if let Some(problem) = self.problem() {
            return Some(format!("branchName.{}", problem.as_str()));
        }
        self.refusal
            .as_ref()
            .and_then(|(name, text)| (name == &self.value).then(|| text.clone()))
    }

    pub fn confirmable(&self) -> bool {
        !self.busy && self.error_key().is_none() && !self.blank()
    }

    pub fn base_label(&self) -> Option<&str> {
        self.from.as_deref().map(branch_label)
    }

    /// Hint shown while the field has no error.
    pub fn hint(&self) -> (&'static str, Option<String>) {
        if self.blank() && self.prefixed() {
            ("nameDialog.prefixOnly", None)
        } else if let Some(base) = self.base_label() {
            ("nameDialog.hint", Some(base.to_string()))
        } else {
            ("nameDialog.hintHead", None)
        }
    }

    /// Enter submits only outside input-method composition and only while confirmation is enabled.
    pub fn enter_submits(&self, key: &str, composing: bool) -> bool {
        key == "Enter" && !composing && self.confirmable()
    }

    /// Whether the generated-name action is offered.
    pub fn offers_generated_names(&self) -> bool {
        self.named && self.mode == WorktreeNameMode::Name && !self.busy
    }

    pub fn edit(&mut self, value: impl Into<String>) {
        self.value = value.into();
    }

    pub fn begin_submit(&mut self) {
        self.busy = true;
    }

    /// Apply one settled request. Returns whether the dialog closes.
    pub fn finish_submit(
        &mut self,
        requested_name: Option<&str>,
        result: WorktreeRequestResult,
        mut t: impl FnMut(&str, &[(&str, &str)]) -> String,
    ) -> bool {
        self.busy = false;
        match result {
            WorktreeRequestResult::Accepted => true,
            WorktreeRequestResult::BranchExists if requested_name.is_some() => {
                let name = requested_name.unwrap_or_default().to_string();
                let text = t("branchName.exists", &[("name", &name)]);
                self.refusal = Some((name, text));
                false
            }
            WorktreeRequestResult::InvalidName if requested_name.is_some() => {
                let name = requested_name.unwrap_or_default().to_string();
                self.refusal = Some((name, t("branchName.invalid", &[])));
                false
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(key: &str, params: &[(&str, &str)]) -> String {
        params.iter().fold(key.to_string(), |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), value)
        })
    }

    #[test]
    fn invalid_refused_and_accepted_names_follow_dialog_rules() {
        let mut state = WorktreeNameDialogState::new(
            WorktreeNameMode::Name,
            "forge/",
            "forge/",
            Some("refs/heads/main".into()),
            true,
        );
        assert!(!state.confirmable());
        assert_eq!(state.base_label(), Some("main"));
        assert_eq!(state.hint(), ("nameDialog.prefixOnly", None));
        assert!(state.offers_generated_names());
        assert!(!state.enter_submits("Enter", false));

        state.edit(state.with_prefix(false));
        assert!(state.blank() && !state.prefixed() && state.problem().is_none());
        assert_eq!(state.hint(), ("nameDialog.hint", Some("main".into())));
        state.edit("topic");
        assert_eq!(state.with_prefix(true), "forge/topic");

        state.edit("forge/a..b");
        assert_eq!(state.error_key().as_deref(), Some("branchName.double-dot"));
        assert!(!state.confirmable());

        state.edit("forge/good");
        assert!(state.confirmable());
        assert!(state.enter_submits("Enter", false));
        assert!(!state.enter_submits("Enter", true));
        state.begin_submit();
        assert!(!state.confirmable());
        assert!(!state.finish_submit(Some("forge/good"), WorktreeRequestResult::BranchExists, t));
        assert!(!state.confirmable());
        assert!(state.error_key().is_some());

        state.edit("forge/other");
        assert!(state.confirmable());
        assert!(state.enter_submits("Enter", false));
        assert!(!state.enter_submits("Enter", true));
        state.begin_submit();
        assert!(state.finish_submit(Some("forge/other"), WorktreeRequestResult::Accepted, t));
    }
}
