use dsh_ui_prelude::serde::{Serialize, Serializer, ser::SerializeMap};
use dsh_ui_prelude::serde_json::{Map, Value, json};
use std::collections::HashSet;

/// An ordered reasoning-effort record. Unrecognized keys and malformed values stay in the draft.
pub type EffortEntries = Vec<(String, Value)>;

/// A model row retains fields outside the editor. If present, ordered effort entries override
/// the corresponding field in `fields`; integrations must capture object entry order on read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelDraft {
    pub fields: Map<String, Value>,
    pub efforts: Option<EffortEntries>,
}

impl Serialize for ModelDraft {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        struct Ordered<'a>(&'a EffortEntries);
        impl Serialize for Ordered<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut map = serializer.serialize_map(Some(self.0.len()))?;
                for (key, value) in self.0 {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
        let mut out = serializer.serialize_map(None)?;
        for (key, value) in &self.fields {
            if key != "reasoningEfforts" || self.efforts.is_none() {
                out.serialize_entry(key, value)?;
            }
        }
        if let Some(entries) = &self.efforts {
            out.serialize_entry("reasoningEfforts", &Ordered(entries))?;
        }
        out.end()
    }
}

impl ModelDraft {
    pub(crate) fn blank() -> Self {
        let mut model = Self::default();
        model.set("id", Some(json!("")));
        model
    }

    /// The row "Add model" makes. A new DeepSeek model takes pictures; other lists declare nothing.
    pub(crate) fn added(field: InputField) -> Self {
        let mut model = Self::blank();
        if field == InputField::DeepSeek {
            model.set(field.key(), Some(json!(["text", "image"])));
        }
        model
    }

    /// Set or unset a curated field without rewriting the rest of the model.
    pub fn set(&mut self, field: &str, value: Option<Value>) {
        if let Some(value) = value {
            self.fields.insert(field.into(), value);
        } else {
            self.fields.remove(field);
        }
    }

    /// The declared levels, including an explicitly empty or null record.
    pub fn reasoning(&self) -> Option<EffortEntries> {
        self.efforts
            .clone()
            .or_else(|| match self.fields.get("reasoningEfforts") {
                Some(Value::Null) => Some(Vec::new()),
                Some(Value::Object(entries)) => Some(
                    entries
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                ),
                _ => None,
            })
    }

    /// Inherit, or replace the ordered effort record.
    pub fn set_reasoning(&mut self, entries: Option<EffortEntries>) {
        self.fields.remove("reasoningEfforts");
        self.efforts = entries;
    }
}

/// Blank inherits; invalid text produces NaN and is retained in the view until corrected.
pub fn parse_capacity(input: &str) -> Option<f64> {
    let input = super::copy::js_trim(input);
    if input.is_empty() {
        return None;
    }
    let (number, scale) = match input.as_bytes().last() {
        Some(b'k' | b'K') => (&input[..input.len() - 1], 1_000.0),
        Some(b'm' | b'M') => (&input[..input.len() - 1], 1_000_000.0),
        _ => (input, 1.0),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    if !number
        .split_once('.')
        .map_or_else(|| digits(number), |(a, b)| digits(a) && digits(b))
    {
        return Some(f64::NAN);
    }
    let value = number.parse::<f64>().unwrap_or(f64::NAN) * scale;
    let rounded = value.round();
    Some(if (value - rounded).abs() < 1e-6 {
        rounded
    } else {
        value
    })
}

/// ECMAScript `String(number)` for values copied between drafts and wire data.
pub(crate) fn js_number_string(value: f64) -> String {
    ryu_js::Buffer::new().format(value).to_owned()
}

/// Display an integral capacity using K/M only for exact multiples.
pub fn format_capacity(value: f64) -> String {
    if value > 0.0 && value.fract() == 0.0 {
        for (scale, suffix) in [(1_000_000.0, "M"), (1_000.0, "K")] {
            if value % scale == 0.0 {
                return format!("{}{suffix}", js_number_string(value / scale));
            }
        }
    }
    js_number_string(value)
}

/// GPUI reports DOM arrow keys in lowercase arrow form; map the two oracle
/// reorder keys and leave every other key untouched.
pub(crate) fn reorder_key_delta(key: &str) -> Option<isize> {
    match key {
        "arrowup" => Some(-1),
        "arrowdown" => Some(1),
        _ => None,
    }
}

/// First model validation error, in model-array and field order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelFailure {
    pub index: usize,
    pub key: &'static str,
}

