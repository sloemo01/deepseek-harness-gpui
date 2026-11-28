// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: apps/web/src/main.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DesktopBootGlobal {
    #[serde(rename = "dshDesktopBoot")]
    pub dsh_desktop_boot: Option<serde_json::Value>,
}


// source: packages/client/ui-brand-official/src/client/home-whale/PixelWhale.tsx
pub type PixelWhaleProps = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/ChatView.tsx
pub type PendingInput = serde_json::Value;

