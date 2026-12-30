//! The settings the original's page and plugins know: their forms, their
//! defaults, and which of the saved values are the person's own choices.
use super::*;
use crate::profile_settings::{PROFILE_DEFAULT_MODEL_EDITOR, ProfileDefaultModelEditor};
use dsh_core_agent_default_model::units::u041a::{
    AgentDefaultModelConfig, ModelSelection as DefaultModelSelection,
};
use dsh_boot_app_boot::units::u093a::{PERSONA_TEXTS_SERVICE, PersonaTexts, team::TeamRuntime};
use dsh_boot_plugin_manager::units::u094b::manager::PLUGIN_MANAGER_SERVICE_KEY;
use dsh_vendor_loader::units::u101b::activation::LoaderService;
use std::sync::LazyLock;

/// What the original answers in a new home. The model providers and the MCP
/// servers are not here: the profile describes their forms itself.
static FORMS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("original_settings.json")).expect("recorded settings forms")
});

const ANALYTICS: &str = "product-analytics";
const COMPUTER_USE: &str = "ui-cua";
const DEFAULT_MODEL: &str = "agent-default-model";
pub(super) const PRESETS: &str = "agent-preset-registry";
pub(super) const SYSTEM_PROMPT: &str = "system-prompt";
pub(super) const TEAM: &str = "agent-team";
/// Row of the stop interval, which the original calls `shortcuts`. The row of
/// that name holds the key bindings.
const STOP_SEQUENCE: &str = "shortcuts-sequence";
/// The fields a person set to the very value DSH fills in, by namespace.
const CHOSEN: &str = "settings-chosen";

/// Rows that documents written before DSH served them do not hold.
pub(super) const ADDED: [&str; 11] = [
    PRESETS, "app-cast", "connection", ANALYTICS, STOP_SEQUENCE, SYSTEM_PROMPT,
    TEAM, "ui-account-notifications", "ui-context-menu", COMPUTER_USE, "ui-workspace",
];

/// The row that holds a namespace a page names.
pub(super) fn row_name(ns: &str) -> &str {
    if ns == SHORTCUTS_SETTINGS_NAMESPACE { STOP_SEQUENCE } else { ns }
}

/// The namespace a row is served as; `None` for the store's own rows.
fn served_name(row: &str) -> Option<&str> {
    match row {
        CHOSEN | SHORTCUTS_SETTINGS_NAMESPACE => None,
        STOP_SEQUENCE => Some(SHORTCUTS_SETTINGS_NAMESPACE),
        COMPUTER_USE if !cfg!(target_os = "macos") => None,
        row => Some(row),
    }
}

/// The namespaces whose readers a changed row concerns.
pub(super) fn announced(row: &str) -> Vec<&str> {
    match row {
        // The key bindings have always been announced under this name.
        SHORTCUTS_SETTINGS_NAMESPACE => vec![row],
        "llm" => vec![row, DEFAULT_MODEL],
        row => served_name(row).into_iter().collect(),
    }
}

fn form(row: &str) -> Option<&'static Value> {
    FORMS.get(served_name(row)?)
}

pub(super) fn base(row: &str) -> Option<Value> {
    Some(form(row)?["base"].clone())
}

/// A field of the original's form for `row`.
fn field(row: &str, name: &str) -> Option<&'static Value> {
    let schema = &form(row)?["schema"];
    node(schema, &schema["uid"])["dict"].get(name).map(|id| node(schema, id))
}

/// Whether the original's form of a namespace has this field.
pub(super) fn knows(ns: &str, name: &str) -> bool {
    field(row_name(ns), name).is_some()
}

