// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/browser-use/browser-use/src/brand.ts
pub type BrowserUseProviderName = String;


// source: packages/browser-use/browser-use/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct BrowserUseRegistry {
    pub registration: Option<BrowserUseProviderName>,
}


// source: packages/client/ui-approval/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ApprovalDetailOwnerProps {
    #[serde(rename = "callId")]
    pub call_id: ToolCallId,
}


// source: packages/client/ui-approval/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ApprovalPresentationRequest {
    #[serde(rename = "toolName")]
    pub tool_name: String,
    #[serde(rename = "callId")]
    pub call_id: Option<ToolCallId>,
    pub reason: Option<String>,
    #[serde(rename = "displayReason")]
    pub display_reason: Option<serde_json::Value>,
    pub signal: Option<AbortSignal>,
}


// source: packages/client/ui-approval/src/client/contract/slots.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ApprovalDecision {
    #[serde(rename = "allowed-once")]
    AllowedOnce,
    #[serde(rename = "rejected")]
    Rejected,
}


// source: packages/client/ui-approval/src/client/contract/slots.ts
pub type ApprovalInteractionKind = String;


// source: packages/client/ui-approval/src/client/contract/slots.ts
#[derive(Clone, Debug, Default)]
pub struct PendingApproval {
    pub kind: String,
    pub key: String,
    pub tool_name: String,
    pub call_id: Option<ToolCallId>,
    pub reason: Option<String>,
    pub display_reason: serde_json::Value,
    pub result: ApprovalDecision,
    pub resolve: serde_json::Value,
    pub reject: serde_json::Value,
    pub signal: Option<AbortSignal>,
    pub on_abort: Option<serde_json::Value>,
    pub delegated: serde_json::Value,
    pub settled: serde_json::Value,
}


// source: packages/client/ui-approval/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ApprovalInjected {

}

// omitted interface member MethodSignature resolveReason


// source: packages/client/ui-approval/src/client/contract/slots.ts
pub type ApprovalComposerProps = serde_json::Value;


// source: packages/client/ui-approval/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ApprovalCardInput {
    #[serde(rename = "requestKey")]
    pub request_key: String,
    pub title: String,
    pub description: Option<String>,
    pub warning: Option<serde_json::Value>,
    pub subject: Option<serde_json::Value>,
    #[serde(rename = "callId")]
    pub call_id: Option<ToolCallId>,
    #[serde(rename = "allowLabel")]
    pub allow_label: Option<String>,
    #[serde(rename = "canAnswer")]
    pub can_answer: serde_json::Value,
    #[serde(rename = "onAllow")]
    pub on_allow: serde_json::Value,
    #[serde(rename = "onReject")]
    pub on_reject: serde_json::Value,
    #[serde(rename = "onAlways")]
    pub on_always: Option<serde_json::Value>,
}


// source: packages/client/ui-approval/src/client/index.ts
pub type ApprovalListener = TypertClientEventListener<String>;


// source: packages/client/ui-approval/src/client/index.ts
pub type ClientApprovalRequest = serde_json::Value;


// source: packages/client/ui-approval/src/client/index.ts
pub type ClientApprovalNext = serde_json::Value;


// source: packages/client/ui-approval/src/client/index.ts
pub type ClientApprovalOutcome = Awaited<ReturnType<ApprovalListener>>;


// source: packages/client/ui-approval/src/client/locales.ts
pub type ApprovalKey = serde_json::Value;


// source: packages/client/ui-chat/src/chat-settings.ts
pub type CollapseTiming = serde_json::Value;


// source: packages/client/ui-chat/src/chat-settings.ts
pub type FoldedReplies = serde_json::Value;


// source: packages/client/ui-chat/src/chat-settings.ts
pub type TranscriptViewMode = serde_json::Value;


// source: packages/client/ui-chat/src/chat-settings.ts
pub type PerformanceUsageMode = serde_json::Value;


// source: packages/client/ui-chat/src/chat-settings.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum LinkOpening {
    #[serde(rename = "sidebar")]
    Sidebar,
    #[serde(rename = "new-tab")]
    NewTab,
}


// source: packages/client/ui-chat/src/chat-settings.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatSettings {
    #[serde(rename = "transcriptView")]
    pub transcript_view: Option<serde_json::Value>,
    #[serde(rename = "collapseTiming")]
    pub collapse_timing: Option<CollapseTiming>,
    #[serde(rename = "foldedReplies")]
    pub folded_replies: Option<FoldedReplies>,
    #[serde(rename = "performanceUsage")]
    pub performance_usage: PerformanceUsageMode,
    #[serde(rename = "linkOpening")]
    pub link_opening: LinkOpening,
}


// source: packages/client/ui-chat/src/client/chat/ApprovalCommand.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ApprovalToolCall {
    #[serde(rename = "callId")]
    pub call_id: String,
    pub name: String,
    #[serde(rename = "argsRaw")]
    pub args_raw: String,
}


// source: packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantMarkdownProps {
    #[serde(rename = "groupPart")]
    pub group_part: Option<String>,
    #[serde(rename = "useDisclosure")]
    pub use_disclosure: UseDisclosure,
    pub blocks: Vec<AssistantBlock>,
    pub streaming: bool,
    #[serde(rename = "textInteractionSource")]
    pub text_interaction_source: Option<bool>,
    pub interrupted: Option<bool>,
    #[serde(rename = "reasoningHidden")]
    pub reasoning_hidden: Option<bool>,
    #[serde(rename = "useGroupAction")]
    pub use_group_action: UseGroupAction,
    #[serde(rename = "usePresentation")]
    pub use_presentation: UsePresentation,
    #[serde(rename = "revealProcess")]
    pub reveal_process: Option<serde_json::Value>,
    pub mentions: Option<MarkdownFileMentions>,
    pub t: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/AssistantNodeView.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantNodeInjected {
    #[serde(rename = "resolveFilePath")]
    pub resolve_file_path: serde_json::Value,
    #[serde(rename = "fileMentions")]
    pub file_mentions: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/AssistantNodeView.tsx
pub type AssistantNodeViewProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/ChatFlow.tsx
pub type PendingInput = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/ChatGroupSeat.tsx
pub type SeatProps = Omit<ComponentProps<serde_json::Value>, String>;


// source: packages/client/ui-chat/src/client/chat/ChatGroupSeat.tsx
pub type ChatGroupSeatProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/ChatGroupSeat.tsx
pub type ProcessTitleActivity = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/ChatGroupSeat.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LiveProcessTitle {
    pub activity: serde_json::Value,
    pub detail: String,
    pub preparing: bool,
}


// source: packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatNodeSeatProps {
    #[serde(rename = "nodeKey")]
    pub node_key: String,
    #[serde(rename = "nodeStore")]
    pub node_store: ChatNodeStore,
    #[serde(rename = "useChatNode")]
    pub use_chat_node: serde_json::Value,
    #[serde(rename = "useChatNodeProcess")]
    pub use_chat_node_process: serde_json::Value,
    #[serde(rename = "usePresentation")]
    pub use_presentation: UsePresentation,
    #[serde(rename = "useStore")]
    pub use_store: serde_json::Value,
    pub actions: serde_json::Value,
    #[serde(rename = "renderSlot")]
    pub render_slot: serde_json::Value,
    pub t: serde_json::Value,
    #[serde(rename = "useChatNodeBottom")]
    pub use_chat_node_bottom: serde_json::Value,
    #[serde(rename = "deferCollapse")]
    pub defer_collapse: bool,
    #[serde(rename = "useGroupAction")]
    pub use_group_action: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx
pub type RoutedChatNodeOwner = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/ChatView.tsx
pub type PendingInput = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/CommandNodeView.tsx
pub type CommandNodeViewProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum CommandRowState {
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "ok")]
    Ok,
    #[serde(rename = "error")]
    Error,
}


