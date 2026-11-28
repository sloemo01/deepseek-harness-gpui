// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/core/agent-default-model/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub provider: Volatile<String>,
    pub model: Volatile<String>,
    #[serde(rename = "reasoningEffort")]
    pub reasoning_effort: Volatile<Option<String>>,
}


// source: packages/core/agent-default-model/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct AgentDefaultModelConfig {
    pub saves: (),
    pub config: serde_json::Value,
}


// source: packages/core/scope/src/index.ts
pub type ScopeKey = serde_json::Value;


// source: packages/core/scope/src/index.ts
pub type Scoped<T> = serde_json::Value;


// source: packages/core/scope/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScopeParentBinding {

}

// omitted interface member MethodSignature rebind


// source: packages/core/scope/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Scope {
    pub ctx: Context,
    #[serde(rename = "rawDispose")]
    pub raw_dispose: serde_json::Value,
}

// omitted interface member MethodSignature dispose


// source: packages/core/scope/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateScopeOptions {
    pub parent: Option<ScopeKey>,
}


// source: packages/core/scope/src/store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScopeLayer {

}

// omitted interface member MethodSignature isEmpty


// source: packages/core/scope/src/store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EntryValues<V> {

}

// omitted interface member MethodSignature values
// omitted interface member MethodSignature isEmpty


// source: packages/core/scope/src/store.ts
#[derive(Clone, Debug, Default)]
pub struct NamedEntries<V> {
    pub data: serde_json::Value,
}


// source: packages/core/scope/src/store.ts
#[derive(Clone, Debug, Default)]
pub struct AnonymousEntries<V> {
    pub data: serde_json::Value,
}


// source: packages/core/scope/src/store.ts
#[derive(Clone, Debug, Default)]
pub struct ScopedLayers<L> {
    pub global: L,
    pub scoped: serde_json::Value,
}


// source: packages/settings/settings/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsDescriptor {
    pub ns: SettingsNamespace,
    #[serde(rename = "autoGenerate")]
    pub auto_generate: bool,
    pub schema: serde_json::Value,
    pub value: serde_json::Value,
    pub revision: f64,
    pub base: Option<serde_json::Value>,
    pub user: Option<serde_json::Value>,
    pub applies: String,
    pub secrets: Option<Vec<RedactedSecret>>,
}


// source: packages/settings/settings/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsDescribeOptions {
    #[serde(rename = "redactSecrets")]
    pub redact_secrets: Option<bool>,
}


// source: packages/settings/settings/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SettingsConflictError {
    pub code: serde_json::Value,
    pub expected: f64,
    pub actual: f64,
}


// source: packages/settings/settings/src/index.ts
pub type SettingsPathOp = serde_json::Value;


// source: packages/settings/settings/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SettingsForms {
    pub inject: serde_json::Value,
    pub revisions: serde_json::Value,
    pub closed: serde_json::Value,
    pub scheduled: serde_json::Value,
    pub presentations: serde_json::Value,
}


// source: packages/settings/settings/src/redact.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SchemaNode {
    pub r#type: Option<String>,
    pub meta: Option<serde_json::Value>,
    pub dict: Option<std::collections::HashMap<String, SchemaNode>>,
    pub inner: Option<SchemaNode>,
    pub list: Option<Vec<SchemaNode>>,
}


// source: packages/settings/settings/src/redact.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RedactedSecret {
    pub path: Vec<String>,
    pub set: bool,
}


// source: packages/settings/settings/src/redact.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RedactedValue {
    pub value: serde_json::Value,
    pub secrets: Vec<RedactedSecret>,
}


// source: packages/settings/settings/src/types.ts
pub type SettingsNamespace = String;


// source: packages/settings/settings/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsSecretView {
    pub path: Vec<String>,
    pub set: bool,
}


// source: packages/settings/settings/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsNamespaceView {
    #[serde(rename = "autoGenerate")]
    pub auto_generate: bool,
    pub ns: String,
    pub schema: JsonValue,
    pub value: JsonValue,
    pub base: Option<JsonValue>,
    pub user: Option<JsonValue>,
    pub applies: String,
    pub secrets: Vec<SettingsSecretView>,
    pub revision: f64,
}


// source: packages/settings/settings/src/types.ts
pub type SettingsPathOpView = serde_json::Value;


// source: packages/settings/settings/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsDescribeValue {
    pub writable: bool,
    #[serde(rename = "hasDocument")]
    pub has_document: bool,
    pub namespaces: Vec<SettingsNamespaceView>,
}

