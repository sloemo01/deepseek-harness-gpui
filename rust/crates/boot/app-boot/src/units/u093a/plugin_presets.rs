//! rc.3 `agentPresets` members worker plugins reach through host calls. The
//! native registry owns every preset; the worker addresses an Agent by the
//! scope key its mirrored facts carry.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};

use dsh_cordis::js_bridge::JsServiceValue;
use dsh_prelude::serde_json::{Value, json};
use dsh_preset_agent_preset_registry::units::u103b::{Definition, PresetScopeLease, Registry, RosterRow};

static LEASES: Mutex<Option<HashMap<u64, PresetScopeLease>>> = Mutex::new(None);
static NEXT_LEASE: AtomicU64 = AtomicU64::new(1);

fn preset_value(row: &RosterRow) -> Value {
    let mut value = json!({ "id": row.id });
    let object = value.as_object_mut().expect("preset row object");
    if let Some(name) = &row.name {
        object.insert("name".into(), json!(name));
    }
    if let Some(description) = &row.description {
        object.insert("description".into(), json!(description));
    }
    if let Some(order) = row.order {
        object.insert("order".into(), json!(order));
    }
    if let Some(broken) = &row.broken {
        object.insert("broken".into(), json!(broken));
    }
    value
}

fn scope_key(params: &Value) -> Result<u64, String> {
    params
        .get("scopeKey")
        .and_then(|key| key.as_u64().or_else(|| key.as_str()?.parse().ok()))
        .ok_or_else(|| "agentPresets: missing Agent scope key".to_owned())
}

/// The mark of the compaction engine in an Agent's preset, null without one.
pub(super) fn compaction(presets: Option<Arc<Registry>>, params: &Value) -> Result<Value, String> {
    let Some(registry) = presets else { return Ok(Value::Null) };
    let service = registry
        .service_for_scope(scope_key(params)?, super::compaction_factories::worker::MARKER)
        .map_err(|error| error.to_string())?;
    Ok(service.and_then(|service| service.downcast::<JsServiceValue>().ok()).map_or(Value::Null, |marker| marker.0.clone()))
}

/// rc.4 `inspectCompositions`, which answers at once.
pub(super) fn inspect(presets: Option<Arc<Registry>>, params: &Value) -> Result<Value, String> {
    let scope = params.get("scopeKey").map(|_| scope_key(params)).transpose()?;
    let compositions = presets.map(|registry| registry.inspect_compositions(scope));
    Ok(compositions
        .unwrap_or_default()
        .into_iter()
        .map(|composition| {
            let modules: Vec<Value> = composition
                .modules
                .into_iter()
                .map(|module| {
                    let mut value = json!({ "moduleName": module.module_name, "useHostBase": module.use_host_base });
                    if let Some(base) = module.base_url {
                        value["baseUrl"] = json!(base);
                    }
                    value
                })
                .collect();
            json!({ "id": composition.id, "modules": modules, "leakedServices": composition.leaked_services })
        })
        .collect())
}

/// rc.4 `definitions`: each preset with its rows as written, and as they run.
pub(super) fn definitions(presets: Option<Arc<Registry>>) -> Value {
    let registered = presets.map(|registry| registry.registered()).unwrap_or_default();
    registered
        .into_iter()
        .map(|preset| {
            let Definition { id, name, description, order, plugins } = preset.definition;
            let row = RosterRow { id, name, description, order, broken: None, is_default: false };
            let mut config = preset_value(&row);
            config["plugins"] = plugins;
            json!({ "config": config, "rows": preset.rows, "broken": preset.broken, "key": preset.key })
        })
        .collect()
}

