// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/client/ui-chat/src/client/chat/ChatView.tsx
pub type PendingInput = serde_json::Value;


// source: packages/client/ui-chat/src/client/chat/ChatFlow.tsx
pub type PendingInput = serde_json::Value;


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


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelsSectionInjected {
    pub controller: ModelsSettingsStore,
    pub hooks: serde_json::Value,
    pub operations: ModelsOperations,
    pub schema: SettingsSchemaOperations,
    pub t: serde_json::Value,
}


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum AddMode {
    #[serde(rename = "catalog")]
    Catalog,
    #[serde(rename = "custom")]
    Custom,
}


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ModelsChildSlots {
    #[serde(rename = "settings.models.provider-card")]
    SettingsModelsProviderCard,
    #[serde(rename = "settings.models.footer")]
    SettingsModelsFooter,
}


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
pub type ModelsRenderSlot = serde_json::Value;


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
pub type ModelsSectionProps = serde_json::Value;


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
pub type ModelsSectionFace = InjectFace<ModelsSectionInjected>;


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProviderIdentity {
    pub provider: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
}


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EditorTarget {
    #[serde(rename = "settingsNs")]
    pub settings_ns: String,
    #[serde(rename = "settingsPath")]
    pub settings_path: Vec<String>,
    #[serde(rename = "credentialRef")]
    pub credential_ref: Option<String>,
    pub declared: Option<bool>,
    #[serde(rename = "defaultBaseURL")]
    pub default_base_url: Option<String>,
    #[serde(rename = "baseURLEnv")]
    pub base_urlenv: Option<Vec<String>>,
    #[serde(rename = "nativeAuth")]
    pub native_auth: Option<LlmNativeAuth>,
}


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AddableRow {
    pub row: ProviderRow,
    pub namespace: SettingsNamespaceView,
}


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CatalogDraft {
    pub target: EditorTarget,
    pub namespace: SettingsNamespaceView,
}


// source: packages/client/ui-settings-models/src/client/ModelsSection.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProviderEditorRenderProps {
    pub target: EditorTarget,
    pub row: ProviderRow,
}


// source: packages/client/ui-settings-models/src/client/ModelListEditor.tsx
pub type ModelDraft = DeepSeekModelDraft;


// source: packages/client/ui-settings-models/src/client/ModelListEditor.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProbeTarget {
    #[serde(rename = "settingsNs")]
    pub settings_ns: String,
    pub provider: Option<String>,
    #[serde(rename = "baseURL")]
    pub base_url: Option<String>,
    pub api: Option<String>,
    #[serde(rename = "apiKey")]
    pub api_key: Option<String>,
}


// source: packages/client/ui-settings-models/src/client/ModelListEditor.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelListEditorProps {
    pub models: Vec<ModelDraft>,
    #[serde(rename = "catalogProvider")]
    pub catalog_provider: Option<String>,
    #[serde(rename = "reasoningLevels")]
    pub reasoning_levels: Option<Vec<String>>,
    #[serde(rename = "reasoningLevelsOnly")]
    pub reasoning_levels_only: Option<bool>,
    #[serde(rename = "defaultInput")]
    pub default_input: Option<Vec<String>>,
    pub overridden: Option<bool>,
    #[serde(rename = "onChange")]
    pub on_change: serde_json::Value,
    #[serde(rename = "onReset")]
    pub on_reset: Option<serde_json::Value>,
    pub probe: ProbeTarget,
    #[serde(rename = "probeBlocked")]
    pub probe_blocked: Option<serde_json::Value>,
    pub operations: ModelsOperations,
    pub t: serde_json::Value,
    pub disabled: bool,
    #[serde(rename = "onBusyChange")]
    pub on_busy_change: serde_json::Value,
}


// source: packages/client/ui-agent-preset/src/client/AgentPresetSection.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AgentPresetSectionInjected {
    pub hooks: serde_json::Value,
    #[serde(rename = "startCreatorDraft")]
    pub start_creator_draft: Option<serde_json::Value>,
    pub load: serde_json::Value,
    pub view: serde_json::Value,
    #[serde(rename = "closeView")]
    pub close_view: serde_json::Value,
    #[serde(rename = "makeDefault")]
    pub make_default: serde_json::Value,
}


// source: packages/client/ui-agent-preset/src/client/AgentPresetSection.tsx
pub type AgentPresetSectionProps = serde_json::Value;


// source: packages/client/ui-permission-presets/src/client/PermissionSelect.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PermissionSelectInjected {
    pub hooks: serde_json::Value,
    pub select: serde_json::Value,
}


// source: packages/client/ui-permission-presets/src/client/PermissionSelect.tsx
pub type PermissionSelectProps = serde_json::Value;