pub fn validate_models(models: &[ModelDraft]) -> Option<ModelFailure> {
    let mut seen = HashSet::new();
    for (index, model) in models.iter().enumerate() {
        let id = model
            .fields
            .get("id")
            .and_then(Value::as_str)
            .map(super::copy::js_trim);
        let key = match id {
            None | Some("") => "modelIdRequired",
            Some(id) if !seen.insert(id) => "modelIdDuplicate",
            _ if model
                .fields
                .get("name")
                .is_some_and(|name| name.as_str().is_none_or(str::is_empty)) =>
            {
                "modelNameInvalid"
            }
            _ if invalid_capacity(model.fields.get("contextWindow")) => "modelContextInvalid",
            _ if invalid_capacity(model.fields.get("maxTokens")) => "modelMaxTokensInvalid",
            _ => continue,
        };
        return Some(ModelFailure { index, key });
    }
    None
}

fn invalid_capacity(value: Option<&Value>) -> bool {
    value.is_some_and(|value| value.as_f64().is_none_or(|n| n <= 0.0 || n.fract() != 0.0))
}

/// Select the field address used by the native or pi-ai model adapter.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InputField {
    DeepSeek,
    PiAi,
}

impl InputField {
    fn key(self) -> &'static str {
        match self {
            Self::DeepSeek => "inputModalities",
            Self::PiAi => "input",
        }
    }

    /// Return effective modalities without materializing an override.
    pub fn selected(self, row: &ModelDraft, fallback: Option<&[String]>) -> Vec<Value> {
        row.fields
            .get(self.key())
            .and_then(Value::as_array)
            .filter(|v| !v.is_empty())
            .cloned()
            .unwrap_or_else(|| {
                fallback.map_or_else(
                    || vec![json!("text")],
                    |f| f.iter().map(|s| json!(s)).collect(),
                )
            })
    }

    /// Update in UI order; the last selected modality is not deselectable.
    pub fn set(
        self,
        row: &mut ModelDraft,
        fallback: Option<&[String]>,
        modality: &str,
        checked: bool,
    ) {
        let effective = self.selected(row, fallback);
        if !checked && effective.len() == 1 && effective.iter().any(|v| v == modality) {
            return;
        }
        let selected: Vec<Value> = ["text", "image"]
            .into_iter()
            .filter(|value| {
                if *value == modality {
                    checked
                } else {
                    effective.iter().any(|v| v == *value)
                }
            })
            .map(|value| json!(value))
            .collect();
        if self == Self::DeepSeek && !selected.iter().any(|value| value == "image") {
            row.fields.remove("imagePixelBudget");
            row.fields.remove("imageTargetBytes");
        }
        row.set(self.key(), Some(Value::Array(selected)));
    }
}

pub(crate) fn default_effort(level: &str) -> Value {
    if level == "off" {
        Value::Null
    } else {
        json!(level)
    }
}

pub(crate) fn accepts_effort(level: &str, value: &Value) -> bool {
    value.as_str().is_some_and(|s| !s.is_empty()) || (value.is_null() && level == "off")
}

pub(crate) fn effort_failure(
    entries: &EffortEntries,
    only: Option<&[String]>,
) -> Option<&'static str> {
    if only.is_some_and(|levels| {
        entries
            .iter()
            .any(|(level, wire)| !levels.contains(level) || wire != level.as_str())
    }) {
        Some("modelReasoningLevelsOnly")
    } else if entries
        .iter()
        .any(|(level, wire)| !accepts_effort(level, wire))
    {
        Some("modelReasoningValueRequired")
    } else if entries.iter().all(|(level, _)| level == "off") {
        Some("modelReasoningNeedsLevel")
    } else {
        None
    }
}

/// Validate fixed-name protocols before generic value and missing-level checks.
pub fn validate_reasoning(models: &[ModelDraft], only: Option<&[String]>) -> Option<ModelFailure> {
    models.iter().enumerate().find_map(|(index, model)| {
        effort_failure(&model.reasoning()?, only).map(|key| ModelFailure { index, key })
    })
}

/// Switch on with the supported subset of the common levels, in oracle order.
pub fn initial_efforts(levels: &[String]) -> EffortEntries {
    ["off", "low", "medium", "high"]
        .into_iter()
        .filter(|level| levels.iter().any(|v| v == level))
        .map(|level| (level.into(), default_effort(level)))
        .collect()
}

