//! Cordis Include YAML and ordered entry overlays.

use dsh_cordis::js_bridge::{
    contains_js_expr, is_js_expr, parse_entry_yaml, stringify_entry_yaml, validate_entry_options,
};
use dsh_prelude::{
    anyhow::{Context, Result, bail, ensure},
    serde_json::Value,
    uuid::Uuid,
};
use std::{collections::HashMap, fs, io, path::Path};
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryOwner {
    File,
    Patch(usize),
    Insert(usize),
    GroupConfig(usize),
}

pub struct ComposedEntries {
    pub entries: Vec<Value>,
    owners: HashMap<String, EntryOwner>,
    overrides: HashMap<(String, String), EntryOwner>,
}

impl ComposedEntries {
    pub fn entry_owner(&self, id: &str) -> EntryOwner {
        self.owners.get(id).copied().unwrap_or(EntryOwner::File)
    }

    pub fn key_owner(&self, id: &str, key: &str) -> EntryOwner {
        self.overrides
            .get(&(id.into(), key.into()))
            .copied()
            .unwrap_or_else(|| self.entry_owner(id))
    }

    pub fn yaml(&self) -> String {
        stringify_entry_yaml(&Value::Array(self.entries.clone()))
    }
}

pub fn read_patch(path: &Path, optional: bool) -> Result<Vec<Value>> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if optional && error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(error).with_context(|| format!("read patches {}", path.display()));
        }
    };
    parse_patch(&content, path)
}

pub fn parse_patch(content: &str, path: &Path) -> Result<Vec<Value>> {
    let Some(Value::Array(mut patches)) =
        parse_entry_yaml(content).with_context(|| format!("parse patches {}", path.display()))?
    else {
        bail!(
            "{} must be a top-level YAML array of loader patch entries",
            path.display()
        );
    };
    for (index, patch) in patches.iter_mut().enumerate() {
        validate_patch(patch)
            .with_context(|| format!("patch {} in {}", index + 1, path.display()))?;
        if let Some(rows) = patch.get_mut("insert").and_then(Value::as_array_mut) {
            anchor_rows(rows, path)?;
        }
    }
    Ok(patches)
}

fn validate_patch(patch: &Value) -> Result<()> {
    let Some(map) = patch.as_object().filter(|_| is_js_expr(patch).is_none()) else {
        bail!("must be a mapping");
    };
    for (key, value) in map {
        match key.as_str() {
            "config" => {}
            "disabled" => ensure!(
                value.is_null() || value.is_boolean() || is_js_expr(value).is_some(),
                "disabled must be a boolean or !!js"
            ),
            "insert" if value.is_null() => {}
            "insert" => {
                let Some(rows) = value.as_array() else {
                    bail!("insert must be an array");
                };
                validate_rows(rows)?;
            }
            _ => ensure!(!contains_js_expr(value), "!!js is forbidden in {key}"),
        }
    }
    Ok(())
}

pub fn validate_rows(rows: &[Value]) -> Result<()> {
    for (index, row) in rows.iter().enumerate() {
        let issues = validate_entry_options(row, true);
        if let Some(issue) = issues.first() {
            bail!(
                "entry {} {}: {}",
                index + 1,
                issue.path.join("."),
                issue.message
            );
        }
    }
    Ok(())
}

fn anchor_rows(rows: &mut [Value], file: &Path) -> Result<()> {
    for row in rows {
        if let Some(name) = row["name"].as_str() {
            let path = Path::new(name);
            if name.starts_with("./") || name.starts_with("../") || path.is_absolute() {
                let path = file.parent().unwrap_or(Path::new("")).join(path);
                let path = std::path::absolute(path)?;
                let url = Url::from_file_path(&path).map_err(|()| {
                    dsh_prelude::anyhow::anyhow!("invalid plugin path {}", path.display())
                })?;
                row["name"] = url.to_string().into();
            }
        }
        if let Some(children) = children_mut(row) {
            anchor_rows(children, file)?;
        }
    }
    Ok(())
}

fn children_mut(row: &mut Value) -> Option<&mut Vec<Value>> {
    if row["group"] != true {
        return None;
    }
    row.get_mut("config")?.as_array_mut()
}

fn set_ids(rows: &mut [Value], owner: EntryOwner, composed: &mut ComposedEntries) {
    for row in rows {
        let id = if let Some(id) = id_field(row) {
            id.to_owned()
        } else {
            let id = loop {
                let id = Uuid::new_v4().simple().to_string()[..8].to_owned();
                if !composed.owners.contains_key(&id) {
                    break id;
                }
            };
            row["id"] = id.clone().into();
            id
        };
        composed.overrides.retain(|(entry, _), _| entry != &id);
        composed.owners.insert(id, owner);
        if let Some(children) = children_mut(row) {
            set_ids(children, owner, composed);
        }
    }
}

