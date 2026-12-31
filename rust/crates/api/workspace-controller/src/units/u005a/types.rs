//! Browser-safe Workspace and directory-picker wire vocabulary.

use dsh_prelude::serde::{Deserialize, Serialize};

pub type WorkspaceId = String;
pub type SessionId = String;

/// One active item of an activity family that has per-item identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionActivityItem {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// One reason a Session counts as active for archive admission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionActivity {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<SessionActivityItem>>,
}

/// One directory row: a listing child or breadcrumb ancestor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryEntry {
    pub name: String,
    pub path: String,
    pub hidden: bool,
}

/// One directory level plus ancestry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryListing {
    pub path: String,
    pub home: String,
    pub crumbs: Vec<DirectoryEntry>,
    pub entries: Vec<DirectoryEntry>,
    pub truncated: bool,
}

/// One folder of an environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentResource {
    pub kind: String,
    pub path: String,
}

impl EnvironmentResource {
    pub fn directory(path: impl Into<String>) -> Self {
        Self { kind: "dir".into(), path: path.into() }
    }
}

/// The folders of a Workspace as 0.4 sends them, in a record of their own. DSH
/// stores them with the Workspace, so the environment has the Workspace's id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentView {
    pub environment_id: WorkspaceId,
    /// The main folder first.
    pub resources: Vec<EnvironmentResource>,
    pub created_at: String,
    pub updated_at: String,
}

/// One durable Workspace projected for browser consumers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceView {
    pub workspace_id: WorkspaceId,
    #[serde(default)]
    pub default_environment_id: WorkspaceId,
    pub path: String,
    pub title: String,
    pub session_ids: Vec<SessionId>,
    pub created_at: String,
    pub updated_at: String,
    /// The folders after `path`, the main one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_folders: Vec<String>,
}

impl WorkspaceView {
    pub fn environment(&self) -> EnvironmentView {
        EnvironmentView {
            environment_id: self.default_environment_id.clone(),
            resources: std::iter::once(&self.path)
                .chain(&self.other_folders)
                .map(EnvironmentResource::directory)
                .collect(),
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCreateRequest {
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCreateValue {
    pub workspace: WorkspaceView,
    pub created: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRenameRequest {
    pub workspace_id: WorkspaceId,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceValue {
    pub workspace: WorkspaceView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDeleteRequest {
    pub workspace_id: WorkspaceId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDeleteValue {
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInsertBeforeRequest {
    pub workspace_id: WorkspaceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_workspace_id: Option<WorkspaceId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceOrderValue {
    pub workspace_ids: Vec<WorkspaceId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInsertSessionBeforeRequest {
    pub workspace_id: WorkspaceId,
    pub session_id: SessionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_session_id: Option<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceArchiveSessionRequest {
    pub session_id: SessionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_activity: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceUnarchiveSessionRequest {
    pub session_id: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceArchiveValue {
    pub archived_session_ids: Vec<SessionId>,
}

/// Archive every unarchived Session of one Workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceArchiveAllSessionsRequest {
    pub workspace_id: WorkspaceId,
}

/// The archive set after `archiveAllSessions`, and the ids it added in
/// Workspace order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceArchiveAllSessionsValue {
    pub archived_session_ids: Vec<SessionId>,
    pub newly_archived_session_ids: Vec<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspacePinSessionRequest {
    pub session_id: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceUnpinSessionRequest {
    pub session_id: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspacePinValue {
    pub pinned_session_ids: Vec<SessionId>,
}

/// Complete reconnect baseline for Workspace browser state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceBaseline {
    pub items: Vec<WorkspaceView>,
    /// The environment of each Workspace in `items`, in the same order.
    #[serde(default)]
    pub environments: Vec<EnvironmentView>,
    pub archived_session_ids: Vec<SessionId>,
    pub pinned_session_ids: Vec<SessionId>,
}

/// One ordered Workspace change after a generation's baseline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum WorkspaceFollowIncrement {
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
    Environment {
        environment: Box<EnvironmentView>,
    },
    #[serde(rename = "environmentRemoved")]
    EnvironmentRemoved {
        #[serde(rename = "environmentId")]
        environment_id: WorkspaceId,
    },
}

/// Workspace state stream frame; every generation starts with one baseline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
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
    Environment {
        environment: Box<EnvironmentView>,
    },
    #[serde(rename = "environmentRemoved")]
    EnvironmentRemoved {
        #[serde(rename = "environmentId")]
        environment_id: WorkspaceId,
    },
}

/// Stable Remote failure shape consumed by client state models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFailure {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub details: dsh_prelude::serde_json::Value,
}

/// Result of one generated Remote operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteResult<T> {
    Ok(T),
    Err(RemoteFailure),
}

impl<T> RemoteResult<T> {
    pub fn ok(value: T) -> Self {
        Self::Ok(value)
    }
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }
    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Ok(value) => Some(value),
            Self::Err(_) => None,
        }
    }
}