// source: packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandStatusRowProps {
    pub title: String,
    pub state: CommandRowState,
    pub summary: String,
    pub body: Option<String>,
    pub t: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/CompactionCommandCard.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CompactionCommandCardProps {
    #[serde(rename = "openCompaction")]
    pub open_compaction: Option<serde_json::Value>,
    pub t: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/CompactionItem.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CompactionRowInjected {
    pub hooks: serde_json::Value,
    #[serde(rename = "openCompaction")]
    pub open_compaction: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/CompactionItem.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CompactionItemProps {
    #[serde(rename = "openCompaction")]
    pub open_compaction: Option<serde_json::Value>,
    pub node: CompactionSummaryNode,
    pub title: Option<String>,
    #[serde(rename = "fallbackSummary")]
    pub fallback_summary: Option<String>,
    pub t: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub type Translate = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub type ContentRun = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InstructionChange {
    pub action: String,
    pub path: String,
    pub digest: Option<String>,
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CatalogEntry {
    pub name: String,
    pub description: String,
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SnapshotSection {
    pub name: String,
    pub text: String,
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RecalledSession {
    pub label: String,
    pub retained: f64,
    pub omitted: f64,
    pub truncated: bool,
}


// source: packages/client/ui-chat/src/client/chat/ContextInjectionRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextInjectionRowProps {
    pub content: serde_json::Value,
    pub source: serde_json::Value,
    pub producer: serde_json::Value,
    pub form: serde_json::Value,
    pub t: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GenericCommandCardProps {
    pub t: serde_json::Value,
    #[serde(rename = "runningSummary")]
    pub running_summary: Option<String>,
}


// source: packages/client/ui-chat/src/client/chat/MessageIconActions.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MessageIconActionsProps {
    pub text: String,
    pub time: Option<f64>,
    pub clock: String,
    #[serde(rename = "onBranch")]
    pub on_branch: Option<serde_json::Value>,
    #[serde(rename = "branchUnavailable")]
    pub branch_unavailable: Option<bool>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
    #[serde(rename = "extraActions")]
    pub extra_actions: Option<ReactNode>,
    #[serde(rename = "usageAction")]
    pub usage_action: Option<ReactNode>,
    pub t: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub type UserImage = Extract<serde_json::Value, serde_json::Value>;


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub type UserFile = Extract<serde_json::Value, serde_json::Value>;


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RetryCountdown {
    pub deadline: f64,
    pub seconds: f64,
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DecoratedRow {
    pub kind: String,
    pub data: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/ReasoningContent.tsx
pub type ReasoningBodyProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/RunningStatus.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RunningStatusProps {
    #[serde(rename = "startTime")]
    pub start_time: Option<f64>,
    pub paused: bool,
    pub holding: Option<bool>,
    pub t: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WindowStats {
    pub turns: f64,
    pub steps: f64,
    #[serde(rename = "llmMs")]
    pub llm_ms: f64,
    #[serde(rename = "toolMs")]
    pub tool_ms: f64,
    #[serde(rename = "ttftMs")]
    pub ttft_ms: f64,
    #[serde(rename = "ttftSteps")]
    pub ttft_steps: f64,
    #[serde(rename = "decodeMs")]
    pub decode_ms: f64,
    #[serde(rename = "decodeTokens")]
    pub decode_tokens: f64,
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub type Translate = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StatPillProps {
    #[serde(rename = "useChat")]
    pub use_chat: SnapshotSelectorHook<ChatSnapshot>,
    #[serde(rename = "useProjection")]
    pub use_projection: UseProjection,
    pub t: Translate,
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum StatId {
    #[serde(rename = "activity")]
    Activity,
    #[serde(rename = "usage")]
    Usage,
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PillContent {
    pub stat: StatId,
    pub icon: ReactNode,
    pub label: ReactNode,
    pub text: String,
}


// source: packages/client/ui-chat/src/client/chat/SystemPromptRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SystemPromptRowProps {
    pub text: String,
    pub update: Option<bool>,
    pub t: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/TurnNavigator.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnNavigatorProps {
    pub items: Vec<TurnRailItem>,
    #[serde(rename = "activeTurn")]
    pub active_turn: Option<f64>,
    #[serde(rename = "busyTurn")]
    pub busy_turn: Option<f64>,
    #[serde(rename = "onNavigate")]
    pub on_navigate: serde_json::Value,
    pub t: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/TurnNavigator.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnNavigatorHandle {

}

// omitted interface member MethodSignature activateTurn
// omitted interface member MethodSignature scrollToTurn


// source: packages/client/ui-chat/src/client/chat/TurnNavigator.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnMarkProps {
    pub item: TurnRailItem,
    pub index: f64,
    pub active: bool,
    pub busy: bool,
    #[serde(rename = "previewId")]
    pub preview_id: Option<String>,
    #[serde(rename = "registerElement")]
    pub register_element: serde_json::Value,
    #[serde(rename = "onPreview")]
    pub on_preview: serde_json::Value,
    #[serde(rename = "onFocusChange")]
    pub on_focus_change: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx
pub type TurnTailNodeViewProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnUsagePanelProps {
    pub usage: TurnTokenUsage,
    pub t: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FlowMotionRows {

}

// omitted interface member MethodSignature collapse
// omitted interface member MethodSignature reveal
// omitted interface member MethodSignature cancelMotion
// omitted interface member MethodSignature hideNow


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputFoldBox {
    pub element: HTMLElement,
    pub height: f64,
    #[serde(rename = "marginTop")]
    pub margin_top: f64,
    pub closing: bool,
}


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputFoldDriver {

}

// omitted interface member MethodSignature begin
// omitted interface member MethodSignature prepare
// omitted interface member MethodSignature frame
// omitted interface member MethodSignature finish


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FlowMotion {

}

// omitted interface member MethodSignature active
// omitted interface member MethodSignature foldActive
// omitted interface member MethodSignature onFoldIdle
// omitted interface member MethodSignature cancelInput
// omitted interface member MethodSignature resumeInput
// omitted interface member MethodSignature inputActive
// omitted interface member MethodSignature clear


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct OwnedBox {
    pub element: HTMLElement,
    pub height: f64,
    #[serde(rename = "marginTop")]
    pub margin_top: f64,
    #[serde(rename = "fromHeight")]
    pub from_height: f64,
    #[serde(rename = "fromMarginTop")]
    pub from_margin_top: f64,
    pub closing: bool,
    pub held: bool,
}

// omitted interface member MethodSignature release
// omitted interface member MethodSignature take
// omitted interface member MethodSignature finish


// source: packages/client/ui-chat/src/client/chat/message-chrome.ts
pub type ClockTranslate = Translate<String>;


// source: packages/client/ui-chat/src/client/chat/message-chrome.ts
pub type RunDurationTranslate = Translate<String>;


// source: packages/client/ui-chat/src/client/chat/message-chrome.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RunDurationPart {
    pub text: String,
    pub numeric: bool,
}


// source: packages/client/ui-chat/src/client/chat/searchable-hidden.ts
pub type HiddenTransition = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/stat-dialog.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StatDialogSeat {
    pub open: bool,
    #[serde(rename = "setOpen")]
    pub set_open: serde_json::Value,
    #[serde(rename = "rootRef")]
    pub root_ref: MutableRefObject<Option<HTMLSpanElement>>,
    #[serde(rename = "panelRef")]
    pub panel_ref: MutableRefObject<Option<HTMLDivElement>>,
    #[serde(rename = "anchorName")]
    pub anchor_name: String,
}


// source: packages/client/ui-chat/src/client/chat/text-interaction.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TextInteractionBinding {
    pub active: Option<serde_json::Value>,
}


// source: packages/client/ui-chat/src/client/chat/text-interaction.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Target {
    pub source: HTMLElement,
    pub selection: Option<TextSelection>,
    pub text: Option<String>,
    pub point: Option<serde_json::Value>,
}


// source: packages/client/ui-chat/src/client/chat/text-interaction.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Bounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProjectedText {
    pub text: String,
    pub offsets: Vec<f64>,
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProjectedTextSpan {
    pub node: Text,
    pub start: f64,
    pub offsets: Vec<f64>,
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProjectedFragment {
    pub text: String,
    pub spans: Vec<ProjectedTextSpan>,
    pub boundaries: Vec<(Node, Vec<f64>)>,
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TextSelection {
    pub source: HTMLElement,
    pub range: Range,
}


// source: packages/client/ui-chat/src/client/chat/turn-rail-items.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnRailItem {
    pub turn: f64,
    pub prompt: String,
    pub response: String,
    pub anchor: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/turn-trigger.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TurnTriggerIcon {
    #[serde(rename = "agent")]
    Agent,
    #[serde(rename = "continue")]
    Continue,
    #[serde(rename = "github")]
    Github,
    #[serde(rename = "goal")]
    Goal,
    #[serde(rename = "job")]
    Job,
    #[serde(rename = "plugin")]
    Plugin,
    #[serde(rename = "request")]
    Request,
    #[serde(rename = "schedule")]
    Schedule,
    #[serde(rename = "subagent")]
    Subagent,
    #[serde(rename = "team")]
    Team,
    #[serde(rename = "webhook")]
    Webhook,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-navigation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatNavigationInput {
    #[serde(rename = "firstSeq")]
    pub first_seq: Option<serde_json::Value>,
    #[serde(rename = "hasMore")]
    pub has_more: bool,
    #[serde(rename = "loadingOlder")]
    pub loading_older: bool,
    #[serde(rename = "historyLoadStatus")]
    pub history_load_status: serde_json::Value,
    #[serde(rename = "isOpen")]
    pub is_open: bool,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-navigation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnJump {
    pub turn: f64,
    pub seq: SessionSeq,
    pub phase: String,
    pub landing: String,
    #[serde(rename = "repageHead")]
    pub repage_head: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-navigation.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum HistoryIntent {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "manual")]
    Manual,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-navigation.ts
#[derive(Clone, Debug, Default)]
pub struct ChatNavigation {
    pub jump: Option<TurnJump>,
    pub settle_frame: Option<f64>,
    pub history_frame: Option<f64>,
    pub history_intent: HistoryIntent,
    pub history_requested: serde_json::Value,
    pub navigate_to_turn: serde_json::Value,
    pub load_earlier: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-reading.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatReadingState {
    pub initialized: bool,
    #[serde(rename = "followingTail")]
    pub following_tail: bool,
    #[serde(rename = "activeTurn")]
    pub active_turn: Option<f64>,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-reading.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReadingSample {
    pub position: Option<ChatScrollPosition>,
    #[serde(rename = "movedByReader")]
    pub moved_by_reader: bool,
    #[serde(rename = "followingTail")]
    pub following_tail: bool,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-reading.ts
pub type PositionStore = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/use-chat-reading.ts
#[derive(Clone, Debug, Default)]
pub struct ChatReading {
    pub sample_timer: Option<f64>,
    pub probe_frame: Option<f64>,
    pub sampled: Option<serde_json::Value>,
    pub on_scroll: serde_json::Value,
    pub on_scroll_end: serde_json::Value,
    pub probe: serde_json::Value,
    pub flush_sample: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-scroll.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatScrollInput {
    #[serde(rename = "chatScroll")]
    pub chat_scroll: serde_json::Value,
    pub order: Vec<String>,
    #[serde(rename = "lastKey")]
    pub last_key: Option<String>,
    #[serde(rename = "lastIsUser")]
    pub last_is_user: bool,
    #[serde(rename = "steeringId")]
    pub steering_id: Option<String>,
    #[serde(rename = "submissionId")]
    pub submission_id: Option<String>,
    #[serde(rename = "submissionSteers")]
    pub submission_steers: bool,
    pub running: bool,
    #[serde(rename = "deferCompletedTurns")]
    pub defer_completed_turns: bool,
    #[serde(rename = "transcriptView")]
    pub transcript_view: TranscriptViewMode,
    #[serde(rename = "loadedTurns")]
    pub loaded_turns: ReturnType<serde_json::Value>,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-scroll.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatScrollState {
    #[serde(rename = "listRef")]
    pub list_ref: RefObject<HTMLDivElement>,
    #[serde(rename = "columnRef")]
    pub column_ref: RefObject<HTMLDivElement>,
    #[serde(rename = "busyTurn")]
    pub busy_turn: Option<f64>,
    #[serde(rename = "navigateToTurn")]
    pub navigate_to_turn: serde_json::Value,
    #[serde(rename = "loadEarlier")]
    pub load_earlier: serde_json::Value,
    #[serde(rename = "historyInputHeld")]
    pub history_input_held: bool,
    #[serde(rename = "historyProcessing")]
    pub history_processing: bool,
    #[serde(rename = "historyPending")]
    pub history_pending: bool,
    #[serde(rename = "historyEdgeRef")]
    pub history_edge_ref: serde_json::Value,
    #[serde(rename = "returnToBottom")]
    pub return_to_bottom: serde_json::Value,
    pub motion: FlowMotionRows,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ViewportScroll {
    pub metrics: ViewportMetrics,
    #[serde(rename = "movedByReader")]
    pub moved_by_reader: bool,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ViewportLanding {
    pub metrics: ViewportMetrics,
    pub position: Option<ChatScrollPosition>,
    pub turn: Option<f64>,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ViewportEvents {
    pub scroll: serde_json::Value,
    #[serde(rename = "scrollEnd")]
    pub scroll_end: serde_json::Value,
    pub resize: serde_json::Value,
    pub interact: serde_json::Value,
    pub intent: Option<serde_json::Value>,
    pub history: Option<serde_json::Value>,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ViewportElements {
    pub list: HTMLElement,
    pub column: HTMLElement,
    pub scroller: HTMLElement,
    pub composer: Option<HTMLElement>,
    pub spacer: Option<HTMLElement>,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FoldReader {
    pub follow: ScrollFollow,
    #[serde(rename = "landedAtTail")]
    pub landed_at_tail: serde_json::Value,
    pub pending: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShrinkAnchor {
    pub element: HTMLElement,
    #[serde(rename = "fromEnd")]
    pub from_end: f64,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClosingLayout {
    pub rows: Vec<ShrinkAnchor>,
    pub content: f64,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PagingPosition {
    pub row: HTMLElement,
    pub position: ChatScrollPosition,
    pub group: Option<serde_json::Value>,
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
#[derive(Clone, Debug, Default)]
pub struct ChatViewport {
    pub elements: Option<ViewportElements>,
    pub observer: Option<ResizeObserver>,
    pub events: Option<ViewportEvents>,
    pub turns: ReturnType<serde_json::Value>,
    pub observation: serde_json::Value,
    pub paging: Option<PagingPosition>,
    pub history_prepend: Option<PagingPosition>,
    pub reader: Option<FoldReader>,
    pub history_edge: Option<HTMLElement>,
    pub history_height: serde_json::Value,
    pub history_scrolling: serde_json::Value,
    pub history_pointer: serde_json::Value,
    pub history_touch: serde_json::Value,
    pub closing: Option<ClosingLayout>,
    pub closing_frame: Option<f64>,
    pub settled_content: serde_json::Value,
    pub tail_requested: serde_json::Value,
    pub tail_input: serde_json::Value,
    pub retarget: Option<serde_json::Value>,
    pub motion: serde_json::Value,
    pub set_history_edge: serde_json::Value,
    pub on_history_scroll: serde_json::Value,
    pub on_history_pointer_down: serde_json::Value,
    pub on_history_touch: serde_json::Value,
    pub on_history_release: serde_json::Value,
    pub on_scroll: serde_json::Value,
    pub on_scroll_end: serde_json::Value,
    pub on_intent: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/chat/use-process-scroll.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScrollEdges {
    #[serde(rename = "canScrollUp")]
    pub can_scroll_up: bool,
    #[serde(rename = "canScrollDown")]
    pub can_scroll_down: bool,
}


// source: packages/client/ui-chat/src/client/chat/use-scroll-follow.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ViewportMetrics {
    pub top: f64,
    pub floor: f64,
    pub height: f64,
}


// source: packages/client/ui-chat/src/client/chat/use-scroll-follow.ts
#[derive(Clone, Debug, Default)]
pub struct ScrollFollow {
    pub owners: serde_json::Value,
    pub target: Option<f64>,
    pub sampled_top: Option<f64>,
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatConversationViewNode {
    pub target: String,
    #[serde(rename = "anchorSeq")]
    pub anchor_seq: f64,
    pub location: ConversationLocation,
    pub visibility: String,
    #[serde(rename = "groupTree")]
    pub group_tree: Option<ChatGroupTree>,
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatNodeDataMap {

}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
pub type ChatNodeKind = Extract<serde_json::Value, String>;


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
pub type ChatNode<Kind> = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantChatData {
    pub status: String,
    pub turn: f64,
    pub step: f64,
    pub blocks: Vec<AssistantBlock>,
    pub time: f64,
    pub usage: Option<serde_json::Value>,
    #[serde(rename = "finalNode")]
    pub final_node: Option<AssistantMessageNode>,
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
pub type FinalAssistantChatData = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolChatData {
    pub root: ToolCallBlock,
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ManualCompactionChatData {
    pub command: CommandNode,
    pub compaction: Option<CompactionSummaryNode>,
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RetryChatData {
    pub attempts: Vec<ModelRetryNode>,
    pub current: ModelRetryNode,
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnTokenUsageRoute {
    pub provider: String,
    pub model: String,
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnTokenUsage {
    #[serde(rename = "uncachedInputTokens")]
    pub uncached_input_tokens: f64,
    #[serde(rename = "outputTokens")]
    pub output_tokens: f64,
    #[serde(rename = "totalTokens")]
    pub total_tokens: f64,
    #[serde(rename = "cacheReadTokens")]
    pub cache_read_tokens: Option<f64>,
    #[serde(rename = "cacheWriteTokens")]
    pub cache_write_tokens: Option<f64>,
    #[serde(rename = "reasoningTokens")]
    pub reasoning_tokens: Option<f64>,
    pub routes: Option<Vec<TurnTokenUsageRoute>>,
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnTailChatData {
    pub turn: f64,
    pub seq: f64,
    pub time: f64,
    pub closing: Option<FinalAssistantChatData>,
    #[serde(rename = "branchUnavailable")]
    pub branch_unavailable: bool,
    #[serde(rename = "tokenUsage")]
    pub token_usage: Option<TurnTokenUsage>,
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnProcessChatData {
    pub turn: f64,
    #[serde(rename = "controlAnchorSeq")]
    pub control_anchor_seq: f64,
    #[serde(rename = "processStartSeq")]
    pub process_start_seq: f64,
    #[serde(rename = "answerAnchorSeq")]
    pub answer_anchor_seq: Option<f64>,
    #[serde(rename = "answerStep")]
    pub answer_step: Option<f64>,
    #[serde(rename = "inlineReasoning")]
    pub inline_reasoning: bool,
    #[serde(rename = "messageCount")]
    pub message_count: f64,
    #[serde(rename = "toolCallCount")]
    pub tool_call_count: f64,
    #[serde(rename = "subagentCount")]
    pub subagent_count: f64,
}


// source: packages/client/ui-chat/src/client/contract/group-tree.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ChatGroupTree {
    #[serde(rename = "exchange")]
    Exchange,
    #[serde(rename = "input")]
    Input,
    #[serde(rename = "turn")]
    Turn,
    #[serde(rename = "process")]
    Process,
}


// source: packages/client/ui-chat/src/client/contract/process-groups.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ProcessActivity {
    #[serde(rename = "read")]
    Read,
    #[serde(rename = "readImage")]
    ReadImage,
    #[serde(rename = "search")]
    Search,
    #[serde(rename = "write")]
    Write,
    #[serde(rename = "edit")]
    Edit,
    #[serde(rename = "commands")]
    Commands,
    #[serde(rename = "code")]
    Code,
    #[serde(rename = "webSearch")]
    WebSearch,
    #[serde(rename = "webFetch")]
    WebFetch,
    #[serde(rename = "subagents")]
    Subagents,
    #[serde(rename = "plan")]
    Plan,
    #[serde(rename = "questions")]
    Questions,
    #[serde(rename = "tools")]
    Tools,
    #[serde(rename = "context")]
    Context,
}


// source: packages/client/ui-chat/src/client/contract/process-groups.ts
pub type RunningProcessActivity = Exclude<ProcessActivity, String>;


// source: packages/client/ui-chat/src/client/contract/process-groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessActivitySummary {
    pub counts: Vec<serde_json::Value>,
    pub running: Option<RunningProcessActivity>,
    #[serde(rename = "runningDetail")]
    pub running_detail: String,
    pub preparing: Option<bool>,
}


// source: packages/client/ui-chat/src/client/contract/process-groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessGroupData {
    pub turn: f64,
    pub closed: bool,
    pub summary: ProcessActivitySummary,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type UseChat = SnapshotSelectorHook<ChatSnapshot>;


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type UseChatNode = KeyedSnapshotSelectorHook<Option<ChatConversationViewNode>>;


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type UseChatNodeProcess = KeyedSnapshotSelectorHook<Option<ChatTurnProcessPresentation>>;


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type UsePresentation = SnapshotSelectorHook<ChatPresentationPolicy>;


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct OpenFileOptions {
    pub line: Option<f64>,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnTailOwnerProps {
    pub turn: TurnLocation,
    pub seq: f64,
    #[serde(rename = "openFile")]
    pub open_file: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantActionOwnerProps {
    #[serde(rename = "messageId")]
    pub message_id: MessageId,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum QuotaNoticeCode {
    #[serde(rename = "QUOTA")]
    QUOTA,
    #[serde(rename = "ACCOUNT_QUOTA")]
    ACCOUNTQUOTA,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuotaNoticeState {
    pub code: QuotaNoticeCode,
    pub seq: f64,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReasoningBodyOwnerProps {
    #[serde(rename = "rawText")]
    pub raw_text: String,
    pub text: String,
    pub running: bool,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReasoningContentInput {
    pub text: String,
    pub running: bool,
    pub labels: Option<MarkdownLabels>,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuotaNoticeOwnerProps {
    pub code: QuotaNoticeCode,
    pub message: String,
    pub dismiss: serde_json::Value,
    #[serde(rename = "keepOpen")]
    pub keep_open: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuotaNoticeInjected {
    pub hooks: serde_json::Value,
    #[serde(rename = "dismissNotice")]
    pub dismiss_notice: serde_json::Value,
    #[serde(rename = "keepNoticeOpen")]
    pub keep_notice_open: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type QuotaNoticeHostProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatFileMentions {

}

// omitted interface member MethodSignature forClosing


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type UseChatNodeTurnData = Option<serde_json::Value>;


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type UseDisclosure = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type UseGroupAction = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type UseGroupHeaderAction = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatFlowHookContext {
    pub motion: FlowMotionRows,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatFlowInjected {
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatNodeHookContext {
    #[serde(rename = "turnData")]
    pub turn_data: Option<ConversationLocationDataStore<ConversationTurnDataMap>>,
    #[serde(rename = "disclosureReset")]
    pub disclosure_reset: ObservableSnapshot<f64>,
    #[serde(rename = "useGroupAction")]
    pub use_group_action: UseGroupAction,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatNodeInjected {
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserBeforeOwnerProps {
    pub source: serde_json::Value,
    pub kind: String,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatNodeOwnerProps {
    #[serde(rename = "groupPart")]
    pub group_part: Option<String>,
    pub cwd: Option<String>,
    #[serde(rename = "openFile")]
    pub open_file: serde_json::Value,
    #[serde(rename = "inspectCall")]
    pub inspect_call: Option<serde_json::Value>,
    #[serde(rename = "forkAt")]
    pub fork_at: serde_json::Value,
    #[serde(rename = "loadImage")]
    pub load_image: MessageImageLoader,
    #[serde(rename = "turnProcess")]
    pub turn_process: Option<TurnProcessOwnerProps>,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type UserContentAttachment = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserContentData {
    pub text: String,
    pub attachments: Vec<UserContentAttachment>,
    #[serde(rename = "extraBlocks")]
    pub extra_blocks: Vec<serde_json::Value>,
    #[serde(rename = "referenceLabels")]
    pub reference_labels: Option<Vec<String>>,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserContentInput {
    pub content: UserContentData,
    pub facts: Readonly<Partial<UserTextFacts>>,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnProcessOwnerProps {
    #[serde(rename = "hasContent")]
    pub has_content: bool,
    pub spec: TurnProcessSpec,
    pub foldable: bool,
    pub open: bool,
}

// omitted interface member MethodSignature setOpen


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PresentationInjected {
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type ChatNodeViewProps<Kind> = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandRowOwnerProps {
    pub node: CommandNode,
    pub compaction: Option<CompactionSummaryNode>,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type CommandRowProps = PropsRuntime<String>;


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type ChatStore = ReturnType<serde_json::Value>;


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatScrollPosition {
    #[serde(rename = "anchorKey")]
    pub anchor_key: String,
    #[serde(rename = "anchorTop")]
    pub anchor_top: f64,
    #[serde(rename = "scrollTop")]
    pub scroll_top: f64,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PerformanceUsageInjected {
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatViewInjected {
    #[serde(rename = "fileDrag")]
    pub file_drag: FileDragActions,
    #[serde(rename = "resolveFilePath")]
    pub resolve_file_path: serde_json::Value,
    #[serde(rename = "dispatchInteraction")]
    pub dispatch_interaction: Option<serde_json::Value>,
    pub hooks: serde_json::Value,
    #[serde(rename = "keyedHooks")]
    pub keyed_hooks: serde_json::Value,
    #[serde(rename = "openExternalLink")]
    pub open_external_link: serde_json::Value,
    #[serde(rename = "openFile")]
    pub open_file: serde_json::Value,
    #[serde(rename = "loadOlder")]
    pub load_older: serde_json::Value,
    #[serde(rename = "consumeOlder")]
    pub consume_older: serde_json::Value,
    #[serde(rename = "loadThrough")]
    pub load_through: serde_json::Value,
    #[serde(rename = "loadImage")]
    pub load_image: MessageImageLoader,
    #[serde(rename = "chatScroll")]
    pub chat_scroll: serde_json::Value,
    #[serde(rename = "forkAt")]
    pub fork_at: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type ChatFlowDataInjected = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatFlowOwnerProps {
    pub entries: Vec<RenderEntry>,
    #[serde(rename = "pendingInputs")]
    pub pending_inputs: Vec<serde_json::Value>,
    #[serde(rename = "lastInputTurn")]
    pub last_input_turn: Option<f64>,
    #[serde(rename = "deferCollapse")]
    pub defer_collapse: bool,
}


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type ChatFlowSlotProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type ChatViewSlotProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/slots.ts
pub type MessageImagesProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatNodeSource {
    #[serde(rename = "getSnapshot")]
    pub get_snapshot: Option<serde_json::Value>,
    pub subscribe: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatNodeProcessSource {
    #[serde(rename = "getSnapshot")]
    pub get_snapshot: Option<serde_json::Value>,
    pub subscribe: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatNodeStore {

}

// omitted interface member MethodSignature get
// omitted interface member MethodSignature source
// omitted interface member MethodSignature bottomSource
// omitted interface member MethodSignature turnDataSource
// omitted interface member MethodSignature processSource
// omitted interface member MethodSignature values


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnNavigationItem {
    pub turn: f64,
    #[serde(rename = "anchorKey")]
    pub anchor_key: String,
    pub prompt: String,
    pub response: String,
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatTurnNavigationIndex {

}

// omitted interface member MethodSignature items


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatLocationNodeIndex {

}

// omitted interface member MethodSignature getTurn
// omitted interface member MethodSignature getStep


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatTurnProcessPresentation {
    pub turn: f64,
    pub spec: TurnProcessSpec,
    #[serde(rename = "turnStarted")]
    pub turn_started: bool,
    #[serde(rename = "turnClosed")]
    pub turn_closed: bool,
    #[serde(rename = "hasExternalProcess")]
    pub has_external_process: bool,
    #[serde(rename = "hasNonReplyProcess")]
    pub has_non_reply_process: bool,
    #[serde(rename = "hasInterleavedInput")]
    pub has_interleaved_input: bool,
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LegacyConversationSlice {
    pub nodes: Vec<ConversationNode>,
    #[serde(rename = "turnTimings")]
    pub turn_timings: std::collections::HashMap<f64, serde_json::Value>,
    #[serde(rename = "turnEnds")]
    pub turn_ends: std::collections::HashMap<f64, f64>,
    pub partial: Option<PartialAssistant>,
    #[serde(rename = "runningCalls")]
    pub running_calls: Vec<RunningToolCall>,
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatSnapshot {
    pub order: Vec<String>,
    pub nodes: ChatNodeStore,
    pub locations: ChatLocationNodeIndex,
    pub navigation: ChatTurnNavigationIndex,
    pub timeline: ConversationTimelineSnapshot,
    pub legacy: LegacyConversationSlice,
}


// source: packages/client/ui-chat/src/client/contract/store.ts
pub type ToolCallId = String;


// source: packages/client/ui-chat/src/client/contract/store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnProcessViewEntry {
    pub turn: f64,
    #[serde(rename = "answerStep")]
    pub answer_step: f64,
    pub collapsed: Option<bool>,
}


// source: packages/client/ui-chat/src/client/contract/store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatStoreState {
    #[serde(rename = "turnProcesses")]
    pub turn_processes: Vec<TurnProcessViewEntry>,
}


// source: packages/client/ui-chat/src/client/contract/turn-metrics.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StepReading {
    #[serde(rename = "ttftMs")]
    pub ttft_ms: Option<f64>,
    #[serde(rename = "decodeMs")]
    pub decode_ms: Option<f64>,
    #[serde(rename = "outputTokens")]
    pub output_tokens: Option<f64>,
}


// source: packages/client/ui-chat/src/client/contract/turn-metrics.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UsageLike {
    #[serde(rename = "outputTokens")]
    pub output_tokens: Option<f64>,
}


// source: packages/client/ui-chat/src/client/contract/turn-metrics.ts
pub type AssistantNode = AssistantMessageNode;


// source: packages/client/ui-chat/src/client/contract/turn-process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnProcessSpec {
    pub turn: f64,
    #[serde(rename = "controlAnchorSeq")]
    pub control_anchor_seq: f64,
    #[serde(rename = "processStartSeq")]
    pub process_start_seq: f64,
    #[serde(rename = "answerAnchorSeq")]
    pub answer_anchor_seq: Option<f64>,
    #[serde(rename = "answerStep")]
    pub answer_step: Option<f64>,
    #[serde(rename = "inlineReasoning")]
    pub inline_reasoning: bool,
    #[serde(rename = "messageCount")]
    pub message_count: f64,
    #[serde(rename = "toolCallCount")]
    pub tool_call_count: f64,
    #[serde(rename = "subagentCount")]
    pub subagent_count: f64,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantState {
    pub turn: f64,
    pub step: f64,
    pub blocks: Vec<Option<AssistantBlock>>,
    #[serde(rename = "visibleByIndex")]
    pub visible_by_index: Vec<bool>,
    #[serde(rename = "visibleBlocks")]
    pub visible_blocks: f64,
    #[serde(rename = "firstVisibleSeq")]
    pub first_visible_seq: Option<f64>,
    #[serde(rename = "firstVisibleTime")]
    pub first_visible_time: Option<f64>,
    #[serde(rename = "firstTokenTime")]
    pub first_token_time: Option<f64>,
    pub r#final: Option<ConversationMatch>,
    pub usage: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantProjection {
    pub data: AssistantChatData,
    #[serde(rename = "anchorSeq")]
    pub anchor_seq: f64,
    pub visible: bool,
    pub settled: Option<AssistantMessageNode>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, Default)]
pub struct MutableChatSource<Value> {
    pub listeners: serde_json::Value,
    pub published: Value,
    pub get_snapshot: serde_json::Value,
    pub subscribe: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, Default)]
pub struct TurnKindNodes {
    pub nodes: serde_json::Value,
    pub current: Vec<serde_json::Value>,
    pub dirty: serde_json::Value,
    pub observable: Option<MutableChatSource<Vec<serde_json::Value>>>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, Default)]
pub struct MutableChatNodeStore {
    pub by_key: serde_json::Value,
    pub turn_processes: serde_json::Value,
    pub sources: serde_json::Value,
    pub process_sources: serde_json::Value,
    pub bottom_sources: serde_json::Value,
    pub exchanges: serde_json::Value,
    pub dirty_keys: serde_json::Value,
    pub dirty_bottom_keys: serde_json::Value,
    pub dirty_process_keys: serde_json::Value,
    pub turn_kinds: serde_json::Value,
    pub dirty_turn_kinds: serde_json::Value,
    pub values_cache: Vec<ChatConversationViewNode>,
    pub values_dirty: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, Default)]
pub struct MutableChatLocationIndex {
    pub turns: serde_json::Value,
    pub steps: serde_json::Value,
    pub positions: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, Default)]
pub struct MutableTurnNavigationIndex {
    pub current: Vec<TurnNavigationItem>,
    pub by_turn: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnProcessPresentation {
    pub control: Option<ChatNode<String>>,
    #[serde(rename = "openingInputAnchor")]
    pub opening_input_anchor: Option<f64>,
    #[serde(rename = "earliestProcessAnchor")]
    pub earliest_process_anchor: Option<f64>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PresentationPosition {
    pub anchor: f64,
    pub rank: f64,
    #[serde(rename = "originalAnchor")]
    pub original_anchor: f64,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, Default)]
pub struct ReferenceLabelProjector {
    pub messages_by_seq: serde_json::Value,
    pub labels_by_message_seq: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SlashEntryKind {
    #[serde(rename = "message")]
    Message,
    #[serde(rename = "skill")]
    Skill,
    #[serde(rename = "boundary")]
    Boundary,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SlashEntry {
    pub key: String,
    pub seq: f64,
    pub kind: SlashEntryKind,
    pub name: Option<String>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, Default)]
pub struct SkillNameProjector {
    pub entries: serde_json::Value,
    pub sorted: Vec<SlashEntry>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LegacyContribution {
    #[serde(rename = "anchorSeq")]
    pub anchor_seq: f64,
    pub nodes: Vec<ConversationNode>,
    pub partial: Option<PartialAssistant>,
    pub running: Option<RunningToolCall>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, Default)]
pub struct LegacySliceBuilder {
    pub contributions: serde_json::Value,
    pub finalized_contributions: serde_json::Value,
    pub running_contributions: serde_json::Value,
    pub partial_contributions: serde_json::Value,
    pub finalized: Vec<ConversationNode>,
    pub running_calls: Vec<RunningToolCall>,
    pub partial: Option<PartialAssistant>,
    pub timeline: Option<ConversationTimelineSnapshot>,
    pub turn_timings: serde_json::Value,
    pub turn_ends: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
#[derive(Clone, Debug, Default)]
pub struct ChatSnapshotBuilder {
    pub store: serde_json::Value,
    pub locations: serde_json::Value,
    pub navigation: serde_json::Value,
    pub legacy: serde_json::Value,
    pub reference_labels: serde_json::Value,
    pub skill_names: serde_json::Value,
    pub order: Vec<String>,
    pub latest_group_input: ConversationGroupInput<ChatConversationViewNode>,
    pub read_group_node: serde_json::Value,
    pub read_group_turn: serde_json::Value,
    pub read_group_position: serde_json::Value,
    pub timeline: Option<ConversationTimelineSnapshot>,
    pub empty: ChatSnapshot,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub type CommandId = serde_json::Value;


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandState {
    pub command: CommandNode,
    pub summary: Option<ConversationMatch>,
    pub checkpoint: Option<ConversationMatch>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CompactionEvidence {
    pub summary: Option<ConversationMatch>,
    pub checkpoint: Option<ConversationMatch>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/compaction.ts
pub type CompactionProgress = serde_json::Value;


// source: packages/client/ui-chat/src/client/conversation-nodes/compaction.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CompactionState {
    pub ended: Option<ConversationMatch>,
    pub summary: Option<ConversationMatch>,
    pub checkpoint: Option<ConversationMatch>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DisplayFailure {
    pub code: Option<String>,
    pub message: String,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/group-tree-segments.ts
#[derive(Clone, Debug, Default)]
pub struct GroupTreeSegments {
    pub openings: serde_json::Value,
    pub latest_opening: Option<f64>,
    pub latest_start: Option<f64>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InboxIdentity {
    pub id: String,
    pub source: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InboxSplice {
    pub start: f64,
    #[serde(rename = "removedCount")]
    pub removed_count: Option<f64>,
    pub inserted: Vec<InboxIdentity>,
    pub outcome: Option<String>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingSnapshot {
    pub kind: String,
    pub ids: Vec<InboxIdentity>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingSplice {
    pub kind: String,
    pub previous: PendingState,
    pub start: f64,
    #[serde(rename = "removedCount")]
    pub removed_count: f64,
    pub inserted: Vec<InboxIdentity>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
pub type PendingState = serde_json::Value;


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InboxState {
    pub pending: PendingState,
    #[serde(rename = "currentClaimed")]
    pub current_claimed: ReadonlySet<String>,
    #[serde(rename = "claimSeq")]
    pub claim_seq: f64,
    #[serde(rename = "firstClaimedHuman")]
    pub first_claimed_human: Option<String>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReferencedUserMessageNode {
    #[serde(rename = "referenceLabels")]
    pub reference_labels: Option<Vec<String>>,
    #[serde(rename = "skillNames")]
    pub skill_names: Option<Vec<String>>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReferencedSteeringMessageNode {
    #[serde(rename = "referenceLabels")]
    pub reference_labels: Option<Vec<String>>,
    #[serde(rename = "skillNames")]
    pub skill_names: Option<Vec<String>>,
    #[serde(rename = "batchStart")]
    pub batch_start: Option<bool>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub type MessageNode = serde_json::Value;


// source: packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct NormalizedDetail {
    pub text: String,
    pub truncated: bool,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub type ProcessInput = ConversationGroupInput<ChatConversationViewNode>;


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
#[derive(Clone, Debug, Default)]
pub struct ProcessGroup {
    pub nodes: Vec<ChatNode>,
    pub snapshot: GroupSnapshot<ProcessGroupData>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
#[derive(Clone, Debug, Default)]
pub struct TurnGroups {
    pub groups: serde_json::Value,
    pub membership: serde_json::Value,
    pub roots: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
#[derive(Clone, Debug, Default)]
pub struct ProcessState {
    pub turns: serde_json::Value,
    pub order: Vec<NodeKey>,
    pub pending: Option<GroupUpdate<ProcessGroupData>>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/request-prompt.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RequestPromptState {
    #[serde(rename = "anchorSeq")]
    pub anchor_seq: f64,
    #[serde(rename = "showsPrompt")]
    pub shows_prompt: bool,
    pub turn: Option<f64>,
    pub step: Option<f64>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/retry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RetryState {
    pub turn: f64,
    pub step: f64,
    pub attempts: Vec<ModelRetryNode>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolState {
    pub root: Option<ToolCallBlock>,
    pub children: std::collections::HashMap<String, Vec<ToolCallBlock>>,
    pub parents: std::collections::HashMap<String, String>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProjectedBlockCache {
    pub children: Vec<ToolCallBlock>,
    #[serde(rename = "interruptionSeq")]
    pub interruption_seq: Option<f64>,
    #[serde(rename = "interruptionTime")]
    pub interruption_time: Option<f64>,
    pub value: ToolCallBlock,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DispatchData {
    #[serde(rename = "parentCallId")]
    pub parent_call_id: String,
    #[serde(rename = "subCallId")]
    pub sub_call_id: String,
    pub name: String,
    pub arguments: serde_json::Value,
    #[serde(rename = "isError")]
    pub is_error: Option<bool>,
    pub error: Option<serde_json::Value>,
    pub content: Option<serde_json::Value>,
    pub meta: Option<serde_json::Value>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnErrorState {
    pub turn: f64,
    pub failure: Option<serde_json::Value>,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-max-tokens.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnMaxTokensState {
    pub turn: f64,
    pub seq: f64,
    pub time: f64,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process-presentation.ts
#[derive(Clone, Debug, Default)]
pub struct ChatTurnProcessProjector {
    pub presentations: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnProcessState {
    pub turn: f64,
    #[serde(rename = "assistantStartByStep")]
    pub assistant_start_by_step: std::collections::HashMap<f64, f64>,
    #[serde(rename = "messageCountByStep")]
    pub message_count_by_step: std::collections::HashMap<f64, f64>,
    #[serde(rename = "otherStartSeq")]
    pub other_start_seq: Option<f64>,
    #[serde(rename = "controlAnchorSeq")]
    pub control_anchor_seq: Option<f64>,
    #[serde(rename = "messageCount")]
    pub message_count: f64,
    #[serde(rename = "toolCallCount")]
    pub tool_call_count: f64,
    #[serde(rename = "subagentCount")]
    pub subagent_count: f64,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub type ConversationEvent = serde_json::Value;


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub type ProcessEvidence = serde_json::Value;


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessEvidenceState {
    pub turn: f64,
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnTailState {
    pub turn: f64,
    pub end: Option<ConversationMatch>,
}


// source: packages/client/ui-chat/src/client/fence/FenceLayers.tsx
pub type MathFenceLayerProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/fence/FenceLayers.tsx
pub type DiffFenceLayerProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatNodeDataMap {

}


// source: packages/client/ui-chat/src/client/index.ts
pub type PublicChatNodeDataMap = ChatNodeDataMap;


// source: packages/client/ui-chat/src/client/locale.ts
pub type ChatKey = serde_json::Value;


// source: packages/client/ui-chat/src/client/model/conversation-context.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ConversationContextOriginKind {
    #[serde(rename = "compaction")]
    Compaction,
    #[serde(rename = "rewind")]
    Rewind,
    #[serde(rename = "rewrite")]
    Rewrite,
}


// source: packages/client/ui-chat/src/client/model/conversation-context.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationContext {
    pub id: f64,
    #[serde(rename = "parentId")]
    pub parent_id: Option<f64>,
    pub origin: Option<ConversationContextOriginKind>,
    #[serde(rename = "originSeq")]
    pub origin_seq: Option<f64>,
    #[serde(rename = "createdAt")]
    pub created_at: Option<f64>,
    pub prompt: Option<ConversationPromptSnapshot>,
    pub nodes: Vec<ConversationNode>,
}


// source: packages/client/ui-chat/src/client/model/steering-history.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingIdentity {
    pub id: String,
}


// source: packages/client/ui-chat/src/client/model/steering-history.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InboxSplice {
    pub target: InboxTarget,
    pub start: f64,
    #[serde(rename = "removedCount")]
    pub removed_count: Option<f64>,
    pub inserted: Vec<PendingIdentity>,
    pub outcome: Option<String>,
}


// source: packages/client/ui-chat/src/client/model/steering-history.ts
#[derive(Clone, Debug, Default)]
pub struct SteeringHistory {
    pub inbox: std::collections::HashMap<InboxTarget, Vec<PendingIdentity>>,
    pub claimed_next_step: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/model/tool-call-tree.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProjectedBlock {
    pub source: ToolCallBlock,
    pub children: Vec<ToolCallBlock>,
    pub value: ToolCallBlock,
}


// source: packages/client/ui-chat/src/client/model/tool-call-tree.ts
#[derive(Clone, Debug, Default)]
pub struct ToolCallTree {
    pub children_by_parent: serde_json::Value,
    pub depth_by_call: serde_json::Value,
    pub projected_by_call: serde_json::Value,
    pub revision: serde_json::Value,
    pub nodes_cache: Option<serde_json::Value>,
    pub running_cache: Option<serde_json::Value>,
}


// source: packages/client/ui-chat/src/client/performance-usage.ts
#[derive(Clone, Debug, Default)]
pub struct PerformanceUsagePolicy {
    pub unsubscribe: serde_json::Value,
    pub mode: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/presentation-policy.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChatPresentationPolicy {
    pub mode: TranscriptViewMode,
    #[serde(rename = "collapseTiming")]
    pub collapse_timing: CollapseTiming,
    #[serde(rename = "foldedReplies")]
    pub folded_replies: FoldedReplies,
    #[serde(rename = "foldCompletedTurns")]
    pub fold_completed_turns: bool,
    #[serde(rename = "stepGrouping")]
    pub step_grouping: String,
    #[serde(rename = "liveProcessDetail")]
    pub live_process_detail: bool,
    #[serde(rename = "settledReasoningPreview")]
    pub settled_reasoning_preview: bool,
}


// source: packages/client/ui-chat/src/client/settings/LinkOpeningRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LinkOpeningRowInjected {
    pub hooks: serde_json::Value,
    #[serde(rename = "setLinkOpening")]
    pub set_link_opening: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/settings/LinkOpeningRow.tsx
pub type LinkOpeningRowProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/settings/PerformanceUsageRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PerformanceUsageRowInjected {
    #[serde(rename = "setPerformanceUsage")]
    pub set_performance_usage: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/settings/PerformanceUsageRow.tsx
pub type PerformanceUsageRowProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/settings/TranscriptViewRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TranscriptViewRowInjected {
    pub hooks: serde_json::Value,
    #[serde(rename = "setTranscriptView")]
    pub set_transcript_view: serde_json::Value,
    #[serde(rename = "setCollapseTiming")]
    pub set_collapse_timing: serde_json::Value,
    #[serde(rename = "setFoldedReplies")]
    pub set_folded_replies: serde_json::Value,
}


// source: packages/client/ui-chat/src/client/settings/TranscriptViewRow.tsx
pub type TranscriptViewRowProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/stores.ts
pub type ChatActions = serde_json::Value;


// source: packages/client/ui-chat/src/client/transcript-view.ts
#[derive(Clone, Debug, Default)]
pub struct TranscriptViewPolicy {
    pub unsubscribe: serde_json::Value,
    pub mode: SnapshotStore<TranscriptViewMode>,
    pub collapse_timing: SnapshotStore<CollapseTiming>,
    pub folded_replies: SnapshotStore<FoldedReplies>,
}


// source: packages/client/ui-chat/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "transcriptView")]
    pub transcript_view: Volatile<serde_json::Value>,
    #[serde(rename = "collapseTiming")]
    pub collapse_timing: Volatile<CollapseTiming>,
    #[serde(rename = "foldedReplies")]
    pub folded_replies: Volatile<FoldedReplies>,
    #[serde(rename = "performanceUsage")]
    pub performance_usage: Volatile<PerformanceUsageMode>,
    #[serde(rename = "linkOpening")]
    pub link_opening: Volatile<LinkOpening>,
}


// source: packages/client/ui-conversation/src/client/apply.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HostPathBridge {

}

// omitted interface member MethodSignature pathFor


// source: packages/client/ui-conversation/src/client/apply.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkspaceNavigation {

}

// omitted interface member MethodSignature openSession
// omitted interface member MethodSignature openWorkspace


// source: packages/client/ui-conversation/src/client/apply.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FileCommandRegistry {

}

// omitted interface member MethodSignature register


// source: packages/client/ui-conversation/src/client/context-occupancy.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextOccupancy {
    pub percent: f64,
    #[serde(rename = "usedTokens")]
    pub used_tokens: f64,
    #[serde(rename = "contextWindow")]
    pub context_window: f64,
}


// source: packages/client/ui-conversation/src/client/contract/composer-blocks.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerBlock {
    pub reason: String,
}


// source: packages/client/ui-conversation/src/client/contract/composer-blocks.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerBlocks {

}

// omitted interface member MethodSignature set
// omitted interface member MethodSignature storeFor
// omitted interface member MethodSignature forget


// source: packages/client/ui-conversation/src/client/contract/composer-submission.ts
pub type InputSubmitMode = BusyEnterBehavior;


// source: packages/client/ui-conversation/src/client/contract/composer-submission.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ComposerSubmitGesture {
    #[serde(rename = "enter")]
    Enter,
    #[serde(rename = "accelerated")]
    Accelerated,
}


// source: packages/client/ui-conversation/src/client/contract/composer-submission.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MessageSubmissionState {
    #[serde(rename = "sessionId")]
    pub session_id: Option<serde_json::Value>,
    pub model: Option<serde_json::Value>,
    #[serde(rename = "runMode")]
    pub run_mode: String,
    pub running: bool,
    #[serde(rename = "newSession")]
    pub new_session: bool,
    #[serde(rename = "agentPreset")]
    pub agent_preset: Option<String>,
}


// source: packages/client/ui-conversation/src/client/contract/composer-submission.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MessageSubmission {
    pub timestamp: f64,
    pub source: Option<String>,
    pub mode: InputSubmitMode,
    pub state: Option<MessageSubmissionState>,
}


// source: packages/client/ui-conversation/src/client/contract/context-producer.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ContextRole {
    #[serde(rename = "inject")]
    Inject,
    #[serde(rename = "recall")]
    Recall,
}


// source: packages/client/ui-conversation/src/client/contract/context-producer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextProducerView {
    pub role: ContextRole,
    pub label: Option<String>,
}


// source: packages/client/ui-conversation/src/client/contract/context-producer.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum KnownContextForm {
    #[serde(rename = "instructions")]
    Instructions,
    #[serde(rename = "catalog")]
    Catalog,
    #[serde(rename = "snapshot")]
    Snapshot,
    #[serde(rename = "notice")]
    Notice,
    #[serde(rename = "relay")]
    Relay,
    #[serde(rename = "recall")]
    Recall,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationMatchResult {
    pub id: String,
    pub role: String,
    pub exclusive: Option<bool>,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationTurnDataMap {

}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationStepDataMap {

}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationLocationDataSource<Value> {
    #[serde(rename = "getSnapshot")]
    pub get_snapshot: serde_json::Value,
    pub subscribe: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationLocationDataStore<DataMap> {

}

// omitted interface member MethodSignature get
// omitted interface member MethodSignature source


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationLocationDataValue {
    pub kind: String,
    pub turn: f64,
    pub step: Option<f64>,
    pub key: String,
    pub value: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
pub type RegisteredTurnData<DataMap> = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
pub type RegisteredStepData<DataMap> = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
pub type ConversationLocationDataOf<TurnData, StepData> = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
pub type ConversationLocationData = ConversationLocationDataOf<ConversationTurnDataMap, ConversationStepDataMap>;


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StepLocation {
    pub turn: f64,
    pub step: f64,
    pub start: Option<SessionEvent<String>>,
    pub end: Option<SessionEvent<String>>,
    pub status: String,
    pub data: ConversationLocationDataStore<ConversationStepDataMap>,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnLocation {
    pub turn: f64,
    pub start: Option<SessionEvent<String>>,
    pub end: Option<SessionEvent<String>>,
    pub status: String,
    pub steps: Vec<StepLocation>,
    pub data: ConversationLocationDataStore<ConversationTurnDataMap>,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
pub type ConversationLocation = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationMatchOf<Event, Role> {
    pub event: Event,
    pub role: Role,
    pub location: ConversationLocation,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
pub type ConversationStartMatch = ConversationMatchOf<SessionEventLike, String>;


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
pub type ConversationMatch = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationViewNode {
    pub key: String,
    pub kind: String,
    pub id: String,
    pub target: String,
    pub data: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationViewSnapshotMap {

}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationViewSnapshotStore {

}

// omitted interface member MethodSignature get
// omitted interface member MethodSignature grouped


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationNodeContext<State> {
    pub key: String,
    pub kind: String,
    pub id: String,
    pub matches: Vec<ConversationMatch>,
    pub start: Option<ConversationStartMatch>,
    pub state: Option<State>,
    pub current: std::collections::HashMap<String, Option<ConversationViewNode>>,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationPreviousContext<State> {
    pub key: String,
    pub kind: String,
    pub id: String,
    #[serde(rename = "startSeq")]
    pub start_seq: f64,
    pub state: Readonly<State>,
    pub matches: Vec<ConversationMatch>,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationContextReader {

}

// omitted interface member MethodSignature previous


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ConversationPublication {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "animation-frame")]
    AnimationFrame,
    #[serde(rename = "immediate")]
    Immediate,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ConversationLocationDataScope {
    #[serde(rename = "step")]
    Step,
    #[serde(rename = "turn")]
    Turn,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
pub type ConversationMatchHandler = Option<serde_json::Value>;


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationNodeDefinition<State> {
    pub kind: String,
    pub target: Option<String>,
}

// omitted interface member MethodSignature match
// omitted interface member MethodSignature start
// omitted interface member MethodSignature update
// omitted interface member MethodSignature publication
// omitted interface member MethodSignature buildLocationData
// omitted interface member MethodSignature buildViewNode


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
pub type ConversationNodeDefinitionInput<State> = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationTimelineSnapshot {
    #[serde(rename = "turnOrder")]
    pub turn_order: Vec<f64>,
    pub turns: std::collections::HashMap<f64, TurnLocation>,
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationViewBuilder<Node, Snapshot> {
    pub empty: Snapshot,
}

// omitted interface member MethodSignature replace
// omitted interface member MethodSignature apply
// omitted interface member MethodSignature groupInput
// omitted interface member MethodSignature publish


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationViewDefinition<Node, Snapshot> {
    pub target: String,
}

// omitted interface member MethodSignature toolCallFocus
// omitted interface member MethodSignature create
// omitted interface member MethodSignature isActive


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TokenSpan {
    pub start: f64,
    pub end: f64,
    #[serde(rename = "draftRev")]
    pub draft_rev: f64,
}


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReferenceInsert {
    pub source: String,
    pub r#ref: String,
    pub label: String,
    pub appearance: Option<String>,
    #[serde(rename = "clipboardText")]
    pub clipboard_text: String,
}


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
pub type DraftReference = Omit<Occurrence, String>;


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DraftQuote {
    pub offset: f64,
    pub length: f64,
    pub text: String,
    pub summary: Option<QuoteSummary>,
}


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DraftCommand {
    pub token: String,
}


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DraftSnapshot {
    pub text: String,
    pub references: Vec<DraftReference>,
    pub command: Option<DraftCommand>,
    pub quotes: Option<Vec<DraftQuote>>,
}


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
pub type DraftInput = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ArbitrateKey {
    #[serde(rename = "up")]
    Up,
    #[serde(rename = "down")]
    Down,
    #[serde(rename = "enter")]
    Enter,
    #[serde(rename = "escape")]
    Escape,
    #[serde(rename = "tab")]
    Tab,
    #[serde(rename = "tabBack")]
    TabBack,
}


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ArbitrateOutcome {
    #[serde(rename = "consumed")]
    Consumed,
    #[serde(rename = "pick-highlighted")]
    PickHighlighted,
    #[serde(rename = "pass")]
    Pass,
}


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerKeyboard {
    pub snapshot: InputState,
    pub editor: LexicalEditor,
}

// omitted interface member MethodSignature submit
// omitted interface member MethodSignature steerQueue
// omitted interface member MethodSignature paste
// omitted interface member MethodSignature caretSpan
// omitted interface member MethodSignature arbitrate
// omitted interface member MethodSignature space
// omitted interface member MethodSignature dismissPopup
// omitted interface member MethodSignature recallHistory
// omitted interface member MethodSignature bindFilePicker


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EditSelection {
    pub start: f64,
    pub end: f64,
}


// source: packages/client/ui-conversation/src/client/contract/draft-editor.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Occurrence {
    #[serde(rename = "occurrenceId")]
    pub occurrence_id: f64,
    pub source: String,
    pub r#ref: String,
    pub offset: f64,
    pub length: f64,
    pub label: String,
    pub appearance: Option<serde_json::Value>,
    #[serde(rename = "clipboardText")]
    pub clipboard_text: String,
    pub invalid: Option<bool>,
}


// source: packages/client/ui-conversation/src/client/contract/groups.ts
pub type NodeKey = String;


// source: packages/client/ui-conversation/src/client/contract/groups.ts
pub type GroupKey = String;


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct NodeReference {
    pub kind: String,
    pub key: NodeKey,
    #[serde(rename = "groupPart")]
    pub group_part: Option<String>,
}


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GroupReference {
    pub kind: String,
    pub key: GroupKey,
}


// source: packages/client/ui-conversation/src/client/contract/groups.ts
pub type RenderEntry = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GroupSnapshot<Data> {
    pub key: GroupKey,
    pub data: Data,
    pub members: Vec<NodeReference>,
}


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GroupUpdate<Data> {
    pub entries: Option<Vec<RenderEntry>>,
    pub groups: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct NodeChange<Node> {
    pub previous: Option<Node>,
    pub current: Node,
}


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GroupNodePosition {
    pub turn: Option<f64>,
    pub previous: Option<NodeKey>,
    pub next: Option<NodeKey>,
}


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GroupInputNodes<Node> {
    pub order: Vec<NodeKey>,
    #[serde(rename = "readNode")]
    pub read_node: Option<serde_json::Value>,
    #[serde(rename = "readTurn")]
    pub read_turn: Vec<serde_json::Value>,
    #[serde(rename = "readPosition")]
    pub read_position: Option<serde_json::Value>,
    pub timeline: ConversationTimelineSnapshot,
}


// source: packages/client/ui-conversation/src/client/contract/groups.ts
pub type ConversationGroupInput<Node> = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationGroupContext<State> {
    pub state: State,
}


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationGroupDefinition<Node, State, Data> {
    pub kind: String,
    pub target: String,
}

// omitted interface member MethodSignature create
// omitted interface member MethodSignature update
// omitted interface member MethodSignature buildGroups


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationGroupDataMap {

}


// source: packages/client/ui-conversation/src/client/contract/groups.ts
pub type ConversationGroupData<Target> = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationGroupedView<Data> {
    pub entries: Vec<RenderEntry>,
}

// omitted interface member MethodSignature groupSource


// source: packages/client/ui-conversation/src/client/contract/input.ts
pub type SubmitAttachment = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DraftAttachmentSerializationResult {
    pub attachments: Vec<SubmitAttachment>,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubmitOutcome {
    pub kind: String,
    pub text: Option<String>,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandClaim {
    pub name: String,
    pub token: String,
    pub hint: Option<String>,
    pub attachments: Option<bool>,
}

// omitted interface member MethodSignature submit


// source: packages/client/ui-conversation/src/client/contract/input.ts
pub type PickOutcome = Option<serde_json::Value>;


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BeginCommandRequest {
    pub claim: CommandClaim,
    pub span: TokenSpan,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InsertReferenceRequest {
    pub reference: ReferenceInsert,
    pub span: TokenSpan,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConsumeTokenRequest {
    pub guard: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InsertTextRequest {
    pub text: String,
    pub span: TokenSpan,
    pub r#continue: Option<bool>,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputTriggerHit {
    pub trigger: String,
    pub query: String,
    pub quoted: bool,
    pub position: String,
    pub span: TokenSpan,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputTriggerController {
    pub launcher: ObservableSnapshot<Option<String>>,
    pub lexicon: ObservableSnapshot<std::collections::HashMap<String, Vec<String>>>,
}

// omitted interface member MethodSignature track
// omitted interface member MethodSignature arbitrate
// omitted interface member MethodSignature onSpace
// omitted interface member MethodSignature serializeReference
// omitted interface member MethodSignature adjudicate
// omitted interface member MethodSignature resolveClaim
// omitted interface member MethodSignature openReference
// omitted interface member MethodSignature toggleSource


// source: packages/client/ui-conversation/src/client/contract/input.ts
pub type DraftAttachmentId = String;


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputTarget {

}

// omitted interface member MethodSignature beginCommand
// omitted interface member MethodSignature insertReference


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionInput {
    pub state: SnapshotStore<InputState>,
}

// omitted interface member MethodSignature insertQuote
// omitted interface member MethodSignature setDraft
// omitted interface member MethodSignature addAttachments
// omitted interface member MethodSignature addReferences
// omitted interface member MethodSignature canInsertReferences
// omitted interface member MethodSignature removeAttachment
// omitted interface member MethodSignature pruneAttachments
// omitted interface member MethodSignature submit
// omitted interface member MethodSignature notify
// omitted interface member MethodSignature focus


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionInputResolver {

}

// omitted interface member MethodSignature for
// omitted interface member MethodSignature requestDraftInitialization


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DraftInitializationOptions {
    pub prompt: Option<String>,
    #[serde(rename = "clearPreviousDraft")]
    pub clear_previous_draft: Option<bool>,
    #[serde(rename = "whenDraftExists")]
    pub when_draft_exists: Option<String>,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum DraftInitializationResult {
    #[serde(rename = "applied")]
    Applied,
    #[serde(rename = "preserved")]
    Preserved,
    #[serde(rename = "blocked")]
    Blocked,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputActions {

}

// omitted interface member MethodSignature insertQuote
// omitted interface member MethodSignature captureInsertion
// omitted interface member MethodSignature insertText
// omitted interface member MethodSignature setDraft
// omitted interface member MethodSignature persistDraft
// omitted interface member MethodSignature addAttachments
// omitted interface member MethodSignature removeAttachment
// omitted interface member MethodSignature pruneAttachments
// omitted interface member MethodSignature submit


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputNotice {
    pub level: String,
    pub text: String,
    pub seq: f64,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
pub type ConsumeTokenGuard = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputState {
    pub draft: String,
    #[serde(rename = "attachmentIds")]
    pub attachment_ids: Vec<DraftAttachmentId>,
    #[serde(rename = "draftRev")]
    pub draft_rev: f64,
    pub phase: String,
    pub claim: Option<serde_json::Value>,
    pub occurrences: Vec<Occurrence>,
    pub queue: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubmitAttempt {
    pub seq: f64,
    pub signal: AbortSignal,
    #[serde(rename = "draftSnapshot")]
    pub draft_snapshot: String,
    pub occurrences: Vec<Occurrence>,
    pub quotes: Vec<DraftQuote>,
    #[serde(rename = "attachmentIds")]
    pub attachment_ids: Vec<DraftAttachmentId>,
    pub mode: InputSubmitMode,
    pub submission: Option<MessageSubmission>,
}


// source: packages/client/ui-conversation/src/client/contract/input.ts
pub type InputEvent = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/input.ts
pub type InputEffect = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantRequestConfig {
    pub provider: String,
    pub model: String,
    pub purpose: Option<String>,
    pub thinking: Option<String>,
    #[serde(rename = "reasoningEffort")]
    pub reasoning_effort: Option<String>,
    pub temperature: Option<f64>,
    #[serde(rename = "maxTokens")]
    pub max_tokens: Option<f64>,
    pub stop: Option<Vec<String>>,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantProviderMetadataView {
    pub provider: String,
    pub model: String,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
pub type AssistantBlock = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserMessageNode {
    pub kind: String,
    #[serde(rename = "messageId")]
    pub message_id: Option<MessageId>,
    pub seq: f64,
    pub time: f64,
    pub content: Vec<ContentBlock>,
    pub source: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantTiming {
    #[serde(rename = "stepStartTime")]
    pub step_start_time: Option<f64>,
    #[serde(rename = "firstTokenTime")]
    pub first_token_time: Option<f64>,
    #[serde(rename = "completedTime")]
    pub completed_time: f64,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantMessageNode {
    pub kind: String,
    pub seq: f64,
    #[serde(rename = "messageId")]
    pub message_id: Option<MessageId>,
    pub time: f64,
    pub turn: f64,
    pub step: f64,
    pub blocks: Vec<AssistantBlock>,
    pub usage: Option<serde_json::Value>,
    #[serde(rename = "providerMetadata")]
    pub provider_metadata: Option<AssistantProviderMetadataView>,
    #[serde(rename = "requestConfig")]
    pub request_config: Option<AssistantRequestConfig>,
    pub timing: Option<AssistantTiming>,
    pub interrupted: Option<bool>,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SteeringMessageNode {
    pub kind: String,
    #[serde(rename = "messageId")]
    pub message_id: MessageId,
    pub seq: f64,
    pub time: f64,
    pub content: Vec<ContentBlock>,
    pub source: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextMessageNode {
    pub kind: String,
    pub seq: f64,
    pub time: f64,
    pub content: Vec<ContentBlock>,
    pub source: serde_json::Value,
    pub producer: ContextProducerView,
    pub form: Option<KnownContextForm>,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
pub type ModelRetryNode = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnErrorNode {
    pub kind: String,
    pub seq: f64,
    pub time: f64,
    pub turn: f64,
    pub step: f64,
    pub message: String,
    pub code: Option<String>,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnMaxTokensNode {
    pub kind: String,
    pub seq: f64,
    pub time: f64,
    pub turn: f64,
    pub step: f64,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolResultNode {
    pub kind: String,
    pub seq: f64,
    pub time: f64,
    #[serde(rename = "callId")]
    pub call_id: String,
    #[serde(rename = "parentCallId")]
    pub parent_call_id: Option<String>,
    pub name: String,
    pub args: ToolArgs,
    pub call: Option<serde_json::Value>,
    #[serde(rename = "callTime")]
    pub call_time: Option<f64>,
    pub content: Vec<ContentBlock>,
    #[serde(rename = "isError")]
    pub is_error: bool,
    pub error: Option<serde_json::Value>,
    pub meta: Option<serde_json::Value>,
    #[serde(rename = "subCalls")]
    pub sub_calls: Vec<ToolCallBlock>,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CompactionSummaryNode {
    pub kind: String,
    pub seq: f64,
    pub time: f64,
    #[serde(rename = "summaryEventSeq")]
    pub summary_event_seq: Option<f64>,
    #[serde(rename = "shadowedItemCount")]
    pub shadowed_item_count: Option<f64>,
    #[serde(rename = "shadowedTokenCount")]
    pub shadowed_token_count: Option<f64>,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UnknownSurfaceNode {
    pub kind: String,
    pub seq: f64,
    pub time: f64,
    pub r#type: String,
    pub data: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandNode {
    pub kind: String,
    pub seq: f64,
    pub time: f64,
    #[serde(rename = "commandId")]
    pub command_id: CommandId,
    pub name: Option<String>,
    pub args: Option<String>,
    pub outcome: Option<serde_json::Value>,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
pub type ConversationNode = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolCallHead {
    #[serde(rename = "callId")]
    pub call_id: String,
    #[serde(rename = "parentCallId")]
    pub parent_call_id: Option<String>,
    pub name: String,
    pub turn: f64,
    pub step: f64,
    pub time: f64,
    #[serde(rename = "subCalls")]
    pub sub_calls: Vec<ToolCallBlock>,
    pub args: ToolArgs,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
pub type ToolArgs = PartialArguments;


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PreparingToolCall {
    pub phase: String,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StartedToolCall {
    pub phase: String,
    #[serde(rename = "argsRaw")]
    pub args_raw: String,
}


// source: packages/client/ui-conversation/src/client/contract/records.ts
pub type RunningToolCall = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/records.ts
pub type ToolCallBlock = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/records.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PartialAssistant {
    pub turn: f64,
    pub step: f64,
    pub blocks: Vec<AssistantBlock>,
}


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationPromptSnapshot {
    pub config: AssistantRequestConfig,
    pub system: String,
    pub tools: Vec<ToolSchema>,
}


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SystemPromptNode {
    pub seq: f64,
    pub time: f64,
    pub turn: f64,
    pub step: f64,
    pub text: String,
    pub update: bool,
}


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RequestPromptChange {
    pub seq: f64,
    pub time: f64,
    pub kind: String,
    pub previous: Option<ConversationPromptSnapshot>,
}


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RequestPromptInspection {
    pub prompt: ConversationPromptSnapshot,
    pub change: Option<RequestPromptChange>,
}


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
pub type RequestPromptInspector = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RequestViewBase {
    #[serde(rename = "startSeq")]
    pub start_seq: f64,
    #[serde(rename = "startedAt")]
    pub started_at: f64,
    #[serde(rename = "completedAt")]
    pub completed_at: Option<f64>,
    pub status: String,
    pub error: Option<String>,
    #[serde(rename = "errorCode")]
    pub error_code: Option<String>,
    #[serde(rename = "providerMetadata")]
    pub provider_metadata: Option<AssistantProviderMetadataView>,
    #[serde(rename = "requestConfig")]
    pub request_config: Option<AssistantRequestConfig>,
    pub usage: Option<serde_json::Value>,
    #[serde(rename = "resultSeq")]
    pub result_seq: Option<f64>,
}


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantRequestView {
    pub purpose: String,
    pub turn: f64,
    pub step: f64,
    pub prompt: Option<ConversationPromptSnapshot>,
    #[serde(rename = "promptChange")]
    pub prompt_change: Option<RequestPromptChange>,
    pub retry: Option<f64>,
    #[serde(rename = "maxRetries")]
    pub max_retries: Option<f64>,
    #[serde(rename = "retryDelayMs")]
    pub retry_delay_ms: Option<f64>,
}


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CompactionRequestView {
    pub purpose: String,
    pub turn: Option<f64>,
    pub step: f64,
    #[serde(rename = "replacementSeq")]
    pub replacement_seq: Option<f64>,
    pub summary: Option<Vec<ContentBlock>>,
    #[serde(rename = "rawOutput")]
    pub raw_output: Option<Vec<ContentBlock>>,
}


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
pub type RequestView = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RequestInspectionSnapshot {
    pub requests: Vec<RequestView>,
    #[serde(rename = "callSchemas")]
    pub call_schemas: std::collections::HashMap<String, ToolSchema>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ComposerAttachment = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerImageAttachment {
    pub kind: String,
    pub id: DraftAttachmentId,
    pub file: File,
    #[serde(rename = "previewUrl")]
    pub preview_url: String,
    pub width: Option<f64>,
    pub height: Option<f64>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerFileAttachment {
    pub kind: String,
    pub id: DraftAttachmentId,
    pub file: File,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type DraftFileUpload = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type DraftFileUploads = Readonly<std::collections::HashMap<String, DraftFileUpload>>;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerAttachmentsOwnerProps {
    pub attachments: Vec<ComposerAttachment>,
    #[serde(rename = "canAcceptDrop")]
    pub can_accept_drop: bool,
    #[serde(rename = "onAddFiles")]
    pub on_add_files: serde_json::Value,
    #[serde(rename = "onRemoveAttachment")]
    pub on_remove_attachment: serde_json::Value,
    pub uploads: DraftFileUploads,
    #[serde(rename = "onRetryFile")]
    pub on_retry_file: serde_json::Value,
    #[serde(rename = "uploadFailureText")]
    pub upload_failure_text: serde_json::Value,
    #[serde(rename = "dropLimits")]
    pub drop_limits: Option<serde_json::Value>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type MessageImageSource = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type MessageImageLoader = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MessageImagesOwnerProps {
    pub images: Vec<MessageImageSource>,
    #[serde(rename = "loadImage")]
    pub load_image: MessageImageLoader,
    pub align: String,
    pub compact: Option<bool>,
    pub thumbnail: Option<bool>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MessageImageLabels {
    pub image: String,
    pub open: String,
    #[serde(rename = "openNamed")]
    pub open_named: serde_json::Value,
    pub loading: String,
    #[serde(rename = "loadFailed")]
    pub load_failed: String,
    pub lightbox: ImageLightboxLabels,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MessageImagesContentInput {
    pub labels: Option<MessageImageLabels>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserTextInput {
    pub interactive: Option<bool>,
    pub ellipsis: Option<bool>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserTextInjected {
    pub hooks: serde_json::Value,
    #[serde(rename = "createUserTextEvaluator")]
    pub create_user_text_evaluator: serde_json::Value,
    #[serde(rename = "reportTransformFailure")]
    pub report_transform_failure: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserTextNodeOwnerProps {
    pub raw: String,
    pub interactive: bool,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type UserTextNodeProps<Id> = PropsRuntime<String, Id>;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type UseConversation = SnapshotSelectorHook<ConversationSnapshot>;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type UseConversationViews = SnapshotSelectorHook<Vec<ViewTab>>;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HeroAgentPresetOwnerProps {
    pub children: Option<Never>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationHeaderActionOwnerProps {
    pub children: Option<Never>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationHeaderCornerOwnerProps {
    pub children: Option<Never>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationHeaderLeadingOwnerProps {
    pub children: Option<Never>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationHeaderLineageOwnerProps {
    #[serde(rename = "lineageSessionId")]
    pub lineage_session_id: SessionId,
    #[serde(rename = "displayTitle")]
    pub display_title: String,
    #[serde(rename = "openTitle")]
    pub open_title: Option<serde_json::Value>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputZone {
    pub session: SessionSnapshot,
    pub input: InputState,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConvViewOwnerProps {
    #[serde(rename = "inspectCall")]
    pub inspect_call: Option<serde_json::Value>,
    #[serde(rename = "viewRequest")]
    pub view_request: Option<serde_json::Value>,
    #[serde(rename = "openView")]
    pub open_view: serde_json::Value,
    #[serde(rename = "completeViewRequest")]
    pub complete_view_request: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ConvViewProps = PropsRuntime<String>;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type WorkspaceSessionAdopter = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type WorkspaceSelectedHandler = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationShellInjected {
    #[serde(rename = "openWorkspace")]
    pub open_workspace: WorkspaceSelectedHandler,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationInjected {
    #[serde(rename = "moveDraft")]
    pub move_draft: WorkspaceSessionAdopter,
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationSessionInjected {
    pub hooks: serde_json::Value,
    #[serde(rename = "bindDraftPersistence")]
    pub bind_draft_persistence: serde_json::Value,
    #[serde(rename = "openView")]
    pub open_view: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationViewActionEntry {
    pub id: String,
    pub label: String,
    pub pinned: bool,
    pub active: Option<bool>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationViewActionsOwnerProps {
    pub entries: Vec<ConversationViewActionEntry>,
    #[serde(rename = "onOpen")]
    pub on_open: serde_json::Value,
    #[serde(rename = "onPinnedChange")]
    pub on_pinned_change: serde_json::Value,
    #[serde(rename = "onDismiss")]
    pub on_dismiss: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationSessionHeaderInjected {
    pub hooks: serde_json::Value,
    #[serde(rename = "setPinned")]
    pub set_pinned: serde_json::Value,
    pub open: serde_json::Value,
    #[serde(rename = "selectView")]
    pub select_view: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerBarOwnerProps {
    pub variant: String,
    pub occurrence: serde_json::Value,
    pub blocked: Option<serde_json::Value>,
    pub disabled: Option<bool>,
    #[serde(rename = "workspacePickerOpen")]
    pub workspace_picker_open: Option<bool>,
    #[serde(rename = "onRequestWorkspace")]
    pub on_request_workspace: Option<serde_json::Value>,
    pub placeholder: Option<String>,
    pub accessory: Option<ReactNode>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerFileIntakeTarget {
    pub card: HTMLElement,
    pub occurrence: serde_json::Value,
    pub accepts: serde_json::Value,
    pub add: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ComposerFileIntake = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerBarInjected {
    #[serde(rename = "registerFileIntake")]
    pub register_file_intake: ComposerFileIntake,
    pub keyboard: Option<ComposerKeyboard>,
    #[serde(rename = "addFiles")]
    pub add_files: Option<Option<serde_json::Value>>,
    #[serde(rename = "removeAttachment")]
    pub remove_attachment: Option<serde_json::Value>,
    #[serde(rename = "resolveDraftAttachments")]
    pub resolve_draft_attachments: Option<Vec<serde_json::Value>>,
    #[serde(rename = "retryFileUpload")]
    pub retry_file_upload: Option<serde_json::Value>,
    #[serde(rename = "toggleCommandMenu")]
    pub toggle_command_menu: Option<serde_json::Value>,
    pub stop: Option<serde_json::Value>,
    pub retry: Option<serde_json::Value>,
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputControlOwnerProps {
    pub locked: bool,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputActivityOwnerProps {
    #[serde(rename = "onActiveChange")]
    pub on_active_change: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ComposerBarProps<K> = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputPlaceholderOwnerProps {
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerChainProps {
    #[serde(rename = "sessionId")]
    pub session_id: Option<SessionId>,
    pub session: Option<SessionSnapshot>,
    #[serde(rename = "pendingInteraction")]
    pub pending_interaction: Option<SessionPendingInteraction>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HeroFrameOwnerProps {
    pub hero: bool,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HeroBrandMarkOwnerProps {
    pub size: f64,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ConversationSlotProps = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationContentInputProps {
    pub variant: String,
    pub phase: String,
    pub hero: bool,
    #[serde(rename = "onWorkspaceSelected")]
    pub on_workspace_selected: WorkspaceSelectedHandler,
    pub headline: Option<String>,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationWidthControlsInputProps {
    pub container: Option<HTMLDivElement>,
    pub phase: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ConversationContentProps = FactoryComponentPropsOf<String>;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ConversationStore = ReturnType<serde_json::Value>;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ConversationViewsProps = FactoryLocalComponentPropsOf<String, String>;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ConversationWidthControlsProps = FactoryLocalComponentPropsOf<String, String>;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ConversationSessionSlotProps = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ConversationHeaderProps = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ConversationSessionHeaderSlotProps = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
pub type ComposerAttachmentsProps = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EmptyWorkspaceOwnerProps {
    pub open: bool,
    #[serde(rename = "anchorRef")]
    pub anchor_ref: Option<RefObject<HTMLElement>>,
    #[serde(rename = "selectedId")]
    pub selected_id: Option<WorkspaceId>,
    #[serde(rename = "onPick")]
    pub on_pick: serde_json::Value,
    #[serde(rename = "onClose")]
    pub on_close: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/snapshot.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationSnapshot {
    pub views: ConversationViewSnapshotStore,
    #[serde(rename = "activeTargets")]
    pub active_targets: ReadonlySet<String>,
}


// source: packages/client/ui-conversation/src/client/contract/snapshot.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ConversationPhase {
    #[serde(rename = "blank")]
    Blank,
    #[serde(rename = "engaging")]
    Engaging,
    #[serde(rename = "active")]
    Active,
}


// source: packages/client/ui-conversation/src/client/contract/system-prompt.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PositionedSystem {
    pub position: f64,
    pub node: SystemPromptNode,
}


// source: packages/client/ui-conversation/src/client/contract/system-prompt.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SystemPromptState {
    #[serde(rename = "firstSeq")]
    pub first_seq: f64,
    pub uncertain: bool,
    pub nodes: Vec<PositionedSystem>,
    pub replacements: std::collections::HashMap<f64, f64>,
    pub effective: Option<SystemPromptNode>,
    pub introduced: Option<SystemPromptNode>,
}


// source: packages/client/ui-conversation/src/client/contract/system-prompt.ts
pub type SystemPromptInspector = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/text-interaction.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TextInteractionTrigger {
    #[serde(rename = "selection")]
    Selection,
    #[serde(rename = "contextmenu")]
    Contextmenu,
}


// source: packages/client/ui-conversation/src/client/contract/text-interaction.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TextInteractionGesture {
    pub trigger: TextInteractionTrigger,
    #[serde(rename = "hasSelection")]
    pub has_selection: bool,
    #[serde(rename = "readText")]
    pub read_text: Option<serde_json::Value>,
    #[serde(rename = "preventDefault")]
    pub prevent_default: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/text-interaction.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TextInteractionRequest {
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    pub open: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/text-interaction.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TextInteractionDefinition {
    pub id: String,
    #[serde(rename = "onInteraction")]
    pub on_interaction: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/text-interaction.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TextInteractionSurface {
    pub trigger: TextInteractionTrigger,
    pub dismiss: serde_json::Value,
    #[serde(rename = "readText")]
    pub read_text: Option<serde_json::Value>,
    #[serde(rename = "clearSelection")]
    pub clear_selection: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/contract/user-text.ts
pub type UserTextId = Extract<serde_json::Value, String>;


// source: packages/client/ui-conversation/src/client/contract/user-text.ts
pub type JsonPayload<T> = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/user-text.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserTextDocumentInput {
    pub text: String,
    pub facts: Readonly<Partial<UserTextFacts>>,
}


// source: packages/client/ui-conversation/src/client/contract/user-text.ts
pub type UserTextNode<K> = serde_json::Value;


// source: packages/client/ui-conversation/src/client/contract/user-text.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserTextTransformContext {

}

// omitted interface member MethodSignature read


// source: packages/client/ui-conversation/src/client/contract/user-text.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserTextRule<Id> {
    pub id: Id,
    pub order: f64,
}

// omitted interface member MethodSignature match


// source: packages/client/ui-conversation/src/client/contract/user-text.ts
pub type UserTextEvaluator = Vec<serde_json::Value>;


// source: packages/client/ui-conversation/src/client/contract/views.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ViewTab {
    pub id: String,
    pub label: String,
}


// source: packages/client/ui-conversation/src/client/contract/views.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationViewRequest {
    pub view: String,
    pub focus: String,
}


// source: packages/client/ui-conversation/src/client/contract/views.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationStoreState {
    pub draft: DraftInput,
    pub view: Option<String>,
    #[serde(rename = "viewRequest")]
    pub view_request: Option<ConversationViewRequest>,
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Dependency {
    pub kind: String,
    pub key: Option<String>,
    pub revision: Option<f64>,
    #[serde(rename = "windowGap")]
    pub window_gap: bool,
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InternalContext {
    pub key: String,
    pub kind: String,
    pub id: String,
    pub definition: ConversationNodeDefinition,
    #[serde(rename = "startSeq")]
    pub start_seq: Option<f64>,
    pub start: Option<ConversationStartMatch>,
    pub matches: Vec<ConversationMatch>,
    pub state: serde_json::Value,
    pub revision: f64,
    pub current: std::collections::HashMap<String, Option<ConversationViewNode>>,
    #[serde(rename = "locationData")]
    pub location_data: std::collections::HashMap<ConversationLocationDataScope, Option<ConversationLocationData>>,
    pub dependencies: std::collections::HashMap<String, Dependency>,
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingMatch {
    pub definition: ConversationNodeDefinition,
    pub id: String,
    pub r#match: ConversationMatch,
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ViewState {
    pub target: String,
    pub definition: ConversationViewDefinition,
    #[serde(rename = "groupDefinition")]
    pub group_definition: Option<ConversationGroupDefinition>,
    #[serde(rename = "isActive")]
    pub is_active: Option<serde_json::Value>,
    pub builder: Option<ConversationViewBuilder>,
    pub snapshot: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GroupState {
    pub definition: ConversationGroupDefinition,
    pub state: serde_json::Value,
    pub store: ConversationGroupStore<serde_json::Value>,
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
#[derive(Clone, Debug, Default)]
pub struct ConversationUpdateError {
    pub rebuilt: bool,
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationEventDefinitions {

}

// omitted interface member MethodSignature entries
// omitted interface member MethodSignature fallbackEntry


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationViewDefinitions {

}

// omitted interface member MethodSignature entries


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationGroupDefinitions {

}

// omitted interface member MethodSignature entries
// omitted interface member MethodSignature forTarget


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
#[derive(Clone, Debug, Default)]
pub struct ConversationNodeAssembler {
    pub contexts: serde_json::Value,
    pub contexts_by_kind: serde_json::Value,
    pub contexts_by_seq: serde_json::Value,
    pub contexts_by_target: serde_json::Value,
    pub inputs: serde_json::Value,
    pub location_index: serde_json::Value,
    pub dirty: serde_json::Value,
    pub dirty_by_target: serde_json::Value,
    pub revised: serde_json::Value,
    pub dependents: serde_json::Value,
    pub views: serde_json::Value,
    pub groups: serde_json::Value,
    pub pending_group_stores: serde_json::Value,
    pub active_targets: serde_json::Value,
    pub matched_definitions: Vec<ConversationNodeDefinition>,
    pub matched_results: Vec<ConversationMatchResult>,
    pub has_more: serde_json::Value,
    pub rebuild_pending: serde_json::Value,
    pub replace_pending: serde_json::Value,
    pub timeline_dirty: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/assembly.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationBinding {
    pub snapshot: ObservableSnapshot<ConversationSnapshot>,
    #[serde(rename = "openTurn")]
    pub open_turn: ObservableSnapshot<Option<f64>>,
}

// omitted interface member MethodSignature activate
// omitted interface member MethodSignature target


// source: packages/client/ui-conversation/src/client/conversation/assembly.ts
#[derive(Clone, Debug, Default)]
pub struct BoundConversation {
    pub snapshot: SnapshotStore<ConversationSnapshot>,
    pub open_turn: SnapshotStore<Option<f64>>,
    pub view_store: ConversationViewSnapshotStore,
    pub target_sources: serde_json::Value,
    pub revision: serde_json::Value,
    pub frame: Option<f64>,
    pub following: serde_json::Value,
    pub folded: serde_json::Value,
    pub dispose_feed: serde_json::Value,
    pub dispose_retained: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/assembly.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BindingRecord {
    pub source: SessionBinding,
    pub binding: BoundConversation,
    #[serde(rename = "disposeScope")]
    pub dispose_scope: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/assembly.ts
#[derive(Clone, Debug, Default)]
pub struct UiConversation {
    pub events: ConversationEventRegistry,
    pub views: ConversationViewRegistry,
    pub groups: ConversationGroupRegistry,
    pub user_text: UserTextRegistry,
    pub interactions: ConversationInteractionRegistry,
    pub bindings: serde_json::Value,
    pub images: HistoricalImageCache,
}


// source: packages/client/ui-conversation/src/client/conversation/definition-registry.ts
#[derive(Clone, Debug, Default)]
pub struct ConversationDefinitionRegistry<Definition> {
    pub definitions: serde_json::Value,
    pub listeners: serde_json::Value,
    pub cached: Vec<Definition>,
}


// source: packages/client/ui-conversation/src/client/conversation/event-registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationEventRoute {
    pub definition: ConversationNodeDefinition,
    pub r#match: ConversationMatchHandler,
}


// source: packages/client/ui-conversation/src/client/conversation/event-registry.ts
#[derive(Clone, Debug, Default)]
pub struct ConversationEventRegistry {
    pub fallback: Option<ConversationNodeDefinition>,
    pub routes: serde_json::Value,
    pub unrestricted: ReadonlySet<ConversationEventRoute>,
    pub tables: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/group-registry.ts
#[derive(Clone, Debug, Default)]
pub struct ConversationGroupRegistry {

}


// source: packages/client/ui-conversation/src/client/conversation/group-store.ts
pub type Parts = std::collections::HashSet<Option<String>>;


// source: packages/client/ui-conversation/src/client/conversation/group-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GroupSource<Data> {
    pub observable: ObservableSnapshot<Option<GroupSnapshot<Data>>>,
    pub publication: SnapshotStore<Option<GroupSnapshot<Data>>>,
}


// source: packages/client/ui-conversation/src/client/conversation/group-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GroupChanges<Data> {
    pub upserts: std::collections::HashMap<GroupKey, GroupSnapshot<Data>>,
    pub removes: std::collections::HashSet<GroupKey>,
}


// source: packages/client/ui-conversation/src/client/conversation/group-store.ts
#[derive(Clone, Debug, Default)]
pub struct ConversationGroupStore<Data> {
    pub root: Vec<RenderEntry>,
    pub root_groups: serde_json::Value,
    pub groups: serde_json::Value,
    pub placements: serde_json::Value,
    pub sources: serde_json::Value,
    pub dirty: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/historical-images.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ImageUrlEntry {
    pub binding: SessionBinding,
    pub current: Option<String>,
    pub pending: String,
}


// source: packages/client/ui-conversation/src/client/conversation/historical-images.ts
#[derive(Clone, Debug, Default)]
pub struct HistoricalImageCache {
    pub entries: serde_json::Value,
    pub scope_disposers: serde_json::Value,
    pub urls: serde_json::Value,
    pub disposed: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/interaction-registry.ts
#[derive(Clone, Debug, Default)]
pub struct ConversationInteractionRegistry {
    pub ids: Vec<String>,
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct OwnedLocationData {
    pub owner: String,
    pub value: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationLocationDataChange {
    pub owner: String,
    pub previous: Option<ConversationLocationData>,
    pub next: Option<ConversationLocationData>,
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
#[derive(Clone, Debug, Default)]
pub struct MutableLocationDataSource {
    pub listeners: serde_json::Value,
    pub published: serde_json::Value,
    pub get_snapshot: serde_json::Value,
    pub subscribe: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
#[derive(Clone, Debug, Default)]
pub struct MutableLocationDataStore {
    pub entries: serde_json::Value,
    pub sources: serde_json::Value,
    pub dirty_keys: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Coordinates {
    pub turn: Option<f64>,
    pub step: Option<f64>,
    pub session: Option<bool>,
    pub location: Option<ConversationLocation>,
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StepDraft {
    pub turn: f64,
    pub step: f64,
    #[serde(rename = "firstSeq")]
    pub first_seq: f64,
    pub start: Option<SessionEvent<String>>,
    pub end: Option<SessionEvent<String>>,
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnDraft {
    pub turn: f64,
    #[serde(rename = "firstSeq")]
    pub first_seq: f64,
    pub start: Option<SessionEvent<String>>,
    pub end: Option<SessionEvent<String>>,
    pub steps: std::collections::HashMap<f64, StepDraft>,
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
#[derive(Clone, Debug, Default)]
pub struct ConversationLocationIndex {
    pub coordinates: serde_json::Value,
    pub seqs_by_turn: serde_json::Value,
    pub steps_by_turn: serde_json::Value,
    pub timeline: ConversationTimelineSnapshot,
    pub turn_data_stores: serde_json::Value,
    pub step_data_stores: serde_json::Value,
    pub dirty_data_stores: serde_json::Value,
    pub changed_turns: serde_json::Value,
    pub current_turn: Option<f64>,
    pub current_step: Option<f64>,
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub type FactKey = serde_json::Value;


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
#[derive(Clone, Debug, Default)]
pub struct UserTextTransformError {

}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Query {
    pub from: f64,
    pub node: Option<UserTextNode>,
    pub error: Option<UserTextTransformError>,
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Matcher {
    pub definition: UserTextRule,
    pub reads: std::collections::HashMap<FactKey, serde_json::Value>,
    pub queries: Vec<Query>,
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Traversal {
    pub matcher: Matcher,
    pub added: Vec<Query>,
    pub index: f64,
    pub head: Option<Query>,
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
#[derive(Clone, Debug, Default)]
pub struct UserTextDocument {
    pub text: Option<String>,
    pub rules: Option<Vec<UserTextRule>>,
    pub initial: Vec<UserTextNode>,
    pub output: Vec<UserTextNode>,
    pub matchers: serde_json::Value,
    pub complete: serde_json::Value,
    pub evaluating: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-registry.ts
#[derive(Clone, Debug, Default)]
pub struct UserTextRegistry {
    pub rules: Vec<UserTextRule>,
    pub revision: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/conversation/view-registry.ts
#[derive(Clone, Debug, Default)]
pub struct ConversationViewRegistry {

}


// source: packages/client/ui-conversation/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserTextDataMap {
    pub text: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserTextFacts {
    #[serde(rename = "collapseWhitespace")]
    pub collapse_whitespace: bool,
    #[serde(rename = "trimWhitespace")]
    pub trim_whitespace: bool,
}


// source: packages/client/ui-conversation/src/client/input/blocks.ts
#[derive(Clone, Debug, Default)]
pub struct ComposerBlockRegistry {
    pub stores: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/input/decorations.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TextRefRange {
    pub start: f64,
    pub end: f64,
    pub trigger: String,
}


// source: packages/client/ui-conversation/src/client/input/editor/CommandChip.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandChipProps {
    pub token: String,
}


// source: packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerContentEditableProps {
    pub editor: Option<LexicalEditor>,
    pub editable: bool,
}


// source: packages/client/ui-conversation/src/client/input/editor/DecoratorPortals.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DecoratorPortalsProps {
    pub editor: Option<LexicalEditor>,
}


// source: packages/client/ui-conversation/src/client/input/editor/DraftEditor.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DraftEditorProps {
    #[serde(rename = "classNames")]
    pub class_names: Readonly<std::collections::HashMap<String, String>>,
    pub editor: Option<LexicalEditor>,
    #[serde(rename = "scrollRef")]
    pub scroll_ref: RefObject<HTMLDivElement>,
    pub editable: bool,
    #[serde(rename = "editorDisabled")]
    pub editor_disabled: bool,
    pub phase: serde_json::Value,
    #[serde(rename = "placeholderText")]
    pub placeholder_text: String,
    #[serde(rename = "placeholderSessionId")]
    pub placeholder_session_id: Option<SessionId>,
    #[serde(rename = "renderSlotChain")]
    pub render_slot_chain: serde_json::Value,
    #[serde(rename = "ariaLabel")]
    pub aria_label: String,
    #[serde(rename = "workspaceTrigger")]
    pub workspace_trigger: bool,
    #[serde(rename = "workspacePickerOpen")]
    pub workspace_picker_open: bool,
    #[serde(rename = "onWorkspaceKeyDown")]
    pub on_workspace_key_down: KeyboardEventHandler<HTMLDivElement>,
    pub hint: Option<String>,
    #[serde(rename = "showPlaceholder")]
    pub show_placeholder: bool,
}


// source: packages/client/ui-conversation/src/client/input/editor/QuoteNode.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuoteNodeLabels {
    pub remove: String,
}


// source: packages/client/ui-conversation/src/client/input/editor/QuoteNode.tsx
pub type SerializedQuoteNode = Spread<serde_json::Value, SerializedLexicalNode>;


// source: packages/client/ui-conversation/src/client/input/editor/QuoteNode.tsx
#[derive(Clone, Debug, Default)]
pub struct QuoteNode {
    pub text: String,
    pub summary: Option<QuoteSummary>,
    pub labels: QuoteNodeLabels,
}


// source: packages/client/ui-conversation/src/client/input/editor/ReferenceChip.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReferenceChipProps {
    pub label: String,
    pub appearance: Option<ReferenceIconKind>,
    pub invalid: bool,
}


// source: packages/client/ui-conversation/src/client/input/editor/chip-node.tsx
pub type SerializedReferenceChipNode = Spread<serde_json::Value, SerializedLexicalNode>;


// source: packages/client/ui-conversation/src/client/input/editor/chip-node.tsx
#[derive(Clone, Debug, Default)]
pub struct ReferenceChipNode {
    pub source: String,
    pub r#ref: String,
    pub label: String,
    pub appearance: serde_json::Value,
    pub clipboard_text: String,
    pub invalid: bool,
}


// source: packages/client/ui-conversation/src/client/input/editor/command-chip-node.tsx
pub type SerializedCommandChipNode = Spread<serde_json::Value, SerializedLexicalNode>;


// source: packages/client/ui-conversation/src/client/input/editor/command-chip-node.tsx
#[derive(Clone, Debug, Default)]
pub struct CommandChipNode {
    pub claim: CommandClaim,
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerKeymapHandlers {

}

// omitted interface member MethodSignature arbitrate
// omitted interface member MethodSignature space
// omitted interface member MethodSignature dismissPopup
// omitted interface member MethodSignature recallHistory
// omitted interface member MethodSignature canSubmit
// omitted interface member MethodSignature submit
// omitted interface member MethodSignature intakeFiles
// omitted interface member MethodSignature pasteText


// source: packages/client/ui-conversation/src/client/input/editor/projection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerSegment {
    pub kind: String,
    pub node: Option<LexicalNode>,
    #[serde(rename = "detectStart")]
    pub detect_start: f64,
    #[serde(rename = "detectLength")]
    pub detect_length: f64,
    #[serde(rename = "clipboardStart")]
    pub clipboard_start: f64,
    #[serde(rename = "clipboardLength")]
    pub clipboard_length: f64,
    #[serde(rename = "gapBetween")]
    pub gap_between: Option<serde_json::Value>,
}


// source: packages/client/ui-conversation/src/client/input/editor/projection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerLayout {
    pub segments: Vec<ComposerSegment>,
    #[serde(rename = "detectLength")]
    pub detect_length: f64,
    #[serde(rename = "detectText")]
    pub detect_text: String,
    #[serde(rename = "clipboardText")]
    pub clipboard_text: String,
    #[serde(rename = "byKey")]
    pub by_key: std::collections::HashMap<NodeKey, ComposerSegment>,
    pub children: std::collections::HashMap<NodeKey, Vec<NodeKey>>,
    pub bounds: std::collections::HashMap<NodeKey, serde_json::Value>,
}


// source: packages/client/ui-conversation/src/client/input/editor/projection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EditorProjection {
    #[serde(rename = "detectText")]
    pub detect_text: String,
    #[serde(rename = "clipboardText")]
    pub clipboard_text: String,
    pub occurrences: Vec<Occurrence>,
    pub quotes: Vec<DraftQuote>,
    pub selection: Option<serde_json::Value>,
    pub caret: Option<f64>,
    pub command: Option<CommandClaim>,
}


// source: packages/client/ui-conversation/src/client/input/editor/runtime.ts
pub type Lexicon = std::collections::HashMap<String, Vec<String>>;


// source: packages/client/ui-conversation/src/client/input/editor/runtime.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DraftEditorRuntimeDeps {
    #[serde(rename = "onUpdate")]
    pub on_update: serde_json::Value,
    #[serde(rename = "quoteLabels")]
    pub quote_labels: serde_json::Value,
    #[serde(rename = "openReference")]
    pub open_reference: serde_json::Value,
    pub lexicon: serde_json::Value,
    #[serde(rename = "resolveLexicon")]
    pub resolve_lexicon: Option<serde_json::Value>,
}


// source: packages/client/ui-conversation/src/client/input/editor/runtime.ts
#[derive(Clone, Debug, Default)]
pub struct DraftEditorRuntime {
    pub editor: LexicalEditor,
    pub projected: EditorProjection,
    pub occurrence_ids: serde_json::Value,
    pub occurrence_seq: serde_json::Value,
    pub lexicon_off: Option<serde_json::Value>,
    pub lexicon_source: Option<ObservableSnapshot<Lexicon>>,
    pub history: HistoryState,
}


// source: packages/client/ui-conversation/src/client/input/editor/span-map.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DetectSpan {
    pub start: f64,
    pub end: f64,
}


// source: packages/client/ui-conversation/src/client/input/editor/span-map.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResolvedPoint {
    pub key: String,
    pub offset: f64,
    pub r#type: String,
}


// source: packages/client/ui-conversation/src/client/input/editor/text-ref.ts
pub type SerializedTextRefNode = SerializedTextNode;


// source: packages/client/ui-conversation/src/client/input/editor/text-ref.ts
#[derive(Clone, Debug, Default)]
pub struct TextRefNode {

}


// source: packages/client/ui-conversation/src/client/input/editor/text-ref.ts
pub type TextRefMatch = Option<serde_json::Value>;


// source: packages/client/ui-conversation/src/client/input/editor/view-binding.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DraftViewGate {
    pub locked: bool,
    #[serde(rename = "machineBusy")]
    pub machine_busy: bool,
    #[serde(rename = "canSteerQueue")]
    pub can_steer_queue: bool,
    pub running: bool,
    #[serde(rename = "steeringAvailable")]
    pub steering_available: bool,
    #[serde(rename = "busyEnter")]
    pub busy_enter: BusyEnterBehavior,
    #[serde(rename = "intakeFiles")]
    pub intake_files: serde_json::Value,
    #[serde(rename = "uploadsPending")]
    pub uploads_pending: bool,
    #[serde(rename = "uploadsHeldText")]
    pub uploads_held_text: String,
    #[serde(rename = "showToast")]
    pub show_toast: serde_json::Value,
    #[serde(rename = "canAcceptDrop")]
    pub can_accept_drop: bool,
}


// source: packages/client/ui-conversation/src/client/input/facade.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PopupDismissFace {

}

// omitted interface member MethodSignature dismiss


// source: packages/client/ui-conversation/src/client/input/facade.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionInputDeps {
    pub actx: Context,
    #[serde(rename = "submissionState")]
    pub submission_state: Option<serde_json::Value>,
    #[serde(rename = "messageSubmitted")]
    pub message_submitted: Option<serde_json::Value>,
    #[serde(rename = "inputTriggers")]
    pub input_triggers: Option<Option<serde_json::Value>>,
    pub popup: Option<Option<serde_json::Value>>,
    pub inbox: Option<ObservableSnapshot<Option<InboxState>>>,
    pub events: Option<SessionEventSource>,
    #[serde(rename = "steerQueue")]
    pub steer_queue: Option<serde_json::Value>,
    pub session: Option<serde_json::Value>,
    #[serde(rename = "composerBlock")]
    pub composer_block: Option<Option<serde_json::Value>>,
    #[serde(rename = "quoteRemoveLabel")]
    pub quote_remove_label: Option<serde_json::Value>,
    #[serde(rename = "commandAttachments")]
    pub command_attachments: serde_json::Value,
}

// omitted interface member MethodSignature defaultSink


// source: packages/client/ui-conversation/src/client/input/facade.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LoadedPrompt {
    pub text: String,
    pub newest: SessionSeq,
    pub oldest: SessionSeq,
}


// source: packages/client/ui-conversation/src/client/input/facade.ts
#[derive(Clone, Debug, Default)]
pub struct SessionInputShell {
    pub state: SnapshotStore<InputState>,
    pub notices: SnapshotStore<Option<InputNotice>>,
    pub actions: InputActions,
    pub core: serde_json::Value,
    pub draft_editor: DraftEditorRuntime,
    pub rev: serde_json::Value,
    pub unregister: serde_json::Value,
    pub notice_seq: serde_json::Value,
    pub last_published_draft: Option<DraftSnapshot>,
    pub draft_snapshot_cache: Option<serde_json::Value>,
    pub attachment_ids: Vec<DraftAttachmentId>,
    pub disposed: serde_json::Value,
    pub persist_draft: Option<serde_json::Value>,
    pub pending_command: Option<serde_json::Value>,
    pub command_restore: Option<AbortController>,
    pub file_picker: Option<serde_json::Value>,
    pub unsubscribe_inbox: Option<serde_json::Value>,
    pub recall_position: Option<serde_json::Value>,
    pub lexicon: ObservableSnapshot<std::collections::HashMap<String, Vec<String>>>,
}


// source: packages/client/ui-conversation/src/client/input/hub.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandFace {

}

// omitted interface member MethodSignature popupFor


// source: packages/client/ui-conversation/src/client/input/hub.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputTriggerServiceFace {

}

// omitted interface member MethodSignature sessionOf


// source: packages/client/ui-conversation/src/client/input/hub.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationAttachmentFace {
    pub blocks: ComposerBlocks,
}

// omitted interface member MethodSignature sendSession
// omitted interface member MethodSignature serializeDraftAttachments
// omitted interface member MethodSignature releaseDraftAttachment


// source: packages/client/ui-conversation/src/client/input/hub.ts
#[derive(Clone, Debug, Default)]
pub struct InputHub {
    pub shells: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/input/machine.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubmitSnapshot {
    pub phase: serde_json::Value,
    pub claim: Option<serde_json::Value>,
}


// source: packages/client/ui-conversation/src/client/input/machine.ts
#[derive(Clone, Debug, Default)]
pub struct SubmitMachine {
    pub phase: serde_json::Value,
    pub claim: Option<CommandClaim>,
    pub seq: serde_json::Value,
    pub inflight: Option<serde_json::Value>,
}


// source: packages/client/ui-conversation/src/client/input/prompt.ts
pub type DraftToken = serde_json::Value;


// source: packages/client/ui-conversation/src/client/input/prompt.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DraftSpan {
    pub offset: f64,
    pub length: f64,
    pub token: DraftToken,
}


// source: packages/client/ui-conversation/src/client/input/submission-policy.ts
#[derive(Clone, Debug, Default)]
pub struct ComposerSubmissionPolicy {
    pub busy_enter: SnapshotStore<BusyEnterBehavior>,
    pub unsubscribe: Option<serde_json::Value>,
    pub host: Option<ConfigForm<ConversationSettings>>,
}


// source: packages/client/ui-conversation/src/client/locales.ts
pub type ConversationKey = serde_json::Value;


// source: packages/client/ui-conversation/src/client/queue/QueueDock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QueueDockInjected {
    #[serde(rename = "updateQueue")]
    pub update_queue: serde_json::Value,
    pub notify: serde_json::Value,
    #[serde(rename = "loadImage")]
    pub load_image: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/queue/QueueDock.tsx
pub type QueueDockProps = serde_json::Value;


// source: packages/client/ui-conversation/src/client/service.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct IConversation {
    pub input: SessionInputResolver,
    pub blocks: ComposerBlocks,
}

// omitted interface member MethodSignature send
// omitted interface member MethodSignature updateQueue
// omitted interface member MethodSignature cancel
// omitted interface member MethodSignature loadOlder


// source: packages/client/ui-conversation/src/client/service.ts
#[derive(Clone, Debug, Default)]
pub struct UnsupportedImageMediaTypeError {
    pub media_type: String,
}


// source: packages/client/ui-conversation/src/client/service.ts
#[derive(Clone, Debug, Default)]
pub struct ConversationController {
    pub input: SessionInputResolver,
    pub blocks: ComposerBlocks,
    pub file_uploads: SnapshotStore<std::collections::HashMap<String, DraftFileUpload>>,
    pub draft_attachments: serde_json::Value,
    pub file_upload_operations: serde_json::Value,
    pub pending_file_uploads: serde_json::Value,
    pub file_upload_queue: Vec<serde_json::Value>,
    pub active_file_uploads: serde_json::Value,
    pub max_concurrent_file_uploads: ObservableSnapshot<Option<f64>>,
}


// source: packages/client/ui-conversation/src/client/settings/EnterBehaviorRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EnterBehaviorRowInjected {
    pub hooks: serde_json::Value,
    #[serde(rename = "setBusyEnter")]
    pub set_busy_enter: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/settings/EnterBehaviorRow.tsx
pub type EnterBehaviorRowProps = serde_json::Value;


// source: packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextMeterProps {
    #[serde(rename = "useProjection")]
    pub use_projection: UseProjection,
    pub t: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationRoot.tsx
pub type ConversationRootProps = ConversationSlotProps;


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
pub type ConversationSessionProps = ConversationSessionSlotProps;


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
pub type ConversationSessionHeaderProps = ConversationSessionHeaderSlotProps;


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
pub type ViewsMoreMenuProps = serde_json::Value;


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Breadcrumb {
    pub id: SessionId,
    #[serde(rename = "displayTitle")]
    pub display_title: String,
    pub subagent: bool,
}


// source: packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx
pub type HeroTranslate = serde_json::Value;


// source: packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HeroShellProps {
    pub t: HeroTranslate,
    #[serde(rename = "renderSlot")]
    pub render_slot: serde_json::Value,
    pub headline: Option<String>,
    pub children: Option<ReactNode>,
}


// source: packages/client/ui-conversation/src/client/skeleton/InputBar.tsx
pub type InputBarProps = ComposerBarProps<serde_json::Value>;


// source: packages/client/ui-conversation/src/client/skeleton/TodoPanel.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TodoPanelProps {
    pub todos: Vec<TodoItem>,
    pub t: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/skeleton/TodoPanel.tsx
pub type TodoDockProps = serde_json::Value;


// source: packages/client/ui-conversation/src/client/skeleton/safari.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BrowserIdentity {
    #[serde(rename = "userAgent")]
    pub user_agent: String,
    pub vendor: String,
}


// source: packages/client/ui-conversation/src/client/stop-sequence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StopTarget {
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    pub turn: f64,
    pub generation: serde_json::Value,
    pub region: Element,
    pub cancel: serde_json::Value,
}


// source: packages/client/ui-conversation/src/client/stop-sequence.ts
#[derive(Clone, Debug, Default)]
pub struct StopSequence {
    pub first: Option<serde_json::Value>,
    pub timer: Option<ReturnType<serde_json::Value>>,
}


// source: packages/client/ui-conversation/src/client/stores.ts
pub type ConversationActions = serde_json::Value;


// source: packages/client/ui-conversation/src/client/user-text/UserText.tsx
pub type UserTextOwner = serde_json::Value;


// source: packages/client/ui-conversation/src/client/view-pins.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ViewPins {
    pub unpinned: ObservableSnapshot<Vec<String>>,
    #[serde(rename = "setPinned")]
    pub set_pinned: serde_json::Value,
}


// source: packages/client/ui-conversation/src/index.ts
pub type Config = ConversationConfig;


// source: packages/client/ui-conversation/src/submission-settings.ts
pub type BusyEnterBehavior = serde_json::Value;


// source: packages/client/ui-conversation/src/submission-settings.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationSettings {
    #[serde(rename = "busyEnter")]
    pub busy_enter: BusyEnterBehavior,
}


// source: packages/client/ui-conversation/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConversationConfig {
    #[serde(rename = "busyEnter")]
    pub busy_enter: Volatile<BusyEnterBehavior>,
    #[serde(rename = "maxConcurrentFileUploads")]
    pub max_concurrent_file_uploads: Volatile<f64>,
}


// source: packages/client/ui-message-feedback/src/client/controller.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum MessageFeedbackStatus {
    #[serde(rename = "cold")]
    Cold,
    #[serde(rename = "loading")]
    Loading,
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "error")]
    Error,
}


// source: packages/client/ui-message-feedback/src/client/controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MessageFeedbackView {
    pub status: MessageFeedbackStatus,
    pub items: std::collections::HashMap<MessageId, MessageFeedbackItem>,
    pub error: Option<String>,
}


// source: packages/client/ui-message-feedback/src/client/controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MessageFeedbackActionFailure {
    pub ok: bool,
    pub error: serde_json::Value,
}


// source: packages/client/ui-message-feedback/src/client/controller.ts
pub type MessageFeedbackActionResult = serde_json::Value;


// source: packages/client/ui-message-feedback/src/client/controller.ts
#[derive(Clone, Debug, Default)]
pub struct MessageFeedbackController {
    pub view: serde_json::Value,
    pub listeners: serde_json::Value,
    pub load_promise: Option<MessageFeedbackActionResult>,
    pub operation_tail: (),
    pub disposed: serde_json::Value,
    pub get_snapshot: serde_json::Value,
    pub subscribe: serde_json::Value,
}


// source: packages/client/ui-message-feedback/src/client/dialog.ts
pub type FeedbackDialogTarget = serde_json::Value;


// source: packages/client/ui-message-feedback/src/client/dialog.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FeedbackDialogState {
    pub target: Option<FeedbackDialogTarget>,
    pub category: Option<FeedbackCategory>,
    pub text: String,
    pub submitting: bool,
    pub failure: Option<String>,
    pub toast: f64,
}


// source: packages/client/ui-message-feedback/src/client/dialog.ts
pub type FeedbackSubmit = serde_json::Value;


// source: packages/client/ui-message-feedback/src/client/dialog.ts
#[derive(Clone, Debug, Default)]
pub struct FeedbackDialogController {
    pub state: SnapshotStore<FeedbackDialogState>,
    pub generation: serde_json::Value,
    pub toast_seq: serde_json::Value,
}


// source: packages/client/ui-message-feedback/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FeedbackUi {

}

// omitted interface member MethodSignature openSession


// source: packages/client/ui-message-feedback/src/client/locales.ts
pub type MessageFeedbackKey = serde_json::Value;


// source: packages/client/ui-message-feedback/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MessageFeedbackInjected {
    pub hooks: serde_json::Value,
    pub ensure: serde_json::Value,
    pub current: Option<serde_json::Value>,
    pub retract: serde_json::Value,
    #[serde(rename = "openDialog")]
    pub open_dialog: serde_json::Value,
}


// source: packages/client/ui-message-feedback/src/client/slots.ts
pub type MessageFeedbackActionProps = serde_json::Value;


// source: packages/client/ui-message-feedback/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FeedbackDialogInjected {
    pub hooks: serde_json::Value,
    pub edit: serde_json::Value,
    pub submit: serde_json::Value,
    pub dismiss: serde_json::Value,
    #[serde(rename = "dismissFailure")]
    pub dismiss_failure: serde_json::Value,
    #[serde(rename = "dismissToast")]
    pub dismiss_toast: serde_json::Value,
}


// source: packages/client/ui-message-feedback/src/client/slots.ts
pub type FeedbackDialogProps = serde_json::Value;


// source: packages/client/ui-message-feedback/src/client/surface.ts
#[derive(Clone, Debug, Default)]
pub struct FeedbackSurface {
    pub feedback: MessageFeedbackController,
    pub dialog: FeedbackDialogController,
}


// source: packages/client/ui-renderer/src/client/app.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssemblyDeps {
    pub ctx: Context,
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub type KeyedSnapshotHook = serde_json::Value;


// source: packages/client/ui-renderer/src/client/bindings.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct KeyedHookCall {
    pub key: Option<String>,
    pub member: Option<String>,
    pub selector: Option<serde_json::Value>,
    pub equal: Option<serde_json::Value>,
}


// source: packages/client/ui-renderer/src/client/errors.ts
#[derive(Clone, Debug, Default)]
pub struct SlotAssemblyError {

}


// source: packages/client/ui-renderer/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UiRendererService {
    pub mount: serde_json::Value,
}


// source: packages/client/ui-renderer/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RootOwnerProps {
    pub children: Option<Never>,
}


// source: packages/client/ui-renderer/src/client/registry.ts
pub type EngineStoreHandle = Exclude<StoreDecl, StoreFactory>;


// source: packages/client/ui-renderer/src/client/registry.ts
pub type EngineStoreInstance = ReturnType<serde_json::Value>;


// source: packages/client/ui-renderer/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StoreAxisRecord {
    pub scope: SlotScope,
    pub refs: f64,
    pub instances: std::collections::HashMap<String, EngineStoreInstance>,
}


// source: packages/client/ui-renderer/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FactoryStoreOccurrence {
    pub handle: EngineStoreHandle,
    pub instances: std::collections::HashMap<String, EngineStoreInstance>,
    pub retainers: f64,
}


// source: packages/client/ui-renderer/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FactoryStoreAxis {
    pub occurrences: WeakMap<serde_json::Value, FactoryStoreOccurrence>,
    pub mounted: std::collections::HashMap<serde_json::Value, FactoryStoreOccurrence>,
}


// source: packages/client/ui-renderer/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ErasedRegisterOptions {
    pub name: String,
    pub children: Option<std::collections::HashMap<String, SlotSpec<SlotEntryDef>>>,
    pub store: Option<StoreDecl>,
    pub inject: Option<serde_json::Value>,
    pub key: Option<String>,
    pub id: Option<String>,
    pub order: Option<f64>,
    pub label: Option<String>,
    pub select: Option<serde_json::Value>,
    pub priority: Option<f64>,
    pub locale: Option<String>,
    pub registrant: Option<String>,
    pub module: Option<String>,
}


// source: packages/client/ui-renderer/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ErasedFactoryOptions {
    pub name: String,
    pub scope: SlotScope,
    pub children: Option<std::collections::HashMap<String, SlotSpec<SlotEntryDef>>>,
    pub store: Option<StoreDecl>,
    pub inject: Option<serde_json::Value>,
    pub locale: Option<String>,
    pub slots: Option<std::collections::HashMap<String, serde_json::Value>>,
}


// source: packages/client/ui-renderer/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ErasedCore {

}

// omitted interface member MethodSignature register


// source: packages/client/ui-renderer/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ErasedFactoryCore {

}

// omitted interface member MethodSignature registerFactory


// source: packages/client/ui-renderer/src/client/registry.ts
pub type SlotInjectionEffect = serde_json::Value;


// source: packages/client/ui-renderer/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EntryFiber {
    pub entry: Option<serde_json::Value>,
    pub parent: serde_json::Value,
}


// source: packages/client/ui-renderer/src/client/registry.ts
#[derive(Clone, Debug, Default)]
pub struct SlotRegistry {
    pub core: serde_json::Value,
    pub stores: serde_json::Value,
    pub factory_stores: serde_json::Value,
    pub store_scope_owners: serde_json::Value,
    pub renderer: Option<SlotRenderer>,
    pub locale: Option<LocaleFace>,
    pub host: Option<SlotRendererHost>,
    pub root_contributions: Vec<RootStandardSourceContribution>,
    pub root_listeners: serde_json::Value,
    pub root_binding: StandardSourceBinding,
    pub root_source: serde_json::Value,
    pub scopes: serde_json::Value,
    pub scope_revision: serde_json::Value,
    pub scope_listeners: serde_json::Value,
    pub scope_revision_source: HostObservable<f64>,
    pub register: serde_json::Value,
    pub register_factory: RegisterFactory,
}


// source: packages/client/ui-renderer/src/client/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BootSnapshot {
    #[serde(rename = "className")]
    pub class_name: String,
    pub html: String,
}


// source: packages/client/ui-renderer/src/client/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RendererMount {
    pub styles: DocumentStyles,
    pub root: Option<Root>,
    pub releasing: Option<bool>,
}


// source: packages/client/ui-renderer/src/client/renderer.ts
#[derive(Clone, Debug, Default)]
pub struct UiRenderer {
    pub current: Option<RendererMount>,
    pub disposed: serde_json::Value,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub type InjectedProps = std::collections::HashMap<String, serde_json::Value>;


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SlotAnchorTag {
    #[serde(rename = "div")]
    Div,
    #[serde(rename = "span")]
    Span,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub type SlotHookFactory = serde_json::Value;


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub type SlotHookFactories = Readonly<std::collections::HashMap<String, SlotHookFactory>>;


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BoundSlotInject {
    pub props: InjectedProps,
    #[serde(rename = "slotHookFactories")]
    pub slot_hook_factories: Option<SlotHookFactories>,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub type OutletOpts = serde_json::Value;


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub type RenderSlotBinding = serde_json::Value;


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub type RenderSlotChainBinding = serde_json::Value;


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub type FactoryRenderOwner = serde_json::Value;


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, Default)]
pub struct HocContentError {
    pub original: serde_json::Value,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, Default)]
pub struct HocContentBoundary {

}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, Default)]
pub struct HocOutletBoundary {

}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, Default)]
pub struct SlotErrorBoundary {
    pub state: serde_json::Value,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, Default)]
pub struct FactoryErrorBoundary {
    pub state: serde_json::Value,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EntryProps {
    pub entry: StoredEntry,
    #[serde(rename = "ownerProps")]
    pub owner_props: serde_json::Value,
    #[serde(rename = "slotKey")]
    pub slot_key: String,
    #[serde(rename = "slotInjected")]
    pub slot_injected: BoundSlotInject,
    #[serde(rename = "hookContext")]
    pub hook_context: serde_json::Value,
    #[serde(rename = "hasHookContext")]
    pub has_hook_context: bool,
    pub children: Option<ReactNode>,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MaybeIncarnation {
    pub adopted: Option<serde_json::Value>,
    pub epoch: f64,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FactoryOccurrenceValue {
    pub host: SlotRendererHost,
    pub definition: StoredFactory,
    pub selected: Readonly<std::collections::HashMap<String, FC<InjectedProps>>>,
    #[serde(rename = "registrationKit")]
    pub registration_kit: InjectedProps,
    #[serde(rename = "rootBinding")]
    pub root_binding: StandardSourceBinding,
    pub caller: FactoryRenderOwner,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FactoryOccurrenceProps {
    pub definition: StoredFactory,
    #[serde(rename = "inputProps")]
    pub input_props: serde_json::Value,
    pub selected: Readonly<std::collections::HashMap<String, FC<InjectedProps>>>,
    pub caller: FactoryRenderOwner,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HocLayerProps {
    pub owner: serde_json::Value,
    pub children: ReactNode,
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub type RenderHocInner = serde_json::Value;


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CompiledHoc {
    pub version: f64,
    pub layers: Vec<StoredEntry>,
    pub render: RenderHocInner,
}


// source: packages/client/ui-renderer/src/client/styles/document-styles.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StyleRecord {
    pub element: HTMLStyleElement,
    pub css: String,
}


// source: packages/client/ui-renderer/src/client/styles/document-styles.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RequestedStyle {
    pub owner: String,
    pub path: String,
    pub css: String,
}


// source: packages/client/ui-renderer/src/client/styles/document-styles.ts
pub type ModuleStyles = std::collections::HashMap<String, String>;


// source: packages/client/ui-renderer/src/client/styles/document-styles.ts
#[derive(Clone, Debug, Default)]
pub struct DocumentStyles {
    pub records: serde_json::Value,
    pub produced: serde_json::Value,
    pub conflicts: serde_json::Value,
    pub unsubscribe: Option<serde_json::Value>,
    pub mounted: serde_json::Value,
    pub disposed: serde_json::Value,
}


// source: packages/client/ui-session-panel/src/client/SessionPanel.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DropTarget {
    pub id: String,
    pub placement: String,
}


// source: packages/client/ui-session-panel/src/client/SessionPanel.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PanelMotion {
    pub presentation: serde_json::Value,
    pub fits: bool,
    pub phase: Option<String>,
    pub leaving: Option<SessionPanelPresentation>,
}


// source: packages/client/ui-session-panel/src/client/locales.ts
pub type SessionPanelKey = serde_json::Value;


// source: packages/client/ui-session-panel/src/client/sections.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SectionSource {
    pub r#move: serde_json::Value,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PanelDetailsProps {
    pub title: Option<String>,
    pub lines: Option<Vec<String>>,
    pub status: Option<serde_json::Value>,
    pub facts: Option<Vec<PanelDetailsFact>>,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PanelDetailsFact {
    pub kind: String,
    pub label: String,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PanelFoldProps {
    pub expanded: bool,
    pub label: String,
    pub name: String,
    #[serde(rename = "onToggle")]
    pub on_toggle: serde_json::Value,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
pub type SessionPanelPresentation = serde_json::Value;


// source: packages/client/ui-session-panel/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPanelSectionOwnerProps {
    pub presentation: SessionPanelPresentation,
    #[serde(rename = "dismissOverlay")]
    pub dismiss_overlay: serde_json::Value,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPanelIndicatorOwnerProps {
    #[serde(rename = "panelShown")]
    pub panel_shown: bool,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPanelSectionEntry {
    pub id: String,
    pub label: String,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPanelVisibility {
    pub pinned: bool,
    pub overlay: Option<SessionId>,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
pub type SessionPanelDockable = std::collections::HashMap<SessionId, bool>;


// source: packages/client/ui-session-panel/src/client/slots.ts
pub type SessionPanelProbes = std::collections::HashMap<String, bool>;


// source: packages/client/ui-session-panel/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPanelToggleInjected {
    pub hooks: serde_json::Value,
    pub toggle: serde_json::Value,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPanelInjected {
    pub hooks: serde_json::Value,
    #[serde(rename = "createProbeRef")]
    pub create_probe_ref: serde_json::Value,
    #[serde(rename = "closeOverlay")]
    pub close_overlay: serde_json::Value,
    #[serde(rename = "moveSection")]
    pub move_section: serde_json::Value,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProjectRowInjected {
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-session-panel/src/client/slots.ts
pub type SessionPanelToggleProps = serde_json::Value;


// source: packages/client/ui-session-panel/src/client/slots.ts
pub type SessionPanelProps = serde_json::Value;


// source: packages/client/ui-session-panel/src/client/slots.ts
pub type EnvironmentSectionProps = serde_json::Value;


// source: packages/client/ui-session-panel/src/client/slots.ts
pub type ProjectRowProps = serde_json::Value;


// source: packages/client/ui-session-panel/src/client/visibility.ts
#[derive(Clone, Debug, Default)]
pub struct SessionPanelState {
    pub pinned: serde_json::Value,
    pub overlay: serde_json::Value,
    pub room: serde_json::Value,
    pub fits: serde_json::Value,
    pub owners: serde_json::Value,
    pub detachers: serde_json::Value,
    pub current: SessionPanelVisibility,
    pub unfollow: serde_json::Value,
    pub visibility: ObservableSnapshot<SessionPanelVisibility>,
    pub dockable: ObservableSnapshot<SessionPanelDockable>,
    pub probes: ObservableSnapshot<SessionPanelProbes>,
}


// source: packages/client/ui-session/src/client/index.ts
pub type UseSessions = SnapshotSelectorHook<SessionListState>;


// source: packages/client/ui-session/src/client/index.ts
pub type SessionSnapshotSelector = SnapshotSelectorHook<SessionSnapshot>;


// source: packages/client/ui-session/src/client/index.ts
pub type UseSession = SessionSnapshotSelector;


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPendingInteractionBase {
    pub key: String,
    pub kind: String,
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
}


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPendingInteractionMap {

}


// source: packages/client/ui-session/src/client/index.ts
pub type SessionPendingInteraction = serde_json::Value;


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UseSessionRetainInfo {

}


// source: packages/client/ui-session/src/client/index.ts
pub type PendingInteractionPublisher<T> = serde_json::Value;


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingInteractionEntry<T> {
    pub interaction: T,
    pub delegate: serde_json::Value,
}


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, Default)]
pub struct PendingInteractionDomain<T> {
    pub values: serde_json::Value,
}


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UiSessionService {

}


// source: packages/client/ui-session/src/client/index.ts
pub type SessionSourceRoster = Option<Vec<String>>;


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum StandardMemberKind {
    #[serde(rename = "hook")]
    Hook,
    #[serde(rename = "keyed hook")]
    KeyedHook,
    #[serde(rename = "prop")]
    Prop,
}


// source: packages/client/ui-session/src/client/index.ts
pub type SessionSourceRecord<Roster, Value> = serde_json::Value;


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionSourceContribution<Hooks, KeyedHooks, Props> {
    pub hooks: Option<SessionSourceRecord<Hooks, HostObservable<serde_json::Value>>>,
    #[serde(rename = "keyedHooks")]
    pub keyed_hooks: Option<SessionSourceRecord<KeyedHooks, KeyedStandardSource>>,
    pub props: Option<SessionSourceRecord<Props, serde_json::Value>>,
}


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionSourceDescriptor<Hooks, KeyedHooks, Props> {
    pub hooks: Option<Hooks>,
    #[serde(rename = "keyedHooks")]
    pub keyed_hooks: Option<KeyedHooks>,
    pub props: Option<Props>,
}

// omitted interface member MethodSignature resolve


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RuntimeSessionSourceContribution {
    pub hooks: Option<Readonly<std::collections::HashMap<String, HostObservable<serde_json::Value>>>>,
    #[serde(rename = "keyedHooks")]
    pub keyed_hooks: Option<Readonly<std::collections::HashMap<String, KeyedStandardSource>>>,
    pub props: Option<Readonly<std::collections::HashMap<String, serde_json::Value>>>,
}


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RuntimeSessionSourceDescriptor {
    pub hooks: Option<Vec<String>>,
    #[serde(rename = "keyedHooks")]
    pub keyed_hooks: Option<Vec<String>>,
    pub props: Option<Vec<String>>,
}

// omitted interface member MethodSignature resolve


// source: packages/client/ui-session/src/client/index.ts
pub type RuntimePendingDomain = PendingInteractionDomain<SessionPendingInteractionBase>;


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MaterializedBinding {
    pub owner: SessionBinding,
    pub source: BindingSource,
    pub release: serde_json::Value,
}


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BindingSource {
    pub value: StandardSourceBinding,
    pub listeners: std::collections::HashSet<serde_json::Value>,
}


// source: packages/client/ui-session/src/client/index.ts
#[derive(Clone, Debug, Default)]
pub struct UiSession {
    pub descriptors: Vec<RuntimeSessionSourceDescriptor>,
    pub bindings: serde_json::Value,
    pub absent: BindingSource,
    pub current: BindingSource,
    pub pending_domains: Vec<RuntimePendingDomain>,
    pub pending_snapshot: std::collections::HashMap<SessionId, SessionPendingInteractionBase>,
    pub pending_listeners: serde_json::Value,
    pub main_retain_id: Option<SessionId>,
    pub dispose_main_retain: serde_json::Value,
    pub active: serde_json::Value,
    pub pending_interactions: HostObservable<std::collections::HashMap<SessionId, SessionPendingInteraction>>,
    pub adapter: SlotScopeAdapter,
}


// source: packages/client/ui-user-questions/src/client/PlanReviewPanel.tsx
pub type PlanReviewPanelProps = serde_json::Value;


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
pub type Feedback = serde_json::Value;


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ExpandedCopy {
    pub index: f64,
    pub copies: ReadonlySet<serde_json::Value>,
}


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnswerFieldProps {
    pub variant: String,
    pub value: String,
    pub placeholder: String,
    pub disabled: bool,
    #[serde(rename = "autoFocus")]
    pub auto_focus: Option<bool>,
    #[serde(rename = "onFocus")]
    pub on_focus: Option<serde_json::Value>,
    #[serde(rename = "onChange")]
    pub on_change: serde_json::Value,
    #[serde(rename = "onKeyDown")]
    pub on_key_down: serde_json::Value,
}


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
pub type QuestionFlowProps = serde_json::Value;


// source: packages/client/ui-user-questions/src/client/QuestionReplyView.tsx
pub type QuestionReplyViewProps = serde_json::Value;


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
pub type QuestionAnswer = AskUserQuestionAnswer;


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
pub type QuestionItem = AskUserQuestionItem;


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
pub type QuestionOption = serde_json::Value;


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlanReview {
    pub id: String,
    pub question: String,
    pub plan: String,
    #[serde(rename = "callId")]
    pub call_id: Option<ToolCallId>,
    pub approve: QuestionOption,
    pub decline: Option<QuestionOption>,
}


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum QuestionRejectionCode {
    #[serde(rename = "ASK_ABORTED")]
    ASKABORTED,
    #[serde(rename = "ASK_CANCELLED")]
    ASKCANCELLED,
    #[serde(rename = "ASK_TIMED_OUT")]
    ASKTIMEDOUT,
}


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionWaterfallChannel {
    pub deadline: Option<f64>,
}

// omitted interface member MethodSignature resolve
// omitted interface member MethodSignature reject
// omitted interface member MethodSignature delegate


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionRpcChannel {

}

// omitted interface member MethodSignature answer


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionSeat {

}

// omitted interface member MethodSignature hide


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionWaterfallRequest {
    pub channel: QuestionWaterfallChannel,
    pub result: QuestionAnswer,
}

// omitted interface member MethodSignature isDelegation


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionCardSnapshot {
    pub state: UserQuestionState,
    #[serde(rename = "waitState")]
    pub wait_state: String,
    pub countdown: Option<serde_json::Value>,
    pub channel: String,
    pub closed: bool,
}


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
#[derive(Clone, Debug, Default)]
pub struct PendingQuestion {
    pub kind: String,
    pub key: String,
    pub session_id: SessionId,
    pub questions: Vec<AskUserQuestionItem>,
    pub call_id: Option<ToolCallId>,
    pub review: Option<Vec<AskUserQuestionAnswerItem>>,
    pub dismissal: String,
    pub state: UserQuestionState,
    pub waterfall: Option<QuestionWaterfallChannel>,
    pub rpc: Option<QuestionRpcChannel>,
    pub seat: Option<QuestionSeat>,
    pub timed_wait: serde_json::Value,
    pub timer: Option<ReturnType<serde_json::Value>>,
    pub deadline: Option<f64>,
    pub remaining_ms: Option<f64>,
    pub focused: serde_json::Value,
    pub engaged: serde_json::Value,
    pub held: serde_json::Value,
    pub closed: serde_json::Value,
    pub siblings: Option<Vec<serde_json::Value>>,
    pub listeners: serde_json::Value,
    pub snapshot: QuestionCardSnapshot,
    pub subscribe: serde_json::Value,
    pub snapshot: serde_json::Value,
    pub get_snapshot: serde_json::Value,
}


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
pub type QuestionWait = PendingQuestion;


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
pub type QuestionComposerProps = serde_json::Value;


// source: packages/client/ui-user-questions/src/client/draft-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionDraftAnswer {
    pub selected: Vec<String>,
    pub custom: String,
    pub skipped: bool,
}


// source: packages/client/ui-user-questions/src/client/draft-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionDraftProgress {
    pub index: f64,
    pub drafts: Vec<QuestionDraftAnswer>,
    pub wait: Option<String>,
}


// source: packages/client/ui-user-questions/src/client/draft-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionDraftState {
    #[serde(rename = "progressByRequest")]
    pub progress_by_request: std::collections::HashMap<String, QuestionDraftProgress>,
}


// source: packages/client/ui-user-questions/src/client/draft-store.ts
pub type QuestionDraftActions = serde_json::Value;


// source: packages/client/ui-user-questions/src/client/index.ts
pub type QuestionListener = TypertClientEventListener<String>;


// source: packages/client/ui-user-questions/src/client/index.ts
pub type ClientQuestionRequest = serde_json::Value;


// source: packages/client/ui-user-questions/src/client/index.ts
pub type ClientQuestionNext = serde_json::Value;


// source: packages/client/ui-user-questions/src/client/index.ts
pub type ClientQuestionAnswer = Awaited<ReturnType<QuestionListener>>;


// source: packages/client/ui-user-questions/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionCard {
    pub pending: PendingQuestion,
    pub hide: serde_json::Value,
    pub reveal: serde_json::Value,
    pub remove: serde_json::Value,
    #[serde(rename = "trackRequest")]
    pub track_request: serde_json::Value,
    #[serde(rename = "hasRequest")]
    pub has_request: serde_json::Value,
}


// source: packages/client/ui-user-questions/src/client/index.ts
#[derive(Clone, Debug, Default)]
pub struct QuestionCards {
    pub cards: serde_json::Value,
}


// source: packages/client/ui-user-questions/src/client/locales.ts
pub type QuestionKey = serde_json::Value;


// source: packages/client/ui-user-questions/src/client/question-reply.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionReplyQuestion {
    pub id: String,
    pub question: String,
    pub header: Option<String>,
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionReplyAnswer {
    pub id: String,
    pub selected: Vec<String>,
    pub custom: Option<String>,
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionReplyData {
    #[serde(rename = "callId")]
    pub call_id: String,
    pub outcome: String,
    pub questions: Vec<QuestionReplyQuestion>,
    pub answers: Vec<QuestionReplyAnswer>,
    pub text: String,
    pub time: f64,
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuestionReplyState {
    pub seq: f64,
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnsweredQuestionState {
    pub questions: Option<Vec<QuestionReplyQuestion>>,
    pub reply: Option<QuestionReplyState>,
}


// source: packages/computer-use/computer-use/src/brand.ts
pub type ComputerUseProviderName = String;


// source: packages/computer-use/computer-use/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct ComputerUseRegistry {
    pub registration: Option<ComputerUseProviderName>,
}


// source: packages/fs/fs-local/src/fsio.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsIoInternals {
    pub platform: Option<NodeJS::Platform>,
    #[serde(rename = "tempDirName")]
    pub temp_dir_name: Option<serde_json::Value>,
    #[serde(rename = "tempName")]
    pub temp_name: Option<serde_json::Value>,
    #[serde(rename = "copyFileDacl")]
    pub copy_file_dacl: Option<serde_json::Value>,
    #[serde(rename = "replaceFile")]
    pub replace_file: Option<serde_json::Value>,
    #[serde(rename = "linkFile")]
    pub link_file: Option<serde_json::Value>,
    #[serde(rename = "inspectPublicationTarget")]
    pub inspect_publication_target: Option<serde_json::Value>,
    #[serde(rename = "inspectBeforeMutation")]
    pub inspect_before_mutation: Option<serde_json::Value>,
    #[serde(rename = "removeFile")]
    pub remove_file: Option<serde_json::Value>,
    #[serde(rename = "removeStagingDir")]
    pub remove_staging_dir: Option<serde_json::Value>,
    #[serde(rename = "inspectTemp")]
    pub inspect_temp: Option<serde_json::Value>,
    #[serde(rename = "inspectReadBytesAfterStat")]
    pub inspect_read_bytes_after_stat: Option<serde_json::Value>,
}


// source: packages/fs/fs-local/src/fsio.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocalTarget {
    #[serde(rename = "displayPath")]
    pub display_path: String,
    #[serde(rename = "targetKey")]
    pub target_key: FsTargetKey,
}


// source: packages/fs/fs-local/src/fsio.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PathInfo {
    pub version: FsVersion,
    pub mode: f64,
    pub r#type: String,
    pub size: f64,
}


// source: packages/fs/fs-local/src/fsio.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PathLinkInfo {
    pub version: FsVersion,
    pub mode: f64,
    pub r#type: String,
    pub size: f64,
}


// source: packages/fs/fs-local/src/fsio.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocalDirEntry {
    pub name: String,
    pub r#type: String,
    pub target: LocalTarget,
    pub version: Option<FsVersion>,
    pub size: Option<f64>,
}


// source: packages/fs/fs-local/src/fsio.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum LineEndings {
    #[serde(rename = "LF")]
    LF,
    #[serde(rename = "CRLF")]
    CRLF,
}


// source: packages/fs/fs-local/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub cwd: Option<String>,
    #[serde(rename = "diffBasisMaxBytes")]
    pub diff_basis_max_bytes: Option<f64>,
}


// source: packages/fs/fs-local/src/index.ts
pub type ResolvedConfig = Required<Config>;


// source: packages/fs/fs-local/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct LocalFileSystem {
    pub config: Z<Config>,
    pub config: ResolvedConfig,
    pub internals: FsIoInternals,
    pub locks: serde_json::Value,
}


// source: packages/fs/fs-local/src/win32.ts
pub type GetFileSecurityW = serde_json::Value;


// source: packages/fs/fs-local/src/win32.ts
pub type SetFileSecurityW = serde_json::Value;


// source: packages/fs/fs-local/src/win32.ts
pub type ReplaceFileW = serde_json::Value;


// source: packages/fs/fs-local/src/win32.ts
pub type GetLastError = serde_json::Value;


// source: packages/fs/fs-local/src/win32.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Win32Bindings {
    #[serde(rename = "getFileSecurityW")]
    pub get_file_security_w: GetFileSecurityW,
    #[serde(rename = "setFileSecurityW")]
    pub set_file_security_w: SetFileSecurityW,
    #[serde(rename = "replaceFileW")]
    pub replace_file_w: ReplaceFileW,
    #[serde(rename = "getLastError")]
    pub get_last_error: GetLastError,
}


// source: packages/fs/fs-local/src/win32.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Win32ErrnoException {
    #[serde(rename = "win32Code")]
    pub win32_code: f64,
}


// source: packages/fs/fs-observation-policy/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct ObservedStateGate {
    pub observed: serde_json::Value,
}


// source: packages/fs/fs-observation-policy/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsObservationActor {
    pub agent: Option<serde_json::Value>,
}


// source: packages/fs/fs-patch/src/apply.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Replacement {
    pub start: f64,
    #[serde(rename = "oldLength")]
    pub old_length: f64,
    #[serde(rename = "newLines")]
    pub new_lines: Vec<String>,
}


// source: packages/fs/fs-patch/src/parse.ts
#[derive(Clone, Debug, Default)]
pub struct PatchParseError {

}


// source: packages/fs/fs-patch/src/parse.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputLine {
    pub text: String,
    pub number: f64,
}


// source: packages/fs/fs-patch/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PatchHunk {
    #[serde(rename = "lineNumber")]
    pub line_number: f64,
    pub context: Option<String>,
    #[serde(rename = "oldLines")]
    pub old_lines: Vec<String>,
    #[serde(rename = "newLines")]
    pub new_lines: Vec<String>,
    #[serde(rename = "isEndOfFile")]
    pub is_end_of_file: bool,
}


// source: packages/fs/fs-patch/src/types.ts
pub type PatchOperation = serde_json::Value;


// source: packages/fs/fs-patch/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HunkApplyFailure {
    #[serde(rename = "hunkLineNumber")]
    pub hunk_line_number: f64,
    pub stage: String,
    #[serde(rename = "searchStart")]
    pub search_start: f64,
    pub pattern: Vec<String>,
}


// source: packages/fs/fs-patch/src/types.ts
pub type ApplyHunksResult = serde_json::Value;


// source: packages/fs/fs-sandbox/src/index.ts
pub type Config = LocalConfig;


// source: packages/fs/fs-sandbox/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SandboxedFileSystem {
    pub inject: serde_json::Value,
    pub default_mode: SandboxMode,
}


// source: packages/fs/fs/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct FileSystem {

}


// source: packages/fs/fs/src/types.ts
pub type FsTargetKey = String;


// source: packages/fs/fs/src/types.ts
pub type FsVersion = String;


// source: packages/fs/fs/src/types.ts
pub type FsObservation = serde_json::Value;


// source: packages/fs/fs/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsTarget {
    #[serde(rename = "targetKey")]
    pub target_key: FsTargetKey,
    #[serde(rename = "displayPath")]
    pub display_path: String,
}


// source: packages/fs/fs/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsInfo {
    pub version: FsVersion,
    pub r#type: String,
    pub size: Option<f64>,
}


// source: packages/fs/fs/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsPathInfo {
    pub version: FsVersion,
    pub r#type: String,
    pub size: Option<f64>,
}


// source: packages/fs/fs/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsDirEntry {
    pub name: String,
    pub r#type: String,
    pub target: FsTarget,
    pub version: Option<FsVersion>,
    pub size: Option<f64>,
}


// source: packages/fs/fs/src/types.ts
pub type FsWriteIntent = serde_json::Value;


// source: packages/fs/fs/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsWriteOutcome {
    pub operation: String,
    pub version: FsVersion,
    pub before: Option<String>,
    pub after: String,
}


// source: packages/fs/fs/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsEditRequest {
    #[serde(rename = "oldString")]
    pub old_string: String,
    #[serde(rename = "newString")]
    pub new_string: String,
    #[serde(rename = "replaceAll")]
    pub replace_all: bool,
}


// source: packages/fs/fs/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsEditOutcome {
    pub version: FsVersion,
    pub before: String,
    pub after: String,
}


// source: packages/fs/fs/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsDeleteOutcome {
    pub before: Option<String>,
}


// source: packages/fs/fs/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsMoveSourceFailure {
    pub code: FsErrorCode,
    pub message: String,
}


// source: packages/fs/fs/src/types.ts
pub type FsMoveOutcome = serde_json::Value;


// source: packages/fs/fs/src/types.ts
pub type FsErrorCode = serde_json::Value;


// source: packages/fs/fs/src/types.ts
#[derive(Clone, Debug, Default)]
pub struct FsError {
    pub code: FsErrorCode,
}


// source: packages/fs/tool-fs-search/src/glob.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GlobToolCaps {
    #[serde(rename = "sampleOverCapGlobResults")]
    pub sample_over_cap_glob_results: bool,
    #[serde(rename = "maxResults")]
    pub max_results: f64,
    #[serde(rename = "maxMetaBytes")]
    pub max_meta_bytes: f64,
    #[serde(rename = "rawOutputMaxBytes")]
    pub raw_output_max_bytes: f64,
    #[serde(rename = "graceMs")]
    pub grace_ms: f64,
    #[serde(rename = "stderrMaxBytes")]
    pub stderr_max_bytes: f64,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: f64,
}


// source: packages/fs/tool-fs-search/src/glob.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GlobInput {
    pub pattern: String,
    pub path: Option<String>,
}


// source: packages/fs/tool-fs-search/src/glob.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GlobSample {
    pub items: Vec<String>,
    pub shown: f64,
    pub total: f64,
}


// source: packages/fs/tool-fs-search/src/grep.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GrepToolCaps {
    #[serde(rename = "maxMatches")]
    pub max_matches: f64,
    #[serde(rename = "maxLineBytes")]
    pub max_line_bytes: f64,
    #[serde(rename = "maxMetaBytes")]
    pub max_meta_bytes: f64,
    #[serde(rename = "rawOutputMaxBytes")]
    pub raw_output_max_bytes: f64,
    #[serde(rename = "graceMs")]
    pub grace_ms: f64,
    #[serde(rename = "stderrMaxBytes")]
    pub stderr_max_bytes: f64,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: f64,
}


// source: packages/fs/tool-fs-search/src/grep.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GrepInput {
    pub pattern: String,
    pub path: Option<String>,
    pub include: Option<String>,
}


// source: packages/fs/tool-fs-search/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "sampleOverCapGlobResults")]
    pub sample_over_cap_glob_results: bool,
    #[serde(rename = "globMaxResults")]
    pub glob_max_results: Option<f64>,
    #[serde(rename = "grepMaxMatches")]
    pub grep_max_matches: Option<f64>,
    #[serde(rename = "grepMaxLineBytes")]
    pub grep_max_line_bytes: Option<f64>,
    #[serde(rename = "searchMetaMaxBytes")]
    pub search_meta_max_bytes: Option<f64>,
    #[serde(rename = "rawOutputMaxBytes")]
    pub raw_output_max_bytes: Option<f64>,
    #[serde(rename = "graceMs")]
    pub grace_ms: Option<f64>,
    #[serde(rename = "stderrMaxBytes")]
    pub stderr_max_bytes: Option<f64>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
}


// source: packages/fs/tool-fs-search/src/index.ts
pub type ResolvedConfig = Required<Config>;


// source: packages/fs/tool-fs-search/src/presentation.ts
pub type RetainedPage<T> = Pick<RetainedItems<T>, String>;


// source: packages/fs/tool-fs-search/src/presentation.ts
pub type SearchMeta = serde_json::Value;


// source: packages/fs/tool-fs-search/src/presentation.ts
pub type MetaLineMatch = serde_json::Value;


// source: packages/fs/tool-fs-search/src/presentation.ts
pub type MetaFileMatches = serde_json::Value;


// source: packages/fs/tool-fs-search/src/search-core.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SearchErrorCode {
    #[serde(rename = "SEARCH_INVALID_PATTERN")]
    SEARCHINVALIDPATTERN,
    #[serde(rename = "SEARCH_FAILED")]
    SEARCHFAILED,
    #[serde(rename = "SEARCH_RAW_OUTPUT_OVERFLOW")]
    SEARCHRAWOUTPUTOVERFLOW,
    #[serde(rename = "SEARCH_ABORTED")]
    SEARCHABORTED,
}


// source: packages/fs/tool-fs-search/src/search-core.ts
#[derive(Clone, Debug, Default)]
pub struct SearchError {
    pub code: SearchErrorCode,
}


// source: packages/fs/tool-fs-search/src/search-core.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RipgrepRun {
    pub stdout: String,
    #[serde(rename = "noMatches")]
    pub no_matches: bool,
    pub workdir: String,
}


// source: packages/fs/tool-fs-search/src/search-core.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GrepMatch {
    pub path: String,
    #[serde(rename = "lineNumber")]
    pub line_number: f64,
    pub line: String,
}


// source: packages/fs/tool-fs/src/apply-patch-output.ts
pub type PatchToolValue = InferValue<serde_json::Value>;


// source: packages/fs/tool-fs/src/apply-patch-output.ts
#[derive(Clone, Debug, Default)]
pub struct PatchToolError {

}


// source: packages/fs/tool-fs/src/apply-patch.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ApplyPatchArgs {
    pub input: String,
}


// source: packages/fs/tool-fs/src/diff.ts
pub type FsDiffMeta = serde_json::Value;


// source: packages/fs/tool-fs/src/edit.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EditInput {
    #[serde(rename = "filePath")]
    pub file_path: String,
    #[serde(rename = "oldString")]
    pub old_string: String,
    #[serde(rename = "newString")]
    pub new_string: String,
    #[serde(rename = "replaceAll")]
    pub replace_all: bool,
}


// source: packages/fs/tool-fs/src/edit.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EditToolArgs {
    pub file_path: String,
    pub old_string: String,
    pub new_string: String,
    pub replace_all: Option<bool>,
    pub sandbox_permissions: Option<String>,
    pub justification: Option<String>,
}


// source: packages/fs/tool-fs/src/image-error.ts
pub type ImageInputErrorCode = serde_json::Value;


// source: packages/fs/tool-fs/src/image-error.ts
#[derive(Clone, Debug, Default)]
pub struct ImageInputError {
    pub code: ImageInputErrorCode,
}


// source: packages/fs/tool-fs/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub read: Option<bool>,
    #[serde(rename = "readImage")]
    pub read_image: Option<bool>,
    pub write: Option<bool>,
    pub edit: Option<bool>,
    #[serde(rename = "applyPatch")]
    pub apply_patch: Option<bool>,
    #[serde(rename = "readLimit")]
    pub read_limit: Option<f64>,
    #[serde(rename = "readMaxLineLength")]
    pub read_max_line_length: Option<f64>,
    #[serde(rename = "readMaxBytes")]
    pub read_max_bytes: Option<f64>,
    #[serde(rename = "readStreamMinSize")]
    pub read_stream_min_size: Option<f64>,
}


// source: packages/fs/tool-fs/src/index.ts
pub type ResolvedConfig = Required<Config>;


// source: packages/fs/tool-fs/src/patch/execute.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BeforeTarget {
    pub target: FsTarget,
    pub info: Option<FsInfo>,
}


// source: packages/fs/tool-fs/src/patch/preflight.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SimulatedFile {
    pub exists: bool,
    pub info: Option<FsInfo>,
    pub content: Option<String>,
    pub touched: bool,
}


// source: packages/fs/tool-fs/src/patch/preflight.ts
#[derive(Clone, Debug, Default)]
pub struct Preflight {
    pub failure_path: serde_json::Value,
    pub states: serde_json::Value,
}


// source: packages/fs/tool-fs/src/patch/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PatchExecutionRequest {
    pub patch: String,
    #[serde(rename = "sandboxPolicy")]
    pub sandbox_policy: Option<SandboxExecutionPolicy>,
}


// source: packages/fs/tool-fs/src/patch/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PatchOperationRecord {
    pub index: f64,
    pub kind: String,
    pub path: String,
    pub destination: Option<String>,
    #[serde(rename = "patchLine")]
    pub patch_line: f64,
}


// source: packages/fs/tool-fs/src/patch/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PatchFileChange {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}


// source: packages/fs/tool-fs/src/patch/types.ts
pub type PatchFailureCode = serde_json::Value;


// source: packages/fs/tool-fs/src/patch/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PatchFailure {
    pub code: PatchFailureCode,
    pub message: String,
    #[serde(rename = "hunkLine")]
    pub hunk_line: Option<f64>,
}


// source: packages/fs/tool-fs/src/patch/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PatchRefusal {
    pub operation: PatchOperationRecord,
    pub failure: PatchFailure,
}


// source: packages/fs/tool-fs/src/patch/types.ts
pub type PatchOperationOutcome = serde_json::Value;


// source: packages/fs/tool-fs/src/patch/types.ts
pub type PatchExecutionReport = serde_json::Value;


// source: packages/fs/tool-fs/src/patch/types.ts
pub type PlannedOperation = serde_json::Value;


// source: packages/fs/tool-fs/src/patch/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PatchPlan {
    pub operations: Vec<PlannedOperation>,
    pub refusals: Vec<PatchRefusal>,
}


// source: packages/fs/tool-fs/src/read-image.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ImageReadValue {
    pub path: String,
    pub image: serde_json::Value,
}


// source: packages/fs/tool-fs/src/read-image.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SaveFailureFacts {
    #[serde(rename = "displayPath")]
    pub display_path: String,
    pub extension: String,
    #[serde(rename = "mediaType")]
    pub media_type: ImageMediaType,
    pub sniffed: bool,
}


// source: packages/fs/tool-fs/src/read-render.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReadWindow {
    pub offset: f64,
    pub limit: f64,
    #[serde(rename = "maxLineLength")]
    pub max_line_length: f64,
    #[serde(rename = "maxBytes")]
    pub max_bytes: f64,
}


// source: packages/fs/tool-fs/src/read-render.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FileTextLine {
    pub number: f64,
    pub text: String,
}


// source: packages/fs/tool-fs/src/read-render.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WindowResult {
    pub lines: Vec<FileTextLine>,
    #[serde(rename = "totalLines")]
    pub total_lines: f64,
    #[serde(rename = "truncatedByBytes")]
    pub truncated_by_bytes: bool,
}


// source: packages/fs/tool-fs/src/read-render.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FileReadOutcome {
    pub offset: f64,
    pub lines: Vec<FileTextLine>,
    #[serde(rename = "totalLines")]
    pub total_lines: f64,
    #[serde(rename = "truncatedByBytes")]
    pub truncated_by_bytes: Option<bool>,
}


// source: packages/fs/tool-fs/src/read-render.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WindowAccumulator {
    pub lines: Vec<FileTextLine>,
    #[serde(rename = "totalLines")]
    pub total_lines: f64,
    #[serde(rename = "outputBytes")]
    pub output_bytes: f64,
    #[serde(rename = "truncatedByBytes")]
    pub truncated_by_bytes: bool,
}


// source: packages/fs/tool-fs/src/read-render.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsReadMeta {
    pub path: String,
    pub offset: f64,
    pub lines: Vec<FileTextLine>,
    #[serde(rename = "totalLines")]
    pub total_lines: f64,
    pub lang: Option<String>,
}


// source: packages/fs/tool-fs/src/read.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReadToolCaps {
    pub limit: f64,
    #[serde(rename = "maxLineLength")]
    pub max_line_length: f64,
    #[serde(rename = "maxBytes")]
    pub max_bytes: f64,
    #[serde(rename = "streamMinSize")]
    pub stream_min_size: f64,
}


// source: packages/fs/tool-fs/src/read.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReadInput {
    #[serde(rename = "filePath")]
    pub file_path: String,
    pub offset: f64,
    pub limit: f64,
}


// source: packages/fs/tool-fs/src/sandbox.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FsEscalationArgs {
    pub sandbox_permissions: Option<String>,
    pub justification: Option<String>,
}


// source: packages/fs/tool-fs/src/sandbox.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EscalationSchemaFields {
    pub sandbox_permissions: serde_json::Value,
    pub justification: serde_json::Value,
}


// source: packages/fs/tool-fs/src/sandbox.ts
#[derive(Clone, Debug, Default)]
pub struct FsSandboxController {
    pub escalation_modes: Vec<SandboxMode>,
    pub policy: Option<SandboxPolicyService>,
}


// source: packages/fs/tool-fs/src/write.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WriteToolArgs {
    pub file_path: String,
    pub content: String,
    pub sandbox_permissions: Option<String>,
    pub justification: Option<String>,
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct MutationPolicy {
    pub policy: Option<SandboxPolicyService>,
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResolvedConfig {
    #[serde(rename = "maxOutputChars")]
    pub max_output_chars: f64,
    pub description: String,
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "maxOutputChars")]
    pub max_output_chars: Option<f64>,
    pub description: Option<String>,
}


// source: packages/lsp/lsp-stdio/src/connection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionSpec {
    pub command: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub env: std::collections::HashMap<String, String>,
    #[serde(rename = "maxMessageBytes")]
    pub max_message_bytes: f64,
    #[serde(rename = "maxStderrBytes")]
    pub max_stderr_bytes: f64,
    #[serde(rename = "killGraceMs")]
    pub kill_grace_ms: f64,
    pub configuration: serde_json::Value,
}


// source: packages/lsp/lsp-stdio/src/connection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Pending {
    pub method: String,
    pub resolve: serde_json::Value,
    pub reject: serde_json::Value,
}


// source: packages/lsp/lsp-stdio/src/connection.ts
pub type ConnectionWriter = serde_json::Value;


// source: packages/lsp/lsp-stdio/src/connection.ts
pub type ConnectionSpawner = serde_json::Value;


// source: packages/lsp/lsp-stdio/src/connection.ts
#[derive(Clone, Debug, Default)]
pub struct LspConnection {
    pub handle: SubprocessHandle,
    pub stdin: Writable,
    pub decoder: MessageDecoder,
    pub pending: serde_json::Value,
    pub next_id: serde_json::Value,
    pub close_reason: Option<Error>,
    pub launch_failure: Option<Error>,
    pub closed: (),
}


// source: packages/lsp/lsp-stdio/src/framing.ts
#[derive(Clone, Debug, Default)]
pub struct MessageDecoder {
    pub buffer: Buffer,
    pub max_message_bytes: f64,
}


// source: packages/lsp/lsp-stdio/src/host.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HostWorkspace {
    pub target: FsTarget,
    #[serde(rename = "canonicalPath")]
    pub canonical_path: String,
    #[serde(rename = "fileUrl")]
    pub file_url: String,
}


// source: packages/lsp/lsp-stdio/src/host.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HostSource {
    #[serde(rename = "fileUrl")]
    pub file_url: String,
    pub text: String,
}


// source: packages/lsp/lsp-stdio/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspLocalServerConfig {
    pub command: String,
    #[serde(rename = "extensionToLanguage")]
    pub extension_to_language: std::collections::HashMap<String, String>,
    pub args: Option<Vec<String>>,
    pub env: Option<std::collections::HashMap<String, String>>,
    #[serde(rename = "initializationOptions")]
    pub initialization_options: Option<serde_json::Value>,
    pub configuration: Option<serde_json::Value>,
    #[serde(rename = "maxMessageBytes")]
    pub max_message_bytes: Option<f64>,
    #[serde(rename = "maxStderrBytes")]
    pub max_stderr_bytes: Option<f64>,
    #[serde(rename = "maxDocumentBytes")]
    pub max_document_bytes: Option<f64>,
    #[serde(rename = "shutdownTimeoutMs")]
    pub shutdown_timeout_ms: Option<f64>,
    #[serde(rename = "killGraceMs")]
    pub kill_grace_ms: Option<f64>,
}


// source: packages/lsp/lsp-stdio/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub servers: std::collections::HashMap<String, LspLocalServerConfig>,
}


// source: packages/lsp/lsp-stdio/src/index.ts
pub type ResolvedServerConfig = Required<LspLocalServerConfig>;


// source: packages/lsp/lsp-stdio/src/index.ts
pub type WorkspaceKey = serde_json::Value;


// source: packages/lsp/lsp-stdio/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct LspQueryTeardownError {

}


// source: packages/lsp/lsp-stdio/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct LocalLspProvider {
    pub id: LspProviderId,
    pub extension_to_language: Readonly<std::collections::HashMap<String, String>>,
    pub instances: serde_json::Value,
    pub queues: serde_json::Value,
    pub workspace_lookups: serde_json::Value,
    pub lifetime: serde_json::Value,
    pub disposed: serde_json::Value,
}


// source: packages/lsp/lsp-stdio/src/instance.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InstanceSpec {
    #[serde(rename = "workspaceUri")]
    pub workspace_uri: String,
    #[serde(rename = "initializationOptions")]
    pub initialization_options: serde_json::Value,
    #[serde(rename = "shutdownTimeoutMs")]
    pub shutdown_timeout_ms: f64,
}


// source: packages/lsp/lsp-stdio/src/instance.ts
#[derive(Clone, Debug, Default)]
pub struct LspInstance {
    pub connection: LspConnection,
    pub queue: serde_json::Value,
    pub disposed: serde_json::Value,
    pub teardown_promise: (),
    pub process_closed: serde_json::Value,
    pub ready: WireServerCapabilities,
}


// source: packages/lsp/lsp-stdio/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WirePosition {
    pub line: f64,
    pub character: f64,
}


// source: packages/lsp/lsp-stdio/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WireRange {
    pub start: WirePosition,
    pub end: WirePosition,
}


// source: packages/lsp/lsp-stdio/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WireLocation {
    pub uri: String,
    pub range: WireRange,
}


// source: packages/lsp/lsp-stdio/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WireLocationLink {
    #[serde(rename = "targetUri")]
    pub target_uri: String,
    #[serde(rename = "targetSelectionRange")]
    pub target_selection_range: WireRange,
    #[serde(rename = "targetRange")]
    pub target_range: Option<WireRange>,
}


// source: packages/lsp/lsp-stdio/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WireMarkupContent {
    pub kind: String,
    pub value: String,
}


// source: packages/lsp/lsp-stdio/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WireMarkedStringObject {
    pub language: String,
    pub value: String,
}


// source: packages/lsp/lsp-stdio/src/protocol.ts
pub type WireMarkedString = serde_json::Value;


// source: packages/lsp/lsp-stdio/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WireHover {
    pub contents: serde_json::Value,
    pub range: Option<WireRange>,
}


// source: packages/lsp/lsp-stdio/src/protocol.ts
pub type WireTextDocumentSyncKind = serde_json::Value;


// source: packages/lsp/lsp-stdio/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WireTextDocumentSyncOptions {
    #[serde(rename = "openClose")]
    pub open_close: Option<bool>,
    pub change: Option<WireTextDocumentSyncKind>,
}


// source: packages/lsp/lsp-stdio/src/protocol.ts
pub type WireProviderCapability = Option<serde_json::Value>;


// source: packages/lsp/lsp-stdio/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WireServerCapabilities {
    #[serde(rename = "positionEncoding")]
    pub position_encoding: Option<String>,
    #[serde(rename = "textDocumentSync")]
    pub text_document_sync: Option<serde_json::Value>,
    #[serde(rename = "definitionProvider")]
    pub definition_provider: Option<WireProviderCapability>,
    #[serde(rename = "referencesProvider")]
    pub references_provider: Option<WireProviderCapability>,
    #[serde(rename = "implementationProvider")]
    pub implementation_provider: Option<WireProviderCapability>,
    #[serde(rename = "hoverProvider")]
    pub hover_provider: Option<WireProviderCapability>,
}


// source: packages/lsp/lsp/src/brand.ts
pub type LspProviderId = String;


// source: packages/lsp/lsp/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct LspError {

}


// source: packages/lsp/lsp/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Route {
    pub provider: LspProvider,
    #[serde(rename = "languageId")]
    pub language_id: String,
}


// source: packages/lsp/lsp/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct Lsp {
    pub provider_ids: serde_json::Value,
    pub routes: serde_json::Value,
}


// source: packages/lsp/lsp/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum LspOperation {
    #[serde(rename = "goToDefinition")]
    GoToDefinition,
    #[serde(rename = "findReferences")]
    FindReferences,
    #[serde(rename = "goToImplementation")]
    GoToImplementation,
    #[serde(rename = "hover")]
    Hover,
}


// source: packages/lsp/lsp/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspPosition {
    pub line: f64,
    pub character: f64,
}


// source: packages/lsp/lsp/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspRange {
    pub start: LspPosition,
    pub end: LspPosition,
}


// source: packages/lsp/lsp/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspQueryRequest {
    pub operation: LspOperation,
    #[serde(rename = "filePath")]
    pub file_path: String,
    pub position: LspPosition,
    #[serde(rename = "workspaceRoot")]
    pub workspace_root: String,
}


// source: packages/lsp/lsp/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspProviderQuery {
    #[serde(rename = "languageId")]
    pub language_id: String,
}


// source: packages/lsp/lsp/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspLocation {
    pub uri: String,
    pub range: LspRange,
}


// source: packages/lsp/lsp/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspHover {
    pub contents: String,
    pub range: Option<LspRange>,
}


// source: packages/lsp/lsp/src/types.ts
pub type LspQueryResult = serde_json::Value;


// source: packages/lsp/lsp/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspProvider {
    pub id: LspProviderId,
    #[serde(rename = "extensionToLanguage")]
    pub extension_to_language: Readonly<std::collections::HashMap<String, String>>,
}

// omitted interface member MethodSignature query


// source: packages/lsp/lsp/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspService {

}

// omitted interface member MethodSignature registerProvider
// omitted interface member MethodSignature query


// source: packages/lsp/tool-lsp/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "maxLocations")]
    pub max_locations: Option<f64>,
    #[serde(rename = "maxResultChars")]
    pub max_result_chars: Option<f64>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
}


// source: packages/lsp/tool-lsp/src/index.ts
pub type ResolvedConfig = Required<Config>;


// source: packages/lsp/tool-lsp/src/render.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspToolInput {
    pub operation: LspOperation,
    #[serde(rename = "filePath")]
    pub file_path: String,
    pub position: LspPosition,
}


// source: packages/lsp/tool-lsp/src/render.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LspToolArgs {
    pub operation: String,
    pub file_path: String,
    pub line: f64,
    pub character: f64,
}


// source: packages/mcp/mcp-account/src/account.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum McpAccountKind {
    #[serde(rename = "connect")]
    Connect,
    #[serde(rename = "sign-out")]
    SignOut,
    #[serde(rename = "retry")]
    Retry,
}


// source: packages/mcp/mcp-account/src/account.ts
pub type Running = Exclude<serde_json::Value, String>;


// source: packages/mcp/mcp-account/src/account.ts
pub type McpAccountView = ConnectorAccountView<Option<McpManagedServerView>, McpAccountKind, Running>;


// source: packages/mcp/mcp-account/src/account.ts
#[derive(Clone, Debug, Default)]
pub struct ServerAccount {
    pub finished: Option<ConnectorOperationResult<McpAccountKind>>,
    pub listeners: serde_json::Value,
}


// source: packages/mcp/mcp-account/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct McpAccounts {
    pub inject: serde_json::Value,
    pub owner_context: Context,
}


// source: packages/mcp/mcp-account/src/locales.ts
pub type McpAccountKey = serde_json::Value;


// source: packages/mcp/mcp-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpAccountCopy<Text> {
    pub title: Text,
    pub connect: Text,
    pub activation: serde_json::Value,
    pub detail: serde_json::Value,
    #[serde(rename = "signOut")]
    pub sign_out: serde_json::Value,
    pub notice: serde_json::Value,
}


// source: packages/mcp/mcp-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpAccountRegistration {
    pub server: String,
    #[serde(rename = "packageName")]
    pub package_name: String,
    pub copy: McpAccountCopy,
}


// source: packages/mcp/mcp-client/src/config.ts
pub type StdioConfigInput = serde_json::Value;


// source: packages/mcp/mcp-client/src/config.ts
pub type StreamableHttpConfigInput = serde_json::Value;


// source: packages/mcp/mcp-client/src/config.ts
pub type ConfigInput = serde_json::Value;


// source: packages/mcp/mcp-client/src/connection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReconnectConfig {
    pub enabled: Option<bool>,
    #[serde(rename = "initialDelayMs")]
    pub initial_delay_ms: Option<f64>,
    #[serde(rename = "maxDelayMs")]
    pub max_delay_ms: Option<f64>,
    #[serde(rename = "maxAttempts")]
    pub max_attempts: Option<f64>,
}


// source: packages/mcp/mcp-client/src/connection.ts
pub type ResolvedReconnectPolicy = Readonly<Required<ReconnectConfig>>;


// source: packages/mcp/mcp-client/src/connection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionOutcome {
    pub error: Option<serde_json::Value>,
}


// source: packages/mcp/mcp-client/src/connection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionHandle {
    pub ready: ConnectionOutcome,
}

// omitted interface member MethodSignature dispose


// source: packages/mcp/mcp-client/src/credentials.ts
#[derive(Clone, Debug, Default)]
pub struct McpTemplateBinding<T> {
    pub refs: ReadonlySet<String>,
    pub secrets: serde_json::Value,
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
pub type McpLocalErrorCode = serde_json::Value;


// source: packages/mcp/mcp-client/src/diagnostic.ts
#[derive(Clone, Debug, Default)]
pub struct McpLocalError {
    pub code: McpLocalErrorCode,
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
pub type McpToolErrorCode = serde_json::Value;


// source: packages/mcp/mcp-client/src/diagnostic.ts
#[derive(Clone, Debug, Default)]
pub struct McpToolError {
    pub code: McpToolErrorCode,
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
#[derive(Clone, Debug, Default)]
pub struct McpAuthorizationRequired {

}


// source: packages/mcp/mcp-client/src/generation.ts
#[derive(Clone, Debug, Default)]
pub struct McpGeneration {
    pub lifetime: serde_json::Value,
    pub pending: serde_json::Value,
    pub closed: serde_json::Value,
    pub transport: Option<Transport>,
    pub started: serde_json::Value,
    pub close_observed: serde_json::Value,
    pub closing: Option<McpCloseResult>,
}


// source: packages/mcp/mcp-client/src/host.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpServerInstance {
    pub ready: McpConnectionStatusHandle,
}

// omitted interface member MethodSignature dispose


// source: packages/mcp/mcp-client/src/host.ts
#[derive(Clone, Debug, Default)]
pub struct McpClientHost {
    pub owner_context: Context,
}


// source: packages/mcp/mcp-client/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StdioConfig {
    pub transport: String,
    #[serde(rename = "serverName")]
    pub server_name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: std::collections::HashMap<String, String>,
    pub cwd: String,
    #[serde(rename = "toolCallTimeoutMs")]
    pub tool_call_timeout_ms: f64,
    #[serde(rename = "startupTimeoutMs")]
    pub startup_timeout_ms: Option<f64>,
    #[serde(rename = "closeTimeoutMs")]
    pub close_timeout_ms: f64,
    #[serde(rename = "expandTemplates")]
    pub expand_templates: bool,
    #[serde(rename = "failOnStartupError")]
    pub fail_on_startup_error: bool,
    #[serde(rename = "maxInstructionBytes")]
    pub max_instruction_bytes: Option<f64>,
    pub reconnect: Option<ReconnectConfig>,
    #[serde(rename = "toolLoading")]
    pub tool_loading: String,
    #[serde(rename = "catalogDescriptionMaxLength")]
    pub catalog_description_max_length: f64,
}


// source: packages/mcp/mcp-client/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StreamableHttpConfig {
    pub oauth: Option<McpOAuthConfig>,
    pub transport: String,
    #[serde(rename = "serverName")]
    pub server_name: String,
    pub url: String,
    pub headers: std::collections::HashMap<String, String>,
    #[serde(rename = "toolCallTimeoutMs")]
    pub tool_call_timeout_ms: f64,
    #[serde(rename = "startupTimeoutMs")]
    pub startup_timeout_ms: Option<f64>,
    #[serde(rename = "closeTimeoutMs")]
    pub close_timeout_ms: f64,
    #[serde(rename = "expandTemplates")]
    pub expand_templates: bool,
    #[serde(rename = "failOnStartupError")]
    pub fail_on_startup_error: bool,
    #[serde(rename = "maxInstructionBytes")]
    pub max_instruction_bytes: Option<f64>,
    pub reconnect: Option<ReconnectConfig>,
    #[serde(rename = "toolLoading")]
    pub tool_loading: String,
    #[serde(rename = "catalogDescriptionMaxLength")]
    pub catalog_description_max_length: f64,
}


// source: packages/mcp/mcp-client/src/index.ts
pub type Config = serde_json::Value;


// source: packages/mcp/mcp-client/src/oauth-credentials.ts
pub type McpOAuthGrant = Z::Infer<serde_json::Value>;


// source: packages/mcp/mcp-client/src/oauth-credentials.ts
#[derive(Clone, Debug, Default)]
pub struct McpOAuthCredentials {
    pub key: CredentialKey,
}


// source: packages/mcp/mcp-client/src/oauth-options.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpOAuthConfig {
    #[serde(rename = "credentialKey")]
    pub credential_key: String,
    #[serde(rename = "clientId")]
    pub client_id: Option<String>,
    pub scope: Option<String>,
    #[serde(rename = "requestTimeoutMs")]
    pub request_timeout_ms: f64,
    #[serde(rename = "authorizationTimeoutMs")]
    pub authorization_timeout_ms: f64,
}


// source: packages/mcp/mcp-client/src/oauth-options.ts
pub type McpOAuthConfigInput = serde_json::Value;


// source: packages/mcp/mcp-client/src/oauth.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Attempt {
    pub view: McpOAuthAttemptView,
    pub controller: AbortController,
    pub running: (),
    pub done: (),
    #[serde(rename = "removeCallback")]
    pub remove_callback: Option<serde_json::Value>,
}


// source: packages/mcp/mcp-client/src/oauth.ts
#[derive(Clone, Debug, Default)]
pub struct McpOAuthAuthorization {
    pub credentials: McpOAuthCredentials,
    pub binding: McpTemplateBinding<serde_json::Value>,
    pub attempt: Option<Attempt>,
    pub closed: serde_json::Value,
}


// source: packages/mcp/mcp-client/src/probe.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpProbeOptions {
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    #[serde(rename = "maxPages")]
    pub max_pages: Option<f64>,
    #[serde(rename = "maxToolNames")]
    pub max_tool_names: Option<f64>,
    pub signal: Option<AbortSignal>,
}


// source: packages/mcp/mcp-client/src/server-context.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ServerContext {
    pub resources: McpResourceProvider,
    pub catalog: Option<serde_json::Value>,
}

// omitted interface member MethodSignature instructions


// source: packages/mcp/mcp-client/src/status.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpConnectionStatusHandle {

}

// omitted interface member MethodSignature current
// omitted interface member MethodSignature closure
// omitted interface member MethodSignature onChange


// source: packages/mcp/mcp-client/src/status.ts
#[derive(Clone, Debug, Default)]
pub struct McpStatusCell {
    pub value: McpConnectionStatus,
    pub close_result: McpCloseResult,
    pub listeners: serde_json::Value,
}


// source: packages/mcp/mcp-client/src/templates.ts
#[derive(Clone, Debug, Default)]
pub struct MissingTemplateValue {

}


// source: packages/mcp/mcp-client/src/tool-loading.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AgentLoads {
    pub scope: Scope,
    pub names: std::collections::HashSet<String>,
    pub registered: std::collections::HashMap<String, serde_json::Value>,
}


// source: packages/mcp/mcp-client/src/tool-loading.ts
#[derive(Clone, Debug, Default)]
pub struct McpToolLoader {
    pub name: String,
    pub tool: ToolDefinition,
    pub offered: std::collections::HashMap<String, ToolDefinition>,
    pub loads: serde_json::Value,
}


// source: packages/mcp/mcp-client/src/tools.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolBridgeOptions {
    #[serde(rename = "serverName")]
    pub server_name: String,
    #[serde(rename = "toolCallTimeoutMs")]
    pub tool_call_timeout_ms: f64,
    pub signal: AbortSignal,
    pub redact: Option<serde_json::Value>,
    pub loader: Option<McpToolLoader>,
}


// source: packages/mcp/mcp-client/src/tools.ts
#[derive(Clone, Debug, Default)]
pub struct McpToolRegistrationError {

}


// source: packages/mcp/mcp-client/src/tools.ts
pub type ToolDisposers = std::collections::HashMap<String, serde_json::Value>;


// source: packages/mcp/mcp-client/src/tools.ts
pub type McpResult<Structured> = serde_json::Value;


// source: packages/mcp/mcp-client/src/tools.ts
pub type OutputCheck = serde_json::Value;


// source: packages/mcp/mcp-client/src/tools.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpContentBlock {
    pub r#type: String,
    pub text: Option<String>,
    #[serde(rename = "mimeType")]
    pub mime_type: Option<String>,
    pub data: Option<String>,
    pub name: Option<String>,
    pub uri: Option<String>,
}


// source: packages/mcp/mcp-client/src/tools.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PreparedProjection {
    pub value: McpResult,
    pub fallback: Vec<ContentBlock>,
    pub content: Vec<ContentBlock>,
}


// source: packages/mcp/mcp-client/src/tools.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpToolDefinitionOptions {
    pub name: String,
    #[serde(rename = "rawName")]
    pub raw_name: String,
    pub description: String,
    #[serde(rename = "inputSchema")]
    pub input_schema: std::collections::HashMap<String, serde_json::Value>,
    #[serde(rename = "outputSchema")]
    pub output_schema: Option<serde_json::Value>,
    #[serde(rename = "taskRequired")]
    pub task_required: Option<bool>,
}

// omitted interface member MethodSignature call


// source: packages/mcp/mcp-client/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum McpAuthorizationReason {
    #[serde(rename = "missing")]
    Missing,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "binding")]
    Binding,
    #[serde(rename = "rejected")]
    Rejected,
    #[serde(rename = "scope")]
    Scope,
}


