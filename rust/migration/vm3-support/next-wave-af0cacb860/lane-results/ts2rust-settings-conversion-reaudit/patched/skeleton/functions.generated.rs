// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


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

