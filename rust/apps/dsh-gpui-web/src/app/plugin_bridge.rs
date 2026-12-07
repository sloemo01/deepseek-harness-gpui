//! Third-party plugin surfaces hosted by the platform layer.

use gpui::Styled as _;

#[cfg(target_arch = "wasm32")]
pub(crate) use crate::platform::plugin_bridge_web::{
    booting, catalog, ensure_mounted, has_slot, intern, measure, overlay, pending, probe_after_input,
    sections, set_modal, set_session, surface, surfaces_report, sweep, unhosted_report, viewport,
};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use crate::platform::plugin_bridge_native::{
    booting, catalog, ensure_mounted, has_slot, intern, measure, overlay, pending, probe_after_input,
    sections, set_modal, set_session, surface, surfaces_report, sweep, unhosted_report, viewport,
};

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
