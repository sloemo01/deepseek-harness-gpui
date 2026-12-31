//! Workspace list wire values and reconnect-safe projection folding.

use serde::{Deserialize, Serialize};

use crate::states::{RemoteFailure, WorkspaceListPhase, WorkspaceStreamState};

pub type WorkspaceId = String;
pub type SessionId = String;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceView {
    pub workspace_id: WorkspaceId,
    pub path: String,
    pub title: String,
    pub session_ids: Vec<SessionId>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceBaseline {
    pub items: Vec<WorkspaceView>,
    pub archived_session_ids: Vec<SessionId>,
    pub pinned_session_ids: Vec<SessionId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum WorkspaceFollowFrame {
    Baseline {
        value: Box<WorkspaceBaseline>,
    },
    Replace {
        value: Box<WorkspaceBaseline>,
    },
    Upsert {
        workspace: Box<WorkspaceView>,
    },
    Remove {
        #[serde(rename = "workspaceId")]
        workspace_id: WorkspaceId,
    },
    Order {
        #[serde(rename = "workspaceIds")]
        workspace_ids: Vec<WorkspaceId>,
    },
    Archived {
        #[serde(rename = "archivedSessionIds")]
        archived_session_ids: Vec<SessionId>,
    },
    Pinned {
        #[serde(rename = "pinnedSessionIds")]
        pinned_session_ids: Vec<SessionId>,
    },
    /// The folders of a Workspace, which its row carries too.
    Environment {},
    EnvironmentRemoved {},
}

/// Complete client projection of the Workspace feed. Feed generations always
/// begin with a baseline, so reconnect replacement cannot duplicate rows.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceProjection {
    pub items: Vec<WorkspaceView>,
    pub archived_session_ids: Vec<SessionId>,
    pub pinned_session_ids: Vec<SessionId>,
    /// Stream/mutation-read state (`idle`/`loading`/`error`).
    pub state: WorkspaceStreamState,
    /// Monotone list arrival lifecycle (`pending`/`ready`).
    pub phase: WorkspaceListPhase,
    /// Terminal stream failure; already published rows remain visible.
    pub error: Option<RemoteFailure>,
}

impl Default for WorkspaceProjection {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            archived_session_ids: Vec::new(),
            pinned_session_ids: Vec::new(),
            state: WorkspaceStreamState::Loading,
            phase: WorkspaceListPhase::Pending,
            error: None,
        }
    }
}

impl WorkspaceProjection {
    pub fn apply(&mut self, frame: WorkspaceFollowFrame) {
        match frame {
            WorkspaceFollowFrame::Baseline { value } | WorkspaceFollowFrame::Replace { value } => {
                *self = Self::from_baseline(*value);
            }
            WorkspaceFollowFrame::Upsert { workspace } => self.upsert(*workspace),
            WorkspaceFollowFrame::Remove { workspace_id } => {
                self.items.retain(|item| item.workspace_id != workspace_id);
            }
            WorkspaceFollowFrame::Order { workspace_ids } => self.order(workspace_ids),
            WorkspaceFollowFrame::Archived {
                archived_session_ids,
            } => {
                self.archived_session_ids = archived_session_ids;
            }
            WorkspaceFollowFrame::Pinned { pinned_session_ids } => {
                self.pinned_session_ids = pinned_session_ids;
            }
            WorkspaceFollowFrame::Environment {} | WorkspaceFollowFrame::EnvironmentRemoved {} => {}
        }
    }

    pub fn from_baseline(value: WorkspaceBaseline) -> Self {
        Self {
            items: value.items,
            archived_session_ids: value.archived_session_ids,
            pinned_session_ids: value.pinned_session_ids,
            state: WorkspaceStreamState::Idle,
            phase: WorkspaceListPhase::Ready,
            error: None,
        }
    }

    /// Keep the last complete projection visible while a lost carrier reconnects.
    pub fn handle_carrier_failure(&mut self) {
        self.state = WorkspaceStreamState::Loading;
        self.error = None;
    }

    /// Publish a terminal stream failure without discarding already visible rows.
    pub fn handle_stream_failure(&mut self, error: RemoteFailure) {
        self.state = WorkspaceStreamState::Error;
        self.error = Some(error);
    }