// source: packages/mcp/mcp-client/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpCloseResult {
    #[serde(rename = "closeConfirmed")]
    pub close_confirmed: bool,
    #[serde(rename = "cleanupError")]
    pub cleanup_error: Option<String>,
}


// source: packages/mcp/mcp-client/src/types.ts
pub type McpConnectionStatus = serde_json::Value;


// source: packages/mcp/mcp-client/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum McpProbeStage {
    #[serde(rename = "connect")]
    Connect,
    #[serde(rename = "list")]
    List,
}


// source: packages/mcp/mcp-client/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpProbeSuccess {
    pub ok: bool,
    #[serde(rename = "serverInfo")]
    pub server_info: Option<serde_json::Value>,
    #[serde(rename = "toolNames")]
    pub tool_names: Vec<String>,
    pub truncated: bool,
    #[serde(rename = "durationMs")]
    pub duration_ms: f64,
}


// source: packages/mcp/mcp-client/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpProbeFailure {
    pub ok: bool,
    pub stage: McpProbeStage,
    pub message: String,
    #[serde(rename = "durationMs")]
    pub duration_ms: f64,
}


// source: packages/mcp/mcp-client/src/types.ts
pub type McpProbeResult = serde_json::Value;


// source: packages/mcp/mcp-client/src/types.ts
pub type McpOAuthAttemptId = String;