fn node(schema: &'static Value, id: &Value) -> &'static Value {
    &schema["refs"][id.to_string()]
}

/// Whether the original's form names null as an answer of its own.
fn accepts_null(row: &str, name: &str) -> bool {
    let options = field(row, name).and_then(|field| field["list"].as_array());
    let schema = form(row).map(|form| &form["schema"]);
    options.zip(schema).is_some_and(|(options, schema)| {
        options.iter().map(|id| node(schema, id)).any(|option| option["type"] == "const" && option["value"].is_null())
    })
}

/// The original leaves a field out that is not set. DSH's own rows stay as saved.
pub(super) fn set_fields(row: &str, value: &Value) -> Value {
    fn clean(value: &Value) -> Value {
        match value {
            Value::Object(fields) => fields
                .iter()
                .filter(|(_, value)| !value.is_null())
                .map(|(name, value)| (name.clone(), clean(value)))
                .collect(),
            value => value.clone(),
        }
    }
    let Some(fields) = value.as_object() else { return json!({}) };
    if form(row).is_none() {
        return value.clone();
    }
    fields
        .iter()
        .filter(|(name, value)| !value.is_null() || accepts_null(row, name))
        .map(|(name, value)| (name.clone(), clean(value)))
        .collect()
}

/// DSH reports no usage, whatever the profile or the person says.
pub(super) fn pin(row: &str, layer: &mut Value) {
    if row == ANALYTICS {
        layer["enabled"] = json!(false);
    }
}

pub(super) fn chosen(rows: &Value, row: &str) -> BTreeSet<String> {
    let names = rows[CHOSEN]["value"][row].as_array().into_iter().flatten();
    names.filter_map(Value::as_str).map(str::to_owned).collect()
}

pub(super) fn remember_chosen(rows: &mut Value, row: &str, names: &BTreeSet<String>) {
    if !rows[CHOSEN]["value"].is_object() {
        rows[CHOSEN] = json!({"value": {}, "revision": 0});
    }
    let all = rows[CHOSEN]["value"].as_object_mut().expect("chosen fields object");
    if names.is_empty() { all.remove(row); } else { all.insert(row.to_owned(), json!(names)); }
}

/// One namespace as the original describes it.
pub(super) struct Layers {
    pub value: Value,
    pub base: Value,
    pub user: Value,
}

/// The effective value of a row, its defaults and the person's own choices.
/// Every reader of a namespace's `value` gets it from here.
pub(super) fn layers(rows: &Value, profile: &Value, row: &str) -> Layers {
    let filled = settings_namespace_base(row);
    let chosen = chosen(rows, row);
    let saved = rows[row]["value"].as_object().into_iter().flatten();
    let user: Value = saved
        .filter(|(name, value)| chosen.contains(*name) || filled.get(name.as_str()) != Some(*value))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let user = set_fields(row, &user);
    let (value, base) = settings_layers(row, profile, &user);
    Layers { value, base, user }
}

/// Service key of the [`ProfileRows`] of the running profile.
pub const PROFILE_ROWS: &str = "settings.profileRows";

/// What the composed profile sets in the rows a person can edit, noted before
/// their own choices are merged in. A plugin's patch can change such a row: the
/// settings then name its choice as the default, as the original does.
#[derive(Debug, Default)]
pub struct ProfileRows(SyncMutex<BTreeMap<String, Value>>);

impl ProfileRows {
    /// Note a composition, replacing the last one.
    pub fn note(&self, entries: &[Value]) {
        let mut rows = BTreeMap::new();
        collect(entries, &mut rows);
        *self.0.lock().expect("profile rows poisoned") = rows;
    }
}

fn collect(entries: &[Value], rows: &mut BTreeMap<String, Value>) {
    for entry in entries {
        let config = &entry["config"];
        if let Some(children) = config.as_array() {
            collect(children, rows);
        }
        let (Some(id), Some(config)) = (entry["id"].as_str(), config.as_object()) else { continue };
        // The other rows say themselves what an edit starts from.
        let edited = plugin_row_defaults(id).is_some() || id == "permission";
        if !edited || forge_settings::ROWS.contains(&id) || reset_row(id).is_some() {
            continue;
        }
        // An expression is no value a form can show.
        let fields: Value = config
            .iter()
            .filter(|(name, value)| field(id, name).is_some() && validate(id, &json!({}), &json!({(*name): value})).is_ok())
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        rows.insert(id.to_owned(), fields);
    }
}

/// What the running profile sets in a row; `Null` before it has started.
pub(super) fn profile_row(services: &SyncMutex<Option<dsh_cordis::WeakServices>>, row: &str) -> Value {
    let services = services.lock().expect("subagent services poisoned").clone();
    let rows = services.and_then(|services| services.get::<ProfileRows>(PROFILE_ROWS));
    rows.and_then(|rows| rows.0.lock().expect("profile rows poisoned").get(row).cloned()).unwrap_or_default()
}

/// The fields of a profile row's configuration that its form can edit.
pub(super) fn project(row: &str, config: &Value) -> Value {
    if !ADDED.contains(&row) {
        return config.clone();
    }
    let fields = config.as_object().into_iter().flatten();
    fields
        // The switch lives in the profile itself; see `computer_use`.
        .filter(|(name, _)| row != COMPUTER_USE || *name != "enabled")
        .filter(|(name, value)| field(row, name).is_some() && validate(row, &json!({}), &json!({(*name): value})).is_ok())
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// What a row the running profile takes from the document starts from once a
/// person has edited it, whatever the profile patch says: a reset stays reset.
pub(super) fn reset_row(row: &str) -> Option<Value> {
    match row {
        PRESETS => Some(json!({"selectedDefault": null})),
        SYSTEM_PROMPT => base(row),
        _ => None,
    }
}

/// Refuse a changed field that the original's form refuses. Fields it does not
/// know are DSH's own.
pub(super) fn validate(row: &str, before: &Value, next: &Value) -> Result<(), String> {
    let Some(schema) = form(row).map(|form| &form["schema"]) else { return Ok(()) };
    for (name, value) in next.as_object().into_iter().flatten() {
        if before.get(name) != Some(value) && let Some(field) = field(row, name) {
            check(schema, field, value, &format!("{}.{name}", served_name(row).unwrap_or(row)))?;
        }
    }
    Ok(())
}

fn check(schema: &'static Value, node_: &'static Value, value: &Value, at: &str) -> Result<(), String> {
    let meta = &node_["meta"];
    if value.is_null() && meta["required"] != true || meta["loose"] == true {
        return Ok(());
    }
    let within = |size: f64| {
        meta["min"].as_f64().is_none_or(|min| size >= min) && meta["max"].as_f64().is_none_or(|max| size <= max)
    };
    let valid = match node_["type"].as_str().unwrap_or_default() {
        "boolean" => value.is_boolean(),
        "const" => *value == node_["value"],
        "number" => value.as_f64().is_some_and(|number| {
            let step = meta["step"].as_f64();
            within(number) && step.is_none_or(|step| (number / step).fract() == 0.0)
        }),
        "string" => value.as_str().is_some_and(|text| {
            let pattern = meta["pattern"]["source"].as_str();
            within(text.encode_utf16().count() as f64)
                && pattern.is_none_or(|pattern| regex::Regex::new(pattern).is_ok_and(|pattern| pattern.is_match(text)))
        }),
        "union" => node_["list"].as_array().into_iter().flatten()
            .any(|option| check(schema, node(schema, option), value, at).is_ok()),
        "array" => {
            for (index, item) in value.as_array().into_iter().flatten().enumerate() {
                check(schema, node(schema, &node_["inner"]), item, &format!("{at}.{index}"))?;
            }
            value.is_array()
        }
        "object" if value.is_object() => {
            for (name, id) in node_["dict"].as_object().into_iter().flatten() {
                check(schema, node(schema, id), &value[name], &format!("{at}.{name}"))?;
            }
            true
        }
        "object" => false,
        _ => true,
    };
    if valid { Ok(()) } else { Err(format!("{at} does not accept {value}")) }
}

/// One edit of a settings section, as the page and plugins send it.
pub(super) enum SettingsEdit {
    Update(Value),
    Replace(Value),
    Mutate(Value),
}

impl SettingsEdit {
    /// Change `section`, whose untouched fields read as `filled`, and keep
    /// `chosen` as the names of the fields the person has set.
    pub(super) fn apply(
        self,
        section: &mut Value,
        filled: &Value,
        chosen: &mut BTreeSet<String>,
    ) -> Result<(), RemoteFailure> {
        let names = |value: &Value| value.as_object().into_iter().flatten().map(|(name, _)| name.clone()).collect::<Vec<_>>();
        match self {
            Self::Update(patch) => {
                if !patch.is_object() {
                    return Err(bad_request("settings patch must be an object"));
                }
                chosen.extend(names(&patch));
                merge_json(section, patch);
            }
            Self::Replace(replacement) => {
                if !replacement.is_object() {
                    return Err(bad_request("settings section must be an object"));
                }
                // Oracle `replace` resets live form fields onto the inherited
                // entry config rather than erasing that ordinary configuration.
                *chosen = names(&replacement).into_iter().collect();
                *section = filled.clone();
                merge_json(section, replacement);
            }
            Self::Mutate(ops) => {
                let Some(ops) = ops.as_array() else {
                    return Err(bad_request("settings ops must be an array"));
                };
                // Apply the batch to one detached section and commit it only after
                // every operation succeeds, matching the oracle's in-memory reduce
                // before the provider write. The input document is already bounded
                // by the unary body and settings-document byte limits; no cache or
                // intermediate outlives this call.
                let mut next = section.clone();
                for op in ops {
                    next = apply_settings_path_op(&next, &oracle_effective_settings_op(&next, filled, op))?;
                    match settings_path_segments(op)?.as_slice() {
                        [] => *chosen = names(&next).into_iter().collect(),
                        [name] if op["op"] == "unset" => _ = chosen.remove(*name),
                        [name, ..] => _ = chosen.insert((*name).to_owned()),
                    }
                }
                *section = next;
            }
        }
        Ok(())
    }

    /// The model selection this edit leaves, or `None` for the default one.
    fn model(self, user: &Value, base: &Value) -> Result<Option<DefaultModelSelection>, RemoteFailure> {
        let mut next = if user.is_object() { user.clone() } else { json!({}) };
        self.apply(&mut next, &json!({}), &mut BTreeSet::new())?;
        validate(DEFAULT_MODEL, &json!({}), &next).map_err(bad_request)?;
        let text = |layer: &Value, name: &str| layer[name].as_str().map(str::to_owned);
        if ["provider", "model", "reasoningEffort"].iter().all(|name| next[*name].is_null()) {
            return Ok(None);
        }
        let name = |name: &str| {
            text(&next, name).or_else(|| text(base, name)).filter(|text| !text.trim().is_empty())
                .ok_or_else(|| bad_request(format!("{DEFAULT_MODEL}.{name} must not be empty")))
        };
        Ok(Some(DefaultModelSelection {
            provider: name("provider")?,
            model: name("model")?,
            reasoning_effort: text(&next, "reasoningEffort"),
        }))
    }
}

/// Whether the tools of Computer Use are on; `Some(None)` for a profile without
/// them. The switch is the profile's: DSH's own page and the profile patch turn
/// it as well.
fn computer_use(services: &SyncMutex<Option<dsh_cordis::WeakServices>>) -> Option<Option<bool>> {
    let services = services.lock().expect("subagent services poisoned").clone()?;
    let entries = services.get::<LoaderService>("loader")?.entries();
    let off = |id: &str| entries.iter().any(|row| row.patch_id == id && row.disabled);
    let row = entries.iter().find(|row| row.patch_id == COMPUTER_USE);
    // A profile that sets `enabled: false` keeps the row and disables these tools.
    Some(row.map(|row| !row.disabled && !off("cua-provider-registry")))
}

/// Note that Computer Use was switched elsewhere. Returns the row's change.
pub(super) fn follow_computer_use(
    state: &SyncMutex<Value>,
    services: &SyncMutex<Option<dsh_cordis::WeakServices>>,
) -> Option<(String, u64)> {
    let on = computer_use(services)??;
    let mut rows = state.lock().expect("settings state poisoned");
    let row = rows.get_mut(COMPUTER_USE)?;
    let noted = row["value"]["enabled"].as_bool().unwrap_or(true);
    if noted == on {
        return None;
    }
    let revision = advanced_revision(row["revision"].as_u64().unwrap_or(0));
    let value = row["value"].as_object_mut()?;
    if on { value.remove("enabled"); } else { value.insert("enabled".into(), json!(false)); }
    row["revision"] = json!(revision);
    Some((COMPUTER_USE.into(), revision))
}

fn unknown_namespace(ns: &str) -> RemoteFailure {
    RemoteFailure::with_details(
        "settings/rejected",
        format!("No configurable plugin entry \"{ns}\""),
        json!({"ns": ns}).as_object().expect("details object").clone(),
    )
}

impl SettingsBackend {
    /// What the composed profile sets in a row.
    pub(super) fn profile_row(&self, row: &str) -> Value {
        profile_row(&self.subagent_services, row)
    }

    /// Every namespace a page or a plugin may know, in the original's names.
    pub(super) fn served(&self) -> Vec<settings_controller::SettingsDescriptor> {
        let rows = self.state.lock().expect("settings state poisoned").clone();
        let available = forge_settings::available(self);
        let computer_use = computer_use(&self.subagent_services);
        let mut forms = Vec::new();
        for (row, saved) in rows.as_object().into_iter().flatten() {
            let Some(ns) = served_name(row) else { continue };
            if forge_settings::ROWS.contains(&ns) && !available.contains(&ns) {
                continue;
            }
            let mut layers = layers(&rows, &self.profile_row(row), row);
            if ns == COMPUTER_USE && let Some(switch) = &computer_use {
                let Some(on) = switch else { continue };
                if layers.value["enabled"] != *on {
                    layers.value["enabled"] = json!(on);
                    layers.user["enabled"] = json!(on);
                }
            }
            forms.push(describe(ns, layers, saved["revision"].as_u64().unwrap_or(0)));
        }
        match self.default_model(&rows) {
            Ok((layers, revision)) => forms.push(describe(DEFAULT_MODEL, layers, revision)),
            Err(error) => tracing::warn!("the default model cannot be described: {error:#}"),
        }
        forms.sort_by(|left, right| left.ns.cmp(&right.ns));
        forms
    }

    /// The default model. A profile with its own editor keeps it there; else it
    /// is the choice the model picker saves in `llm`, and shares its revision.
    fn default_model(&self, rows: &Value) -> dsh_prelude::anyhow::Result<(Layers, u64)> {
        if let Some(editor) = self.profile_service::<ProfileDefaultModelEditor>(PROFILE_DEFAULT_MODEL_EDITOR) {
            let (base, user, revision) = editor.layers()?;
            return Ok((Layers { value: serde_json::to_value(editor.current())?, base, user }, revision));
        }
        let base = self.profile_service::<AgentDefaultModelConfig>("agentDefaultModel")
            .and_then(|profile| serde_json::to_value(profile.current_selection()).ok())
            .or_else(|| base(DEFAULT_MODEL))
            .unwrap_or_default();
        let saved = serde_json::from_value::<DefaultModelSelection>(rows["llm"]["value"]["defaultModel"].clone());
        let user = saved.map_or_else(|_| json!({}), |saved| json!(saved));
        let value = if user == json!({}) { base.clone() } else { user.clone() };
        Ok((Layers { value, base, user }, rows["llm"]["revision"].as_u64().unwrap_or(0)))
    }

    /// An edit from a page or a plugin.
    pub(super) async fn edit_served(
        &self,
        ns: &str,
        edit: SettingsEdit,
        expected: Option<u64>,
    ) -> Result<(), RemoteFailure> {
        match ns {
            DEFAULT_MODEL => self.edit_default_model(edit, expected).await,
            COMPUTER_USE if served_name(ns).is_some() => self.edit_computer_use(edit, expected).await,
            PRESETS => {
                let registry = self.presets();
                self.commit(ns.into(), expected, |section, chosen| {
                    edit.apply(section, &json!({}), chosen)?;
                    let Some(id) = section["selectedDefault"].as_str() else { return Ok(()) };
                    match registry.map(|registry| registry.remote_read_result(id)) {
                        Some(Err(error)) => Err(bad_request(error.message)),
                        _ => Ok(()),
                    }
                }).await.map(|_| ())
            }
            STOP_SEQUENCE => Err(unknown_namespace(ns)),
            _ if served_name(row_name(ns)).is_none() => Err(unknown_namespace(ns)),
            _ => self.edit(row_name(ns).into(), edit, expected).await.map(|_| ()),
        }
    }

    async fn edit_default_model(&self, edit: SettingsEdit, expected: Option<u64>) -> Result<(), RemoteFailure> {
        let failed = |error: dsh_prelude::anyhow::Error| RemoteFailure::new("settings/rejected", format!("{error:#}"));
        let rows = self.state.lock().expect("settings state poisoned").clone();
        let (layers, revision) = self.default_model(&rows).map_err(failed)?;
        let Some(editor) = self.profile_service::<ProfileDefaultModelEditor>(PROFILE_DEFAULT_MODEL_EDITOR) else {
            return self.commit("llm".into(), expected, |llm, _| {
                match edit.model(&llm["defaultModel"], &layers.base)? {
                    Some(model) => llm["defaultModel"] = json!(model),
                    None => _ = llm.as_object_mut().and_then(|llm| llm.remove("defaultModel")),
                }
                Ok(())
            }).await.map(|_| ());
        };
        if let Some(expected) = expected.filter(|expected| *expected != revision) {
            return Err(settings_conflict(DEFAULT_MODEL, expected, revision));
        }
        match edit.model(&layers.user, &layers.base)? {
            Some(model) => editor.save(&model).await.map_err(failed)?,
            None => editor.reset().await.map_err(failed)?,
        }
        let (_, revision) = self.default_model(&rows).map_err(failed)?;
        self.changes.send_replace(());
        publish_settings_changes(&self.events, vec![(DEFAULT_MODEL.into(), revision)]);
        Ok(())
    }

    /// Computer Use is switched in the profile, as DSH's own page does it. The
    /// other fields say how the original's page shows it and are only kept.
    async fn edit_computer_use(&self, edit: SettingsEdit, expected: Option<u64>) -> Result<(), RemoteFailure> {
        let Some(switch) = computer_use(&self.subagent_services) else {
            return self.edit(COMPUTER_USE.into(), edit, expected).await.map(|_| ());
        };
        let on = switch.ok_or_else(|| unknown_namespace(COMPUTER_USE))?;
        let (mut next, revision) = {
            let rows = self.state.lock().expect("settings state poisoned");
            (rows[COMPUTER_USE]["value"].clone(), rows[COMPUTER_USE]["revision"].as_u64().unwrap_or(0))
        };
        if let Some(expected) = expected.filter(|expected| *expected != revision) {
            return Err(settings_conflict(COMPUTER_USE, expected, revision));
        }
        edit.apply(&mut next, &json!({}), &mut BTreeSet::new())?;
        validate(COMPUTER_USE, &json!({}), &next).map_err(bad_request)?;
        let wanted = next["enabled"].as_bool().unwrap_or(true);
        if wanted != on {
            let manager = self.profile_service::<PluginManager>(PLUGIN_MANAGER_SERVICE_KEY)
                .ok_or_else(|| bad_request("this profile cannot switch Computer Use"))?;
            // The manager lists the row under another id than the loader.
            let listed = manager.list_plugins().map_err(bad_request)?;
            let entry = listed.iter().find(|plugin| plugin.patch_id.as_deref() == Some(COMPUTER_USE))
                .ok_or_else(|| bad_request("this profile cannot switch Computer Use"))?;
            let result = manager.set_plugin_enabled(&entry.entry_id, wanted).await.map_err(bad_request)?;
            if computer_use(&self.subagent_services).flatten() != Some(wanted) {
                let reason = result.error.map(|error| error.diagnostic.unwrap_or_else(|| format!("{:?}", error.code)));
                let reason = reason.unwrap_or_else(|| format!("{:?}", result.application));
                return Err(bad_request(format!("Computer Use was not switched: {reason}")));
            }
        }
        // The revision was checked; noting the switch may have moved it since.
        self.commit(COMPUTER_USE.into(), None, |section, _| {
            *section = next;
            Ok(())
        }).await.map(|_| ())
    }

    fn presets(&self) -> Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>> {
        self.profile_service(dsh_preset_agent_preset_registry::units::u103b::SERVICE)
    }

    /// Give the running profile what a saved row says.
    pub(super) fn apply_row(&self, row: &str, before: &Value, after: &Value) {
        match row {
            PRESETS => {
                if let Some(registry) = self.presets() {
                    registry.set_default(after["selectedDefault"].as_str().map(str::to_owned));
                }
            }
            TEAM => {
                if let Some(team) = self.profile_service::<TeamRuntime>("agentTeams") {
                    let (value, _) = settings_layers(row, &self.profile_row(row), after);
                    team.set_default_enabled(value["defaultEnabled"] == true);
                }
            }
            SYSTEM_PROMPT => {
                let (before, _) = settings_layers(row, &Value::Null, before);
                let (after, _) = settings_layers(row, &Value::Null, after);
                if let Some(persona) = self.profile_service::<PersonaTexts>(PERSONA_TEXTS_SERVICE) {
                    persona.apply(&before, &after);
                }
            }
            _ => {}
        }
    }
}

fn describe(ns: &str, layers: Layers, revision: u64) -> settings_controller::SettingsDescriptor {
    let Layers { mut value, mut base, mut user } = layers;
    let secrets = redact_settings(ns, &mut value);
    redact_settings(ns, &mut base);
    redact_settings(ns, &mut user);
    let form = FORMS.get(ns);
    settings_controller::SettingsDescriptor {
        ns: ns.to_owned(),
        // DSH's own rows have their places in its window; a page must not draw them.
        auto_generate: form.is_some_and(|form| form["autoGenerate"] == true),
        schema: form.map_or_else(|| forge_settings::schema(ns), |form| form["schema"].clone()),
        value,
        base: Some(base),
        user: Some(user),
        revision,
        applies: settings_controller::SettingsApplies::Live,
        secrets: Some(secrets),
    }
}

#[cfg(test)]
mod tests {
    use super::super::settings_controller::{SettingsDescriptor, SettingsFormsPort};
    use super::super::{Duration, SettingsBackend, Value, json};
    use std::path::Path;

    /// The original's answers in a new home: the keys of every namespace's
    /// base, and the settings each part of its page starts with.
    fn recorded() -> Value {
        serde_json::from_str(include_str!("original_settings_recorded.json")).unwrap()
    }

    fn form(settings: &SettingsBackend, ns: &str) -> SettingsDescriptor {
        let forms = settings.describe_redacted().unwrap();
        forms.into_iter().find(|form| form.ns == ns).unwrap_or_else(|| panic!("{ns} is not served"))
    }

    fn user(settings: &SettingsBackend, ns: &str) -> Value {
        form(settings, ns).user.unwrap()
    }

    async fn open(root: &Path) -> SettingsBackend {
        SettingsBackend::open(root).await.unwrap()
    }

    /// What a page sends.
    async fn update(settings: &SettingsBackend, ns: &str, patch: Value) {
        let patch = patch.as_object().unwrap().clone();
        SettingsFormsPort::update(settings, ns, patch, None).await.unwrap();
    }

    fn has_null(value: &Value) -> bool {
        match value {
            Value::Null => true,
            Value::Array(items) => items.iter().any(has_null),
            Value::Object(fields) => fields.values().any(has_null),
            _ => false,
        }
    }

    #[tokio::test]
    async fn every_namespace_of_the_original_is_served_with_its_base() {
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        let mut wrong = Vec::new();
        let forms = settings.describe_redacted().unwrap();
        for (ns, keys) in recorded()["baseKeys"].as_object().unwrap() {
            // The model providers and the MCP servers are served by the profile's own forms.
            if ns.starts_with("llm-") || ns == "mcp-manager" {
                continue;
            }
            let base = forms.iter().find(|form| form.ns == *ns).map(|form| form.base.clone().unwrap());
            let served = base.map(|base| {
                let mut keys: Vec<String> = base.as_object().unwrap().keys().cloned().collect();
                keys.sort();
                json!(keys)
            });
            if served.as_ref() != Some(keys) {
                wrong.push(format!("{ns}: {served:?} instead of {keys}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[tokio::test]
    async fn the_parts_of_the_page_get_the_settings_the_original_starts_them_with() {
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        for (ns, config) in recorded()["page"].as_object().unwrap() {
            let served = form(&settings, ns);
            if ns == "product-analytics" {
                assert_eq!(served.value, json!({"enabled": false}), "DSH reports no usage");
            } else {
                assert_eq!(&served.value, config, "{ns}");
            }
            assert_eq!(served.user, Some(json!({})), "{ns}");
        }
        for form in settings.describe_redacted().unwrap() {
            assert!(!has_null(&json!([form.value, form.base, form.user])), "{} holds a null", form.ns);
        }
    }

    #[tokio::test]
    async fn usage_reports_stay_off_whatever_a_page_writes() {
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        update(&settings, "product-analytics", json!({"enabled": true})).await;
        assert_eq!(form(&settings, "product-analytics").value, json!({"enabled": false}));
        assert_eq!(user(&settings, "product-analytics"), json!({"enabled": true}));
    }

    /// A settings file as DSH wrote it before it told the person's own choices
    /// from the values it had filled in.
    #[tokio::test]
    async fn an_older_file_keeps_its_choices_and_leaves_out_what_is_not_set() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("settings.json");
        let saved = json!({
            "ui-chat": {"value": {"transcriptView": null, "collapseTiming": "completion", "foldedReplies": "all",
                "performanceUsage": "compact", "linkOpening": "sidebar"}, "revision": 3},
            "ui-settings-account": {"value": {"version": 1, "step": "done", "purpose": null, "process": null,
                "completion": "skipped", "usage": "compact", "developerTools": false}, "revision": 4},
            "ui-settings-models": {"value": {"credentialOnboarding": null}, "revision": 0},
            "permission": {"value": {"defaultPreset": null}, "revision": 0},
            "session-log-deepseek": {"value": {"enabled": true}, "revision": 0},
            "shortcuts": {"value": {"schemaVersion": 1, "profiles": {}}, "revision": 2},
        });
        std::fs::write(&file, saved.to_string()).unwrap();
        let settings = open(root.path()).await;
        assert_eq!(user(&settings, "ui-chat"), json!({"performanceUsage": "compact"}));
        assert_eq!(form(&settings, "ui-chat").revision, 3);
        assert_eq!(
            form(&settings, "ui-chat").value,
            json!({"collapseTiming": "completion", "foldedReplies": "all", "performanceUsage": "compact", "linkOpening": "sidebar"})
        );
        assert_eq!(user(&settings, "ui-settings-account"), json!({"step": "done", "completion": "skipped"}));
        assert_eq!(form(&settings, "ui-settings-models").value, json!({"credentialOnboarding": true}));
        assert_eq!(form(&settings, "permission").value, json!({}));
        assert_eq!(form(&settings, "shortcuts").value, json!({"stopSequenceMs": 500}));
        // Other readers of the file find every row as it was.
        let kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        for (ns, row) in saved.as_object().unwrap() {
            assert_eq!(&kept[ns], row, "{ns}");
        }
    }

    #[tokio::test]
    async fn only_what_the_person_set_is_theirs() {
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        update(&settings, "ui-chat", json!({"linkOpening": "new-tab"})).await;
        // A choice that equals the default is still a choice.
        update(&settings, "ui-conversation", json!({"busyEnter": "queue"})).await;
        update(&settings, "ui-settings-account", json!({"purpose": null})).await;
        let check = |settings: &SettingsBackend| {
            assert_eq!(user(settings, "ui-chat"), json!({"linkOpening": "new-tab"}));
            assert_eq!(user(settings, "ui-conversation"), json!({"busyEnter": "queue"}));
            assert_eq!(form(settings, "ui-conversation").value["maxConcurrentFileUploads"], 2);
            // The original's schema names null as an answer to this question.
            assert_eq!(user(settings, "ui-settings-account"), json!({"purpose": null}));
            assert_eq!(form(settings, "ui-settings-account").value["purpose"], Value::Null);
        };
        check(&settings);
        // The file is read again every second.
        tokio::time::sleep(Duration::from_millis(1300)).await;
        check(&settings);
        drop(settings);
        let settings = open(root.path()).await;
        check(&settings);
        let unset = serde_json::from_value(json!([{"op": "unset", "path": ["busyEnter"]}])).unwrap();
        SettingsFormsPort::mutate(&settings, "ui-conversation", unset, None).await.unwrap();
        assert_eq!(user(&settings, "ui-conversation"), json!({}));
        // Setting the whole section leaves only what it names; the rest reads as the default.
        let whole = serde_json::from_value(json!([{"op": "set", "path": [], "value": {"performanceUsage": "compact"}}])).unwrap();
        SettingsFormsPort::mutate(&settings, "ui-chat", whole, None).await.unwrap();
        assert_eq!(user(&settings, "ui-chat"), json!({"performanceUsage": "compact"}));
        assert_eq!(form(&settings, "ui-chat").value["performanceUsage"], "compact");
        assert_eq!(form(&settings, "ui-chat").value["linkOpening"], "sidebar");
    }

    #[tokio::test]
    async fn a_written_setting_is_served_and_announced() {
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        let mut changes = settings.changes.subscribe();
        for (ns, patch) in [
            ("app-cast", json!({"reconnectDelayMs": 50})),
            ("connection", json!({"recovery": {"backoffBaseMs": 750}})),
            ("shortcuts", json!({"stopSequenceMs": 900})),
            ("system-prompt", json!({"personaSuffix": "Be brief."})),
            ("ui-account-notifications", json!({"notificationPollIntervalMs": 1000})),
            ("ui-context-menu", json!({"resolutionTimeoutMs": 20})),
            ("ui-cua", json!({"blockPreview": true})),
            ("ui-sidebar-documentpreview", json!({"excel": {"maxCells": 10}})),
            ("ui-workspace", json!({"recentViewLimit": 3})),
        ] {
            let before = form(&settings, ns);
            changes.mark_unchanged();
            update(&settings, ns, patch.clone()).await;
            let after = form(&settings, ns);
            assert_eq!(after.user, Some(patch.clone()), "{ns}");
            assert_eq!(after.base, before.base, "{ns}");
            let mut expected = before.value;
            super::super::merge_json(&mut expected, patch);
            assert_eq!(after.value, expected, "{ns}");
            assert_eq!(after.revision, before.revision + 1, "{ns}");
            assert!(changes.has_changed().unwrap(), "{ns}");
        }
    }

    #[tokio::test]
    async fn a_value_the_original_refuses_is_not_saved() {
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        for (ns, patch) in [
            ("ui-workspace", json!({"recentViewLimit": -1})),
            ("ui-workspace", json!({"recentViewLimit": 1.5})),
            ("ui-chat", json!({"linkOpening": "elsewhere"})),
            ("connection", json!({"recovery": {"followBrowserNetwork": "yes"}})),
            ("shortcuts", json!({"stopSequenceMs": "soon"})),
        ] {
            let before = form(&settings, ns).value;
            let patch = patch.as_object().unwrap().clone();
            let refused = SettingsFormsPort::update(&settings, ns, patch, None).await.unwrap_err().to_string();
            assert!(refused.contains(&format!("{ns}.")), "{refused}");
            assert_eq!(form(&settings, ns).value, before, "{ns}");
        }
    }

    #[tokio::test]
    async fn the_key_bindings_and_the_stop_interval_do_not_overwrite_each_other() {
        use dsh_client_shortcuts::units::u144a::{
            ShortcutBinding, ShortcutDefinition, ShortcutEdit, ShortcutModifier, ShortcutPlatform,
        };
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        let bindings = crate::shortcuts::BrowserShortcutsBackend::new(settings.clone());
        let definition = ShortcutDefinition { id: "shortcuts.open".into(), defaults: Default::default(), fixed: None };
        let first = bindings.get(vec![definition.clone()], ShortcutPlatform::Macos).await;
        update(&settings, "shortcuts", json!({"stopSequenceMs": 700})).await;
        let binding = ShortcutBinding {
            code: "KeyK".into(),
            second_code: None,
            modifiers: vec![ShortcutModifier::Primary, ShortcutModifier::Shift],
        };
        let edit = ShortcutEdit::Set { id: "shortcuts.open".into(), binding: Some(binding) };
        let saved = bindings.edit(edit, first.revision, ShortcutPlatform::Macos).await;
        assert_eq!(form(&settings, "shortcuts").value, json!({"stopSequenceMs": 700}));
        update(&settings, "shortcuts", json!({"stopSequenceMs": 800})).await;
        let read = bindings.get(vec![definition], ShortcutPlatform::Macos).await;
        assert_eq!(read.document, saved.snapshot.document);
        assert_eq!(read.document.profiles["web:macos"]["shortcuts.open"].as_ref().unwrap().code, "KeyK");
        assert_eq!(form(&settings, "shortcuts").value, json!({"stopSequenceMs": 800}));
    }

    #[tokio::test]
    async fn the_default_model_is_one_choice_under_both_names() {
        use crate::command_plane::SettingsDefaultModel;
        const NS: &str = "agent-default-model";
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        let fallback = serde_json::from_value(json!({"provider": "deepseek-official", "model": "deepseek-flash"}));
        let model = SettingsDefaultModel::new(settings.clone(), fallback.unwrap());
        update(&settings, NS, json!({"provider": "local", "model": "small"})).await;
        assert_eq!((model.current_model().provider, model.current_model().model), ("local".into(), "small".into()));
        assert_eq!(user(&settings, NS), json!({"provider": "local", "model": "small"}));
        let revision = form(&settings, NS).revision;
        // The model picker of the app.
        let picked = json!({"defaultModel": {"provider": "local", "model": "large", "reasoningEffort": "high"}});
        settings.update("llm".into(), picked, None).await.unwrap();
        let picked = json!({"provider": "local", "model": "large", "reasoningEffort": "high"});
        assert_eq!(form(&settings, NS).value, picked);
        assert_eq!(form(&settings, NS).revision, revision + 1);
        SettingsFormsPort::replace(&settings, NS, Default::default(), None).await.unwrap();
        assert_eq!(model.current_model().model, "deepseek-flash");
        assert_eq!(user(&settings, NS), json!({}));
        let nameless = json!({"model": ""}).as_object().unwrap().clone();
        assert!(SettingsFormsPort::update(&settings, NS, nameless, None).await.is_err());
    }

    #[tokio::test]
    async fn the_preset_for_new_tasks_reaches_the_running_registry() {
        use dsh_preset_agent_preset_registry::units::u103b::{
            AgentPresetRegistry, Definition, MountedPreset, PresetMounter,
        };
        use dsh_prelude::anyhow::Result;
        use std::sync::Arc;
        const NS: &str = "agent-preset-registry";
        struct NoMount;
        #[dsh_prelude::async_trait]
        impl PresetMounter for NoMount {
            async fn mount(&self, _: &dsh_cordis::Context, _: &Definition) -> Result<Arc<dyn MountedPreset>> {
                dsh_prelude::anyhow::bail!("nothing starts here")
            }
        }
        struct Provide(Arc<AgentPresetRegistry>);
        #[dsh_prelude::async_trait]
        impl dsh_cordis::Plugin for Provide {
            fn name(&self) -> &'static str {
                "test-agent-presets"
            }
            async fn apply(&self, ctx: &dsh_cordis::Context) -> Result<()> {
                Ok(ctx.provide("agentPresets", self.0.clone())?)
            }
        }
        let registry = Arc::new(AgentPresetRegistry::new(Arc::new(NoMount), "standard".into(), None));
        for id in ["standard", "minimal"] {
            registry.declare(Definition {
                id: id.into(), name: None, description: None, order: None, plugins: json!([]),
            });
        }
        let mut runtime = dsh_cordis::Runtime::new();
        runtime.mount(&Provide(registry.clone())).await.unwrap();
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        settings.bind_profile_services(runtime.weak_services());
        update(&settings, NS, json!({"selectedDefault": "minimal"})).await;
        assert_eq!(registry.default_id().as_deref(), Some("minimal"));
        assert_eq!(form(&settings, NS).value, json!({"selectedDefault": "minimal"}));
        let unknown = json!({"selectedDefault": "missing"}).as_object().unwrap().clone();
        assert!(SettingsFormsPort::update(&settings, NS, unknown, None).await.is_err());
        // The next start gives the choice to the row the registry starts from.
        let mut rows = [json!({"id": NS, "name": "@deepseek-ai/dsh-agent-preset-registry", "config": {"default": "standard"}})];
        super::super::apply_saved_plugin_settings(root.path(), &mut rows, &Default::default()).await.unwrap();
        assert_eq!(rows[0]["config"], json!({"default": "standard", "selectedDefault": "minimal"}));
        SettingsFormsPort::replace(&settings, NS, Default::default(), None).await.unwrap();
        assert_eq!(registry.default_id().as_deref(), Some("standard"));
        super::super::apply_saved_plugin_settings(root.path(), &mut rows, &Default::default()).await.unwrap();
        assert_eq!(rows[0]["config"]["selectedDefault"], Value::Null);
    }

    #[tokio::test]
    async fn the_team_default_is_served_and_kept_for_the_next_start() {
        const NS: &str = "agent-team";
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        assert_eq!(form(&settings, NS).value, json!({"defaultEnabled": false}));
        assert_eq!(user(&settings, NS), json!({}));
        let mut rows = [json!({"id": NS, "name": "@deepseek-ai/dsh-agent-team", "config": {"maxTasks": 256}})];
        for enabled in [true, false] {
            update(&settings, NS, json!({"defaultEnabled": enabled})).await;
            assert_eq!(form(&settings, NS).value, json!({"defaultEnabled": enabled}));
            super::super::apply_saved_plugin_settings(root.path(), &mut rows, &Default::default()).await.unwrap();
            assert_eq!(rows[0]["config"], json!({"maxTasks": 256, "defaultEnabled": enabled}));
        }
        let wrong = json!({"defaultEnabled": "yes"}).as_object().unwrap().clone();
        assert!(SettingsFormsPort::update(&settings, NS, wrong, None).await.is_err());
    }

    /// A plugin's profile patch can make it the web search provider.
    #[tokio::test]
    async fn a_row_a_plugin_changed_names_the_plugins_choice_as_the_default() {
        struct Provide(super::Arc<super::ProfileRows>);
        #[dsh_prelude::async_trait]
        impl dsh_cordis::Plugin for Provide {
            fn name(&self) -> &'static str {
                "profile-rows"
            }
            async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
                Ok(ctx.provide(super::PROFILE_ROWS, self.0.clone())?)
            }
        }
        let rows = super::Arc::<super::ProfileRows>::default();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime.mount(&Provide(rows.clone())).await.unwrap();
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        settings.bind_profile_services(runtime.weak_services());
        update(&settings, "web", json!({"fetchProvider": "http"})).await;
        let mut entries = [json!({"id": "tools", "config": [
            {"id": "web", "name": "@deepseek-ai/dsh-web", "config": {
                "searchProvider": "anysearch", "fetchProvider": "anysearch", "unknown": 1,
            }},
            {"id": "subagent", "config": {"maxDepth": {"__jsExpr": "1 + 1"}, "maxActiveSubagents": 3}},
            {"id": "worktree", "config": {"retainOnArchive": true}},
        ]})];
        super::super::apply_saved_plugin_settings(root.path(), &mut entries, &rows).await.unwrap();
        let web = form(&settings, "web");
        assert_eq!(web.base, Some(json!({"searchProvider": "anysearch", "fetchProvider": "anysearch"})));
        assert_eq!(web.user, Some(json!({"fetchProvider": "http"})));
        assert_eq!(web.value, json!({"searchProvider": "anysearch", "fetchProvider": "http"}));
        assert_eq!(form(&settings, "subagent").value, json!({"maxDepth": 1, "maxActiveSubagents": 3}));
        // The plugin is gone after the next composition.
        rows.note(&[]);
        assert_eq!(form(&settings, "web").value, json!({"fetchProvider": "http"}));
    }

    /// The profile patch can already set what DSH did not serve before.
    #[tokio::test]
    async fn an_older_file_takes_over_what_the_profile_already_set() {
        let root = tempfile::tempdir().unwrap();
        let patch = root.path().join("cordis.patch.yml");
        std::fs::write(
            &patch,
            "- id: system-prompt\n  config:\n    personaPrefix: Patched persona.\n    personaSuffix: !!js process.env.SUFFIX\n    includeHarnessIdentity: false\n\
             - id: shortcuts\n  config:\n    stopSequenceMs: 300\n\
             - id: ui-cua\n  config:\n    enabled: false\n    blockPreview: true\n\
             - id: ui-chat\n  config:\n    linkOpening: new-tab\n",
        )
        .unwrap();
        let bindings = json!({"value": {"schemaVersion": 1, "profiles": {}}, "revision": 2});
        let saved = json!({"ui-chat": {"value": {"linkOpening": "sidebar"}, "revision": 1}, "shortcuts": bindings});
        std::fs::write(root.path().join("settings.json"), saved.to_string()).unwrap();
        super::super::seed_settings_from_profile_patch(root.path(), &patch).await.unwrap();
        let settings = open(root.path()).await;
        assert_eq!(user(&settings, "system-prompt"), json!({"personaPrefix": "Patched persona."}));
        assert_eq!(user(&settings, "shortcuts"), json!({"stopSequenceMs": 300}));
        assert_eq!(settings.state.lock().unwrap()["shortcuts"], bindings);
        assert_eq!(user(&settings, "ui-cua"), json!({"blockPreview": true}));
        assert_eq!(form(&settings, "ui-chat").value["linkOpening"], "sidebar");
        // A reset holds at the next start.
        SettingsFormsPort::replace(&settings, "system-prompt", Default::default(), None).await.unwrap();
        super::super::seed_settings_from_profile_patch(root.path(), &patch).await.unwrap();
        let mut rows = [json!({"id": "system-prompt", "config": {"personaPrefix": "Patched persona."}})];
        super::super::apply_saved_plugin_settings(root.path(), &mut rows, &Default::default()).await.unwrap();
        assert_eq!(rows[0]["config"], recorded_base("system-prompt"));
    }

    /// A profile of the original names the models of side tasks in its patch.
    #[tokio::test]
    async fn the_side_task_models_of_a_profile_are_taken_over_until_the_person_chooses() {
        let root = tempfile::tempdir().unwrap();
        let patch = root.path().join("cordis.patch.yml");
        std::fs::write(
            &patch,
            "- id: auxiliary-model-session-title\n  config:\n    model: { provider: p, model: small }\n\
             - id: auxiliary-model-translation\n  config:\n    model: { provider: q, model: other }\n    reasoningEffort: 'off'\n\
             - id: auxiliary-model\n  config:\n    model: 7\n",
        )
        .unwrap();
        let title = "auxiliary-model-session-title";
        let saved = json!({(title): {"value": {}, "revision": 0}, "ui-chat": {"value": {}, "revision": 1}});
        std::fs::write(root.path().join("settings.json"), saved.to_string()).unwrap();
        super::super::seed_settings_from_profile_patch(root.path(), &patch).await.unwrap();
        let settings = open(root.path()).await;
        let value = |ns: &str| settings.state.lock().unwrap()[ns]["value"].clone();
        assert_eq!(value(title), json!({"model": {"provider": "p", "model": "small"}}));
        let translation = json!({"model": {"provider": "q", "model": "other"}, "reasoningEffort": "off"});
        assert_eq!(value("auxiliary-model-translation"), translation);
        assert_eq!(value("auxiliary-model"), json!({}), "a value nothing accepts stays out");
        let chosen = json!({(title): {"value": {}, "revision": 1}});
        std::fs::write(root.path().join("settings.json"), chosen.to_string()).unwrap();
        super::super::seed_settings_from_profile_patch(root.path(), &patch).await.unwrap();
        let settings = open(root.path()).await;
        assert_eq!(settings.state.lock().unwrap()[title]["value"], json!({}), "a reset stays reset");
    }

    fn recorded_base(ns: &str) -> Value {
        super::base(ns).unwrap()
    }

    /// DSH's own page turns Computer Use off in the profile, not here.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn the_computer_use_switch_of_the_profile_is_the_one_served() {
        use dsh_cordis::js_bridge::{DisabledJsBridge, EvalScope};
        use dsh_vendor_loader::units::u101b::{Registry, activate};
        use std::sync::Arc;
        let root = tempfile::tempdir().unwrap();
        let settings = open(root.path()).await;
        assert_eq!(form(&settings, "ui-cua").value["enabled"], true);
        let rows = vec![json!({"id": "ui-cua", "name": "@deepseek-ai/dsh-client-ui-cua", "disabled": true})];
        let bridge = Arc::new(DisabledJsBridge::default());
        let booted = activate(rows, &Registry::default(), bridge, EvalScope::default(), &[]).await.unwrap();
        let mut changes = settings.changes.subscribe();
        changes.mark_unchanged();
        settings.bind_profile_services(booted.runtime.weak_services());
        assert_eq!(form(&settings, "ui-cua").value["enabled"], false);
        assert_eq!(user(&settings, "ui-cua"), json!({"enabled": false}));
        tokio::time::timeout(Duration::from_secs(5), changes.changed()).await.expect("the switch is announced").unwrap();
        assert_eq!(form(&settings, "ui-cua").revision, 1);
        // Nothing can switch it here, so the write must not claim that it did.
        let on = json!({"enabled": true}).as_object().unwrap().clone();
        assert!(SettingsFormsPort::update(&settings, "ui-cua", on, None).await.is_err());
        assert_eq!(form(&settings, "ui-cua").value["enabled"], false);
        update(&settings, "ui-cua", json!({"blockPreview": true})).await;
        assert_eq!(user(&settings, "ui-cua"), json!({"enabled": false, "blockPreview": true}));
        // A profile without the row has no such setting.
        let bare = activate(Vec::new(), &Registry::default(), Arc::new(DisabledJsBridge::default()), EvalScope::default(), &[]).await.unwrap();
        settings.bind_profile_services(bare.runtime.weak_services());
        assert!(settings.describe_redacted().unwrap().iter().all(|form| form.ns != "ui-cua"));
    }

    #[test]
    fn changes_are_announced_under_the_names_a_page_knows() {
        assert_eq!(super::announced("shortcuts-sequence"), ["shortcuts"]);
        assert_eq!(super::announced("llm"), ["llm", "agent-default-model"]);
        assert!(super::announced("settings-chosen").is_empty());
    }
}
