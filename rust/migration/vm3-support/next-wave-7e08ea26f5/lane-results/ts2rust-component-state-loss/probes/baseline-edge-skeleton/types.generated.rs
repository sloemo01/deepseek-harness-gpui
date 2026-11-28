// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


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


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnimatedRowsProps {
    pub children: ReactNode,
    #[serde(rename = "className")]
    pub class_name: String,
    pub role: Option<AriaRole>,
    pub label: Option<String>,
    #[serde(rename = "rowKeys")]
    pub row_keys: Vec<String>,
    pub ready: bool,
    #[serde(rename = "resetKey")]
    pub reset_key: String,
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RowPosition {
    pub element: HTMLElement,
    pub rect: DOMRect,
    pub opacity: f64,
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
pub type Viewport = Pick<DOMRect, String>;


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RowSnapshot {
    pub viewport: Viewport,
    pub positions: std::collections::HashMap<String, RowPosition>,
    pub removed: std::collections::HashMap<String, RowPosition>,
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
#[derive(Clone, Debug, Default)]
pub struct AnimatedRows {
    pub armed: serde_json::Value,
    pub list: serde_json::Value,
    pub overlay: serde_json::Value,
    pub movements: serde_json::Value,
    pub exits: serde_json::Value,
}

