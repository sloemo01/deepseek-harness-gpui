// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/client/ui-sidebar-documentpreview/src/client/zoom/ZoomViewport.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PointerAnchor {
    pub surface: HTMLElement,
    pub x: f64,
    pub y: f64,
    #[serde(rename = "clientX")]
    pub client_x: f64,
    #[serde(rename = "clientY")]
    pub client_y: f64,
}


// source: packages/client/ui-sidebar-documentpreview/src/client/zoom/ZoomViewport.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ZoomViewportProps {
    pub preference: ZoomPreference,
    #[serde(rename = "intrinsicWidth")]
    pub intrinsic_width: Option<f64>,
    #[serde(rename = "horizontalInset")]
    pub horizontal_inset: Option<f64>,
    pub labels: ZoomLabels,
    pub signal: AbortSignal,
    #[serde(rename = "scrollportRef")]
    pub scrollport_ref: RefCallback<HTMLElement>,
    #[serde(rename = "onPreference")]
    pub on_preference: serde_json::Value,
    #[serde(rename = "onRenderZoom")]
    pub on_render_zoom: Option<serde_json::Value>,
    pub children: ReactNode,
}


// source: packages/client/ui-sidebar-terminal/src/client/terminal.tsx
pub type TerminalBodyProps = serde_json::Value;


// source: apps/desktop/src/client/WelcomePage.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum Page {
    #[serde(rename = "entry")]
    Entry,
    #[serde(rename = "key")]
    Key,
    #[serde(rename = "account")]
    Account,
}