// source: packages/mcp/mcp-client/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpOAuthAttemptView {
    pub id: McpOAuthAttemptId,
    pub phase: String,
    #[serde(rename = "authorizationUrl")]
    pub authorization_url: Option<String>,
    #[serde(rename = "lastError")]
    pub last_error: Option<String>,
}


// source: packages/mcp/mcp-manager/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpManagedServerEntry {
    pub oauth: Option<McpOAuthConfigInput>,
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: std::collections::HashMap<String, String>,
    pub cwd: String,
    pub url: String,
    pub headers: std::collections::HashMap<String, String>,
    pub enabled: bool,
    #[serde(rename = "toolCallTimeoutMs")]
    pub tool_call_timeout_ms: Option<f64>,
    #[serde(rename = "startupTimeoutMs")]
    pub startup_timeout_ms: f64,
    #[serde(rename = "closeTimeoutMs")]
    pub close_timeout_ms: Option<f64>,
    pub reconnect: Option<ReconnectConfig>,
    #[serde(rename = "toolLoading")]
    pub tool_loading: String,
}


// source: packages/mcp/mcp-manager/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub servers: Volatile<std::collections::HashMap<String, McpManagedServerEntry>>,
}


// source: packages/mcp/mcp-manager/src/index.ts
pub type EntryInput = serde_json::Value;