fn remove_owners(rows: &[Value], composed: &mut ComposedEntries) {
    for row in rows {
        if let Some(id) = id_field(row) {
            composed.owners.remove(id);
            composed.overrides.retain(|(entry, _), _| entry != id);
        }
        if row["group"] == true
            && let Some(children) = row["config"].as_array()
        {
            remove_owners(children, composed);
        }
    }
}

fn id_field(value: &Value) -> Option<&str> {
    value["id"].as_str().filter(|id| !id.is_empty())
}

fn find_mut<'a>(rows: &'a mut [Value], id: &str) -> Option<&'a mut Value> {
    for row in rows.iter_mut().rev() {
        if row["group"] == true
            && let Some(config) = row.get("config").and_then(Value::as_array)
            && contains_id(config, id)
        {
            return find_mut(children_mut(row).expect("checked group config"), id);
        }
        if id_field(row) == Some(id) {
            return Some(row);
        }
    }
    None
}

fn contains_id(rows: &[Value], id: &str) -> bool {
    rows.iter().any(|row| {
        id_field(row) == Some(id)
            || (row["group"] == true
                && row["config"]
                    .as_array()
                    .is_some_and(|rows| contains_id(rows, id)))
    })
}

/// Replace whole keys and append inserted rows in layer order. A missing target or
/// name assertion mismatch is reported with its flattened patch index.
pub fn compose(
    mut entries: Vec<Value>,
    patches: impl IntoIterator<Item = Value>,
    mut warn: impl FnMut(usize, String),
) -> Result<ComposedEntries> {
    validate_rows(&entries)?;
    let mut composed = ComposedEntries {
        entries: Vec::new(),
        owners: HashMap::new(),
        overrides: HashMap::new(),
    };
    set_ids(&mut entries, EntryOwner::File, &mut composed);
    for (index, patch) in patches.into_iter().enumerate() {
        validate_patch(&patch).with_context(|| format!("patch {}", index + 1))?;
        let id = id_field(&patch);
        let target = id.and_then(|id| find_mut(&mut entries, id));
        if let Some(Value::Array(mut inserted)) = patch.get("insert").cloned() {
            let destination = match target {
                Some(row) if row["group"] == true => {
                    if !row["config"].is_array() {
                        row["config"] = Value::Array(Vec::new());
                    }
                    children_mut(row).expect("group config is set")
                }
                Some(_) => {
                    warn(
                        index,
                        format!("patch insert: entry {:?} is not a group", id.unwrap()),
                    );
                    continue;
                }
                None if let Some(id) = id => {
                    warn(index, format!("patch insert: entry {id:?} not found"));
                    continue;
                }
                None => &mut entries,
            };
            set_ids(&mut inserted, EntryOwner::Insert(index), &mut composed);
            destination.extend(inserted);
            continue;
        }

        let Some(id) = id else {
            warn(index, "patch: id is required for non-insert patches".into());
            continue;
        };
        let Some(target) = target else {
            warn(index, format!("patch: entry {id:?} not found"));
            continue;
        };
        if let Some(name) = patch["name"].as_str().filter(|name| !name.is_empty())
            && target["name"] != name
        {
            warn(
                index,
                format!(
                    "patch: name mismatch for {id:?} (expected {}, got {name:?}), skipping",
                    target["name"]
                ),
            );
            continue;
        }
        let patch = patch.as_object().expect("validated patch");
        if patch.contains_key("config")
            && let Some(old) = children_mut(target)
        {
            remove_owners(old, &mut composed);
        }
        for (key, value) in patch {
            if !matches!(key.as_str(), "id" | "insert" | "name") {
                target[key] = value.clone();
                composed
                    .overrides
                    .insert((id.into(), key.clone()), EntryOwner::Patch(index));
            }
        }
        if patch.contains_key("config")
            && let Some(new) = children_mut(target)
        {
            validate_rows(new)?;
            set_ids(new, EntryOwner::GroupConfig(index), &mut composed);
        }
    }
    validate_rows(&entries)?;
    gate_computer_use(&mut entries);
    composed.entries = entries;
    Ok(composed)
}



