// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/client/ui-primitives/src/Button.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ButtonVariant {
    #[serde(rename = "primary")]
    Primary,
    #[serde(rename = "ghost")]
    Ghost,
    #[serde(rename = "outline")]
    Outline,
    #[serde(rename = "toolbar")]
    Toolbar,
}


// source: packages/client/ui-primitives/src/Button.tsx
pub type ButtonProps = serde_json::Value;


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub type FileType = serde_json::Value;


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub type FileTypeKind = FileType;


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub type ClassifiedFileType = Exclude<FileType, String>;


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub type TraditionalFileType = Exclude<FileType, CodeFileType>;


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub type FileTypeIconProps = serde_json::Value;