// source: packages/mcp/mcp-manager/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConfigInput {
    pub servers: Option<std::collections::HashMap<String, EntryInput>>,
}


// source: packages/mcp/mcp-manager/src/index.ts
pub type McpServerRegistration = Omit<EntryInput, String>;


// source: packages/mcp/mcp-manager/src/index.ts
pub type ResolvedEntry = VolatileSnapshot<McpManagedServerEntry>;


// source: packages/mcp/mcp-manager/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ManagedRecord {
    pub oauth: Option<McpOAuthAuthorization>,
    #[serde(rename = "signingOut")]
    pub signing_out: Option<bool>,
    #[serde(rename = "entrySnapshot")]
    pub entry_snapshot: ResolvedEntry,
    pub instance: Option<McpServerInstance>,
    pub probes: std::collections::HashMap<AbortController, McpProbeResult>,
    pub failure: Option<McpCloseResult>,
    pub retired: Option<bool>,
    #[serde(rename = "detachStatus")]
    pub detach_status: Option<serde_json::Value>,
}


// source: packages/mcp/mcp-manager/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct McpServerManager {
    pub config: serde_json::Value,
    pub inject: serde_json::Value,
    pub owner_context: Context,
    pub host: McpClientHost,
    pub instances: serde_json::Value,
    pub statuses: serde_json::Value,
    pub registrations: serde_json::Value,
    pub watchers: serde_json::Value,
    pub lifetime: serde_json::Value,
    pub tail: serde_json::Value,
    pub stopped: serde_json::Value,
}


