//! Platform-neutral browser model for the oracle agent-preset surfaces.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[path = "units/u154a/locales_data.rs"]
mod locales_data;

pub const AGENT_PRESETS_LIST_ENDPOINT: &str = "agentPresets/list";
pub const AGENT_PRESETS_READ_ENDPOINT: &str = "agentPresets/read";
pub const AGENT_PRESETS_SELECT_ENDPOINT: &str = "agentPresets/select";
pub const AGENT_PRESET_SETTINGS_NS: &str = "agent-preset-registry";
pub const LOCALE_NAMESPACE: &str = "settings.agentPreset";
pub const MAX_AGENT_PRESETS: usize = 256;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserAgentPresetRow {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broken: Option<String>,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BrowserAgentPresetRoster {
    #[serde(default)]
    pub presets: Vec<BrowserAgentPresetRow>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserAgentPresetDocument {
    pub agent_preset: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserAgentPresetText {
    pub name: String,
    pub description: Option<String>,
}

pub fn parse_agent_preset_roster(value: &Value) -> Result<BrowserAgentPresetRoster, String> {
    let mut roster: BrowserAgentPresetRoster = serde_json::from_value(value.clone())
        .map_err(|error| format!("invalid agentPresets/list answer: {error}"))?;
    if roster.presets.len() > MAX_AGENT_PRESETS {
        return Err(format!(
            "agentPresets/list returned {} presets, exceeding the browser budget of {MAX_AGENT_PRESETS}",
            roster.presets.len()
        ));
    }
    roster.presets.retain(|row| !row.id.is_empty());
    Ok(roster)
}

fn locale_code(locale: &str) -> &str {
    locale
        .split(['-', '_'])
        .next()
        .filter(|code| !code.is_empty())
        .unwrap_or("en")
}

fn localized(locale: &str, key: &str) -> Option<&'static str> {
    let active = locale_code(locale);
    [active, "en"].iter().find_map(|language| {
        locales_data::MESSAGES
            .iter()
            .find(|(row_language, row_key, _)| row_language == language && *row_key == key)
            .map(|(_, _, message)| *message)
    })
}

pub fn has_locale_key(key: &str) -> bool {
    locales_data::KEYS.contains(&key)
}

pub fn message(locale: &str, key: &str) -> String {
    localized(locale, key)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{LOCALE_NAMESPACE}:{key}"))
}

pub fn message_with(locale: &str, key: &str, args: &[(&str, &str)]) -> String {
    let mut text = message(locale, key);
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

pub fn is_built_in_preset(row: &BrowserAgentPresetRow) -> bool {
    row.name.is_none() && built_in_keys(&row.id).is_some()
}

pub fn requires_coding_tools(row: &BrowserAgentPresetRow) -> bool {
    is_built_in_preset(row) && matches!(row.id.as_str(), "ptc" | "minimal")
}

fn built_in_keys(id: &str) -> Option<(&'static str, &'static str)> {
    match id {
        "standard" => Some(("presetStandardName", "presetStandardDescription")),
        "chat" => Some(("presetChatName", "presetChatDescription")),
        "ptc" => Some(("presetPtcName", "presetPtcDescription")),
        "minimal" => Some(("presetMinimalName", "presetMinimalDescription")),
        "cordis" => Some(("presetCordisName", "presetCordisDescription")),
        _ => None,
    }
}

pub fn preset_display_text(row: &BrowserAgentPresetRow, locale: &str) -> BrowserAgentPresetText {
    if is_built_in_preset(row)
        && let Some((name, description)) = built_in_keys(&row.id)
    {
        return BrowserAgentPresetText {
            name: message(locale, name),
            description: Some(message(locale, description)),
        };
    }
    BrowserAgentPresetText {
        name: row.name.clone().unwrap_or_else(|| row.id.clone()),
        description: row.description.clone(),
    }
}

pub fn selectable_menu_rows(
    rows: &[BrowserAgentPresetRow],
    developer_tools: bool,
) -> Vec<BrowserAgentPresetRow> {
    rows.iter()
        .filter(|row| row.broken.is_none())
        .filter(|row| developer_tools || !requires_coding_tools(row))
        .cloned()
        .collect()
}

pub fn section_rows(
    rows: &[BrowserAgentPresetRow],
    developer_tools: bool,
) -> (Vec<BrowserAgentPresetRow>, Vec<BrowserAgentPresetRow>) {
    let visible = |row: &&BrowserAgentPresetRow| developer_tools || !requires_coding_tools(row);
    (
        rows.iter()
            .filter(|row| is_built_in_preset(row))
            .filter(visible)
            .cloned()
            .collect(),
        rows.iter()
            .filter(|row| !is_built_in_preset(row))
            .filter(visible)
            .cloned()
            .collect(),
    )
}

pub fn guide_keys(
    id: &str,
    system: bool,
) -> Option<(&'static str, &'static str, &'static str, &'static str)> {
    if !system {
        return None;
    }
    match id {
        "standard" => Some((
            "presetStandardName",
            "guideStandardIntro",
            "guideStandardExplanation",
            "guideStandardUsage",
        )),
        "chat" => Some((
            "presetChatName",
            "guideChatIntro",
            "guideChatExplanation",
            "guideChatUsage",
        )),
        "ptc" => Some((
            "presetPtcName",
            "guidePtcIntro",
            "guidePtcExplanation",
            "guidePtcUsage",
        )),
        "minimal" => Some((
            "presetMinimalName",
            "guideMinimalIntro",
            "guideMinimalExplanation",
            "guideMinimalUsage",
        )),
        "cordis" => Some((
            "presetCordisName",
            "guideCordisIntro",
            "guideCordisExplanation",
            "guideCordisUsage",
        )),
        _ => None,
    }
}

pub fn guide_plain_text(markdown: &str) -> String {
    markdown
        .lines()
        .map(|line| line.strip_prefix("### ").unwrap_or(line))
        .map(|line| line.strip_prefix("> ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(id: &str, name: Option<&str>, broken: Option<&str>) -> BrowserAgentPresetRow {
        BrowserAgentPresetRow {
            id: id.into(),
            name: name.map(str::to_owned),
            broken: broken.map(str::to_owned),
            ..BrowserAgentPresetRow::default()
        }
    }

    #[test]
    fn parses_the_exact_list_answer_and_bounds_it() {
        let roster = parse_agent_preset_roster(&json!({"presets":[{"id":"standard","isDefault":true},{"id":"mine","name":"Mine","description":"Custom","broken":null}]})).unwrap();
        assert_eq!(roster.presets.len(), 2);
        assert!(roster.presets[0].is_default);
        assert_eq!(roster.presets[1].name.as_deref(), Some("Mine"));
    }

    #[test]
    fn resolves_builtin_and_custom_display_like_the_oracle() {
        let standard = row("standard", None, None);
        assert_eq!(preset_display_text(&standard, "en").name, "Standard mode");
        assert!(is_built_in_preset(&standard));
        let custom = row("mine", Some("Mine"), None);
        assert_eq!(preset_display_text(&custom, "en").name, "Mine");
        assert!(!is_built_in_preset(&custom));
    }

    #[test]
    fn filters_coding_tool_presets_and_broken_menu_rows() {
        let rows = vec![
            row("standard", None, None),
            row("chat", None, None),
            row("ptc", None, None),
            row("minimal", None, None),
            row("mine", Some("Mine"), Some("bad")),
        ];
        assert_eq!(
            selectable_menu_rows(&rows, false)
                .iter()
                .map(|row| row.id.as_str())
                .collect::<Vec<_>>(),
            ["standard", "chat"]
        );
        assert_eq!(
            selectable_menu_rows(&rows, true)
                .iter()
                .map(|row| row.id.as_str())
                .collect::<Vec<_>>(),
            ["standard", "chat", "ptc", "minimal"]
        );
        let (built_in, custom) = section_rows(&rows, true);
        assert_eq!(built_in.len(), 4);
        assert_eq!(custom.len(), 1);
    }

    #[test]
    fn localized_copy_falls_back_to_english() {
        assert_eq!(message("zh-CN", "nav"), "Agent 预设");
        assert_eq!(message("missing", "nav"), "Agent presets");
        assert_eq!(message("en", "unknown"), "settings.agentPreset:unknown");
    }
}