    /// Oracle row readiness: ready phase and not reconnecting/loading.
    pub fn rows_ready(&self) -> bool {
        crate::states::workspace_rows_ready(self.phase, self.state)
    }

    pub fn upsert(&mut self, workspace: WorkspaceView) {
        if let Some(existing) = self
            .items
            .iter_mut()
            .find(|item| item.workspace_id == workspace.workspace_id)
        {
            *existing = workspace;
        } else {
            self.items.push(workspace);
        }
    }

    pub fn order(&mut self, workspace_ids: Vec<WorkspaceId>) {
        let mut ordered = Vec::with_capacity(self.items.len());
        for id in &workspace_ids {
            if let Some(position) = self.items.iter().position(|item| &item.workspace_id == id) {
                ordered.push(self.items[position].clone());
            }
        }
        for item in &self.items {
            if !workspace_ids.contains(&item.workspace_id) {
                ordered.push(item.clone());
            }
        }
        self.items = ordered;
    }

    pub fn is_archived(&self, session_id: &str) -> bool {
        self.archived_session_ids.iter().any(|id| id == session_id)
    }

    pub fn is_pinned(&self, session_id: &str) -> bool {
        self.pinned_session_ids.iter().any(|id| id == session_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(id: &str) -> WorkspaceView {
        WorkspaceView {
            workspace_id: id.into(),
            path: format!("/tmp/{id}"),
            title: id.into(),
            session_ids: vec![format!("s-{id}")],
            created_at: "0".into(),
            updated_at: "0".into(),
        }
    }

    #[test]
    fn replace_and_order_do_not_duplicate_rows() {
        let mut projection = WorkspaceProjection::default();
        projection.upsert(workspace("b"));
        projection.upsert(workspace("a"));
        projection.upsert(workspace("b"));
        assert_eq!(projection.items.len(), 2);
        projection.order(vec!["a".into(), "b".into()]);
        assert_eq!(projection.items[0].workspace_id, "a");
        projection.apply(WorkspaceFollowFrame::Replace {
            value: Box::new(WorkspaceBaseline {
                items: vec![workspace("c")],
                archived_session_ids: vec!["s-c".into()],
                pinned_session_ids: vec![],
            }),
        });
        assert_eq!(projection.items.len(), 1);
        assert!(projection.is_archived("s-c"));
    }

    #[test]
    fn lifecycle_matches_workspace_model_empty_loading_and_error_states() {
        let mut projection = WorkspaceProjection::default();
        assert_eq!(projection.phase, WorkspaceListPhase::Pending);
        assert_eq!(projection.state, WorkspaceStreamState::Loading);
        assert!(!projection.rows_ready());

        for folders in [
            r#"{"type":"environment","environment":{"environmentId":"w","resources":[]}}"#,
            r#"{"type":"environmentRemoved","environmentId":"w"}"#,
        ] {
            let before = projection.clone();
            projection.apply(serde_json::from_str(folders).unwrap());
            assert_eq!(projection, before);
        }
        projection.apply(WorkspaceFollowFrame::Baseline {
            value: Box::new(WorkspaceBaseline {
                items: vec![workspace("a")],
                archived_session_ids: vec![],
                pinned_session_ids: vec![],
            }),
        });
        assert_eq!(projection.phase, WorkspaceListPhase::Ready);
        assert_eq!(projection.state, WorkspaceStreamState::Idle);
        assert!(projection.rows_ready());

        projection.handle_carrier_failure();
        assert_eq!(projection.state, WorkspaceStreamState::Loading);
        assert_eq!(projection.items.len(), 1);
        assert!(!projection.rows_ready());

        projection.handle_stream_failure(RemoteFailure {
            code: "gateway/internal".into(),
            message: "wire down".into(),
            details: None,
        });
        assert_eq!(projection.state, WorkspaceStreamState::Error);
        assert_eq!(projection.items.len(), 1);
        assert!(projection.rows_ready());
        assert_eq!(
            projection.error.as_ref().map(|e| e.code.as_str()),
            Some("gateway/internal")
        );
    }
}