// source: packages/mcp/mcp-manager/src/types.ts
pub type McpManagedServerStatus = serde_json::Value;


// source: packages/mcp/mcp-manager/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpManagedServerView {
    pub authorization: Option<McpOAuthAttemptView>,
    pub name: String,
    pub configured: bool,
    pub status: McpManagedServerStatus,
}


// source: packages/mcp/mcp-resources/src/index.ts
pub type McpResourceRequest = serde_json::Value;


// source: packages/mcp/mcp-resources/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct McpResourceProvider {

}

// omitted interface member MethodSignature request


// source: packages/mcp/mcp-resources/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct ResourceLayer {
    pub servers: serde_json::Value,
    pub dispose_tools: Option<serde_json::Value>,
}


// source: packages/mcp/mcp-resources/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct McpResourceRuntime {
    pub inject: serde_json::Value,
    pub layers: serde_json::Value,
    pub self_ctx: Context,
}


// source: packages/mcp/mcp-resources/src/tools.ts
pub type RequestResource = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BindingInspection {
    pub snapshot: PtcJsonValue,
    pub text: String,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ImageInspectOptions {
    #[serde(rename = "ptcImageCollector")]
    pub ptc_image_collector: Option<Symbol>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PatchableStream {

}

// omitted interface member MethodSignature write


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
#[derive(Clone, Debug, Default)]
pub struct LogBuffer {
    pub bytes: serde_json::Value,
    pub entries: serde_json::Value,
    pub truncated: serde_json::Value,
    pub sink: serde_json::Value,
    pub on_limit: serde_json::Value,
    pub max_bytes: f64,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub type BindingErrorConstructor = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/config.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub launch: Option<LaunchConfig>,
    #[serde(rename = "executionMode")]
    pub execution_mode: Option<String>,
    #[serde(rename = "scriptPersistence")]
    pub script_persistence: Option<bool>,
    #[serde(rename = "replScoped")]
    pub repl_scoped: Option<bool>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    #[serde(rename = "maxTimeoutMs")]
    pub max_timeout_ms: Option<f64>,
    #[serde(rename = "maxOutputBytes")]
    pub max_output_bytes: Option<f64>,
    #[serde(rename = "maxOldGenerationSizeMb")]
    pub max_old_generation_size_mb: Option<f64>,
    #[serde(rename = "maxMessageBytes")]
    pub max_message_bytes: Option<f64>,
    #[serde(rename = "maxPendingCalls")]
    pub max_pending_calls: Option<f64>,
    #[serde(rename = "stopGraceMs")]
    pub stop_grace_ms: Option<f64>,
    #[serde(rename = "graceMs")]
    pub grace_ms: Option<f64>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/config.ts
pub type ResolvedConfig = Required<Config>;


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/async-function.ts
pub type AsyncProgram = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl-evaluator.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScopedReplEvaluatorOptions {
    pub strict: Option<bool>,
    #[serde(rename = "codeGeneration")]
    pub code_generation: Option<bool>,
    #[serde(rename = "finalExpression")]
    pub final_expression: Option<bool>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ScopedReplBindingKind {
    #[serde(rename = "var")]
    Var,
    #[serde(rename = "let")]
    Let,
    #[serde(rename = "const")]
    Const,
    #[serde(rename = "function")]
    Function,
    #[serde(rename = "class")]
    Class,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScopedReplBinding {
    pub name: String,
    pub kind: ScopedReplBindingKind,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScopedReplFinalExpression {
    #[serde(rename = "statementStart")]
    pub statement_start: f64,
    #[serde(rename = "expressionStart")]
    pub expression_start: f64,
    #[serde(rename = "expressionEnd")]
    pub expression_end: f64,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScopedReplScan {
    pub declarations: std::collections::HashMap<String, ScopedReplBindingKind>,
    #[serde(rename = "useStrict")]
    pub use_strict: bool,
    #[serde(rename = "finalExpression")]
    pub final_expression: Option<ScopedReplFinalExpression>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScopedReplRedeclaration {
    pub name: String,
    pub previous: ScopedReplBindingKind,
    pub current: ScopedReplBindingKind,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
pub type ScopedReplCompletion = Option<serde_json::Value>;


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
pub type ScopedReplProgram = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScopedReplScopesOptions {
    pub strict: bool,
    #[serde(rename = "onRedeclaration")]
    pub on_redeclaration: Option<serde_json::Value>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScopedReplCompileOptions {
    pub filename: String,
    pub context: Context,
    #[serde(rename = "finalExpression")]
    pub final_expression: bool,
    #[serde(rename = "importModuleDynamically")]
    pub import_module_dynamically: Option<serde_json::Value>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
pub type ScopedReplFactory = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CarriedValue {
    pub kind: ScopedReplBindingKind,
    pub value: serde_json::Value,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CompiledProgram {
    pub bindings: Vec<ScopedReplBinding>,
    pub getters: Vec<serde_json::Value>,
    pub replaced: std::collections::HashMap<String, CarriedValue>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
#[derive(Clone, Debug, Default)]
pub struct ScopedReplScopes {
    pub options: ScopedReplScopesOptions,
    pub bindings: serde_json::Value,
    pub replaced: std::collections::HashMap<String, CarriedValue>,
    pub compiled: Option<CompiledProgram>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProgramImportRequest {
    pub specifier: String,
    pub referrer: String,
    pub attributes: Readonly<std::collections::HashMap<String, Option<String>>>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/types.ts
pub type ProgramImportResult = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/types.ts
pub type ProgramImportHandler = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProgramEvaluatorOptions {
    #[serde(rename = "reportError")]
    pub report_error: serde_json::Value,
    #[serde(rename = "importHandler")]
    pub import_handler: Option<ProgramImportHandler>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/types.ts
pub type EvaluationResult = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProgramEvaluator {
    pub globals: std::collections::HashMap<String, serde_json::Value>,
}

// omitted interface member MethodSignature evaluate
// omitted interface member MethodSignature close


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TransformState {
    pub body: BlockStatement,
    pub ancestors: Vec<AnyNode>,
    #[serde(rename = "hoistedDeclarationStatements")]
    pub hoisted_declaration_statements: Vec<String>,
    #[serde(rename = "containsAwait")]
    pub contains_await: bool,
    #[serde(rename = "containsReturn")]
    pub contains_return: bool,
}

// omitted interface member MethodSignature replace
// omitted interface member MethodSignature prepend
// omitted interface member MethodSignature append


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub type Visitor = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/execution.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ExecutionMode {
    pub format: PtcProgramFormat,
    #[serde(rename = "retainsState")]
    pub retains_state: bool,
    #[serde(rename = "executionInstructions")]
    pub execution_instructions: String,
}

// omitted interface member MethodSignature stripTypes


// source: packages/ptc-runtime/ptc-runtime-node/src/execution.ts
#[derive(Clone, Debug, Default)]
pub struct NodeExecution {
    pub owners: serde_json::Value,
    pub workers: serde_json::Value,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/evaluation-ended.ts
#[derive(Clone, Debug, Default)]
pub struct ImportEvaluationEndedError {
    pub retains_state: bool,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/module-hooks.ts
#[derive(Clone, Debug, Default)]
pub struct ModuleHooksImportLoader {
    pub identity: serde_json::Value,
    pub bridge_name: serde_json::Value,
    pub bridge_key: serde_json::Value,
    pub hooks: Module::ModuleHooks,
    pub programs: serde_json::Value,
    pub repl_programs: serde_json::Value,
    pub scope: serde_json::Value,
    pub sources: serde_json::Value,
    pub bindings: serde_json::Value,
    pub modules: serde_json::Value,
    pub sequence: serde_json::Value,
    pub closed: serde_json::Value,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/vm-modules.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SourceModule {
    #[serde(rename = "moduleRequests")]
    pub module_requests: Vec<serde_json::Value>,
}

// omitted interface member MethodSignature instantiate
// omitted interface member MethodSignature linkRequests


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/vm-modules.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModuleRecord {
    pub module: Vm::Module,
    pub dependencies: Option<Vec<ModuleRecord>>,
    pub expired: Option<bool>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/vm-modules.ts
pub type ImportResult = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/vm-modules.ts
#[derive(Clone, Debug, Default)]
pub struct VmModuleImportLoader {
    pub modules: serde_json::Value,
    pub files: serde_json::Value,
    pub handler: ProgramImportHandler,
    pub context: Vm::Context,
    pub closed: serde_json::Value,
    pub native_import: serde_json::Value,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LiveRun {
    pub controller: AbortController,
    pub finished: (),
}


// source: packages/ptc-runtime/ptc-runtime-node/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InitializerRegistration {
    pub program: String,
    pub removing: bool,
    pub cleanup: (),
}


// source: packages/ptc-runtime/ptc-runtime-node/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct NodePtcRuntime {
    pub inject: serde_json::Value,
    pub config: serde_json::Value,
    pub language: serde_json::Value,
    pub isolation: serde_json::Value,
    pub execution: ReturnType<serde_json::Value>,
    pub processes: PolicyProcesses,
    pub config: ResolvedConfig,
    pub live: serde_json::Value,
    pub disposed: serde_json::Value,
    pub admitted: serde_json::Value,
    pub initializer: Option<InitializerRegistration>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub type IntrinsicCallable = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub type SnapshotDestination = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub type SnapshotTask = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ArrayWireToken {
    pub kind: String,
    pub length: f64,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ObjectWireToken {
    pub kind: String,
    pub keys: Vec<String>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PtcImageWire {
    pub kind: String,
    pub id: String,
    #[serde(rename = "attachmentId")]
    pub attachment_id: String,
    pub path: String,
    pub width: f64,
    pub height: f64,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub type PtcJsonToken = Option<serde_json::Value>;


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub type PtcJsonWire = Vec<PtcJsonToken>;


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub type DecodeFrame = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/launch.ts
pub type LaunchConfig = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub type IntrinsicCallable = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime-node/src/output-ledger.ts
#[derive(Clone, Debug, Default)]
pub struct OutputLedger {
    pub bytes: serde_json::Value,
    pub entries: serde_json::Value,
    pub truncated: serde_json::Value,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/policy-processes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Process {
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    pub mode: SandboxMode,
    pub release: serde_json::Value,
    pub invalidated: bool,
    pub cleanup: (),
}


// source: packages/ptc-runtime/ptc-runtime-node/src/policy-processes.ts
#[derive(Clone, Debug, Default)]
pub struct PolicyProcesses {
    pub processes: serde_json::Value,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProgramProcess {
    pub env: NodeJS::ProcessEnv,
    pub stdout: PatchableStream,
    pub stderr: PatchableStream,
    #[serde(rename = "exitCode")]
    pub exit_code: Option<serde_json::Value>,
    #[serde(rename = "emitWarning")]
    pub emit_warning: Option<serde_json::Value>,
}

// omitted interface member MethodSignature chdir


// source: packages/ptc-runtime/ptc-runtime-node/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Evaluation {
    pub logs: LogBuffer,
    #[serde(rename = "maxOutputBytes")]
    pub max_output_bytes: f64,
    pub active: bool,
    pub reusable: bool,
    pub revoked: bool,
}

// omitted interface member MethodSignature finish


// source: packages/ptc-runtime/ptc-runtime-node/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BindingResult {
    pub value: PtcJsonWire,
    pub inspection: Option<String>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProgramBootData {
    pub code: String,
    pub initialization: Option<String>,
    #[serde(rename = "programFormat")]
    pub program_format: Option<PtcProgramFormat>,
    #[serde(rename = "retainsState")]
    pub retains_state: bool,
    #[serde(rename = "discardCompletion")]
    pub discard_completion: Option<bool>,
    pub namespaces: Vec<serde_json::Value>,
    #[serde(rename = "maxOutputBytes")]
    pub max_output_bytes: f64,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProgramResult {
    pub value: Option<PtcJsonWire>,
    #[serde(rename = "outputTruncated")]
    pub output_truncated: Option<bool>,
    pub error: Option<serde_json::Value>,
}


// source: packages/ptc-runtime/ptc-runtime-node/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HostMethods {

}

// omitted interface member MethodSignature ready
// omitted interface member MethodSignature initialized
// omitted interface member MethodSignature invoke
// omitted interface member MethodSignature log
// omitted interface member MethodSignature image
// omitted interface member MethodSignature outputLimit


// source: packages/ptc-runtime/ptc-runtime-node/src/protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProgramMethods {

}

// omitted interface member MethodSignature run
// omitted interface member MethodSignature revoke
// omitted interface member MethodSignature discardOutput


// source: packages/ptc-runtime/ptc-runtime-node/src/worker.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Evaluation {
    pub settled: bool,
    pub completion: Option<ReturnType<serde_json::Value>>,
    pub data: ProgramBootData,
    pub spec: PtcRunSpec,
    pub bindings: std::collections::HashMap<String, PtcBindingNamespace>,
    pub invoke: serde_json::Value,
    pub pending: f64,
    #[serde(rename = "pendingBytes")]
    pub pending_bytes: f64,
}

// omitted interface member MethodSignature admit
// omitted interface member MethodSignature truncateOutput
// omitted interface member MethodSignature finish


// source: packages/ptc-runtime/ptc-runtime-node/src/worker.ts
#[derive(Clone, Debug, Default)]
pub struct ProgramWorker {
    pub unregister: Option<serde_json::Value>,
    pub confined: Option<ConfinedArgv>,
    pub handle: SubprocessHandle,
    pub channel: BirpcReturn<ProgramMethods, HostMethods>,
    pub active: Option<Evaluation>,
    pub running: serde_json::Value,
    pub cleanup_pending: serde_json::Value,
    pub ready: serde_json::Value,
    pub stderr: serde_json::Value,
    pub control_failure: Option<String>,
    pub termination: Option<bool>,
    pub starting: (),
    pub exit_outcome: SubprocessOutcome,
    pub images: serde_json::Value,
    pub controller: serde_json::Value,
    pub closed: serde_json::Value,
}


// source: packages/ptc-runtime/ptc-runtime/src/image.ts
#[derive(Clone, Debug, Default)]
pub struct PtcImage {
    pub path: String,
    pub attachment: Readonly<ImageAttachmentRef>,
}


// source: packages/ptc-runtime/ptc-runtime/src/index.ts
pub type PtcRuntimeErrorCode = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct PtcRuntimeError {
    pub code: PtcRuntimeErrorCode,
}


// source: packages/ptc-runtime/ptc-runtime/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct PtcRuntime {
    pub language: String,
    pub isolation: String,
}


// source: packages/ptc-runtime/ptc-runtime/src/inspectable-value.ts
#[derive(Clone, Debug, Default)]
pub struct PtcInspectableValue {
    pub value: serde_json::Value,
    pub text: String,
}


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
pub type PtcOutput = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum PtcProgramFormat {
    #[serde(rename = "function-body")]
    FunctionBody,
    #[serde(rename = "repl")]
    Repl,
    #[serde(rename = "script")]
    Script,
    #[serde(rename = "scoped-repl")]
    ScopedRepl,
}


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
pub type PtcBindingFunction = serde_json::Value;


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
pub type PtcJsonValue = Option<serde_json::Value>;


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PtcBindingErrorClass {
    pub name: String,
    #[serde(rename = "memberNameProperty")]
    pub member_name_property: String,
}


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PtcBindingNamespace {
    pub global: String,
    pub functions: std::collections::HashMap<String, PtcBindingFunction>,
    #[serde(rename = "errorClass")]
    pub error_class: Option<PtcBindingErrorClass>,
}


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PtcRunRequest {
    pub program: String,
    #[serde(rename = "discardCompletion")]
    pub discard_completion: Option<bool>,
    #[serde(rename = "stateOwner")]
    pub state_owner: Option<serde_json::Value>,
    pub bindings: Vec<PtcBindingNamespace>,
    pub cwd: Option<String>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    #[serde(rename = "sandboxPolicy")]
    pub sandbox_policy: Option<SandboxExecutionPolicy>,
    pub signal: Option<AbortSignal>,
}


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PtcRunSpec {
    pub cwd: String,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
}


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PtcRunSandbox {
    pub mode: SandboxMode,
    pub denied: bool,
    pub enforcement: Option<SandboxEnforcement>,
}


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PtcRunFailure {
    pub kind: String,
    pub message: String,
}


// source: packages/ptc-runtime/ptc-runtime/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PtcRunResult {
    pub sandbox: Option<PtcRunSandbox>,
    pub value: Option<PtcJsonValue>,
    pub output: Vec<PtcOutput>,
    #[serde(rename = "outputTruncated")]
    pub output_truncated: Option<bool>,
    pub error: Option<PtcRunFailure>,
}


// source: packages/sandbox/sandbox-local/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "runnerCommand")]
    pub runner_command: Option<Vec<String>>,
    #[serde(rename = "runnerFailureSignatures")]
    pub runner_failure_signatures: Option<Vec<String>>,
    #[serde(rename = "probeTimeoutMs")]
    pub probe_timeout_ms: Option<f64>,
}


// source: packages/sandbox/sandbox-local/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SandboxInternals {
    pub platform: Option<String>,
    pub chain: Option<Vec<serde_json::Value>>,
    #[serde(rename = "probeBwrap")]
    pub probe_bwrap: Option<serde_json::Value>,
    #[serde(rename = "probeLandlock")]
    pub probe_landlock: Option<serde_json::Value>,
    #[serde(rename = "probeSeatbelt")]
    pub probe_seatbelt: Option<serde_json::Value>,
    #[serde(rename = "landlockLauncher")]
    pub landlock_launcher: Option<String>,
    #[serde(rename = "seatbeltExec")]
    pub seatbelt_exec: Option<String>,
    #[serde(rename = "windowsAclRunnerArgs")]
    pub windows_acl_runner_args: Option<Vec<String>>,
    #[serde(rename = "windowsAclRunnerEntry")]
    pub windows_acl_runner_entry: Option<String>,
    #[serde(rename = "probeWindowsAcl")]
    pub probe_windows_acl: Option<serde_json::Value>,
    #[serde(rename = "rmTempDir")]
    pub rm_temp_dir: Option<serde_json::Value>,
}


// source: packages/sandbox/sandbox-local/src/index.ts
pub type SelectedRunner = serde_json::Value;


// source: packages/sandbox/sandbox-local/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AclTempCapability {
    pub dir: String,
    #[serde(rename = "writeSid")]
    pub write_sid: String,
    pub grant: AclWriteGrant,
}


// source: packages/sandbox/sandbox-local/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct LocalSandboxProvider {
    pub config: Z<Config>,
    pub internals: SandboxInternals,
    pub runner_command: Option<Vec<String>>,
    pub configured_runner_failure_signatures: Vec<String>,
    pub probe_timeout_ms: f64,
    pub selected_runner: Option<serde_json::Value>,
    pub workspace_grants: serde_json::Value,
    pub temp_capabilities: serde_json::Value,
}


// source: packages/sandbox/sandbox-policy/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub mode: Option<SandboxMode>,
    #[serde(rename = "workspaceRoot")]
    pub workspace_root: Option<String>,
    #[serde(rename = "additionalWritableRoots")]
    pub additional_writable_roots: Option<Vec<String>>,
}


// source: packages/sandbox/sandbox-policy/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SandboxPolicyRequest {
    pub session: Option<Session>,
    pub mode: Option<SandboxMode>,
}


// source: packages/sandbox/sandbox-policy/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SandboxPolicyService {
    pub config: Z<Config>,
    pub inject: serde_json::Value,
    pub default_mode: SandboxMode,
    pub workspace_root: String,
    pub additional_writable_roots: Option<Vec<String>>,
    pub writable_root_registrations: serde_json::Value,
    pub sandbox_mode_projection_handle: ProjectionHandle<Option<SandboxMode>>,
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub type LabelEdit = serde_json::Value;


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub type Koffi = serde_json::Value;


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub type Ptr = ReturnType<serde_json::Value>;


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Win32Bindings {

}

// omitted interface member MethodSignature openProcess
// omitted interface member MethodSignature openProcessToken
// omitted interface member MethodSignature localAlloc
// omitted interface member MethodSignature localFree
// omitted interface member MethodSignature convertStringSidToSidW
// omitted interface member MethodSignature createWellKnownSid
// omitted interface member MethodSignature isValidSid
// omitted interface member MethodSignature getLengthSid
// omitted interface member MethodSignature copySid
// omitted interface member MethodSignature getTokenInformation
// omitted interface member MethodSignature setTokenInformation
// omitted interface member MethodSignature createRestrictedToken
// omitted interface member MethodSignature setEntriesInAclW
// omitted interface member MethodSignature initializeAcl
// omitted interface member MethodSignature addMandatoryAce
// omitted interface member MethodSignature setNamedSecurityInfoW
// omitted interface member MethodSignature getNamedSecurityInfoW
// omitted interface member MethodSignature getTempPathW
// omitted interface member MethodSignature setEnvironmentVariableW
// omitted interface member MethodSignature setConsoleCtrlHandler
// omitted interface member MethodSignature createFileW
// omitted interface member MethodSignature lockFileEx
// omitted interface member MethodSignature unlockFileEx


// source: packages/sandbox/sandbox-windows-acl/src/grant.ts
#[derive(Clone, Debug, Default)]
pub struct AclWriteGrant {
    pub write_sid: String,
    pub api: Win32Bindings,
    pub sid_ptr: NativePtr,
    pub low_label_sid_ptr: NativePtr,
    pub world_sid_ptr: NativePtr,
    pub revocable_paths: Vec<String>,
    pub standing_paths: Vec<String>,
}


// source: packages/sandbox/sandbox-windows-acl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AclSandboxOptions {
    #[serde(rename = "writableDirs")]
    pub writable_dirs: Vec<String>,
    #[serde(rename = "tempDir")]
    pub temp_dir: Option<String>,
    #[serde(rename = "writeSid")]
    pub write_sid: Option<String>,
    #[serde(rename = "tempWriteSid")]
    pub temp_write_sid: Option<String>,
    pub mode: String,
    #[serde(rename = "manageDacls")]
    pub manage_dacls: Option<bool>,
}


// source: packages/sandbox/sandbox-windows-acl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AclSandboxSpawnOptions {
    pub command: String,
    pub args: Option<Vec<String>>,
    pub cwd: Option<String>,
    pub stdio: Option<String>,
    #[serde(rename = "controlFileDescriptor")]
    pub control_file_descriptor: Option<f64>,
}


// source: packages/sandbox/sandbox-windows-acl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AclSandboxChildResult {
    pub stdout: Buffer,
    pub stderr: Buffer,
    #[serde(rename = "exitCode")]
    pub exit_code: f64,
}


// source: packages/sandbox/sandbox-windows-acl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AclSandboxChild {
    pub pid: f64,
}

// omitted interface member MethodSignature wait


// source: packages/sandbox/sandbox-windows-acl/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct AclSandbox {
    pub writable_dirs: Vec<String>,
    pub write_sid: Option<String>,
    pub temp_write_sid: Option<String>,
    pub mode: String,
    pub temp_dir_option: Option<String>,
    pub manage_dacls: bool,
    pub temp_dir_resolved: Option<String>,
    pub api: Option<Win32Bindings>,
    pub token: Option<NativePtr>,
    pub write_sid_ptr: Option<NativePtr>,
    pub temp_write_sid_ptr: Option<NativePtr>,
    pub sid_allocations: Vec<NativePtr>,
    pub granted_paths: Vec<serde_json::Value>,
}


// source: packages/sandbox/sandbox-windows-acl/src/runner.ts
#[derive(Clone, Debug, Default)]
pub struct RunnerFailure {

}


// source: packages/sandbox/sandbox-windows-acl/src/runner.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ParsedArgs {
    pub workspace: String,
    pub temp: String,
    pub mode: String,
    #[serde(rename = "writeSid")]
    pub write_sid: Option<String>,
    #[serde(rename = "tempWriteSid")]
    pub temp_write_sid: Option<String>,
    pub command: String,
    pub args: Vec<String>,
}


// source: packages/sandbox/sandbox-windows-acl/src/spawn.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpawnedNative {

}


// source: packages/sandbox/sandbox-windows-acl/src/spawn.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpawnedInherited {

}


// source: packages/sandbox/sandbox-windows-acl/src/token.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RestrictingSidSet {
    pub world: NativePtr,
}


// source: packages/sandbox/sandbox/src/diagnostics.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RunnerFailureMatch {
    pub detail: String,
}


// source: packages/sandbox/sandbox/src/escalation.ts
pub type SandboxEscalationErrorCode = serde_json::Value;


// source: packages/sandbox/sandbox/src/escalation.ts
#[derive(Clone, Debug, Default)]
pub struct SandboxEscalationError {
    pub code: SandboxEscalationErrorCode,
}


// source: packages/sandbox/sandbox/src/escalation.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum EscalationOutcome {
    #[serde(rename = "allowed-once")]
    AllowedOnce,
    #[serde(rename = "rejected")]
    Rejected,
    #[serde(rename = "cancelled")]
    Cancelled,
    #[serde(rename = "unavailable")]
    Unavailable,
}


// source: packages/sandbox/sandbox/src/escalation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EscalationApprover<A, C> {

}

// omitted interface member MethodSignature request


// source: packages/sandbox/sandbox/src/escalation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EscalationApproval<A, C> {
    pub approver: Option<EscalationApprover<A, C>>,
    pub agent: Option<A>,
    #[serde(rename = "callId")]
    pub call_id: C,
    #[serde(rename = "toolName")]
    pub tool_name: String,
    pub signal: Option<AbortSignal>,
}


// source: packages/sandbox/sandbox/src/escalation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EscalationRequest {
    #[serde(rename = "requestedMode")]
    pub requested_mode: String,
    pub justification: String,
    #[serde(rename = "effectiveMode")]
    pub effective_mode: SandboxMode,
    pub subject: String,
}


