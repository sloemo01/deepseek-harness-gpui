//! Third-party plugin surfaces hosted by the platform layer.

use gpui::Styled as _;

#[cfg(target_arch = "wasm32")]
pub(crate) use crate::platform::plugin_bridge_web::{
    booting, catalog, composer_style, content_settled, ensure_mounted, full_client_active, has_slot, sync_fullscreen, intern, measure,
    overlay,
    pending, probe_after_input, sections, set_modal, set_session, shared_overlay, surface, surface_with_callbacks,
    surfaces_report,
    sweep, unhosted_report, viewport,
};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use crate::platform::plugin_bridge_native::{
    booting, catalog, composer_style, content_settled, ensure_mounted, full_client_active, has_slot, sync_fullscreen, intern, measure,
    observe_first_frame,
    overlay, pending, probe_after_input, sections, set_modal, set_session, shared_overlay, surface,
    surface_with_callbacks, surfaces_report, sweep, unhosted_report, viewport,
};

/// Composer text layout a composer seat plugin's stylesheet computes on the
/// runtime's stand-ins for the original composer anchors.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ComposerStyle {
    /// Computed `--dsh-composer-text-max-height` of the seat, as CSS text.
    pub(crate) text_max_height: String,
    /// `min-height` of the text scrollport in CSS pixels.
    pub(crate) scroll_min_height: f32,
    /// `min-height` of the editable host in CSS pixels.
    pub(crate) input_min_height: f32,
}

/// The original seat's `--dsh-composer-text-max-height`.
const COMPOSER_TEXT_MAX_HEIGHT: &str = "336px";

impl ComposerStyle {
    /// The `composer` field of a runtime measure reply.
    pub(crate) fn from_json(value: &serde_json::Value) -> Option<Self> {
        let value = value.get("composer")?;
        let number = |name: &str| value.get(name).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32;
        Some(Self {
            text_max_height: value.get("textMaxHeight")?.as_str()?.to_owned(),
            scroll_min_height: number("scrollMinHeight"),
            input_min_height: number("inputMinHeight"),
        })
    }

    /// Whether a plugin changed the original layout.
    pub(crate) fn restyled(&self) -> bool {
        self.text_max_height != COMPOSER_TEXT_MAX_HEIGHT || self.scroll_min_height > 0.0 || self.input_min_height > 0.0
    }

    /// Text scrollport cap in pixels against a viewport `viewport_height` tall,
    /// for the `px` and `vh` lengths a seat variable holds.
    pub(crate) fn text_max_height(&self, viewport_height: f32) -> Option<f32> {
        let text = self.text_max_height.trim();
        if let Some(value) = text.strip_suffix("px") {
            value.trim().parse().ok()
        } else if let Some(value) = text.strip_suffix("vh") {
            value.trim().parse::<f32>().ok().map(|value| value * viewport_height / 100.0)
        } else {
            None
        }
    }
}

/// The composer layout the first restyling surface of `ids` reports.
pub(crate) fn composer_restyle(ids: &[&str]) -> Option<ComposerStyle> {
    ids.iter().filter_map(|id| composer_style(id)).find(ComposerStyle::restyled)
}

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

#[cfg(test)]
mod composer_style_tests {
    use super::ComposerStyle;

    #[test]
    fn reads_the_measure_reply_and_resolves_viewport_lengths() {
        let reply = serde_json::json!({
            "width": 80, "height": 24, "rects": [],
            "composer": { "textMaxHeight": "70vh", "scrollMinHeight": 300, "inputMinHeight": 260 },
        });
        let style = ComposerStyle::from_json(&reply).expect("composer field");
        assert!(style.restyled());
        assert_eq!(style.text_max_height(1000.0), Some(700.0));
        assert_eq!(style.scroll_min_height, 300.0);
        assert_eq!(style.input_min_height, 260.0);
    }

    #[test]
    fn the_original_layout_is_not_a_restyle() {
        let reply = serde_json::json!({ "composer": { "textMaxHeight": "336px", "scrollMinHeight": 0, "inputMinHeight": 0 } });
        let style = ComposerStyle::from_json(&reply).expect("composer field");
        assert!(!style.restyled());
        assert_eq!(style.text_max_height(1000.0), Some(336.0));
        assert_eq!(ComposerStyle::from_json(&serde_json::json!({ "width": 1 })), None);
    }
}
