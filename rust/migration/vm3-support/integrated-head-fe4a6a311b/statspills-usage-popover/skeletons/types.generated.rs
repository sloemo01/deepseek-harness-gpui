// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/StatsPills.tsx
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


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub type Translate = serde_json::Value;


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/StatsPills.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StatPillProps {
    #[serde(rename = "useChat")]
    pub use_chat: SnapshotSelectorHook<ChatSnapshot>,
    #[serde(rename = "useProjection")]
    pub use_projection: UseProjection,
    pub t: Translate,
}


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/StatsPills.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum StatId {
    #[serde(rename = "activity")]
    Activity,
    #[serde(rename = "usage")]
    Usage,
}


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/StatsPills.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PillContent {
    pub stat: StatId,
    pub icon: ReactNode,
    pub label: ReactNode,
    pub text: String,
}


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextMeterProps {
    #[serde(rename = "useProjection")]
    pub use_projection: UseProjection,
    pub t: serde_json::Value,
}


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnUsagePanelProps {
    pub usage: TurnTokenUsage,
    pub t: serde_json::Value,
}