/// Offer unused choices while preserving an unknown level in the row that declares it.
pub fn effort_choices(entries: &EffortEntries, levels: &[String], current: &str) -> Vec<String> {
    (!levels.iter().any(|level| level == current))
        .then(|| current.to_owned())
        .into_iter()
        .chain(
            levels
                .iter()
                .filter(|choice| {
                    choice.as_str() == current || !entries.iter().any(|(used, _)| used == *choice)
                })
                .cloned(),
        )
        .collect()
}

/// Add the next available level above the current highest, wrapping to the first unused.
pub fn append_effort(entries: &mut EffortEntries, levels: &[String]) {
    let used = |level: &String| entries.iter().any(|(entry, _)| entry == level);
    let start = levels.iter().rposition(used).map_or(0, |i| i + 1);
    if let Some(level) = levels[start..]
        .iter()
        .chain(&levels[..start])
        .find(|level| !used(level))
    {
        entries.push((level.clone(), default_effort(level)));
    }
}

/// Change level in place, carrying only custom wire values between two thinking levels.
pub fn change_effort(entries: &mut EffortEntries, index: usize, to: String, fixed: bool) {
    if let Some((from, wire)) = entries.get_mut(index) {
        let carry = !fixed
            && from != "off"
            && to != "off"
            && wire
                .as_str()
                .is_some_and(|value| !value.is_empty() && value != from);
        if !carry {
            *wire = default_effort(&to);
        }
        *from = to;
    }
}

/// pi-ai's dispatch requires `compat.thinkingFormat: "deepseek"` to spell a
/// reasoning level as anything other than `reasoning_effort`.
///
/// The OpenAI-style dispatch sends nothing at all for `off` — pi-ai documents
/// that as "supported, send nothing", which leaves the provider's own default
/// in place. A gateway that thinks by default therefore keeps thinking with
/// `off` selected. The `deepseek` dispatch sends `thinking: {type: "disabled"}`
/// for `off` and `thinking: {type: "enabled"}` beside `reasoning_effort` for
/// every other level, so the level does what its name says. Detection only
/// recognizes `deepseek.com` base URLs, so a DeepSeek model served by another
/// gateway keeps the OpenAI protocol unless the profile says otherwise.
///
/// The rewrite is confined to a model that declares its own levels (a reasoning
/// model) and to a route speaking `openai-completions`; every other field and
/// every other provider is returned untouched, and an explicit
/// `compat.thinkingFormat` always wins.
/// @param provider - one provider profile object from the Models settings section.
/// @returns the same value with the thinking protocol written where it applies.
pub fn with_deepseek_thinking_format(provider: &Value) -> Value {
    let mut provider = provider.clone();
    let route_api = provider.get("api").and_then(Value::as_str).map(str::to_owned);
    let Some(models) = provider.get_mut("models").and_then(Value::as_array_mut) else {
        return provider;
    };
    for model in models {
        let api = model
            .get("api")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| route_api.clone());
        if api.as_deref() != Some("openai-completions") {
            continue;
        }
        let declares_levels = model.get("reasoningEfforts").is_some_and(Value::is_object);
        let is_deepseek = model
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| id.to_ascii_lowercase().contains("deepseek"));
        if !declares_levels || !is_deepseek {
            continue;
        }
        let declared = model
            .get("compat")
            .and_then(Value::as_object)
            .and_then(|compat| compat.get("thinkingFormat"))
            .is_some_and(|format| !format.is_null());
        if declared {
            continue;
        }
        match model.get_mut("compat") {
            Some(Value::Object(compat)) => {
                compat.insert("thinkingFormat".into(), Value::String("deepseek".into()));
            }
            Some(_) => {} // A malformed compat block stays as the user wrote it.
            None => {
                model["compat"] = json!({ "thinkingFormat": "deepseek" });
            }
        }
    }
    provider
}

#[cfg(test)]
mod tests {
    use super::{InputField, ModelDraft, accepts_effort, default_effort, format_capacity};
    use super::{reorder_key_delta, with_deepseek_thinking_format};
    use crate::units::u155b::ModelsCopy;
    use dsh_ui_prelude::Locale;
    use dsh_ui_prelude::serde_json::{self, json};

    #[test]
    fn a_new_deepseek_model_takes_pictures_and_others_declare_nothing() {
        assert_eq!(
            serde_json::to_value(ModelDraft::added(InputField::DeepSeek)).unwrap(),
            json!({"id": "", "inputModalities": ["text", "image"]})
        );
        assert_eq!(
            serde_json::to_value(ModelDraft::added(InputField::PiAi)).unwrap(),
            json!({"id": ""})
        );
    }

