// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/client/ui-layout/src/client/AppFrame.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AppFrameInjected {
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-layout/src/client/AppFrame.tsx
pub type AppFrameProps = PropsRuntime;


// source: packages/client/ui-layout/src/client/columns.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Columns {
    pub sidebar: f64,
    pub center: f64,
    pub rightbar: f64,
}


// source: packages/client/ui-conversation/src/client/input/machine.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubmitSnapshot {
    pub phase: InputStatePhase,
    pub claim: Option<InputStateClaim>,
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationRoot.tsx
pub type ConversationRootProps = ConversationSlotProps;


// source: packages/client/ui-conversation/src/client/skeleton/InputBar.tsx
pub type InputBarProps = ComposerBarProps;


// source: packages/client/ui-chat/src/client/chat/ChatView.tsx
pub type PendingInput = PendingSubmissionInboxStateNextStepNumber;


// source: packages/client/ui-workspace/src/client/WorkspacePicker.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkspacePickFlowProps {
    pub t: WorkspacePickerPropsT,
    pub open: bool,
    #[serde(rename = "anchorRef")]
    pub anchor_ref: Option<RefObject>,
    #[serde(rename = "useWorkspaces")]
    pub use_workspaces: Value,
    #[serde(rename = "createWorkspace")]
    pub create_workspace: InputPathStringPromise,
    #[serde(rename = "useDirectoryFlow")]
    pub use_directory_flow: SnapshotSelectorHook,
    #[serde(rename = "renderDirectoryFlow")]
    pub render_directory_flow: OwnerDirectoryFlowOwnerPropsReactNode,
    #[serde(rename = "onPick")]
    pub on_pick: WorkspaceIdWorkspaceIdVoid,
    #[serde(rename = "onClose")]
    pub on_close: Void,
    #[serde(rename = "onBusyChange")]
    pub on_busy_change: Option<BusyBooleanVoid>,
    #[serde(rename = "addOnly")]
    pub add_only: Option<bool>,
    pub side: Option<String>,
    #[serde(rename = "selectedId")]
    pub selected_id: Option<WorkspaceId>,
}


// source: packages/client/ui-workspace/src/client/WorkspacePicker.tsx
pub type PickerSurfaceProps = Pick;