/// Handle one `agentPresets/*` host call; `None` for any other service.
pub(super) async fn call(
    presets: Option<Arc<Registry>>,
    service: &str,
    params: &Value,
) -> Option<Result<Value, String>> {
    if !service.starts_with("agentPresets/") {
        return None;
    }
    let Some(registry) = presets else {
        return Some(Err("agentPresets: no preset registry is composed in this profile".to_owned()));
    };
    let requested = params.get("id").and_then(Value::as_str);
    let outcome = match service {
        "agentPresets/list" => {
            let mut rows = registry.roster().await;
            rows.sort_by(|a, b| {
                a.order
                    .unwrap_or(f64::INFINITY)
                    .total_cmp(&b.order.unwrap_or(f64::INFINITY))
                    .then_with(|| a.id.cmp(&b.id))
            });
            Ok(Value::Array(rows.iter().map(preset_value).collect()))
        }
        "agentPresets/resolve" => registry
            .resolve(requested)
            .await
            .map(|row| {
                let mut value = json!({ "id": row.id });
                if let Some(broken) = row.broken {
                    value["broken"] = json!(broken);
                }
                value
            })
            .map_err(|error| error.to_string()),
        // rc.3 `mount`/`recompose`: bind the Agent to the requested revision.
        // DSH composes an Agent when it is created, so an Agent already on
        // the requested preset keeps its composition.
        "agentPresets/mount" | "agentPresets/recompose" => match scope_key(params) {
            Ok(scope) => match registry.resolve(requested).await {
                Ok(row)
                    if registry.composed_preset_for_scope(scope).as_deref() == Some(row.id.as_str())
                        && service == "agentPresets/mount" =>
                {
                    Ok(json!({ "id": row.id }))
                }
                Ok(row) => registry
                    .recompose_external(scope, &row.id)
                    .await
                    .map(|id| json!({ "id": id }))
                    .map_err(|error| error.to_string()),
                Err(error) => Err(error.to_string()),
            },
            Err(error) => Err(error),
        },
        "agentPresets/composeFrom" => {
            let child = scope_key(params);
            let parent = params
                .get("parentScopeKey")
                .and_then(|key| key.as_u64().or_else(|| key.as_str()?.parse().ok()))
                .ok_or_else(|| "agentPresets: missing parent scope key".to_owned());
            match (child, parent) {
                // A native agent joined its preset when it was created; joining
                // it to the parent's revision replaces that binding.
                (Ok(child), Ok(parent)) if registry.generation_key_for_scope(child).is_some() => registry
                    .rejoin_from_external(child, parent)
                    .await
                    .map(|id| json!(id))
                    .map_err(|error| error.to_string()),
                (Ok(child), Ok(parent)) => {
                    registry.compose_from_external(child, parent).map(|id| json!(id)).map_err(|error| error.to_string())
                }
                (Err(error), _) | (_, Err(error)) => Err(error),
            }
        }
        "agentPresets/acquireScope" => registry
            .acquire_scope(requested)
            .await
            .map(|lease| {
                let lease_id = NEXT_LEASE.fetch_add(1, Ordering::Relaxed);
                let key = lease.generation_key();
                let id = lease.id().to_owned();
                LEASES.lock().expect("preset leases poisoned").get_or_insert_with(HashMap::new).insert(lease_id, lease);
                json!({ "lease": lease_id, "key": key.to_string(), "id": id })
            })
            .map_err(|error| error.to_string()),
        "agentPresets/updateRow" => {
            let row = params.get("row").and_then(Value::as_str);
            let options = params.get("options").and_then(Value::as_object);
            match (requested, row, options) {
                (Some(id), Some(row), Some(options)) => registry
                    .update_row(id, row, options)
                    .await
                    .map(|()| Value::Null)
                    .map_err(|error| error.to_string()),
                _ => Err("agentPresets: a row change names the preset, the row and its options".to_owned()),
            }
        }
        "agentPresets/releaseScope" => {
            let lease = params.get("lease").and_then(Value::as_u64).and_then(|id| {
                LEASES.lock().expect("preset leases poisoned").get_or_insert_with(HashMap::new).remove(&id)
            });
            if let Some(lease) = lease {
                lease.close().await;
            }
            Ok(Value::Null)
        }
        "agentPresets/inventory" => {
            let rows = registry.roster().await;
            Ok(Value::Array(
                rows.iter()
                    .map(|row| {
                        let mut value = preset_value(row);
                        value.as_object_mut().expect("a preset").remove("order");
                        value["isDefault"] = json!(row.is_default);
                        value["rows"] = json!(registry.composition_rows(&row.id));
                        value
                    })
                    .collect(),
            ))
        }
        "agentPresets/read" => match requested {
            Some(id) => registry
                .remote_read(id)
                .map(|document| {
                    json!({
                        "agentPreset": document.agent_preset,
                        "name": document.name,
                        "description": document.description,
                        "content": document.content,
                    })
                })
                .map_err(|error| error.to_string()),
            None => Err("agentPresets.read: missing preset id".to_owned()),
        },
        other => Err(format!("{other} is not a host call")),
    };
    Some(outcome)
}

/// The worker that held every scope lease is gone: release them.
pub(super) fn release_all() {
    let leases = LEASES.lock().expect("preset leases poisoned").take();
    if let Some(leases) = leases {
        dsh_prelude::tokio::spawn(async move {
            for lease in leases.into_values() {
                lease.close().await;
            }
        });
    }
}