/// Rows the `ui-cua` row's `enabled` setting mounts. The original mounts them
/// inside a Loader group gated on the `cuaEnabled` service the `ui-cua` row
/// provides; DSH composes them as plain rows, and each composition of a
/// profile tree applies this gate.
#[cfg(not(windows))]
const COMPUTER_USE_ROWS: &[&str] = &["cua-provider-registry", "cua-macos"];
#[cfg(windows)]
const COMPUTER_USE_ROWS: &[&str] = &["cua-provider-registry", "cua-macos", "cua-windows"];

/// Disable [`COMPUTER_USE_ROWS`] when Computer Use is switched off: the
/// composed `ui-cua` row sets `enabled: false`, or the row itself is disabled.
/// Either way the original's gated group does not mount, so the rows' tools
/// leave the model's list. Any other value, or no `ui-cua` row, leaves the rows
/// as composed.
pub fn gate_computer_use(data: &mut [Value]) {
    fn find<'a>(list: &'a [Value], id: &str) -> Option<&'a Value> {
        list.iter().find_map(|entry| {
            if entry.get("id").and_then(Value::as_str) == Some(id) {
                return Some(entry);
            }
            (entry.get("group") == Some(&Value::Bool(true)))
                .then(|| entry.get("config")?.as_array())
                .flatten()
                .and_then(|children| find(children, id))
        })
    }
    fn disable(list: &mut [Value]) {
        for entry in list {
            if entry.get("id").and_then(Value::as_str).is_some_and(|id| COMPUTER_USE_ROWS.contains(&id)) {
                if let Some(row) = entry.as_object_mut() {
                    row.insert("disabled".to_owned(), Value::Bool(true));
                }
            } else if (entry.get("group") == Some(&Value::Bool(true))) && let Some(children) = entry.get_mut("config").and_then(Value::as_array_mut) {
                disable(children);
            }
        }
    }
    let off = find(data, "ui-cua").is_some_and(|row| {
        row.get("disabled") == Some(&Value::Bool(true))
            || row.get("config").and_then(|config| config.get("enabled")) == Some(&Value::Bool(false))
    });
    if off {
        disable(data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    #[test]
    fn a_profile_that_switches_computer_use_off_composes_its_rows_disabled() {
        let rows = vec![
            json!({"id": "ui-cua", "name": "@deepseek-ai/dsh-cua"}),
            json!({"id": "cua-provider-registry", "name": "@deepseek-ai/dsh-computer-use"}),
            json!({"id": "cua-macos", "name": "@deepseek-ai/dsh-cua-macos"}),
            #[cfg(windows)]
            json!({"id": "cua-windows", "name": "@deepseek-ai/dsh-cua-windows"}),
        ];
        let on = compose(rows.clone(), Vec::new(), |_, _| {}).unwrap();
        assert!(on.entries[1].get("disabled").is_none());
        let off = compose(rows, vec![json!({"id": "ui-cua", "config": {"enabled": false}})], |_, _| {}).unwrap();
        assert_eq!(off.entries[1]["disabled"], json!(true));
        assert_eq!(off.entries[2]["disabled"], json!(true));
        #[cfg(windows)]
        assert_eq!(off.entries[3]["disabled"], json!(true));
        let removed = compose(
            vec![
                json!({"id": "ui-cua", "name": "@deepseek-ai/dsh-cua", "config": {"enabled": true}}),
                json!({"id": "cua-macos", "name": "@deepseek-ai/dsh-cua-macos"}),
            ],
            vec![json!({"id": "ui-cua", "disabled": true})],
            |_, _| {},
        )
        .unwrap();
        assert_eq!(removed.entries[1]["disabled"], json!(true));
    }

    #[test]
    fn overlays_replace_group_config_and_reassign_owners() {
        let start = vec![
            json!({"id":"grp", "name":"group", "group":true, "config":[{"id":"old","name":"a"}]}),
        ];
        let patches = vec![
            json!({"id":"grp", "config":[{"id":"new","name":"b", "config": {"a": 1}}]}),
            json!({"id":"old", "disabled":true}),
            json!({"id":"new", "config":{"b":2}}),
            json!({"id":"grp", "insert":[{"id":"last","name":"c"}]}),
        ];
        let mut warnings = Vec::new();
        let result = compose(start, patches, |i, _| warnings.push(i)).unwrap();
        assert_eq!(warnings, [1]);
        assert_eq!(result.entries[0]["config"][0]["config"], json!({"b":2}));
        assert_eq!(result.entry_owner("new"), EntryOwner::GroupConfig(0));
        assert_eq!(result.entry_owner("last"), EntryOwner::Insert(3));
        assert_eq!(result.key_owner("new", "config"), EntryOwner::Patch(2));
    }
}
