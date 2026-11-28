// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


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

