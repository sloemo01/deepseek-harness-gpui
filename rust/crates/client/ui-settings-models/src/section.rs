//! Models settings page shared by the native and browser GPUI clients.
//!
//! The page itself is [`ModelsSection`]. This module binds it to one Host
//! transport, which each client supplies as a [`HostRpc`]: the settings-schema
//! operations, the directory reads behind the store, the writes, and the OAuth
//! sign-in card.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use crate::units::u150a as model_list;
use crate::units::u150b::{ModelsSection, ModelsSlotHost, delete_modal};
use crate::units::u150c::{EditorReply, ProviderEditorHost};
use crate::units::u155b::{
    self as deepseek_editor, CustomProviderHost, DiscoveryRequest, FieldInput, ModelsCopy,
    NewProviderProfile, ProviderWrite,
};
use crate::units::u155c::{
    self as projection, ConfigurableProvider, CredentialInfo, ModelDiscoveryRequest,
    ModelsReadHost, ModelsSettingsStore, ProviderDirectoryEntry, RegisteredProvider, RemoteAnswer,
    RemoteRefusal, SettingsDescription, SettingsMirrorSnapshot, SettingsPathOp,
    SettingsSchemaOperations, SettingsWriteOutcome,
};
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    self, AnyView, App, Context, Div, Entity, FocusHandle, Render, Window,
};
use dsh_ui_prelude::serde_json::{self, Map, Value, json};
use dsh_ui_prelude::{ActiveTheme, div, metrics::radius, px};