// source: packages/sandbox/sandbox/src/index.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SandboxMode {
    #[serde(rename = "read-only")]
    ReadOnly,
    #[serde(rename = "workspace-write")]
    WorkspaceWrite,
    #[serde(rename = "danger-full-access")]
    DangerFullAccess,
}


// source: packages/sandbox/sandbox/src/index.ts
pub type ConfinedSandboxMode = Exclude<SandboxMode, String>;


// source: packages/sandbox/sandbox/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SandboxExecutionPolicy {
    pub mode: SandboxMode,
    #[serde(rename = "workspaceRoot")]
    pub workspace_root: String,
    #[serde(rename = "additionalWritableRoots")]
    pub additional_writable_roots: Option<Vec<String>>,
    #[serde(rename = "sessionId")]
    pub session_id: Option<SessionId>,
}


// source: packages/sandbox/sandbox/src/index.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SandboxEnforcement {
    #[serde(rename = "full")]
    Full,
    #[serde(rename = "partial")]
    Partial,
}


// source: packages/sandbox/sandbox/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SandboxPolicy {
    pub mode: ConfinedSandboxMode,
}


// source: packages/sandbox/sandbox/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RunnerFailureRule {
    #[serde(rename = "allowedExitCodes")]
    pub allowed_exit_codes: Option<Vec<f64>>,
    #[serde(rename = "fatalSignatures")]
    pub fatal_signatures: Vec<String>,
    #[serde(rename = "informationalLines")]
    pub informational_lines: Option<Vec<String>>,
}


// source: packages/sandbox/sandbox/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConfinedArgv {
    pub argv: Vec<String>,
    pub enforcement: SandboxEnforcement,
    #[serde(rename = "denialSignatures")]
    pub denial_signatures: Vec<String>,
    #[serde(rename = "runnerFailureRules")]
    pub runner_failure_rules: Vec<RunnerFailureRule>,
}


// source: packages/sandbox/sandbox/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SandboxUnavailableError {

}


// source: packages/sandbox/sandbox/src/index.ts
pub type SandboxPreparationErrorCode = serde_json::Value;


// source: packages/sandbox/sandbox/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SandboxPreparationError {
    pub code: SandboxPreparationErrorCode,
}


// source: packages/sandbox/sandbox/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SandboxProvider {

}


// source: packages/sandbox/sandbox/src/roots.ts
#[derive(Clone, Debug, Default)]
pub struct SandboxInvalidRootError {

}


// source: packages/shell/bash-local/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub cwd: Volatile<Option<String>>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Volatile<f64>,
    #[serde(rename = "maxTimeoutMs")]
    pub max_timeout_ms: Volatile<f64>,
    #[serde(rename = "maxOutputBytes")]
    pub max_output_bytes: Volatile<f64>,
    #[serde(rename = "maxSpillBytes")]
    pub max_spill_bytes: Volatile<f64>,
    #[serde(rename = "graceMs")]
    pub grace_ms: Volatile<f64>,
}


// source: packages/shell/bash-local/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct LocalBashExecutor {
    pub inject: serde_json::Value,
    pub config: serde_json::Value,
}


// source: packages/shell/bash-sandbox/src/index.ts
pub type Config = LocalConfig;


// source: packages/shell/bash-sandbox/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SandboxBashExecutor {
    pub inject: serde_json::Value,
    pub mode: SandboxMode,
    pub process_facts: serde_json::Value,
}


// source: packages/shell/pwsh-local/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub cwd: Volatile<Option<String>>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Volatile<f64>,
    #[serde(rename = "maxTimeoutMs")]
    pub max_timeout_ms: Volatile<f64>,
    #[serde(rename = "maxOutputBytes")]
    pub max_output_bytes: Volatile<f64>,
    #[serde(rename = "maxSpillBytes")]
    pub max_spill_bytes: Volatile<f64>,
    #[serde(rename = "graceMs")]
    pub grace_ms: Volatile<f64>,
    #[serde(rename = "pwshPath")]
    pub pwsh_path: Volatile<Option<String>>,
}


// source: packages/shell/pwsh-local/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct PwshLocalExecutor {
    pub inject: serde_json::Value,
    pub config: serde_json::Value,
    pub declared_pwsh_path: Option<String>,
    pub resolved_pwsh_path: String,
}


// source: packages/shell/pwsh-sandbox/src/helpers.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RunnerFailureMatch {
    pub detail: String,
}


// source: packages/shell/pwsh-sandbox/src/index.ts
pub type Config = LocalConfig;


// source: packages/shell/pwsh-sandbox/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SandboxPwshExecutor {
    pub inject: serde_json::Value,
    pub mode: SandboxMode,
    pub process_facts: serde_json::Value,
}


// source: packages/shell/shell-env/src/error.ts
pub type ShellEnvErrorCode = serde_json::Value;


// source: packages/shell/shell-env/src/error.ts
#[derive(Clone, Debug, Default)]
pub struct ShellEnvError {
    pub code: ShellEnvErrorCode,
}


// source: packages/shell/shell-env/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "dshHome")]
    pub dsh_home: Option<String>,
}


// source: packages/shell/shell-env/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BashEnvVariable {
    pub description: String,
}


// source: packages/shell/shell-env/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BashEnvContributor {
    pub name: String,
    pub variables: Readonly<std::collections::HashMap<DshEnvironmentKey, BashEnvVariable>>,
}

// omitted interface member MethodSignature resolve


// source: packages/shell/shell-env/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BashEnvVariableInfo {
    pub contributor: String,
    pub key: DshEnvironmentKey,
}


// source: packages/shell/shell-env/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct ShellEnvRegistry {
    pub contributors: serde_json::Value,
    pub key_owners: serde_json::Value,
    pub dsh_home: String,
}


// source: packages/shell/shell/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct ShellExecutor {

}


// source: packages/shell/shell/src/render.ts
pub type ParsedExitStatus = serde_json::Value;


// source: packages/shell/shell/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShellObservedStreams {
    pub stdout: SubprocessOutputReader,
    pub stderr: SubprocessOutputReader,
}


// source: packages/shell/shell/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShellSandboxInfo {
    pub mode: SandboxMode,
    pub denied: bool,
    pub enforcement: Option<SandboxEnforcement>,
    #[serde(rename = "runnerFailed")]
    pub runner_failed: Option<bool>,
}


// source: packages/shell/shell/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ShellExpiryPolicy {
    #[serde(rename = "kill")]
    Kill,
    #[serde(rename = "none")]
    None,
}


// source: packages/shell/shell/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShellExecRequest {
    pub command: String,
    pub workdir: Option<String>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    #[serde(rename = "onExpiry")]
    pub on_expiry: Option<ShellExpiryPolicy>,
    #[serde(rename = "stdoutMaxBytes")]
    pub stdout_max_bytes: Option<f64>,
    pub signal: Option<AbortSignal>,
    pub stdin: Option<String>,
    pub env: Option<std::collections::HashMap<String, String>>,
    #[serde(rename = "dshEnv")]
    pub dsh_env: Option<DshEnvironment>,
    #[serde(rename = "sandboxPolicy")]
    pub sandbox_policy: Option<SandboxExecutionPolicy>,
}


// source: packages/shell/shell/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShellExecSpec {
    pub command: String,
    pub workdir: String,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: f64,
    #[serde(rename = "onExpiry")]
    pub on_expiry: ShellExpiryPolicy,
    #[serde(rename = "stdoutMaxBytes")]
    pub stdout_max_bytes: f64,
    pub signal: Option<AbortSignal>,
    pub stdin: Option<String>,
    pub env: Option<std::collections::HashMap<String, String>>,
    #[serde(rename = "dshEnv")]
    pub dsh_env: Option<DshEnvironment>,
    #[serde(rename = "sandboxPolicy")]
    pub sandbox_policy: Option<SandboxExecutionPolicy>,
}


// source: packages/shell/shell/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShellRunResult {
    #[serde(rename = "exitCode")]
    pub exit_code: Option<f64>,
    pub signal: Option<NodeJS::Signals>,
    #[serde(rename = "timedOut")]
    pub timed_out: bool,
    pub aborted: bool,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: f64,
    pub stdout: CollectedOutput,
    pub stderr: CollectedOutput,
    pub sandbox: Option<ShellSandboxInfo>,
}


// source: packages/shell/shell/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ShellProcessStatus {
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "killed")]
    Killed,
}


// source: packages/shell/shell/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShellProcessRead {
    pub delta: String,
    pub lossy: bool,
    #[serde(rename = "stdoutSpillPath")]
    pub stdout_spill_path: Option<String>,
    #[serde(rename = "stderrSpillPath")]
    pub stderr_spill_path: Option<String>,
}


// source: packages/shell/shell/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShellProcess {
    pub status: ShellProcessStatus,
    #[serde(rename = "exitCode")]
    pub exit_code: Option<f64>,
    pub signal: Option<NodeJS::Signals>,
    pub done: (),
    pub sandbox: Option<ShellSandboxInfo>,
    pub observed: ShellObservedStreams,
}

// omitted interface member MethodSignature readOutput
// omitted interface member MethodSignature kill


// source: packages/shell/shell/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShellExecution {

}

// omitted interface member MethodSignature result


// source: packages/shell/tool-bash-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResolvedConfig {
    #[serde(rename = "backendType")]
    pub backend_type: String,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: f64,
    #[serde(rename = "maxOutputChars")]
    pub max_output_chars: f64,
    pub description: String,
}


// source: packages/shell/tool-bash-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandMarkers {
    pub start: String,
    pub end: String,
}


// source: packages/shell/tool-bash-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RetainedOutput {
    pub text: String,
    pub truncated: bool,
}


// source: packages/shell/tool-bash-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CapturedOutput {
    pub text: String,
    pub incomplete: bool,
    #[serde(rename = "exitCode")]
    pub exit_code: Option<f64>,
}


// source: packages/shell/tool-bash-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PersistentShells {

}

// omitted interface member MethodSignature get
// omitted interface member MethodSignature reset


// source: packages/shell/tool-bash-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "backendType")]
    pub backend_type: Option<String>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    #[serde(rename = "maxOutputChars")]
    pub max_output_chars: Option<f64>,
    pub description: Option<String>,
}


// source: packages/shell/tool-bash/src/background.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessJobHooks {

}

// omitted interface member MethodSignature failure


// source: packages/shell/tool-bash/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "enableRunInBackground")]
    pub enable_run_in_background: Option<bool>,
    #[serde(rename = "promoteOnTimeout")]
    pub promote_on_timeout: Option<bool>,
}


// source: packages/shell/tool-bash/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BashToolArgs {
    pub command: String,
    pub description: String,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    pub workdir: Option<String>,
    pub run_in_background: Option<bool>,
    pub sandbox_permissions: Option<String>,
    pub justification: Option<String>,
}


// source: packages/shell/tool-bash/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AdvertisedArgs {
    pub escalation: bool,
    pub background: bool,
}


// source: packages/shell/tool-bash/src/index.ts
pub type BashCallArgs = serde_json::Value;


// source: packages/shell/tool-bash/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StartedJob {
    pub id: JobId,
    pub process: Option<serde_json::Value>,
    pub stopped: Option<serde_json::Value>,
    pub failure: Option<serde_json::Value>,
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResolvedConfig {
    #[serde(rename = "backendType")]
    pub backend_type: String,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: f64,
    #[serde(rename = "maxOutputChars")]
    pub max_output_chars: f64,
    pub description: String,
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandMarkers {
    pub start: String,
    pub end: String,
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RetainedOutput {
    pub text: String,
    pub truncated: bool,
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CapturedOutput {
    pub text: String,
    pub incomplete: bool,
    #[serde(rename = "exitCode")]
    pub exit_code: Option<f64>,
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PersistentShells {

}

// omitted interface member MethodSignature get
// omitted interface member MethodSignature reset


// source: packages/shell/tool-pwsh-persistent/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "backendType")]
    pub backend_type: Option<String>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    #[serde(rename = "maxOutputChars")]
    pub max_output_chars: Option<f64>,
    pub description: Option<String>,
}


// source: packages/shell/tool-pwsh/src/background.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessJobHooks {

}

// omitted interface member MethodSignature failure


// source: packages/shell/tool-pwsh/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "enableRunInBackground")]
    pub enable_run_in_background: Option<bool>,
    #[serde(rename = "promoteOnTimeout")]
    pub promote_on_timeout: Option<bool>,
}


// source: packages/shell/tool-pwsh/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PwshToolArgs {
    pub command: String,
    pub description: String,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    pub workdir: Option<String>,
    pub run_in_background: Option<bool>,
    pub sandbox_permissions: Option<String>,
    pub justification: Option<String>,
}


// source: packages/shell/tool-pwsh/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PwshForegroundResult {
    pub cwd: String,
    pub kind: String,
    #[serde(rename = "exitCode")]
    pub exit_code: Option<f64>,
    pub signal: Option<NodeJS::Signals>,
    #[serde(rename = "timedOut")]
    pub timed_out: bool,
    pub aborted: bool,
    pub stopped: Option<String>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: f64,
    pub stdout: serde_json::Value,
    pub stderr: serde_json::Value,
    pub sandbox: Option<serde_json::Value>,
}


// source: packages/shell/tool-pwsh/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AdvertisedArgs {
    pub escalation: bool,
    pub background: bool,
}


// source: packages/shell/tool-pwsh/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StartedJob {
    pub id: JobId,
    pub process: Option<serde_json::Value>,
    pub stopped: Option<serde_json::Value>,
    pub failure: Option<serde_json::Value>,
}


// source: packages/shell/tool-pwsh/src/render.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RenderablePwshResult {
    #[serde(rename = "exitCode")]
    pub exit_code: Option<f64>,
    pub signal: Option<String>,
    #[serde(rename = "timedOut")]
    pub timed_out: bool,
    pub stopped: Option<String>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: f64,
    pub stdout: CollectedOutput,
    pub stderr: CollectedOutput,
    pub sandbox: Option<ShellSandboxInfo>,
}


// source: packages/ssh/fs-ssh/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SshFileSystem {
    pub inject: serde_json::Value,
}


// source: packages/ssh/sandbox-ssh/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SshSandboxProvider {
    pub inject: serde_json::Value,
}


// source: packages/ssh/ssh/src/helper-processes.ts
pub type Request = Z::Infer<serde_json::Value>;


// source: packages/ssh/ssh/src/helper-processes.ts
pub type Completion = Z::Infer<serde_json::Value>;


// source: packages/ssh/ssh/src/helper-processes.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum Channel {
    #[serde(rename = "stdin")]
    Stdin,
    #[serde(rename = "stdout")]
    Stdout,
    #[serde(rename = "stderr")]
    Stderr,
    #[serde(rename = "control")]
    Control,
    #[serde(rename = "terminal")]
    Terminal,
}


// source: packages/ssh/ssh/src/helper-processes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Endpoint {
    pub server: Server,
    pub connected: Socket,
    pub pending: std::collections::HashSet<Socket>,
    pub socket: Option<Socket>,
}


// source: packages/ssh/ssh/src/helper-processes.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessRecord {
    pub request: Request,
    pub directory: String,
    pub endpoints: Partial<std::collections::HashMap<Channel, Endpoint>>,
    pub controller: AbortController,
    pub preparing: (),
    pub release: (),
    pub ordinary: Option<SubprocessHandle>,
    pub terminal: Option<SubprocessTerminalHandle>,
    pub start: (),
    pub done: Option<Completion>,
    pub expiry: NodeJS::Timeout,
}


// source: packages/ssh/ssh/src/helper-processes.ts
#[derive(Clone, Debug, Default)]
pub struct CollectedOutputForwarder {
    pub peer: SshRpcPeer,
    pub dirty: serde_json::Value,
    pub stopped: serde_json::Value,
    pub running: (),
}


// source: packages/ssh/ssh/src/helper-processes.ts
#[derive(Clone, Debug, Default)]
pub struct RemoteProcesses {
    pub records: serde_json::Value,
    pub completed: serde_json::Value,
    pub cleanups: serde_json::Value,
    pub closing: serde_json::Value,
    pub report_spill_failure: SpillFailureReporter,
}


// source: packages/ssh/ssh/src/helper.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HelperTransport {
    pub input: Readable,
    pub output: Writable,
    #[serde(rename = "entryPath")]
    pub entry_path: String,
    pub kind: String,
    pub signal: AbortSignal,
}


// source: packages/ssh/ssh/src/index.ts
pub type Hello = Z::Infer<serde_json::Value>;


// source: packages/ssh/ssh/src/index.ts
pub type HelperLaunch = serde_json::Value;


// source: packages/ssh/ssh/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub host: String,
    pub launch: HelperLaunch,
    pub helper: String,
    #[serde(rename = "helperHash")]
    pub helper_hash: String,
    pub workspace: String,
    #[serde(rename = "requestTimeoutMs")]
    pub request_timeout_ms: Option<f64>,
    #[serde(rename = "maxFrameBytes")]
    pub max_frame_bytes: Option<f64>,
    #[serde(rename = "maxPending")]
    pub max_pending: Option<f64>,
    #[serde(rename = "leaseMs")]
    pub lease_ms: Option<f64>,
}


// source: packages/ssh/ssh/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SshConnection {
    pub config: Schema<Config>,
    pub ready: Hello,
    pub rpc: Option<SshRpcPeer>,
    pub child: Option<ChildProcessWithoutNullStreams>,
    pub child_closed: (),
    pub directory: Option<String>,
    pub heartbeat: Option<NodeJS::Timeout>,
    pub closed: serde_json::Value,
    pub lifetime: serde_json::Value,
    pub operations: serde_json::Value,
    pub disposal: (),
    pub failure: Option<Error>,
    pub sockets: serde_json::Value,
    pub next_socket: serde_json::Value,
    pub config: Required<Config>,
    pub remote: Option<Hello>,
}


// source: packages/ssh/ssh/src/protocol.ts
pub type RequestClass = serde_json::Value;


// source: packages/ssh/ssh/src/protocol.ts
pub type SshRpcRequestId = String;


// source: packages/ssh/ssh/src/protocol.ts
pub type Frame = Z::Infer<serde_json::Value>;


// source: packages/ssh/ssh/src/protocol.ts
pub type RequestHandler = serde_json::Value;


// source: packages/ssh/ssh/src/protocol.ts
#[derive(Clone, Debug, Default)]
pub struct RemoteOperationError {

}


// source: packages/ssh/ssh/src/protocol.ts
#[derive(Clone, Debug, Default)]
pub struct SshRpcPeer {
    pub pending: serde_json::Value,
    pub active: serde_json::Value,
    pub write_tail: serde_json::Value,
    pub queued_bytes: serde_json::Value,
    pub failure: Option<Error>,
}


// source: packages/ssh/ssh/src/schemas.ts
pub type SshProcessId = String;


// source: packages/ssh/ssh/src/schemas.ts
pub type SshTextStreamId = String;


// source: packages/ssh/ssh/src/schemas.ts
pub type SshStreamEndpoint = Z::Infer<serde_json::Value>;


// source: packages/ssh/subprocess-ssh/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct RemoteCleanupError {

}


// source: packages/ssh/subprocess-ssh/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct RemoteProcess {
    pub stdin: Option<Writable>,
    pub stdout: Option<Readable>,
    pub stderr: Option<Readable>,
    pub control: Option<Duplex>,
    pub collected: SubprocessCollectedOutputs,
    pub done: SubprocessOutcome,
    pub streams_closed: (),
    pub inbound: serde_json::Value,
    pub out: serde_json::Value,
    pub err: serde_json::Value,
    pub to_control: serde_json::Value,
    pub from_control: serde_json::Value,
    pub controller: serde_json::Value,
    pub started: (),
    pub id: Option<SshProcessId>,
    pub sockets: Vec<Socket>,
    pub quiescent: serde_json::Value,
    pub committed: serde_json::Value,
    pub termination: (),
    pub detach_abort: serde_json::Value,
    pub spills: serde_json::Value,
    pub update_collection: serde_json::Value,
}


// source: packages/ssh/subprocess-ssh/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SshSubprocessRuntime {
    pub inject: serde_json::Value,
    pub live: serde_json::Value,
    pub terminals: serde_json::Value,
    pub terminal_allocations: serde_json::Value,
    pub lifetime: serde_json::Value,
}


// source: packages/subprocess/subprocess-local/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct LocalSubprocessRuntime {
    pub live: serde_json::Value,
    pub terminals: serde_json::Value,
    pub control_channels: serde_json::Value,
    pub internals: SpawnInternals,
    pub fallback_warning_issued: serde_json::Value,
    pub linux_scope: serde_json::Value,
    pub linux_scope_decision: Option<Extract<LinuxScopeDecision, serde_json::Value>>,
    pub terminal_inspector: Option<ProcessInspector>,
    pub report_spill_failure: serde_json::Value,
}


// source: packages/subprocess/subprocess-local/src/linux-execve.ts
pub type LinuxExecve = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/linux-execve.ts
pub type NativeExecve = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/linux-execve.ts
pub type NativeFcntl = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/linux-scope-selector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LinuxScopeObservations {

}

// omitted interface member MethodSignature probe
// omitted interface member MethodSignature managerListener
// omitted interface member MethodSignature confirmManager
// omitted interface member MethodSignature launcherIdentity


// source: packages/subprocess/subprocess-local/src/linux-scope-selector.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum LinuxProbeTrigger {
    #[serde(rename = "first")]
    First,
    #[serde(rename = "scope-not-started")]
    ScopeNotStarted,
    #[serde(rename = "new-listener")]
    NewListener,
    #[serde(rename = "launcher-changed")]
    LauncherChanged,
}