    #[test]
    fn off_keeps_a_written_value_and_is_complete_without_one() {
        assert!(accepts_effort("off", &json!("none")));
        assert!(accepts_effort("off", &default_effort("off")));
        assert_eq!(ModelsCopy(Locale::En).text("modelReasoningOffValuePlaceholder"), "Optional");
    }

    #[test]
    fn a_deepseek_model_on_an_openai_route_gains_the_deepseek_thinking_protocol() {
        let provider = json!({
            "api": "openai-completions",
            "baseURL": "https://api.commandcode.ai/provider/v1",
            "models": [{
                "id": "deepseek/deepseek-v4.1-flash",
                "name": "DeepSeek V4.1 Flash (latest)",
                "reasoningEfforts": {"off": null, "low": "low", "max": "max"}
            }]
        });
        let written = with_deepseek_thinking_format(&provider);
        let model = &written["models"][0];
        assert_eq!(model["compat"]["thinkingFormat"], json!("deepseek"));
        // The declared level map and every unrelated field survive verbatim.
        assert_eq!(model["reasoningEfforts"], provider["models"][0]["reasoningEfforts"]);
        assert_eq!(model["name"], provider["models"][0]["name"]);
        assert_eq!(written["baseURL"], provider["baseURL"]);
    }

    #[test]
    fn the_thinking_protocol_is_written_only_where_it_applies() {
        let anthropic = json!({
            "api": "anthropic-messages",
            "models": [{"id": "deepseek-chat", "reasoningEfforts": {"off": null}}]
        });
        assert_eq!(with_deepseek_thinking_format(&anthropic), anthropic);

        let other_model = json!({
            "api": "openai-completions",
            "models": [{"id": "gpt-5.5", "reasoningEfforts": {"off": null, "high": "high"}}]
        });
        assert_eq!(with_deepseek_thinking_format(&other_model), other_model);

        // A model with no declared levels does not reason, so pi-ai ignores compat.
        let no_levels = json!({
            "api": "openai-completions",
            "models": [{"id": "deepseek-chat"}]
        });
        assert_eq!(with_deepseek_thinking_format(&no_levels), no_levels);

        let per_model_api = json!({
            "api": "anthropic-messages",
            "models": [{
                "id": "deepseek-chat",
                "api": "openai-completions",
                "reasoningEfforts": {"off": null, "high": "high"}
            }]
        });
        assert_eq!(
            with_deepseek_thinking_format(&per_model_api)["models"][0]["compat"]["thinkingFormat"],
            json!("deepseek")
        );
    }

    #[test]
    fn an_explicit_thinking_protocol_wins_and_the_rewrite_is_idempotent() {
        let declared = json!({
            "api": "openai-completions",
            "models": [{
                "id": "deepseek/deepseek-v4.1-flash",
                "reasoningEfforts": {"off": null, "high": "high"},
                "compat": {"thinkingFormat": "string-thinking"}
            }]
        });
        assert_eq!(with_deepseek_thinking_format(&declared), declared);

        let plain = json!({
            "api": "openai-completions",
            "models": [{
                "id": "deepseek/deepseek-v4.1-flash",
                "reasoningEfforts": {"off": null, "high": "high"},
                "compat": {"supportsStore": false}
            }]
        });
        let once = with_deepseek_thinking_format(&plain);
        assert_eq!(once["models"][0]["compat"]["supportsStore"], json!(false));
        assert_eq!(once["models"][0]["compat"]["thinkingFormat"], json!("deepseek"));
        assert_eq!(with_deepseek_thinking_format(&once), once);
    }

    #[test]
    fn capacity_formatting_is_ecmascript_string_conversion() {
        assert_eq!(format_capacity(256_000.0), "256K");
        assert_eq!(format_capacity(2_000_000.0), "2M");
        assert_eq!(
            format_capacity(f64::from_bits(0xc2322400ce518400)),
            "-77913443921.51562"
        );
        assert_eq!(format_capacity(1e21), "1000000000000000M");
        assert_eq!(format_capacity(f64::NAN), "NaN");
    }

    #[test]
    fn arrow_keys_match_gpui_key_names() {
        assert_eq!(reorder_key_delta("arrowup"), Some(-1));
        assert_eq!(reorder_key_delta("arrowdown"), Some(1));
        assert_eq!(reorder_key_delta("up"), None);
        assert_eq!(reorder_key_delta("down"), None);
        assert_eq!(reorder_key_delta("enter"), None);
    }
}
