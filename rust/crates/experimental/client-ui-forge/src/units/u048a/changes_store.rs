//! Volatile per-tab changes-view choices, mirroring the client store actions exactly.

use std::collections::HashMap;

use crate::units::u044::types::{ForgeBaseBranch, ForgeCommitRange, ForgeFileLayer};

/// The branch local changes show in place of the Session's checked-out one.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangesHead {
    /// Full ref name of the branch.
    pub r#ref: String,
    /// The ref without its prefix, which the picker shows.
    pub name: String,
    /// Top-level directory of the worktree that has the branch checked out, or None.
    pub worktree: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LocalScopeKind {
    Branch,
    Uncommitted,
    Unstaged,
    Staged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangesLens {
    All,
    Layer(ForgeFileLayer),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangesTabState {
    pub scope: LocalScopeKind,
    /// Branch the local changes show in place of the Session's own checkout.
    pub head: Option<ChangesHead>,
    pub base: Option<ForgeBaseBranch>,
    pub commits: Option<ForgeCommitRange>,
    pub lens: ChangesLens,
    pub filter_lens: Option<String>,
    pub hide_tests: bool,
    pub split: bool,
    pub wrap: bool,
    pub navigated: u64,
}

impl Default for ChangesTabState {
    fn default() -> Self {
        Self {
            scope: LocalScopeKind::Branch,
            head: None,
            base: None,
            commits: None,
            lens: ChangesLens::All,
            filter_lens: None,
            hide_tests: false,
            split: true,
            wrap: true,
            navigated: 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangesState {
    pub by_tab: HashMap<String, ChangesTabState>,
}

fn bucket<'a>(
    state: &'a mut ChangesState,
    tab_id: &str,
) -> Result<&'a mut ChangesTabState, String> {
    state
        .by_tab
        .get_mut(tab_id)
        .ok_or_else(|| format!("forge-panel: no changes state for tab {tab_id:?}"))
}

impl ChangesState {
    /// Apply navigation; first one seeds defaults shown by the TypeScript action.
    pub fn navigated(&mut self, tab_id: &str, revision: u64) {
        self.by_tab
            .entry(tab_id.to_string())
            .or_insert_with(|| ChangesTabState {
                navigated: revision,
                ..Default::default()
            })
            .navigated = revision;
    }
    pub fn scoped(&mut self, tab_id: &str, scope: LocalScopeKind) -> Result<(), String> {
        let tab = bucket(self, tab_id)?;
        tab.scope = scope;
        tab.commits = None;
        Ok(())
    }
    /// Show local changes of another branch, compared with its automatic fork
    /// point and with all of its commits. A branch without a worktree shows
    /// the `branch` scope alone.
    pub fn headed(&mut self, tab_id: &str, head: Option<ChangesHead>) -> Result<(), String> {
        let tab = bucket(self, tab_id)?;
        let no_worktree = head.as_ref().is_some_and(|head| head.worktree.is_none());
        tab.head = head;
        tab.base = None;
        tab.commits = None;
        if no_worktree {
            tab.scope = LocalScopeKind::Branch;
        }
        Ok(())
    }

    /// Record where the shown branch's worktree is now. A tab on the Session's
    /// own checkout is unchanged; a branch without a worktree shows the
    /// `branch` scope.
    pub fn rooted(&mut self, tab_id: &str, worktree: Option<String>) -> Result<(), String> {
        let tab = bucket(self, tab_id)?;
        let Some(head) = tab.head.as_mut() else {
            return Ok(());
        };
        let no_worktree = worktree.is_none();
        head.worktree = worktree;
        if no_worktree {
            tab.scope = LocalScopeKind::Branch;
        }
        Ok(())
    }

    pub fn based(&mut self, tab_id: &str, base: Option<ForgeBaseBranch>) -> Result<(), String> {
        let tab = bucket(self, tab_id)?;
        tab.base = base;
        tab.commits = None;
        Ok(())
    }
    pub fn committed(
        &mut self,
        tab_id: &str,
        commits: Option<ForgeCommitRange>,
    ) -> Result<(), String> {
        bucket(self, tab_id)?.commits = commits;
        Ok(())
    }
    pub fn lensed(&mut self, tab_id: &str, lens: ChangesLens) -> Result<(), String> {
        bucket(self, tab_id)?.lens = lens;
        Ok(())
    }
    pub fn filtered(&mut self, tab_id: &str, lens: Option<String>) -> Result<(), String> {
        bucket(self, tab_id)?.filter_lens = lens;
        Ok(())
    }
    pub fn toggled_tests(&mut self, tab_id: &str) -> Result<(), String> {
        let tab = bucket(self, tab_id)?;
        tab.hide_tests = !tab.hide_tests;
        if tab.hide_tests && tab.lens == ChangesLens::Layer(ForgeFileLayer::Test) {
            tab.lens = ChangesLens::All
        }
        Ok(())
    }
    pub fn toggled_split(&mut self, tab_id: &str) -> Result<(), String> {
        let tab = bucket(self, tab_id)?;
        tab.split = !tab.split;
        Ok(())
    }
    pub fn toggled_wrap(&mut self, tab_id: &str) -> Result<(), String> {
        let tab = bucket(self, tab_id)?;
        tab.wrap = !tab.wrap;
        Ok(())
    }
    pub fn forget(&mut self, tab_id: &str) {
        self.by_tab.remove(tab_id);
    }
}

/// Change request card expansion choices of one Session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeRequestsSectionState {
    pub expanded: HashMap<String, bool>,
    pub unfolded: bool,
}
impl ChangeRequestsSectionState {
    pub fn toggled(&mut self, url: &str, expanded: bool) {
        self.expanded.insert(url.to_string(), expanded);
    }
    pub fn unfolded_set(&mut self, unfolded: bool) {
        self.unfolded = unfolded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headed_clears_base_and_commits_and_worktreeless_head_shows_branch() {
        let mut state = ChangesState::default();
        state.navigated("tab", 1);
        state.by_tab.get_mut("tab").unwrap().scope = LocalScopeKind::Unstaged;
        state
            .based(
                "tab",
                Some(ForgeBaseBranch {
                    r#ref: "refs/remotes/origin/main".into(),
                    name: "origin/main".into(),
                    worktree: None,
                }),
            )
            .unwrap();
        state
            .committed(
                "tab",
                Some(ForgeCommitRange {
                    from: "a".into(),
                    to: "b".into(),
                }),
            )
            .unwrap();
        state
            .headed(
                "tab",
                Some(ChangesHead {
                    r#ref: "refs/heads/topic".into(),
                    name: "topic".into(),
                    worktree: None,
                }),
            )
            .unwrap();
        let tab = &state.by_tab["tab"];
        assert_eq!(tab.scope, LocalScopeKind::Branch);
        assert!(tab.base.is_none() && tab.commits.is_none());
        assert_eq!(tab.head.as_ref().unwrap().name, "topic");

        state
            .headed(
                "tab",
                Some(ChangesHead {
                    r#ref: "refs/heads/other".into(),
                    name: "other".into(),
                    worktree: Some("/repo/other".into()),
                }),
            )
            .unwrap();
        state
            .lensed("tab", ChangesLens::Layer(ForgeFileLayer::Test))
            .unwrap();
        state.scoped("tab", LocalScopeKind::Staged).unwrap();
        state.rooted("tab", None).unwrap();
        let tab = &state.by_tab["tab"];
        assert_eq!(tab.scope, LocalScopeKind::Branch);
        assert_eq!(tab.head.as_ref().unwrap().worktree, None);
        assert_eq!(tab.lens, ChangesLens::Layer(ForgeFileLayer::Test));
        state.rooted("tab", Some("/repo/other".into())).unwrap();
        assert_eq!(
            state.by_tab["tab"].head.as_ref().unwrap().worktree.as_deref(),
            Some("/repo/other")
        );
        state.rooted("tab", None).unwrap();
        assert_eq!(state.by_tab["tab"].scope, LocalScopeKind::Branch);
    }

    #[test]
    fn rooted_leaves_the_sessions_own_checkout_alone() {
        let mut state = ChangesState::default();
        state.navigated("tab", 1);
        state.scoped("tab", LocalScopeKind::Uncommitted).unwrap();
        state.rooted("tab", None).unwrap();
        assert_eq!(state.by_tab["tab"].scope, LocalScopeKind::Uncommitted);
    }
}