// source: packages/subprocess/subprocess-local/src/linux-scope-selector.ts
pub type LinuxScopeDecision = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/linux-scope-selector.ts
pub type LinuxScopeState = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/linux-scope-selector.ts
#[derive(Clone, Debug, Default)]
pub struct LinuxScopeSelector {
    pub state: LinuxScopeState,
    pub generation: serde_json::Value,
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LinuxScopeInternals {
    pub spawn: Option<serde_json::Value>,
    #[serde(rename = "spawnSync")]
    pub spawn_sync: Option<serde_json::Value>,
    #[serde(rename = "systemctlQuery")]
    pub systemctl_query: Option<serde_json::Value>,
    #[serde(rename = "systemdRun")]
    pub systemd_run: Option<String>,
    pub systemctl: Option<String>,
    #[serde(rename = "runnerInvocation")]
    pub runner_invocation: Option<RunnerInvocation>,
    #[serde(rename = "resolveRunnerInvocation")]
    pub resolve_runner_invocation: Option<serde_json::Value>,
    #[serde(rename = "runnerAvailable")]
    pub runner_available: Option<serde_json::Value>,
    #[serde(rename = "loadLinuxExecve")]
    pub load_linux_execve: Option<serde_json::Value>,
    pub sleep: Option<serde_json::Value>,
    #[serde(rename = "unixSocketTable")]
    pub unix_socket_table: Option<String>,
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SystemctlResult {
    pub status: Option<f64>,
    pub stdout: String,
    pub stderr: String,
    pub error: Option<Error>,
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub type LiteralArgvOptions = Vec<String>;


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DirectRange {
    pub settled: serde_json::Value,
}

// omitted interface member MethodSignature running
// omitted interface member MethodSignature signal


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
#[derive(Clone, Debug, Default)]
pub struct LinuxScopeNotStartedError {
    pub name: serde_json::Value,
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
#[derive(Clone, Debug, Default)]
pub struct LinuxScopeStartup {
    pub termination_signals: serde_json::Value,
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
#[derive(Clone, Debug, Default)]
pub struct SystemdScopeOwner {
    pub establishment: String,
    pub stopped: serde_json::Value,
    pub termination_requested: serde_json::Value,
    pub observation: (),
    pub kill_failure: Option<Error>,
    pub direct_kill_settlement: (),
    pub wake_generation: serde_json::Value,
    pub wake_waiter: Option<serde_json::Value>,
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LinuxTerminalScopeLaunch {
    pub command: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub env: NodeJS::ProcessEnv,
    #[serde(rename = "bindOwner")]
    pub bind_owner: serde_json::Value,
    #[serde(rename = "resolveOutcome")]
    pub resolve_outcome: serde_json::Value,
    pub cleanup: serde_json::Value,
}


// source: packages/subprocess/subprocess-local/src/managed-owner.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BoundProcessOwner {

}

// omitted interface member MethodSignature signal
// omitted interface member MethodSignature waitForExit
// omitted interface member MethodSignature inspectTaskCount
// omitted interface member MethodSignature terminateForHostExit
// omitted interface member MethodSignature cleanup


// source: packages/subprocess/subprocess-local/src/managed-owner.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ManagedProcessLaunch {
    pub stdin: Option<Writable>,
    pub stdout: Option<Readable>,
    pub stderr: Option<Readable>,
    pub control: Option<Duplex>,
    pub direct: SubprocessOutcome,
    pub owner: BoundProcessOwner,
}


// source: packages/subprocess/subprocess-local/src/output.ts
pub type SpillFailureReporter = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/output.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpillOptions {
    #[serde(rename = "maxBytes")]
    pub max_bytes: f64,
    pub dir: String,
    #[serde(rename = "onFailure")]
    pub on_failure: SpillFailureReporter,
}


// source: packages/subprocess/subprocess-local/src/output.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ManagedProcessBinding {
    #[serde(rename = "spillDir")]
    pub spill_dir: String,
    #[serde(rename = "onSpillFailure")]
    pub on_spill_failure: SpillFailureReporter,
}


// source: packages/subprocess/subprocess-local/src/output.ts
#[derive(Clone, Debug, Default)]
pub struct OutputCollector {
    pub chunks: Vec<Buffer>,
    pub bytes: serde_json::Value,
    pub dropped: serde_json::Value,
    pub spill_fd: Option<f64>,
    pub spill_file: Option<String>,
    pub spill_disabled: bool,
    pub total: serde_json::Value,
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessIdentity {
    pub pid: f64,
    pub started: String,
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FileStatus {
    pub rdev: f64,
}

// omitted interface member MethodSignature isCharacterDevice


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessSnapshot {
    pub complete: Option<bool>,
}

// omitted interface member MethodSignature tree
// omitted interface member MethodSignature session
// omitted interface member MethodSignature alive


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessInspector {

}

// omitted interface member MethodSignature foregroundPgid
// omitted interface member MethodSignature isStdinWaiting
// omitted interface member MethodSignature snapshot
// omitted interface member MethodSignature isAlive
// omitted interface member MethodSignature signalGroup
// omitted interface member MethodSignature signalProcess


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessInspectorInternals {

}

// omitted interface member MethodSignature readFile
// omitted interface member MethodSignature readDir
// omitted interface member MethodSignature readLink
// omitted interface member MethodSignature stat
// omitted interface member MethodSignature open
// omitted interface member MethodSignature read
// omitted interface member MethodSignature close
// omitted interface member MethodSignature exec
// omitted interface member MethodSignature kill


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcStat {
    pub pid: f64,
    #[serde(rename = "parentPid")]
    pub parent_pid: f64,
    pub pgrp: f64,
    pub session: f64,
    pub state: String,
    #[serde(rename = "ttyDevice")]
    pub tty_device: f64,
    pub tpgid: f64,
    pub started: String,
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SyscallInfo {
    pub number: f64,
    pub args: Vec<f64>,
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SyscallTable {
    pub read: f64,
    pub select: Option<f64>,
    pub pselect: f64,
    pub poll: Option<f64>,
    pub ppoll: f64,
    #[serde(rename = "epollWait")]
    pub epoll_wait: Option<f64>,
    #[serde(rename = "epollPwait")]
    pub epoll_pwait: f64,
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, Default)]
pub struct PosixProcessInspector {

}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessTreeEntry {
    #[serde(rename = "parentPid")]
    pub parent_pid: f64,
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessRow {
    pub session: Option<f64>,
    pub state: Option<String>,
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, Default)]
pub struct PosixProcessSnapshot {
    pub by_pid: std::collections::HashMap<f64, ProcessRow>,
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, Default)]
pub struct LinuxProcessInspector {

}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
#[derive(Clone, Debug, Default)]
pub struct MacProcessInspector {

}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub type RunnerInvocation = (String, Vec<serde_json::Value>);


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LinuxLaunchRequest {
    pub cwd: String,
    pub env: std::collections::HashMap<String, String>,
    #[serde(rename = "pipeFds")]
    pub pipe_fds: Option<Vec<f64>>,
    pub control: Option<String>,
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SerializedRunnerError {
    pub name: String,
    pub message: String,
    pub code: Option<String>,
    pub syscall: Option<String>,
    pub path: Option<String>,
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub type LinuxStartupError = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WindowsStartRequest {
    pub r#type: String,
    pub cwd: String,
    pub env: std::collections::HashMap<String, String>,
    pub control: Option<String>,
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WindowsTerminateRequest {
    pub r#type: String,
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub type WindowsRunnerResult = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LinuxLaunchFiles {
    pub directory: String,
    #[serde(rename = "requestPath")]
    pub request_path: String,
    #[serde(rename = "startupErrorPath")]
    pub startup_error_path: String,
}


// source: packages/subprocess/subprocess-local/src/shell-activity.ts
#[derive(Clone, Debug, Default)]
pub struct ShellActivity {
    pub revision: serde_json::Value,
    pub observed: serde_json::Value,
    pub invalidated: Option<String>,
    pub state: serde_json::Value,
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub type RunnerHost = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpawnRunnerInternals {
    pub execve: ReturnType<serde_json::Value>,
    #[serde(rename = "spawnCurrentTokenJobProcess")]
    pub spawn_current_token_job_process: serde_json::Value,
    #[serde(rename = "resolveWindowsExecutable")]
    pub resolve_windows_executable: serde_json::Value,
    #[serde(rename = "pollProcessExit")]
    pub poll_process_exit: serde_json::Value,
    #[serde(rename = "isJobEmpty")]
    pub is_job_empty: serde_json::Value,
    #[serde(rename = "terminateJob")]
    pub terminate_job: serde_json::Value,
    #[serde(rename = "closeHandleChecked")]
    pub close_handle_checked: serde_json::Value,
}

// omitted interface member MethodSignature loadWin32ProcessBindings
// omitted interface member MethodSignature closeFileDescriptor


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
#[derive(Clone, Debug, Default)]
pub struct WindowsJobRunner {
    pub api: Option<CurrentTokenProcessBindings>,
    pub process_handle: Option<NativePtr>,
    pub job_handle: Option<NativePtr>,
    pub poll_timer: Option<ReturnType<serde_json::Value>>,
    pub start_seen: serde_json::Value,
    pub terminate_requested: serde_json::Value,
    pub result_started: serde_json::Value,
    pub result_delivered: serde_json::Value,
    pub finished: serde_json::Value,
    pub completion: serde_json::Value,
    pub on_message: serde_json::Value,
    pub on_disconnect: serde_json::Value,
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub type SpawnProcess = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/spawn.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpawnInternals {
    pub spawn: Option<SpawnProcess>,
    #[serde(rename = "spillDir")]
    pub spill_dir: Option<String>,
    #[serde(rename = "onSpillFailure")]
    pub on_spill_failure: Option<SpillFailureReporter>,
    pub taskkill: Option<serde_json::Value>,
    pub platform: Option<NodeJS::Platform>,
    #[serde(rename = "linuxProcessGroupLiveMember")]
    pub linux_process_group_live_member: Option<serde_json::Value>,
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocalSubprocessHandle {

}

// omitted interface member MethodSignature terminateForHostExit


// source: packages/subprocess/subprocess-local/src/terminal.ts
#[derive(Clone, Debug, Default)]
pub struct LocalTerminalHandle {
    pub pid: f64,
    pub output: serde_json::Value,
    pub done: SubprocessOutcome,
    pub outcome: serde_json::Value,
    pub data_disposable: IDisposable,
    pub exit_disposable: IDisposable,
    pub cleanup: (),
    pub managed_owner_cleaned: serde_json::Value,
    pub exited: serde_json::Value,
    pub output_paused: serde_json::Value,
    pub tracked_descendants: Vec<ProcessIdentity>,
    pub activity_revision: serde_json::Value,
    pub activity_key: serde_json::Value,
    pub quiescent: serde_json::Value,
    pub managed_range_empty: serde_json::Value,
    pub root_identity: Option<ProcessIdentity>,
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub type Koffi = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub type KoffiType = ReturnType<serde_json::Value>;


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessEntry {
    pub pid: f64,
    #[serde(rename = "parentPid")]
    pub parent_pid: f64,
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WindowsProcessState {
    pub started: String,
    pub active: bool,
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WindowsProcessInspectorInternals {

}

// omitted interface member MethodSignature snapshot
// omitted interface member MethodSignature processState
// omitted interface member MethodSignature taskkill


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
#[derive(Clone, Debug, Default)]
pub struct WindowsProcessInspector {

}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub type NativePtr = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Win32Bindings {

}

// omitted interface member MethodSignature createToolhelp32Snapshot
// omitted interface member MethodSignature process32FirstW
// omitted interface member MethodSignature process32NextW
// omitted interface member MethodSignature openProcess
// omitted interface member MethodSignature getProcessTimes
// omitted interface member MethodSignature waitForSingleObject
// omitted interface member MethodSignature closeHandle


// source: packages/subprocess/subprocess-local/src/windows-job.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WindowsJobInternals {
    pub spawn: Option<serde_json::Value>,
    #[serde(rename = "runnerInvocation")]
    pub runner_invocation: Option<RunnerInvocation>,
    #[serde(rename = "resolveRunnerInvocation")]
    pub resolve_runner_invocation: Option<serde_json::Value>,
    #[serde(rename = "runnerAvailable")]
    pub runner_available: Option<serde_json::Value>,
    #[serde(rename = "loadWin32ProcessBindings")]
    pub load_win32_process_bindings: Option<serde_json::Value>,
    #[serde(rename = "probeCurrentTokenJobSupport")]
    pub probe_current_token_job_support: Option<serde_json::Value>,
}


// source: packages/subprocess/subprocess-local/src/windows-job.ts
pub type RunnerProcess = serde_json::Value;


// source: packages/subprocess/subprocess-local/src/windows-job.ts
#[derive(Clone, Debug, Default)]
pub struct WindowsJobOwner {
    pub cancellation_reason: serde_json::Value,
    pub cancellation_reason_set: serde_json::Value,
    pub termination_sent: serde_json::Value,
}


// source: packages/subprocess/subprocess/src/error.ts
pub type SubprocessErrorCode = serde_json::Value;


// source: packages/subprocess/subprocess/src/error.ts
#[derive(Clone, Debug, Default)]
pub struct SubprocessError {
    pub code: SubprocessErrorCode,
}


// source: packages/subprocess/subprocess/src/error.ts
#[derive(Clone, Debug, Default)]
pub struct SubprocessExecutableNotFoundError {

}


// source: packages/subprocess/subprocess/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SubprocessRuntime {

}


// source: packages/subprocess/subprocess/src/types.ts
pub type DshEnvironmentKey = serde_json::Value;


// source: packages/subprocess/subprocess/src/types.ts
pub type DshEnvironment = Readonly<std::collections::HashMap<DshEnvironmentKey, String>>;


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CollectedOutput {
    pub text: String,
    pub truncated: bool,
    #[serde(rename = "spillPath")]
    pub spill_path: Option<String>,
}


// source: packages/subprocess/subprocess/src/types.ts
pub type SubprocessStdinMode = serde_json::Value;


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessCollect {
    #[serde(rename = "maxBytes")]
    pub max_bytes: f64,
    pub spill: Option<serde_json::Value>,
}


// source: packages/subprocess/subprocess/src/types.ts
pub type SubprocessOutputMode = serde_json::Value;


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessStdio {
    pub stdin: SubprocessStdinMode,
    pub stdout: SubprocessOutputMode,
    pub stderr: SubprocessOutputMode,
    pub control: Option<String>,
}


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessSpawnSpec {
    pub argv: Vec<String>,
    pub cwd: String,
    pub stdio: SubprocessStdio,
    #[serde(rename = "graceMs")]
    pub grace_ms: f64,
    pub signal: Option<AbortSignal>,
    pub env: Option<NodeJS::ProcessEnv>,
}


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessOutcome {
    #[serde(rename = "exitCode")]
    pub exit_code: Option<f64>,
    pub signal: Option<NodeJS::Signals>,
}


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessOutputRead {
    pub text: String,
    #[serde(rename = "nextOffset")]
    pub next_offset: f64,
    pub lossy: bool,
    #[serde(rename = "spillPath")]
    pub spill_path: Option<String>,
}


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessOutputReader {

}

// omitted interface member MethodSignature readFrom


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessCollectedOutputs {
    pub stdout: Option<SubprocessOutputReader>,
    pub stderr: Option<SubprocessOutputReader>,
}


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessHandle {
    pub stdin: Option<Writable>,
    pub stdout: Option<Readable>,
    pub stderr: Option<Readable>,
    pub control: Option<Duplex>,
    pub collected: SubprocessCollectedOutputs,
    pub done: SubprocessOutcome,
}

// omitted interface member MethodSignature terminate
// omitted interface member MethodSignature waitForExit


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SubprocessTerminalSignal {
    #[serde(rename = "SIGINT")]
    SIGINT,
    #[serde(rename = "SIGTERM")]
    SIGTERM,
    #[serde(rename = "SIGKILL")]
    SIGKILL,
    #[serde(rename = "SIGTSTP")]
    SIGTSTP,
    #[serde(rename = "SIGHUP")]
    SIGHUP,
}


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessTerminalEnvironment {
    pub platform: String,
    #[serde(rename = "defaultShell")]
    pub default_shell: Option<String>,
}


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessTerminalSpawnSpec {
    pub argv: Vec<String>,
    pub cwd: String,
    pub env: Option<std::collections::HashMap<String, String>>,
    pub rows: f64,
    pub cols: f64,
    #[serde(rename = "terminalType")]
    pub terminal_type: String,
    #[serde(rename = "shellActivity")]
    pub shell_activity: Option<bool>,
    #[serde(rename = "graceMs")]
    pub grace_ms: f64,
    pub signal: Option<AbortSignal>,
}


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessTerminalForeground {
    #[serde(rename = "processGroupId")]
    pub process_group_id: f64,
    #[serde(rename = "inputWaiting")]
    pub input_waiting: bool,
}


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessTerminalActivity {
    pub state: String,
    pub revision: f64,
}


// source: packages/subprocess/subprocess/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubprocessTerminalHandle {
    pub pid: f64,
    pub output: Readable,
    pub done: SubprocessOutcome,
}

// omitted interface member MethodSignature write
// omitted interface member MethodSignature resize
// omitted interface member MethodSignature inspectForeground
// omitted interface member MethodSignature inspectActivity
// omitted interface member MethodSignature signalForeground
// omitted interface member MethodSignature terminate


// source: packages/subprocess/win32-process/src/control-stdio.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InheritedControlStdio {
    pub stdin: NativePtr,
    pub stdout: NativePtr,
    pub stderr: NativePtr,
    pub control: serde_json::Value,
}


// source: packages/subprocess/win32-process/src/errors.ts
#[derive(Clone, Debug, Default)]
pub struct Win32Error {
    pub api: String,
    pub win32_code: f64,
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub type NativePtr = serde_json::Value;


// source: packages/subprocess/win32-process/src/ffi.ts
pub type Ptr = ReturnType<serde_json::Value>;


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Win32BindingContext {
    pub kernel32: ReturnType<serde_json::Value>,
    pub advapi32: ReturnType<serde_json::Value>,
    pub bind: serde_json::Value,
}


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StartupInfoInput {
    pub cb: f64,
    #[serde(rename = "dwFlags")]
    pub dw_flags: f64,
    #[serde(rename = "wShowWindow")]
    pub w_show_window: f64,
    #[serde(rename = "hStdInput")]
    pub h_std_input: NativePtr,
    #[serde(rename = "hStdOutput")]
    pub h_std_output: NativePtr,
    #[serde(rename = "hStdError")]
    pub h_std_error: NativePtr,
    #[serde(rename = "cbReserved2")]
    pub cb_reserved2: Option<f64>,
    #[serde(rename = "lpReserved2")]
    pub lp_reserved2: Option<NativePtr>,
}


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessInfoOutput {
    #[serde(rename = "hProcess")]
    pub h_process: Option<NativePtr>,
    #[serde(rename = "hThread")]
    pub h_thread: Option<NativePtr>,
    #[serde(rename = "dwProcessId")]
    pub dw_process_id: f64,
    #[serde(rename = "dwThreadId")]
    pub dw_thread_id: f64,
}


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Win32ProcessBindings {

}

// omitted interface member MethodSignature closeHandle
// omitted interface member MethodSignature getLastError
// omitted interface member MethodSignature getFileType
// omitted interface member MethodSignature uvGetOsfhandle
// omitted interface member MethodSignature formatMessageW
// omitted interface member MethodSignature createPipe
// omitted interface member MethodSignature setHandleInformation
// omitted interface member MethodSignature createProcessAsUserW
// omitted interface member MethodSignature createProcessW
// omitted interface member MethodSignature readFile
// omitted interface member MethodSignature peekNamedPipe
// omitted interface member MethodSignature waitForSingleObject
// omitted interface member MethodSignature getExitCodeProcess
// omitted interface member MethodSignature createJobObjectW
// omitted interface member MethodSignature setInformationJobObject
// omitted interface member MethodSignature queryInformationJobObject
// omitted interface member MethodSignature assignProcessToJobObject
// omitted interface member MethodSignature resumeThread
// omitted interface member MethodSignature terminateProcess
// omitted interface member MethodSignature terminateJobObject
// omitted interface member MethodSignature getStdHandle


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CurrentTokenProcessBindings {

}

// omitted interface member MethodSignature uvGetOsfhandle


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Win32Types {
    #[serde(rename = "PVOID")]
    pub pvoid: Ptr,
    #[serde(rename = "PPVOID")]
    pub ppvoid: Ptr,
    #[serde(rename = "STARTUPINFOW")]
    pub startupinfow: ReturnType<serde_json::Value>,
    #[serde(rename = "PROCESS_INFORMATION")]
    pub process_information: ReturnType<serde_json::Value>,
}


// source: packages/subprocess/win32-process/src/koffi.ts
pub type Koffi = serde_json::Value;


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessSpawnOptions {
    pub command: String,
    pub args: Vec<String>,
    pub cwd: String,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CurrentTokenProcessSpawnOptions {
    #[serde(rename = "applicationName")]
    pub application_name: String,
    pub env: Readonly<std::collections::HashMap<String, String>>,
    pub stdio: CurrentTokenStdioFileDescriptors,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CurrentTokenStdioFileDescriptors {
    pub stdin: f64,
    pub stdout: f64,
    pub stderr: f64,
    pub control: Option<f64>,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RestrictedProcessSpawnOptions {
    pub token: NativePtr,
    #[serde(rename = "controlFileDescriptor")]
    pub control_file_descriptor: Option<f64>,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpawnedPipedProcess {
    pub pid: f64,
    pub process: NativePtr,
    #[serde(rename = "stdoutRead")]
    pub stdout_read: NativePtr,
    #[serde(rename = "stderrRead")]
    pub stderr_read: NativePtr,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpawnedJobProcess {
    pub pid: f64,
    pub process: NativePtr,
    pub job: NativePtr,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PipePair {
    pub read: NativePtr,
    pub write: NativePtr,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessStandardHandles {
    pub stdin: NativePtr,
    pub stdout: NativePtr,
    pub stderr: NativePtr,
    pub control: Option<serde_json::Value>,
}


// source: packages/terminal/terminal-bash/src/config.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ShellDialect {
    #[serde(rename = "bash")]
    Bash,
    #[serde(rename = "pwsh")]
    Pwsh,
}


// source: packages/terminal/terminal-bash/src/config.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "backendType")]
    pub backend_type: Option<String>,
    #[serde(rename = "shellDialect")]
    pub shell_dialect: Option<ShellDialect>,
    #[serde(rename = "shellPath")]
    pub shell_path: Option<String>,
    #[serde(rename = "shellArgs")]
    pub shell_args: Option<Vec<String>>,
    pub rows: Option<f64>,
    pub cols: Option<f64>,
    #[serde(rename = "scrollbackLines")]
    pub scrollback_lines: Option<f64>,
    #[serde(rename = "scrollbackMaxBytes")]
    pub scrollback_max_bytes: Option<f64>,
    #[serde(rename = "maxReadBytes")]
    pub max_read_bytes: Option<f64>,
    #[serde(rename = "pollIntervalMs")]
    pub poll_interval_ms: Option<f64>,
    #[serde(rename = "exactProbeAfterMs")]
    pub exact_probe_after_ms: Option<f64>,
    #[serde(rename = "idleSilenceMs")]
    pub idle_silence_ms: Option<f64>,
    #[serde(rename = "handoffGraceMs")]
    pub handoff_grace_ms: Option<f64>,
    #[serde(rename = "promptTailGraceMs")]
    pub prompt_tail_grace_ms: Option<f64>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    #[serde(rename = "disposeGraceMs")]
    pub dispose_grace_ms: Option<f64>,
}


// source: packages/terminal/terminal-bash/src/config.ts
pub type ResolvedConfig = serde_json::Value;


// source: packages/terminal/terminal-bash/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SandboxModeFenceState {
    pub pty: serde_json::Value,
    #[serde(rename = "sandboxPolicy")]
    pub sandbox_policy: serde_json::Value,
}


// source: packages/terminal/terminal-bash/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct BashTerminalBackend {
    pub r#type: String,
}


// source: packages/terminal/terminal-bash/src/sanitize.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SanitizedChunk {
    pub text: String,
    pub prompt: bool,
    #[serde(rename = "promptTail")]
    pub prompt_tail: Option<String>,
}


// source: packages/terminal/terminal-bash/src/sanitize.ts
#[derive(Clone, Debug, Default)]
pub struct TerminalSanitizer {
    pub pending: serde_json::Value,
    pub discard_mode: Option<String>,
    pub discard_osc_escape: serde_json::Value,
    pub trailing_carriage_return: serde_json::Value,
    pub tracking_prompt_tail: serde_json::Value,
}


// source: packages/terminal/terminal-bash/src/session.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TextChunk {
    pub text: String,
    pub start: f64,
    pub next: Option<TextChunk>,
}


// source: packages/terminal/terminal-bash/src/session.ts
#[derive(Clone, Debug, Default)]
pub struct BoundedTextBuffer {
    pub head: Option<TextChunk>,
    pub tail: Option<TextChunk>,
    pub bytes: serde_json::Value,
    pub newlines: serde_json::Value,
    pub last_code_unit: serde_json::Value,
    pub dropped: serde_json::Value,
}


// source: packages/terminal/terminal-bash/src/session.ts
#[derive(Clone, Debug, Default)]
pub struct LocalSendOperation {
    pub output: BoundedTextBuffer,
    pub promise: PromiseWithResolvers<TerminalSendResult>,
    pub finished: serde_json::Value,
    pub cancellation_requested: serde_json::Value,
    pub initial_foreground_left_wait: bool,
    pub initial_foreground_pgid: Option<f64>,
}


// source: packages/terminal/terminal-bash/src/session.ts
#[derive(Clone, Debug, Default)]
pub struct LocalPtySession {
    pub motd: serde_json::Value,
    pub pid: f64,
    pub decoder: serde_json::Value,
    pub emulator: HeadlessTerminalType,
    pub emulator_data: IDisposable,
    pub sanitizer: TerminalSanitizer,
    pub scrollback: BoundedTextBuffer,
    pub output_ended: serde_json::Value,
    pub completion: (),
    pub status_value: TerminalSessionStatus,
    pub active: Option<LocalSendOperation>,
    pub active_timer: Option<NodeJS::Timeout>,
    pub active_deadline_timer: Option<NodeJS::Timeout>,
    pub active_abort: Option<serde_json::Value>,
    pub interrupting: Option<LocalSendOperation>,
    pub active_write: Option<bool>,
    pub polling_ready: Option<LocalSendOperation>,
    pub polling: serde_json::Value,
    pub prompt_seen: serde_json::Value,
    pub prompt_text_seen: serde_json::Value,
    pub prompt_tail: serde_json::Value,
    pub shell_pgid: Option<f64>,
    pub initializing: serde_json::Value,
    pub last_output_at: serde_json::Value,
    pub closing: serde_json::Value,
    pub close_promise: (),
    pub transport_failure: Option<Error>,
    pub emulator_writes: serde_json::Value,
    pub emulator_write_done: Option<serde_json::Value>,
    pub emulator_buffer: serde_json::Value,
    pub emulator_writing: serde_json::Value,
    pub response_writes: serde_json::Value,
    pub pending_response_writes: serde_json::Value,
    pub emulator_closed: serde_json::Value,
    pub on_terminal_data: serde_json::Value,
    pub on_terminal_end: serde_json::Value,
    pub on_terminal_error: serde_json::Value,
}


// source: packages/terminal/terminal/src/error.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TerminalErrorCode {
    #[serde(rename = "CLEANUP_FAILED")]
    CLEANUPFAILED,
    #[serde(rename = "DUPLICATE_BACKEND")]
    DUPLICATEBACKEND,
    #[serde(rename = "DUPLICATE_NAME")]
    DUPLICATENAME,
    #[serde(rename = "FOREIGN_SESSION")]
    FOREIGNSESSION,
    #[serde(rename = "INIT_REJECTED")]
    INITREJECTED,
    #[serde(rename = "NO_BACKEND")]
    NOBACKEND,
    #[serde(rename = "NO_SANDBOX")]
    NOSANDBOX,
    #[serde(rename = "NO_SESSION")]
    NOSESSION,
    #[serde(rename = "OWNER_NOT_LIVE")]
    OWNERNOTLIVE,
    #[serde(rename = "SEND_ACTIVE")]
    SENDACTIVE,
    #[serde(rename = "SERVICE_DISPOSING")]
    SERVICEDISPOSING,
    #[serde(rename = "SESSION_CLOSING")]
    SESSIONCLOSING,
    #[serde(rename = "SESSION_EXITED")]
    SESSIONEXITED,
    #[serde(rename = "STARTUP_EXITED")]
    STARTUPEXITED,
    #[serde(rename = "STARTUP_TIMEOUT")]
    STARTUPTIMEOUT,
}


// source: packages/terminal/terminal/src/error.ts
#[derive(Clone, Debug, Default)]
pub struct TerminalError {
    pub code: TerminalErrorCode,
}


// source: packages/terminal/terminal/src/error.ts
#[derive(Clone, Debug, Default)]
pub struct TerminalBackendCleanupError {
    pub errors: Vec<serde_json::Value>,
}


// source: packages/terminal/terminal/src/index.ts
pub type TerminalSessionId = TerminalSessionIdValue;


// source: packages/terminal/terminal/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionRecord {
    pub id: TerminalSessionId,
    pub owner: Agent,
    pub name: Option<String>,
    pub r#type: String,
    pub session: TerminalBackendSession,
    pub active: Option<TerminalSendOperation>,
    pub closing: (),
}


// source: packages/terminal/terminal/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingSpawn {
    pub owner: Agent,
    pub controller: AbortController,
    pub settled: (),
    #[serde(rename = "cleanupFailure")]
    pub cleanup_failure: Option<serde_json::Value>,
}


// source: packages/terminal/terminal/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpawnReservation {
    pub signal: AbortSignal,
}

// omitted interface member MethodSignature release


// source: packages/terminal/terminal/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct TerminalSessionService {
    pub backends: serde_json::Value,
    pub sessions: serde_json::Value,
    pub reserved_names: serde_json::Value,
    pub pending_spawns: serde_json::Value,
    pub owner_cleanups: serde_json::Value,
    pub disposed_owners: serde_json::Value,
    pub next_id: serde_json::Value,
    pub disposing: serde_json::Value,
}


// source: packages/terminal/terminal/src/types.ts
pub type TerminalSessionIdValue = String;


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TerminalWaitReason {
    #[serde(rename = "stdin_read")]
    StdinRead,
    #[serde(rename = "inferred_idle")]
    InferredIdle,
    #[serde(rename = "timeout")]
    Timeout,
    #[serde(rename = "session_exit")]
    SessionExit,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TerminalSignal {
    #[serde(rename = "SIGINT")]
    SIGINT,
    #[serde(rename = "SIGTERM")]
    SIGTERM,
    #[serde(rename = "SIGKILL")]
    SIGKILL,
    #[serde(rename = "SIGTSTP")]
    SIGTSTP,
    #[serde(rename = "SIGHUP")]
    SIGHUP,
}


// source: packages/terminal/terminal/src/types.ts
pub type TerminalSessionStatus = serde_json::Value;


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSpawnRequest {
    pub r#type: String,
    pub name: Option<String>,
    pub cwd: Option<String>,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalBackendSpawnSpec {
    #[serde(rename = "sessionId")]
    pub session_id: TerminalSessionIdValue,
    pub owner: Agent,
    pub signal: Option<AbortSignal>,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSendRequest {
    pub text: String,
    pub submit: bool,
    pub signal: Option<AbortSignal>,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSendRead {
    pub delta: String,
    pub truncated: bool,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSendResult {
    pub viewport: String,
    #[serde(rename = "waitReason")]
    pub wait_reason: TerminalWaitReason,
    #[serde(rename = "sessionStatus")]
    pub session_status: TerminalSessionStatus,
    pub truncated: bool,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSendOperation {
    pub done: TerminalSendResult,
}

// omitted interface member MethodSignature readOutput
// omitted interface member MethodSignature cancel


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalReadRequest {
    pub offset: Option<f64>,
    pub count: Option<f64>,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalReadResult {
    pub text: String,
    #[serde(rename = "totalLines")]
    pub total_lines: f64,
    #[serde(rename = "lineBegin")]
    pub line_begin: f64,
    #[serde(rename = "lineEnd")]
    pub line_end: f64,
    pub truncated: bool,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSignalResult {
    pub delivered: bool,
    #[serde(rename = "targetPgid")]
    pub target_pgid: f64,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSessionSnapshot {
    #[serde(rename = "sessionId")]
    pub session_id: TerminalSessionIdValue,
    pub name: Option<String>,
    pub r#type: String,
    pub pid: Option<f64>,
    pub status: TerminalSessionStatus,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalBackendSession {
    pub motd: String,
    pub pid: Option<f64>,
}

// omitted interface member MethodSignature startSend
// omitted interface member MethodSignature read
// omitted interface member MethodSignature signal
// omitted interface member MethodSignature status
// omitted interface member MethodSignature close


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalBackend {
    pub r#type: String,
}

// omitted interface member MethodSignature spawn


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSpawnResult {
    pub motd: String,
}


// source: packages/web/tool-web/src/fetch.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RenderedBody {
    pub text: String,
    #[serde(rename = "sourceTruncated")]
    pub source_truncated: bool,
}


// source: packages/web/tool-web/src/fetch.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RenderedFetch {
    pub text: String,
    pub truncated: bool,
}


// source: packages/web/tool-web/src/fetch.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebFetchMeta {
    pub url: String,
    #[serde(rename = "statusCode")]
    pub status_code: f64,
    pub truncated: bool,
}


// source: packages/web/tool-web/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub search: Option<bool>,
    pub fetch: Option<bool>,
    #[serde(rename = "searchMaxResults")]
    pub search_max_results: Option<f64>,
    #[serde(rename = "searchMaxQueries")]
    pub search_max_queries: Option<f64>,
    #[serde(rename = "searchSummaryMaxChars")]
    pub search_summary_max_chars: Option<f64>,
    #[serde(rename = "fetchTimeoutMs")]
    pub fetch_timeout_ms: Option<f64>,
    #[serde(rename = "searchTimeoutMs")]
    pub search_timeout_ms: Option<f64>,
    #[serde(rename = "fetchMaxOutputChars")]
    pub fetch_max_output_chars: Option<f64>,
}


// source: packages/web/tool-web/src/index.ts
pub type ResolvedConfig = Required<Config>;


// source: packages/web/tool-web/src/search.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSearchArgs {
    pub queries: Vec<String>,
}


// source: packages/web/tool-web/src/search.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSearchMeta {
    pub sources: Vec<WebSource>,
    pub truncated: bool,
    pub answer: Option<String>,
}


// source: packages/web/web-deepseek-api/src/fetch.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekFetchApiOptions {
    pub auth: DeepSeekWebAuth,
    pub guidance: DeepSeekWebGuidance,
}


// source: packages/web/web-deepseek-api/src/fetch.ts
#[derive(Clone, Debug, Default)]
pub struct DeepSeekFetchApiProvider {
    pub id: serde_json::Value,
    pub description: NonNullable<serde_json::Value>,
}


// source: packages/web/web-deepseek-api/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub count: Volatile<f64>,
    #[serde(rename = "searchRequestsPerSecond")]
    pub search_requests_per_second: Volatile<f64>,
    #[serde(rename = "sendOriginalQuestion")]
    pub send_original_question: Volatile<bool>,
    #[serde(rename = "searchBilling")]
    pub search_billing: Volatile<String>,
    #[serde(rename = "fetchBilling")]
    pub fetch_billing: Volatile<String>,
    #[serde(rename = "searchBaseURL")]
    pub search_base_url: Volatile<Option<String>>,
    #[serde(rename = "searchApiKeyEnv")]
    pub search_api_key_env: Volatile<Option<String>>,
    #[serde(rename = "fetchBaseURL")]
    pub fetch_base_url: Volatile<Option<String>>,
    #[serde(rename = "fetchApiKeyEnv")]
    pub fetch_api_key_env: Volatile<Option<String>>,
}


// source: packages/web/web-deepseek-api/src/index.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum Capability {
    #[serde(rename = "search")]
    Search,
    #[serde(rename = "fetch")]
    Fetch,
}


// source: packages/web/web-deepseek-api/src/index.ts
pub type Billing = serde_json::Value;


// source: packages/web/web-deepseek-api/src/index.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum Rule {
    #[serde(rename = "account-conversation")]
    AccountConversation,
    #[serde(rename = "official-conversation")]
    OfficialConversation,
    #[serde(rename = "other-conversation")]
    OtherConversation,
    #[serde(rename = "account")]
    Account,
    #[serde(rename = "api-key")]
    ApiKey,
}


// source: packages/web/web-deepseek-api/src/search.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekSearchApiOptions {
    pub auth: DeepSeekWebAuth,
    pub guidance: DeepSeekWebGuidance,
    pub count: f64,
    #[serde(rename = "requestsPerSecond")]
    pub requests_per_second: f64,
    #[serde(rename = "originalQuestion")]
    pub original_question: Option<serde_json::Value>,
}


// source: packages/web/web-deepseek-api/src/search.ts
#[derive(Clone, Debug, Default)]
pub struct DeepSeekSearchApiProvider {
    pub id: serde_json::Value,
    pub starts: Vec<f64>,
    pub description: NonNullable<serde_json::Value>,
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub type DeepSeekWebAuthSource = serde_json::Value;


// source: packages/web/web-deepseek-api/src/transport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekWebAuth {
    pub sources: Vec<DeepSeekWebAuthSource>,
    #[serde(rename = "missingCredentialMessage")]
    pub missing_credential_message: Option<String>,
}


// source: packages/web/web-deepseek-api/src/transport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekWebGuidance {
    pub subject: String,
    pub plugin: String,
    pub custom: bool,
    #[serde(rename = "baseURLField")]
    pub base_urlfield: String,
    #[serde(rename = "apiKeyEnvField")]
    pub api_key_env_field: String,
}


// source: packages/web/web-deepseek-api/src/transport.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekWebRequest<T> {
    pub body: serde_json::Value,
    pub headers: Option<Readonly<std::collections::HashMap<String, String>>>,
    pub decode: serde_json::Value,
    pub guidance: DeepSeekWebGuidance,
    #[serde(rename = "recordRequest")]
    pub record_request: Option<serde_json::Value>,
    #[serde(rename = "waitToSend")]
    pub wait_to_send: Option<serde_json::Value>,
}


// source: packages/web/web-fetch-http/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "maxResponseBytes")]
    pub max_response_bytes: Option<f64>,
    #[serde(rename = "maxBodyChars")]
    pub max_body_chars: Option<f64>,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    #[serde(rename = "maxRedirects")]
    pub max_redirects: Option<f64>,
    #[serde(rename = "userAgent")]
    pub user_agent: Option<String>,
}


// source: packages/web/web-fetch-http/src/index.ts
pub type ResolvedConfig = Required<Config>;


// source: packages/web/web-fetch-http/src/policy.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum FetchableKind {
    #[serde(rename = "html")]
    Html,
    #[serde(rename = "text")]
    Text,
}


// source: packages/web/web-fetch-http/src/provider.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HttpFetchLimits {
    #[serde(rename = "maxResponseBytes")]
    pub max_response_bytes: f64,
    #[serde(rename = "maxBodyChars")]
    pub max_body_chars: f64,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: f64,
    #[serde(rename = "maxRedirects")]
    pub max_redirects: f64,
    #[serde(rename = "userAgent")]
    pub user_agent: String,
}


// source: packages/web/web-fetch-http/src/provider.ts
#[derive(Clone, Debug, Default)]
pub struct HttpFetchProvider {
    pub id: serde_json::Value,
    pub description: NonNullable<serde_json::Value>,
}


// source: packages/web/web-fetch-http/src/transport-failure.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TransportFailure {
    pub code: String,
    pub message: String,
}


// source: packages/web/web-fetch-http/src/transport-failure.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FailureClass {
    pub code: String,
    pub summary: String,
    #[serde(rename = "systemCodes")]
    pub system_codes: Vec<String>,
}


// source: packages/web/web-search-deepseek/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "apiKey")]
    pub api_key: Volatile<Option<String>>,
    #[serde(rename = "apiKeyEnv")]
    pub api_key_env: Volatile<String>,
    #[serde(rename = "baseURL")]
    pub base_url: Volatile<Option<String>>,
    pub model: Volatile<String>,
    #[serde(rename = "apiVersion")]
    pub api_version: Volatile<String>,
    #[serde(rename = "maxTokens")]
    pub max_tokens: Volatile<f64>,
    #[serde(rename = "maxUses")]
    pub max_uses: Volatile<f64>,
}


// source: packages/web/web-search-deepseek/src/index.ts
pub type SearchOptions = serde_json::Value;


// source: packages/web/web-search-deepseek/src/provider.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekSearchLlmRequest {
    pub endpoint: String,
    #[serde(rename = "apiVersion")]
    pub api_version: String,
    pub body: serde_json::Value,
}


// source: packages/web/web-search-deepseek/src/provider.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekSearchProviderOptions {
    pub authorize: Option<serde_json::Value>,
    #[serde(rename = "apiKey")]
    pub api_key: Option<String>,
    #[serde(rename = "apiKeyEnv")]
    pub api_key_env: Option<CredentialRef>,
    #[serde(rename = "baseURL")]
    pub base_url: String,
    pub model: String,
    #[serde(rename = "apiVersion")]
    pub api_version: String,
    #[serde(rename = "maxTokens")]
    pub max_tokens: f64,
    #[serde(rename = "maxUses")]
    pub max_uses: f64,
    #[serde(rename = "recordRequest")]
    pub record_request: Option<serde_json::Value>,
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub type SearchAuth = Pick<DeepSeekAuthorization, String>;


// source: packages/web/web-search-deepseek/src/provider.ts
#[derive(Clone, Debug, Default)]
pub struct DeepSeekSearchProvider {
    pub id: serde_json::Value,
    pub description: NonNullable<serde_json::Value>,
}


// source: packages/web/web-search-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSearchResultItem {
    pub r#type: String,
    pub url: String,
    pub title: Option<String>,
    pub page_age: Option<String>,
    pub snippet: Option<String>,
}


// source: packages/web/web-search-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSearchToolResultBlock {
    pub r#type: String,
    pub content: Option<Vec<WebSearchResultItem>>,
}


// source: packages/web/web-search-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CitationLocation {
    pub r#type: Option<String>,
    pub url: Option<String>,
    pub cited_text: Option<String>,
}


// source: packages/web/web-search-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TextBlock {
    pub r#type: String,
    pub text: Option<String>,
    pub citations: Option<Vec<CitationLocation>>,
}


// source: packages/web/web-search-deepseek/src/types.ts
pub type ContentBlock = serde_json::Value;


// source: packages/web/web-search-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnthropicResponse {
    pub content: Option<Vec<ContentBlock>>,
}


// source: packages/web/web-search-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnthropicError {
    pub error: Option<serde_json::Value>,
    pub message: Option<String>,
}


// source: packages/web/web/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Selection<P> {
    #[serde(rename = "configuredId")]
    pub configured_id: Option<String>,
    pub providers: std::collections::HashMap<String, P>,
    #[serde(rename = "preferredId")]
    pub preferred_id: Option<String>,
}


// source: packages/web/web/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebRuntimeConfig {
    #[serde(rename = "searchProvider")]
    pub search_provider: Volatile<Option<String>>,
    #[serde(rename = "fetchProvider")]
    pub fetch_provider: Volatile<Option<String>>,
}


// source: packages/web/web/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct WebRuntime {
    pub config: serde_json::Value,
    pub search_providers: serde_json::Value,
    pub fetch_providers: serde_json::Value,
    pub search_provider_env: Option<String>,
    pub fetch_provider_env: Option<String>,
}


// source: packages/web/web/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResolvableProvider {
    pub id: String,
}

// omitted interface member MethodSignature available
// omitted interface member MethodSignature ready


// source: packages/web/web/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSearchRequest {
    pub query: String,
    #[serde(rename = "maxResults")]
    pub max_results: Option<f64>,
    #[serde(rename = "llmProvider")]
    pub llm_provider: Option<String>,
}


// source: packages/web/web/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSearchResult {
    pub content: Option<String>,
    pub sources: Vec<WebSearchSource>,
    pub truncated: bool,
}


// source: packages/web/web/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSearchSource {
    pub url: String,
    pub title: Option<String>,
    pub snippet: Option<String>,
    pub summary: Option<String>,
    #[serde(rename = "publishedAt")]
    pub published_at: Option<String>,
}


// source: packages/web/web/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebFetchRequest {
    pub url: String,
}


// source: packages/web/web/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebFetchResult {
    pub url: String,
    #[serde(rename = "statusCode")]
    pub status_code: f64,
    pub body: WebFetchBody,
    pub truncated: bool,
}


// source: packages/web/web/src/types.ts
pub type WebFetchBody = serde_json::Value;


// source: packages/web/web/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSearchProvider {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<LocalizedText>,
}

// omitted interface member MethodSignature available
// omitted interface member MethodSignature ready
// omitted interface member MethodSignature search


// source: packages/web/web/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebFetchProvider {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<LocalizedText>,
}

// omitted interface member MethodSignature available
// omitted interface member MethodSignature ready
// omitted interface member MethodSignature fetch


// source: packages/web/web/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebProviderInfo {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<LocalizedText>,
}


// source: packages/web/web/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebProviderList {
    pub search: Vec<WebProviderInfo>,
    pub fetch: Vec<WebProviderInfo>,
}


// source: packages/web/web/src/types.ts
#[derive(Clone, Debug, Default)]
pub struct WebError {

}