use dsh_prelude::anyhow::{self, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::futures::StreamExt;
use dsh_prelude::futures::channel::{mpsc, oneshot};
use dsh_prelude::futures::future::LocalBoxFuture;
use dsh_prelude::serde::de::DeserializeOwned;

const PI_AI: &str = "llm-pi-ai";
const ACCOUNT: &str = "deepseek-account";

/// A refused or failed Host call; `code` is the Remote error code.
#[derive(Clone, Debug)]
pub struct HostRpcFailure {
    pub code: String,
    pub message: String,
}

/// Host call with named-object arguments.
pub type HostRpc =
    Rc<dyn Fn(&'static str, Value) -> LocalBoxFuture<'static, Result<Value, HostRpcFailure>>>;

/// What a failed write of a new provider means: the Host answered, or nothing
/// is known.
fn failed_write(error: HostRpcFailure) -> ProviderWrite {
    match error.code.as_str() {
        "settings/conflict" => ProviderWrite::Conflict,
        "transport/unavailable" | "gateway/http" => ProviderWrite::Unconfirmed,
        _ => ProviderWrite::Refused(error.message),
    }
}

/// `settings/mutate` arguments. An absent revision is left out of the object.
fn settings_mutate_args(ns: &str, ops: Value, expected_revision: Option<u64>) -> Value {
    let mut args = json!({ "ns": ns, "ops": ops });
    if let Some(revision) = expected_revision {
        args["expectedRevision"] = json!(revision);
    }
    args
}

#[derive(Clone)]
struct NativeHost {
    rpc: HostRpc,
}

impl NativeHost {
    async fn rpc(&self, method: &'static str, args: Value) -> Result<Value, HostRpcFailure> {
        (self.rpc)(method, args).await
    }
}

/// Settings-schema service port. Schemastery serializes object graphs as a
/// uid/ref envelope; rehydration expands the graph into ordinary JSON nodes
/// because the native editors need synchronous, cheap traversal only.
struct NativeSchemaOps;

impl NativeSchemaOps {
    fn resolve_schema(value: &Value, refs: Option<&Map<String, Value>>, depth: usize) -> Value {
        if depth > 128 {
            return value.clone();
        }
        if let Some(object) = value.as_object() {
            if let (Some(uid), Some(refs)) = (
                object.get("uid").and_then(Value::as_u64),
                refs.or_else(|| object.get("refs").and_then(Value::as_object)),
            ) {
                if object.contains_key("refs") {
                    let key = uid.to_string();
                    if let Some(node) = refs.get(&key) {
                        return Self::resolve_schema(node, Some(refs), depth + 1);
                    }
                } else if object.len() == 1 {
                    let key = uid.to_string();
                    if let Some(node) = refs.get(&key) {
                        return Self::resolve_schema(node, Some(refs), depth + 1);
                    }
                }
            }
            let local_refs = object
                .get("refs")
                .and_then(Value::as_object)
                .or_else(|| refs);
            let mut out = Map::new();
            for (key, child) in object {
                if key == "refs" {
                    continue;
                }
                out.insert(
                    key.clone(),
                    match key.as_str() {
                        "dict" => Value::Object(
                            child
                                .as_object()
                                .map(|dict| {
                                    dict.iter()
                                        .map(|(name, node)| {
                                            (
                                                name.clone(),
                                                Self::resolve_schema(node, local_refs, depth + 1),
                                            )
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                        ),
                        "list" => Value::Array(
                            child
                                .as_array()
                                .map(|items| {
                                    items
                                        .iter()
                                        .map(|node| {
                                            Self::resolve_schema(node, local_refs, depth + 1)
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                        ),
                        "inner" | "sKey" => Self::resolve_schema(child, local_refs, depth + 1),
                        _ => child.clone(),
                    },
                );
            }
            return Value::Object(out);
        }
        if let (Some(uid), Some(refs)) = (value.as_u64(), refs) {
            if let Some(node) = refs.get(&uid.to_string()) {
                return Self::resolve_schema(node, Some(refs), depth + 1);
            }
        }
        value.clone()
    }
}

fn get_path<'a>(value: &'a Value, path: &[String]) -> Option<&'a Value> {
    let mut current = value;
    for key in path {
        if let Some(array) = current.as_array() {
            current = array.get(key.parse::<usize>().ok()?)?;
        } else {
            current = current.as_object()?.get(key)?;
        }
    }
    Some(current)
}

fn has_path(value: &Value, path: &[String]) -> bool {
    if path.is_empty() {
        return !value.is_null();
    }
    let Some(parent) = get_path(value, &path[..path.len() - 1]) else {
        return false;
    };
    let key = &path[path.len() - 1];
    if let Some(array) = parent.as_array() {
        key.parse::<usize>().is_ok_and(|index| index < array.len())
    } else {
        parent
            .as_object()
            .is_some_and(|object| object.contains_key(key))
    }
}

fn clone_container(container: Option<&Value>, next_key: &str) -> Value {
    match container {
        Some(Value::Object(object)) => Value::Object(object.clone()),
        Some(Value::Array(array)) => Value::Array(array.clone()),
        _ if next_key.parse::<usize>().is_ok() => json!([]),
        _ => json!({}),
    }
}

fn mutate_path(
    root: &Value,
    path: &[String],
    value: Option<Value>,
    delete_missing_ok: bool,
) -> Result<Value, String> {
    if path.is_empty() {
        return Err("settings path operation needs a non-empty path".into());
    }
    fn write(
        target: &mut Value,
        path: &[String],
        value: Option<Value>,
        delete_missing_ok: bool,
    ) -> Result<(), String> {
        if path.len() == 1 {
            let key = &path[0];
            if let Some(array) = target.as_array_mut() {
                let index = key
                    .parse::<usize>()
                    .map_err(|_| format!("invalid array index {key}"))?;
                if value.is_some() {
                    if index > array.len() {
                        return Err(format!("array index {index} is out of range"));
                    }
                    if index == array.len() {
                        array.push(value.expect("checked"));
                    } else {
                        array[index] = value.expect("checked");
                    }
                } else if index < array.len() {
                    array.remove(index);
                } else if !delete_missing_ok {
                    return Err(format!("array index {index} is absent"));
                }
                return Ok(());
            }
            let object = target
                .as_object_mut()
                .ok_or("settings path parent is not an object")?;
            if let Some(value) = value {
                object.insert(key.clone(), value);
            } else {
                object.remove(key);
            }
            return Ok(());
        }
        let key = &path[0];
        let next_key = &path[1];
        if let Some(array) = target.as_array_mut() {
            let index = key
                .parse::<usize>()
                .map_err(|_| format!("invalid array index {key}"))?;
            if index >= array.len() {
                array.resize_with(index + 1, || Value::Null);
            }
            if array[index].is_null() {
                array[index] = clone_container(None, next_key);
            }
            return write(&mut array[index], &path[1..], value, delete_missing_ok);
        }
        let object = target
            .as_object_mut()
            .ok_or("settings path parent is not an object")?;
        let child = object
            .entry(key.clone())
            .or_insert_with(|| clone_container(None, next_key));
        if child.is_null() {
            *child = clone_container(None, next_key);
        }
        write(child, &path[1..], value, delete_missing_ok)
    }
    let mut result = root.clone();
    if result.is_null() {
        result = if path[0].parse::<usize>().is_ok() {
            json!([])
        } else {
            json!({})
        };
    }
    write(&mut result, path, value, delete_missing_ok)?;
    Ok(result)
}

fn validate_node(schema: &Value, draft: &Value, path: &str) -> Result<(), String> {
    let kind = schema.get("type").and_then(Value::as_str).unwrap_or("any");
    let meta = schema.get("meta");
    if draft.is_null() {
        if meta
            .and_then(|meta| meta.get("required"))
            .and_then(Value::as_bool)
            == Some(true)
        {
            return Err(format!("missing required value at {path}"));
        }
        let mut current = schema;
        let mut fallback = meta.and_then(|meta| meta.get("default"));
        while fallback.is_none_or(Value::is_null)
            && current.get("type").and_then(Value::as_str) == Some("intersect")
        {
            let Some(next) = current
                .get("list")
                .and_then(Value::as_array)
                .and_then(|list| list.first())
            else {
                break;
            };
            current = next;
            fallback = current.get("meta").and_then(|meta| meta.get("default"));
        }
        if fallback.is_none_or(Value::is_null) {
            return Ok(());
        }
        return validate_node(schema, fallback.unwrap_or(&Value::Null), path);
    }
    match kind {
        "any" | "lazy" => Ok(()),
        "const" => {
            if schema.get("value") == Some(draft) {
                Ok(())
            } else {
                Err(format!("invalid constant at {path}"))
            }
        }
        "string" => {
            if draft.as_str().is_some() {
                Ok(())
            } else {
                Err(format!("expected string at {path}"))
            }
        }
        "number" => {
            let Some(number) = draft.as_f64() else {
                return Err(format!("expected number at {path}"));
            };
            if let Some(min) = meta.and_then(|m| m.get("min")).and_then(Value::as_f64)
                && number < min
            {
                return Err(format!("number below minimum at {path}"));
            }
            if let Some(max) = meta.and_then(|m| m.get("max")).and_then(Value::as_f64)
                && number > max
            {
                return Err(format!("number above maximum at {path}"));
            }
            if meta.and_then(|m| m.get("step")).and_then(Value::as_f64) == Some(1.)
                && number.fract() != 0.
            {
                return Err(format!("expected integer at {path}"));
            }
            Ok(())
        }
        "boolean" => {
            if draft.is_boolean() {
                Ok(())
            } else {
                Err(format!("expected boolean at {path}"))
            }
        }
        "object" => {
            let Some(object) = draft.as_object() else {
                return Err(format!("expected object at {path}"));
            };
            if let Some(dict) = schema.get("dict").and_then(Value::as_object) {
                for (key, child) in dict {
                    let value = object.get(key).unwrap_or(&Value::Null);
                    validate_node(child, value, &format!("{path}.{key}"))?;
                }
            }
            Ok(())
        }
        "dict" => {
            let Some(object) = draft.as_object() else {
                return Err(format!("expected dict at {path}"));
            };
            if let Some(inner) = schema.get("inner") {
                for (key, value) in object {
                    validate_node(inner, value, &format!("{path}.{key}"))?;
                }
            }
            Ok(())
        }
        "array" => {
            let Some(array) = draft.as_array() else {
                return Err(format!("expected array at {path}"));
            };
            if let Some(min) = meta.and_then(|m| m.get("min")).and_then(Value::as_u64)
                && array.len() < min as usize
            {
                return Err(format!("array below minimum length at {path}"));
            }
            if let Some(inner) = schema.get("inner") {
                for (index, value) in array.iter().enumerate() {
                    validate_node(inner, value, &format!("{path}.{index}"))?;
                }
            }
            Ok(())
        }
        "tuple" => {
            let Some(array) = draft.as_array() else {
                return Err(format!("expected tuple at {path}"));
            };
            if let Some(items) = schema.get("list").and_then(Value::as_array) {
                for (index, (child, value)) in items.iter().zip(array).enumerate() {
                    validate_node(child, value, &format!("{path}.{index}"))?;
                }
            }
            Ok(())
        }
        "union" => {
            let choices = schema
                .get("list")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if choices
                .iter()
                .any(|choice| validate_node(choice, draft, path).is_ok())
            {
                Ok(())
            } else {
                Err(format!("no union variant accepts value at {path}"))
            }
        }
        "intersect" => {
            if let Some(choices) = schema.get("list").and_then(Value::as_array) {
                for choice in choices {
                    validate_node(choice, draft, path)?;
                }
            }
            Ok(())
        }
        "transform" => schema
            .get("inner")
            .map_or(Ok(()), |inner| validate_node(inner, draft, path)),
        _ => Ok(()),
    }
}

impl SettingsSchemaOperations for NativeSchemaOps {
    fn rehydrate(&self, serialized: &Value) -> Value {
        Self::resolve_schema(serialized, None, 0)
    }

    fn validate(&self, schema: &Value, draft: &Value) -> Option<String> {
        validate_node(schema, draft, "$").err()
    }

    fn node_at_path<'a>(&self, root: &'a Value, path: &[&str]) -> Option<&'a Value> {
        let mut node = root;
        for key in path {
            match node.get("type").and_then(Value::as_str) {
                Some("object") => node = node.get("dict")?.as_object()?.get(*key)?,
                Some("dict") | Some("array") => node = node.get("inner")?,
                _ => return None,
            }
        }
        Some(node)
    }

    fn get_path<'a>(&self, root: &'a Value, path: &[String]) -> Option<&'a Value> {
        get_path(root, path)
    }

    fn has_path(&self, root: &Value, path: &[String]) -> bool {
        has_path(root, path)
    }

    fn set_path(
        &self,
        root: &Value,
        path: &[String],
        value: Value,
    ) -> dsh_ui_prelude::anyhow::Result<Value> {
        mutate_path(root, path, Some(value), true).map_err(dsh_ui_prelude::anyhow::Error::msg)
    }

    fn delete_path(&self, root: &Value, path: &[String]) -> dsh_ui_prelude::anyhow::Result<Value> {
        if !has_path(root, path) {
            return Ok(root.clone());
        }
        mutate_path(root, path, None, true).map_err(dsh_ui_prelude::anyhow::Error::msg)
    }
}

fn discovered_to_native(model: projection::DiscoveredModel) -> deepseek_editor::DiscoveredModel {
    deepseek_editor::DiscoveredModel {
        id: model.id,
        name: model.name,
        context_window: model.context_window.map(|value| value as u64),
        max_tokens: model.max_tokens.map(|value| value as u64),
        input_modalities: model.input_modalities,
    }
}

fn fuzzy_candidates(candidates: &[deepseek_editor::DiscoveredModel], query: &str) -> Vec<usize> {
    fn score(text: &str, query: &str) -> Option<usize> {
        let text = text.to_ascii_lowercase();
        let query = query.to_ascii_lowercase();
        if let Some(position) = text.find(&query) {
            return Some(position);
        }
        let mut cost = 0usize;
        let mut chars = text.chars();
        for wanted in query.chars() {
            let mut advanced = 0usize;
            loop {
                match chars.next() {
                    Some(ch) if ch == wanted => break,
                    Some(_) => advanced += 1,
                    None => return None,
                }
            }
            cost += advanced + 20;
        }
        Some(cost)
    }
    let mut scored: Vec<_> = candidates
        .iter()
        .enumerate()
        .filter_map(|(index, candidate)| {
            let id = score(&candidate.id, query);
            let name = candidate
                .name
                .as_deref()
                .and_then(|name| score(name, query));
            id.or(name).map(|value| (value, index))
        })
        .collect();
    scored.sort();
    scored.into_iter().map(|(_, index)| index).collect()
}

struct NativeCustomProviderHost {
    host: NativeHost,
}

impl CustomProviderHost for NativeCustomProviderHost {
    fn is_http_url(&self, value: &str) -> bool {
        url::Url::parse(value).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
    }

    fn write_profile(
        &self,
        namespace: &str,
        path: [&str; 2],
        profile: NewProviderProfile,
        revision: u64,
    ) -> deepseek_editor::ModelsReply<ProviderWrite> {
        let host = self.host.clone();
        let namespace = namespace.to_owned();
        let profile = dsh_ui_prelude::serde_json::to_value(profile).unwrap_or(Value::Null);
        let path = vec![path[0].to_owned(), path[1].to_owned()];
        Box::pin(async move {
            let ops = json!([{ "op": "set", "path": path, "value": profile }]);
            match host
                .rpc(
                    "settings/mutate",
                    settings_mutate_args(&namespace, ops, Some(revision)),
                )
                .await
            {
                Ok(_) => ProviderWrite::Written,
                Err(error) => failed_write(error),
            }
        })
    }

    fn store_credential(
        &self,
        reference: String,
        value: String,
    ) -> deepseek_editor::ModelsReply<Result<(), String>> {
        let host = self.host.clone();
        Box::pin(async move {
            host.rpc(
                "credentials/set",
                json!({ "ref": reference, "value": value }),
            )
            .await
            .map(|_| ())
            .map_err(|error| error.message)
        })
    }

    fn discover(
        &self,
        namespace: &str,
        request: DiscoveryRequest,
    ) -> deepseek_editor::ModelsReply<Result<Vec<deepseek_editor::DiscoveredModel>, String>> {
        let host = self.host.clone();
        let namespace = namespace.to_owned();
        let mut body = Map::new();
        body.insert("baseURL".into(), json!(request.base_url));
        body.insert("api".into(), json!(request.api));
        if let Some(key) = request.api_key {
            body.insert("apiKey".into(), json!(key));
        }
        Box::pin(async move {
            let value = host
                .rpc(
                    "llm/discoverModels",
                    json!({ "settingsNs": namespace, "request": Value::Object(body) }),
                )
                .await
                .map_err(|error| error.message)?;
            let models: Vec<projection::DiscoveredModel> =
                dsh_ui_prelude::serde_json::from_value(value).map_err(|error| error.to_string())?;
            Ok(models.into_iter().map(discovered_to_native).collect())
        })
    }

    fn search_candidates(
        &self,
        candidates: &[deepseek_editor::DiscoveredModel],
        query: &str,
    ) -> Vec<usize> {
        fuzzy_candidates(candidates, query)
    }
}

struct NativeModelListHost {
    host: NativeHost,
}

impl model_list::ModelListHost for NativeModelListHost {
    fn discover_models(
        &self,
        settings_ns: &str,
        request: ModelDiscoveryRequest,
    ) -> model_list::ModelListReply<model_list::DiscoveryOutcome> {
        let host = self.host.clone();
        let settings_ns = settings_ns.to_owned();
        Box::pin(async move {
            let value = match host
                .rpc(
                    "llm/discoverModels",
                    json!({
                        "settingsNs": settings_ns,
                        "request": dsh_ui_prelude::serde_json::to_value(request).unwrap_or(Value::Null),
                    }),
                )
                .await
            {
                Ok(value) => value,
                Err(error) if error.code == "llm/model-discovery-rejected" => {
                    return model_list::DiscoveryOutcome::Refused(error.message);
                }
                Err(error) => return model_list::DiscoveryOutcome::Failed(error.message),
            };
            match dsh_ui_prelude::serde_json::from_value::<Vec<projection::DiscoveredModel>>(value)
            {
                Ok(models) => model_list::DiscoveryOutcome::Found(models),
                Err(error) => model_list::DiscoveryOutcome::Failed(error.to_string()),
            }
        })
    }

    fn search_candidates(
        &self,
        candidates: &[projection::DiscoveredModel],
        query: &str,
    ) -> Vec<usize> {
        let converted: Vec<_> = candidates
            .iter()
            .cloned()
            .map(discovered_to_native)
            .collect();
        fuzzy_candidates(&converted, query)
    }
}

struct SettingsWrites {
    host: NativeHost,
}

impl SettingsWrites {
    fn credential(&self, method: &'static str, args: Value) -> EditorReply<Option<String>> {
        let host = self.host.clone();
        Box::pin(async move {
            host.rpc(method, args)
                .await
                .err()
                .map(|error| error.message)
        })
    }
}

impl ProviderEditorHost for SettingsWrites {
    fn store_credential(&self, reference: String, value: String) -> EditorReply<Option<String>> {
        self.credential(
            "credentials/set",
            json!({ "ref": reference, "value": value }),
        )
    }

    fn remove_credential(&self, reference: String) -> EditorReply<Option<String>> {
        self.credential("credentials/unset", json!({ "ref": reference }))
    }

    fn write_settings(
        &self,
        ns: String,
        ops: Vec<SettingsPathOp>,
        expected_revision: Option<u64>,
    ) -> EditorReply<SettingsWriteOutcome> {
        let host = self.host.clone();
        Box::pin(async move {
            let args = settings_mutate_args(&ns, json!(ops), expected_revision);
            match host.rpc("settings/mutate", args).await {
                Ok(value) => match serde_json::from_value(value) {
                    Ok(view) => SettingsWriteOutcome::Written(Box::new(view)),
                    Err(error) => SettingsWriteOutcome::Refused(format!(
                        "invalid settings/mutate answer: {error}"
                    )),
                },
                Err(error) if error.code == "settings/conflict" => {
                    SettingsWriteOutcome::Conflict(error.message)
                }
                Err(error) => SettingsWriteOutcome::Refused(error.message),
            }
        })
    }
}

type ReadCall = (
    &'static str,
    Value,
    oneshot::Sender<Result<Value, HostRpcFailure>>,
);

/// Store reads over the window's Host transport. The store needs `Send`
/// futures and [`HostRpc`] is bound to the UI thread, so calls cross a channel
/// that [`serve_reads`] drains there.
struct StoreReads {
    calls: mpsc::UnboundedSender<ReadCall>,
    mirror: Mutex<SettingsMirrorSnapshot>,
}

impl StoreReads {
    async fn call<T: DeserializeOwned>(
        &self,
        method: &'static str,
        args: Value,
    ) -> RemoteAnswer<T> {
        let (reply, answer) = oneshot::channel();
        self.calls
            .unbounded_send((method, args, reply))
            .map_err(|_| anyhow!("{method}: the settings window is closed"))?;
        match answer.await? {
            Ok(value) => serde_json::from_value(value)
                .map(Ok)
                .map_err(|error| anyhow!("invalid {method} answer: {error}")),
            Err(HostRpcFailure { code, message }) => Ok(Err(RemoteRefusal { code, message })),
        }
    }
}

#[async_trait]
impl ModelsReadHost for StoreReads {
    async fn list_providers(&self) -> RemoteAnswer<Vec<RegisteredProvider>> {
        self.call("llm/listProviders", json!({})).await
    }

    async fn list_configurable_providers(&self) -> RemoteAnswer<Vec<ConfigurableProvider>> {
        self.call("llm/listConfigurableProviders", json!({})).await
    }

    async fn ensure_settings(&self) -> anyhow::Result<()> {
        let answer = self
            .call::<SettingsDescription>("settings/describe", json!({}))
            .await?;
        let mut mirror = self.mirror.lock().unwrap();
        match answer {
            Ok(view) => {
                *mirror = SettingsMirrorSnapshot {
                    view: Some(view),
                    error: None,
                }
            }
            Err(refusal) => mirror.error = Some(refusal.message),
        }
        Ok(())
    }

    fn settings_snapshot(&self) -> SettingsMirrorSnapshot {
        self.mirror.lock().unwrap().clone()
    }

    async fn account_catalog_available(&self) -> RemoteAnswer<bool> {
        let catalog = self
            .call::<Value>("session/modelCatalog", json!({}))
            .await?;
        Ok(catalog.map(|catalog| {
            catalog["groups"].as_array().is_some_and(|groups| {
                groups.iter().any(|group| {
                    group["id"] == ACCOUNT
                        && group["models"]
                            .as_array()
                            .is_some_and(|models| !models.is_empty())
                })
            })
        }))
    }

    async fn describe_credentials(
        &self,
        refs: &[String],
    ) -> RemoteAnswer<HashMap<String, CredentialInfo>> {
        self.call("credentials/describe", json!({ "refs": refs }))
            .await
    }
}

/// Answer store reads on the UI thread until the store is dropped.
fn serve_reads(host: NativeHost, mut calls: mpsc::UnboundedReceiver<ReadCall>, cx: &App) {
    let executor = cx.foreground_executor().clone();
    cx.foreground_executor()
        .spawn(async move {
            while let Some((method, args, reply)) = calls.next().await {
                let host = host.clone();
                executor
                    .spawn(async move {
                        let _ = reply.send(host.rpc(method, args).await);
                    })
                    .detach();
            }
        })
        .detach();
}

/// Browser sign-in for a provider whose adapter offers OAuth.
struct SignInCard {
    host: NativeHost,
    provider: String,
    display_name: String,
    authorization_entry: Option<Value>,
    authorization_attempt: Option<Value>,
    authorization_error: Option<String>,
    authorization_busy: bool,
    authorization_opened_url: Option<String>,
    authorization_input: Entity<FieldInput>,
    sign_out: Option<SignOut>,
    sign_out_focus: [FocusHandle; 3],
}

/// The open sign-out dialog.
#[derive(Default)]
struct SignOut {
    focused: bool,
    running: bool,
    failure: Option<String>,
}

/// The first way to sign in that the form does not offer itself: it already takes an API key.
fn sign_in_method(entry: &Value) -> Option<&Value> {
    let mut methods = entry["methods"].as_array()?.iter();
    methods.find(|method| method["id"] != "api-key")
}

impl SignInCard {
    fn new(
        host: NativeHost,
        provider: String,
        display_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let card = Self {
            host,
            provider,
            display_name,
            authorization_entry: None,
            authorization_attempt: None,
            authorization_error: None,
            authorization_busy: false,
            authorization_opened_url: None,
            authorization_input: cx.new(|cx| FieldInput::new("", window, cx)),
            sign_out: None,
            sign_out_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        };
        card.load_authorization(cx);
        card
    }

    fn load_authorization(&self, cx: &mut Context<Self>) {
        let host = self.host.clone();
        let key = format!("{PI_AI}/{}", self.provider);
        cx.spawn(async move |view, cx| {
            let result = host.rpc("authorization/list", json!({})).await;
            let _ = view.update(cx, |view, cx| {
                if let Ok(value) = result {
                    view.authorization_entry = value
                        .get("entries")
                        .and_then(Value::as_array)
                        .and_then(|entries| {
                            entries.iter().find(|entry| {
                                entry.get("key").and_then(Value::as_str) == Some(key.as_str())
                            })
                        })
                        .cloned();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn begin_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.authorization_busy || self.authorization_entry.is_none() {
            return;
        }
        self.authorization_busy = true;
        self.authorization_error = None;
        cx.notify();
        let host = self.host.clone();
        let key = format!("{PI_AI}/{}", self.provider);
        cx.spawn(async move |view, cx| {
            let result = host.rpc("authorization/begin", json!({ "key": key })).await;
            let _ = view.update(cx, |view, cx| {
                view.authorization_busy = false;
                match result {
                    Ok(value) => {
                        if let Some(id) = value.get("attemptId").and_then(Value::as_str) {
                            let id = id.to_owned();
                            view.authorization_attempt = Some(json!({
                                "attemptId": id,
                                "status": "running",
                                "notices": [],
                            }));
                            view.authorization_opened_url = None;
                            view.poll_sign_in(id, cx);
                        }
                    }
                    Err(error) => view.authorization_error = Some(error.message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn poll_sign_in(&mut self, attempt_id: String, cx: &mut Context<Self>) {
        let host = self.host.clone();
        cx.spawn(async move |view, cx| {
            loop {
                gpui::Timer::after(std::time::Duration::from_millis(500)).await;
                let result = host
                    .rpc("authorization/status", json!({ "attemptId": attempt_id }))
                    .await;
                let terminal = view
                    .update(cx, |view, cx| {
                        let current = view
                            .authorization_attempt
                            .as_ref()
                            .and_then(|attempt| attempt.get("attemptId"))
                            .and_then(Value::as_str)
                            == Some(attempt_id.as_str());
                        if !current {
                            return true;
                        }
                        if let Ok(status) = result {
                            if let Some(url) = status
                                .get("notices")
                                .and_then(Value::as_array)
                                .and_then(|notices| {
                                    notices.iter().rev().find_map(|notice| {
                                        notice.get("url").and_then(Value::as_str)
                                    })
                                })
                            {
                                if view.authorization_opened_url.as_deref() != Some(url) {
                                    view.authorization_opened_url = Some(url.to_owned());
                                    cx.open_url(url);
                                }
                            }
                            let state = status.get("status").and_then(Value::as_str);
                            let terminal = state != Some("running");
                            if state == Some("authorized") {
                                view.authorization_attempt = None;
                                view.set_signed_in(true);
                            } else {
                                view.authorization_attempt = Some(status);
                            }
                            cx.notify();
                            terminal
                        } else {
                            false
                        }
                    })
                    .unwrap_or(true);
                if terminal {
                    break;
                }
            }
        })
        .detach();
    }

    fn answer_sign_in(&mut self, answer: String, cx: &mut Context<Self>) {
        let Some(attempt_id) = self
            .authorization_attempt
            .as_ref()
            .and_then(|attempt| attempt.get("attemptId"))
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return;
        };
        let host = self.host.clone();
        cx.spawn(async move |view, cx| {
            let result = host
                .rpc(
                    "authorization/answer",
                    json!({ "attemptId": attempt_id, "answer": answer }),
                )
                .await;
            let _ = view.update(cx, |view, cx| {
                if let Err(error) = result {
                    view.authorization_error = Some(error.message);
                } else {
                    view.authorization_error = None;
                    view.authorization_input
                        .update(cx, |input, cx| input.set_value("", cx));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(attempt_id) = self
            .authorization_attempt
            .as_ref()
            .and_then(|attempt| attempt.get("attemptId"))
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return;
        };
        let host = self.host.clone();
        cx.spawn(async move |view, cx| {
            let result = host
                .rpc("authorization/cancel", json!({ "attemptId": attempt_id }))
                .await;
            let _ = view.update(cx, |view, cx| {
                if let Err(error) = result {
                    view.authorization_error = Some(error.message);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn shown(&self) -> bool {
        let entry = self.authorization_entry.as_ref();
        self.authorization_attempt.is_some()
            || self.signed_in()
            || entry.is_some_and(|entry| sign_in_method(entry).is_some())
    }

    fn signed_in(&self) -> bool {
        let entry = self.authorization_entry.as_ref();
        entry.is_some_and(|entry| entry["signedIn"] == true)
    }

    fn set_signed_in(&mut self, signed_in: bool) {
        if let Some(entry) = &mut self.authorization_entry {
            entry["signedIn"] = json!(signed_in);
        }
    }

    fn confirm_sign_out(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.sign_out.as_mut().filter(|dialog| !dialog.running) else {
            return;
        };
        dialog.running = true;
        dialog.failure = None;
        cx.notify();
        let host = self.host.clone();
        let key = format!("{PI_AI}/{}", self.provider);
        cx.spawn(async move |view, cx| {
            let result = host
                .rpc("authorization/signOut", json!({ "key": key }))
                .await;
            let _ = view.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.sign_out = None;
                        view.set_signed_in(false);
                    }
                    Err(error) => {
                        if let Some(dialog) = &mut view.sign_out {
                            dialog.running = false;
                            dialog.failure = Some(error.message);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn signed_in_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let copy = ModelsCopy::current(cx);
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .pt(px(4.))
            .child(hint(copy.text("signedIn"), cx))
            .child(
                card_button("provider-sign-out", copy.text("signOut"), false, false, cx).on_click(
                    cx.listener(|view, _, _, cx| {
                        view.sign_out = Some(SignOut::default());
                        cx.notify();
                    }),
                ),
            );
        let Some(dialog) = &mut self.sign_out else {
            return row;
        };
        if !std::mem::replace(&mut dialog.focused, true) {
            self.sign_out_focus[0].focus(window);
        }
        let named = |key: &str| copy.text(key).replace("{provider}", &self.display_name);
        let (close, confirm) = (cx.weak_entity(), cx.weak_entity());
        row.child(delete_modal(
            named("signOutTitle"),
            copy.text("close"),
            named("signOutDescription"),
            dialog.failure.as_ref(),
            copy.text("cancel"),
            copy.text(if dialog.running { "signingOut" } else { "signOut" }),
            dialog.running,
            &self.sign_out_focus,
            window,
            cx,
            move |_, cx| {
                let _ = close.update(cx, |view, cx| {
                    view.sign_out = None;
                    cx.notify();
                });
            },
            move |_, cx| {
                let _ = confirm.update(cx, |view, cx| view.confirm_sign_out(cx));
            },
        ))
    }

    fn authorization_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if self.authorization_attempt.is_none() && self.signed_in() {
            return Some(self.signed_in_panel(window, cx));
        }
        let copy = ModelsCopy::current(cx);
        let p = cx.theme().palette;
        let disabled = self.authorization_busy;
        self.authorization_input.update(cx, |input, cx| {
            let placeholder = self
                .authorization_attempt
                .as_ref()
                .and_then(|attempt| attempt.get("prompt"))
                .and_then(|prompt| prompt.get("placeholder"))
                .and_then(Value::as_str)
                .unwrap_or("Authorization response")
                .to_owned();
            input.configure(placeholder, disabled, false, false, cx)
        });
        let mut panel = div().flex().flex_col().gap(px(8.)).pt(px(4.));
        let Some(attempt) = self.authorization_attempt.clone() else {
            let label = sign_in_method(self.authorization_entry.as_ref()?)?
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("Sign in")
                .to_owned();
            panel = panel.child(
                card_button("provider-sign-in", label, true, disabled, cx)
                    .on_click(cx.listener(|view, _, _, cx| view.begin_sign_in(cx))),
            );
            if let Some(error) = &self.authorization_error {
                panel =
                    panel.child(hint(error.clone(), cx).text_color(p.alias_state_error_primary));
            }
            return Some(panel);
        };

        let status = attempt
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("running");
        if let Some(notice) = attempt
            .get("notices")
            .and_then(Value::as_array)
            .and_then(|notices| notices.last())
            .cloned()
        {
            if let Some(message) = notice.get("message").and_then(Value::as_str) {
                panel = panel.child(hint(message.to_owned(), cx));
            }
            if let Some(code) = notice.get("code").and_then(Value::as_str) {
                panel = panel.child(
                    div()
                        .text_size(px(13.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary)
                        .child(code.to_owned()),
                );
            }
            if let Some(url) = notice.get("url").and_then(Value::as_str).map(str::to_owned) {
                panel = panel.child(
                    card_button(
                        "provider-sign-in-open",
                        "Open sign-in page".into(),
                        false,
                        false,
                        cx,
                    )
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))),
                );
            }
        }
        if status == "running" {
            if let Some(prompt) = attempt
                .get("prompt")
                .cloned()
                .filter(|prompt| !prompt.is_null())
            {
                if let Some(message) = prompt.get("message").and_then(Value::as_str) {
                    panel = panel.child(hint(message.to_owned(), cx));
                }
                match prompt.get("kind").and_then(Value::as_str) {
                    Some("select") => {
                        let mut options_row = div().flex().flex_wrap().gap(px(8.));
                        if let Some(options) = prompt.get("options").and_then(Value::as_array) {
                            for (index, option) in options.iter().enumerate() {
                                let id = option
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned();
                                let label = option
                                    .get("label")
                                    .and_then(Value::as_str)
                                    .unwrap_or(&id)
                                    .to_owned();
                                let answer = id.clone();
                                options_row = options_row.child(
                                    card_button(
                                        ("provider-sign-in-option", index),
                                        label,
                                        false,
                                        false,
                                        cx,
                                    )
                                    .on_click(cx.listener(
                                        move |view, _, _, cx| {
                                            view.answer_sign_in(answer.clone(), cx)
                                        },
                                    )),
                                );
                            }
                        }
                        panel = panel.child(options_row);
                    }
                    Some("text") | Some("secret") => {
                        panel = panel.child(self.authorization_input.clone()).child(
                            card_button(
                                "provider-sign-in-submit",
                                "Submit".into(),
                                true,
                                disabled,
                                cx,
                            )
                            .on_click(cx.listener(|view, _, _, cx| {
                                let answer = view.authorization_input.read(cx).value().to_owned();
                                view.answer_sign_in(answer, cx)
                            })),
                        );
                    }
                    _ => {}
                }
            }
            panel = panel.child(
                card_button(
                    "provider-sign-in-cancel",
                    copy.text("cancel"),
                    false,
                    false,
                    cx,
                )
                .on_click(cx.listener(|view, _, _, cx| view.cancel_sign_in(cx))),
            );
        } else {
            let text = match status {
                "cancelled" => "Sign-in cancelled.",
                _ => self
                    .authorization_attempt
                    .as_ref()
                    .and_then(|attempt| attempt.get("error"))
                    .and_then(|error| error.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("Sign-in failed."),
            };
            panel = panel.child(hint(text.to_owned(), cx)).child(
                card_button(
                    "provider-sign-in-retry",
                    copy.text("retry"),
                    true,
                    disabled,
                    cx,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.authorization_attempt = None;
                    view.begin_sign_in(cx);
                })),
            );
        }
        if let Some(error) = &self.authorization_error {
            panel = panel.child(hint(error.clone(), cx).text_color(p.alias_state_error_primary));
        }
        Some(panel)
    }
}

impl Render for SignInCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().children(self.authorization_panel(window, cx))
    }
}

fn hint(text: String, cx: &App) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(text)
}

fn card_button(
    id: impl Into<gpui::ElementId>,
    label: String,
    primary: bool,
    disabled: bool,
    cx: &App,
) -> gpui::Stateful<Div> {
    let p = cx.theme().palette;
    let button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(36.))
        .px(px(14.))
        .rounded(px(radius::MD))
        .text_size(px(14.))
        .line_height(px(22.))
        .child(label);
    let button = if primary {
        button
            .bg(p.alias_button_primary_fill)
            .text_color(p.alias_label_primary_foreground)
    } else {
        button
            .border(hairline())
            .border_color(p.alias_border_l3)
            .text_color(p.alias_label_primary)
    };
    if disabled {
        button.opacity(0.4)
    } else {
        button.cursor_pointer().hover(move |style| {
            style.bg(if primary {
                p.alias_button_primary_hover
            } else {
                p.alias_interactive_bg_hover_solid
            })
        })
    }
}

/// Provider-card contributions: sign-in for OAuth providers.
struct SignInSlots {
    host: NativeHost,
    cards: RefCell<HashMap<String, Entity<SignInCard>>>,
}

impl ModelsSlotHost for SignInSlots {
    fn provider_card(
        &self,
        provider: &ProviderDirectoryEntry,
        _configured: bool,
        _key_configured: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        let declaration = &provider.declaration;
        if declaration.settings_ns != PI_AI
            || !declaration
                .native_auth
                .as_ref()
                .is_some_and(|auth| auth.oauth)
        {
            return None;
        }
        let card = self
            .cards
            .borrow_mut()
            .entry(declaration.provider.clone())
            .or_insert_with(|| {
                let host = self.host.clone();
                let provider = declaration.provider.clone();
                let name = declaration.display_name.clone();
                cx.new(|cx| SignInCard::new(host, provider, name, window, cx))
            })
            .clone();
        card.read(cx).shown().then(|| card.into())
    }
}

/// The Models settings page over one Host transport.
pub struct NativeModelsSection {
    host: NativeHost,
    store: Arc<ModelsSettingsStore>,
    section: Option<Entity<ModelsSection>>,
    sign_in: Rc<SignInSlots>,
    titles: Option<Entity<crate::title_model::AuxiliaryModelCard>>,
    _published: crate::units::u155c::Subscription,
}

impl NativeModelsSection {
    pub fn new(rpc: HostRpc, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let host = NativeHost { rpc };
        let (calls, received) = mpsc::unbounded();
        serve_reads(host.clone(), received, cx);
        let store = ModelsSettingsStore::new(
            Arc::new(StoreReads {
                calls,
                mirror: Mutex::default(),
            }),
            Arc::new(NativeSchemaOps),
        );
        let (publish, mut published) = mpsc::unbounded();
        let subscription = store.subscribe(Arc::new(move || {
            let _ = publish.unbounded_send(());
        }));
        cx.spawn(async move |view, cx| {
            while published.next().await.is_some() {
                let forwarded = view.update(cx, |view, cx| {
                    let snapshot = view.store.snapshot();
                    if let Some(section) = &view.section {
                        section.update(cx, |section, cx| section.update_snapshot(snapshot, cx));
                    }
                    // A provider added or removed here changes the title model menu.
                    if let Some(titles) = &view.titles {
                        titles.update(cx, |titles, cx| titles.refresh(cx));
                    }
                });
                if forwarded.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            sign_in: Rc::new(SignInSlots {
                host: host.clone(),
                cards: RefCell::default(),
            }),
            host,
            store,
            section: None,
            titles: None,
            _published: subscription,
        }
    }

    /// Refresh a page the user returns to. The first load starts with the
    /// first render, and open drafts survive a refresh.
    pub fn refresh_if_loaded(&mut self, cx: &mut Context<Self>) {
        if let Some(load) = self.store.refresh_if_loaded() {
            cx.spawn(async move |_, _| load.refresh.await).detach();
        }
        if let Some(titles) = &self.titles {
            titles.update(cx, |titles, cx| titles.refresh(cx));
        }
        for card in self.sign_in.cards.borrow().values() {
            card.update(cx, |card, cx| card.load_authorization(cx));
        }
    }

    /// Keep the auxiliary model rows in step with another place that edits them.
    pub fn auxiliary_event(&mut self, name: &str, ns: Option<&str>, cx: &mut Context<Self>) {
        if let Some(titles) = &self.titles {
            titles.update(cx, |titles, cx| titles.host_event(name, ns, cx));
        }
    }
}

impl Render for NativeModelsSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = match &self.section {
            Some(section) => section.clone(),
            None => {
                let host = self.host.clone();
                let store = self.store.clone();
                let sign_in = self.sign_in.clone();
                let section = cx.new(|cx| {
                    ModelsSection::new(
                        store,
                        Arc::new(NativeSchemaOps),
                        Rc::new(SettingsWrites { host: host.clone() }),
                        Rc::new(NativeModelListHost { host: host.clone() }),
                        Rc::new(NativeCustomProviderHost { host }),
                        sign_in,
                        window,
                        cx,
                    )
                });
                self.section = Some(section.clone());
                section
            }
        };
        // The settings content column owns the padding and lays its body out as
        // a block child, so the page stays auto-sized instead of claiming a
        // width from inside that padding.
        let rpc = self.host.rpc.clone();
        let titles = self
            .titles
            .get_or_insert_with(|| {
                let scope = crate::title_model::Scope::Page;
                cx.new(|cx| crate::title_model::AuxiliaryModelCard::new(rpc, scope, window, cx))
            })
            .clone();
        div().child(section).child(titles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_connection_is_not_read_as_a_refusal() {
        let failed = |code: &str| failed_write(HostRpcFailure { code: code.into(), message: "m".into() });
        assert!(matches!(failed("transport/unavailable"), ProviderWrite::Unconfirmed));
        assert!(matches!(failed("gateway/http"), ProviderWrite::Unconfirmed));
        assert!(matches!(failed("settings/conflict"), ProviderWrite::Conflict));
        assert!(matches!(failed("settings/rejected"), ProviderWrite::Refused(message) if message == "m"));
    }

    #[test]
    fn a_login_is_offered_only_where_the_form_does_not_take_its_key() {
        let key = json!({ "id": "api-key", "label": "Example API key" });
        let login = json!({ "id": "oauth", "label": "Example" });
        assert_eq!(sign_in_method(&json!({ "methods": [key] })), None);
        assert_eq!(sign_in_method(&json!({})), None);
        let both = json!({ "methods": [login, key] });
        assert_eq!(sign_in_method(&both).unwrap()["label"], "Example");
    }

    #[test]
    fn serialized_schema_rehydrates_union_literals() {
        let serialized = json!({
            "uid": 1,
            "refs": {
                "1": {
                    "uid": 1,
                    "type": "object",
                    "dict": { "api": 2 }
                },
                "2": {
                    "uid": 2,
                    "type": "union",
                    "list": [3, 4],
                    "meta": { "required": true }
                },
                "3": { "uid": 3, "type": "const", "value": "openai-completions" },
                "4": { "uid": 4, "type": "const", "value": "anthropic-messages" }
            }
        });
        let schema = NativeSchemaOps.rehydrate(&serialized);
        assert_eq!(schema["type"], "object");
        assert_eq!(
            schema["dict"]["api"]["list"][1]["value"],
            "anthropic-messages"
        );
        assert_eq!(
            NativeSchemaOps.validate(&schema, &json!({ "api": "openai-completions" })),
            None
        );
        assert!(NativeSchemaOps.validate(&schema, &json!({})).is_some());
    }

    #[test]
    fn serialized_schema_preserves_numeric_metadata_and_literals_that_match_uids() {
        let serialized = json!({
            "uid": 1,
            "refs": {
                "1": { "type": "object", "dict": { "number": 2, "literal": 3 } },
                "2": { "type": "number", "meta": { "default": 2, "max": 3 } },
                "3": { "type": "const", "value": 3 }
            }
        });
        let schema = NativeSchemaOps.rehydrate(&serialized);
        assert_eq!(
            schema["dict"]["number"]["meta"],
            json!({"default": 2, "max": 3})
        );
        assert_eq!(schema["dict"]["literal"]["value"], 3);
    }

    #[test]
    fn path_operations_copy_array_and_object_spines() {
        let root = json!({ "providers": { "acme": { "models": [{ "id": "one" }] } } });
        let path = vec![
            "providers".to_owned(),
            "acme".to_owned(),
            "models".to_owned(),
            "0".to_owned(),
            "id".to_owned(),
        ];
        let changed = NativeSchemaOps
            .set_path(&root, &path, json!("two"))
            .unwrap();
        assert_eq!(changed["providers"]["acme"]["models"][0]["id"], "two");
        assert_eq!(root["providers"]["acme"]["models"][0]["id"], "one");
        let removed = NativeSchemaOps.delete_path(&changed, &path).unwrap();
        assert!(
            removed["providers"]["acme"]["models"][0]
                .get("id")
                .is_none()
        );
    }
}
