//! Third-party plugin surfaces hosted by the platform layer.

use gpui::Styled as _;

#[cfg(target_arch = "wasm32")]
pub(crate) use crate::platform::plugin_bridge_web::{
    booting, catalog, ensure_mounted, has_slot, intern, measure, overlay, pending, probe_after_input,
    sections, set_modal, set_session, surface, surface_with_callbacks, surfaces_report, sweep, unhosted_report,
    viewport,
};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use crate::platform::plugin_bridge_native::{
    booting, catalog, ensure_mounted, has_slot, intern, measure, overlay, pending, probe_after_input,
    sections, set_modal, set_session, surface, surface_with_callbacks, surfaces_report, sweep, unhosted_report,
    viewport,
};

/// Handles one owner callback a plugin entry called: its issued name and JSON arguments.
pub(crate) type CallbackHandler = std::rc::Rc<dyn Fn(&str, &[serde_json::Value], &mut gpui::App)>;

/// Callback names the `{ "$callback": name }` markers of surface content `content` issue.
pub(crate) fn issued_callbacks(content: &str) -> Vec<String> {
    fn walk(value: &serde_json::Value, names: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                if map.len() == 1
                    && let Some(serde_json::Value::String(name)) = map.get("$callback")
                {
                    names.push(name.clone());
                    return;
                }
                map.values().for_each(|item| walk(item, names));
            }
            serde_json::Value::Array(items) => items.iter().for_each(|item| walk(item, names)),
            _ => {}
        }
    }
    let mut names = Vec::new();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(content) {
        walk(&value, &mut names);
    }
    names
}

/// One plugin-registered settings section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PluginSection {
    pub id: String,
    pub label: String,
}

/// One third-party registration of a slot GPUI hosts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotEntry {
    pub slot: String,
    pub key: Option<String>,
    pub id: Option<String>,
    pub label: Option<String>,
}
