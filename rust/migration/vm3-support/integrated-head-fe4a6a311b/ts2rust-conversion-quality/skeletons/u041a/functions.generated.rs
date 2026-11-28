// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


// source: packages/core/agent-default-model/src/index.ts
pub fn selection(settings: serde_json::Value) -> ModelSelection {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/agent-default-model/src/index.ts
impl AgentDefaultModelConfig {
    pub fn new(owner_context: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current_selection(&self) -> ModelSelection {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn save_selection(&self, next: ModelSelection) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/core/scope/src/index.ts
pub fn link_scope_parent(key: ScopeKey, parent: ScopeKey) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/index.ts
pub fn bind_scope_parent(key: ScopeKey, parent: ScopeKey) -> ScopeParentBinding {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/index.ts
pub fn scope_parent_of(key: ScopeKey) -> Option<ScopeKey> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/index.ts
pub fn scope_chain_of(key: Option<ScopeKey>) -> Vec<ScopeKey> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/index.ts
pub async fn quiesce_fiber(fiber: Fiber) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/index.ts
pub fn scope() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/index.ts
pub fn create_scope(ctx: Context, key: ScopeKey, options: Option<CreateScopeOptions>) -> Scope {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/index.ts
pub fn scope_of(ctx: Context) -> Option<ScopeKey> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/index.ts
pub fn scope_target<T>(base: T, key: Option<ScopeKey>) -> Scoped<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/index.ts
pub fn is_scope_carrier(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/index.ts
pub fn carrier_key_of(value: serde_json::Value) -> Option<ScopeKey> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/scope/src/store.ts
impl<V> NamedEntries<V> {
    pub fn new(duplicate_error: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert(&self, name: String, value: V) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get(&self, name: String) -> Option<V> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn has(&self, name: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn keys(&self) -> IterableIterator<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn entries(&self) -> IterableIterator<(String, V)> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn values(&self) -> IterableIterator<V> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_empty(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/core/scope/src/store.ts
impl<V> AnonymousEntries<V> {
    pub fn append(&self, value: V) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn values(&self) -> IterableIterator<V> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_empty(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/core/scope/src/store.ts
impl<L> ScopedLayers<L> {
    pub fn new(create_layer: serde_json::Value, on_change: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn peek(&self, scope: Option<ScopeKey>) -> Option<L> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn chain_layers(&self, scope: Option<ScopeKey>) -> Vec<L> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn merge(&self, scope: Option<ScopeKey>, pick: serde_json::Value) -> std::collections::HashMap<String, V> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn effect(&self, ctx: Context, action: serde_json::Value, options: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/settings/settings/src/index.ts
impl SettingsConflictError {
    pub fn new(ns: SettingsNamespace, expected: f64, actual: f64) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/settings/settings/src/index.ts
pub fn is_plain_object(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/index.ts
pub fn apply_path_op(section: std::collections::HashMap<String, serde_json::Value>, op: SettingsPathOp, schema: Z) -> std::collections::HashMap<String, serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/index.ts
pub fn describe_rejected(value: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/index.ts
pub fn clone_json_shaped(root: serde_json::Value) -> std::collections::HashMap<String, serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/index.ts
pub fn merge_layers(under: serde_json::Value, over: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/index.ts
pub fn member(node: serde_json::Value, key: String, own: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/index.ts
pub fn inherited_config(runtime: serde_json::Value, inherited: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/index.ts
impl SettingsForms {
    pub fn new(owner_context: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn import_legacy_document(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn configure(&self, presentation: serde_json::Value, owner: Fiber) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invalidate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn writable(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn document_path(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prepare_document(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn describe(&self, options: Option<SettingsDescribeOptions>) -> Vec<SettingsDescriptor> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn update(&self, ns: String, patch: serde_json::Value, expected_revision: Option<f64>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn replace(&self, ns: String, section: serde_json::Value, expected_revision: Option<f64>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn mutate(&self, ns: String, ops: Vec<SettingsPathOp>, expected_revision: Option<f64>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn write(&self, ns: String, change: serde_json::Value, expected: Option<f64>, paths: Vec<Vec<String>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn schema(&self, entry: Entry) -> Option<Z> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/settings/settings/src/redact.ts
pub fn is_record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/redact.ts
pub fn walk(node: Option<SchemaNode>, value: serde_json::Value, path: Vec<String>, secrets: Vec<RedactedSecret>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/redact.ts
pub fn redact_secrets(schema: Z<Never>, value: serde_json::Value) -> RedactedValue {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/schema.ts
pub fn plain_config(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/schema.ts
pub fn plain_schema(schema: Z) -> Z {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/schema.ts
pub fn volatile_form(schema: Z) -> Option<Z> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/schema.ts
pub fn is_expression(value: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/schema.ts
pub fn project_form(schema: Z, value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/settings/settings/src/schema.ts
pub fn is_volatile_path(schema: Z, path: Vec<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}

