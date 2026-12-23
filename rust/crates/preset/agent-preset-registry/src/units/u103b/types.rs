//! Client-safe agent-preset payloads and remote error detail shapes.

use dsh_prelude::{
    serde::{Deserialize, Serialize},
    serde_json::{Value, json},
};

/// One declared preset as a client reads it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", crate = "dsh_prelude::serde")]
pub struct AgentPresetRow {
    pub id: String,
    pub is_default: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broken: Option<String>,
}

/// The roster one deployment currently supplies.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
pub struct AgentPresetRoster {
    pub presets: Vec<AgentPresetRow>,
}

/// One preset's declared composition, rendered for reading.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", crate = "dsh_prelude::serde")]
pub struct AgentPresetDocument {
    pub agent_preset: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Stable remote error codes owned by this domain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentPresetErrorCode {
    NotFound,
    Invalid,
    Locked,
}

impl AgentPresetErrorCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NotFound => "agent-preset/not-found",
            Self::Invalid => "agent-preset/invalid",
            Self::Locked => "agent-preset/locked",
        }
    }
}

/// Structured remote failure with the exact code/details families.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentPresetRemoteError {
    pub code: AgentPresetErrorCode,
    pub message: String,
    pub details: Value,
}

impl AgentPresetRemoteError {
    pub fn not_found(agent_preset: &str, available: &[String]) -> Self {
        Self {
            code: AgentPresetErrorCode::NotFound,
            message: format!("Unknown agent preset: {agent_preset}"),
            details: json!({"agentPreset":agent_preset,"available":available}),
        }
    }

    pub fn invalid(agent_preset: &str, reason: &str) -> Self {
        Self {
            code: AgentPresetErrorCode::Invalid,
            message: reason.to_owned(),
            details: json!({"agentPreset":agent_preset,"reason":reason}),
        }
    }

    pub fn locked(session_id: &str, agent_preset: &str) -> Self {
        Self {
            code: AgentPresetErrorCode::Locked,
            message: "This session has already started".to_owned(),
            details: json!({"sessionId":session_id,"agentPreset":agent_preset}),
        }
    }
}

impl std::fmt::Display for AgentPresetRemoteError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}
impl std::error::Error for AgentPresetRemoteError {}

/// Current Session preset projection state.
pub type AgentPresetProjectionState = Option<String>;

/// Initialize from the immutable creation header.
pub fn projection_init(header_agent_preset: Option<&str>) -> AgentPresetProjectionState {
    header_agent_preset.map(str::to_owned)
}

/// Advance the projection for one durable event. Unknown and unrelated events
/// leave state untouched; `agent-preset/selected` replaces it.
pub fn projection_apply(
    state: AgentPresetProjectionState,
    event_type: &str,
    event_data: &Value,
) -> AgentPresetProjectionState {
    if event_type != "agent-preset/selected" {
        return state;
    }
    event_data
        .get("agentPreset")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or(state)
}

/// Projection metadata mirrored from the TypeScript definition.
pub const PROJECTION_KEY: &str = "agentPreset";
pub const PROJECTION_STATE_VERSION: u32 = 1;

/// Durable `agentPreset` projection unit. It is intentionally allocation-free:
/// the state is the small nullable preset id and `apply` returns the previous
/// value unchanged for unrelated events.
pub struct AgentPresetProjection;

impl dsh_session_session_projection::units::u038a::SessionProjection for AgentPresetProjection {
    fn id(&self) -> &str {
        PROJECTION_KEY
    }
    fn version(&self) -> u32 {
        PROJECTION_STATE_VERSION
    }
    fn initial_state(&self) -> Value {
        Value::Null
    }

    fn init(
        &self,
        header: &Value,
        _inherited_event_count: dsh_session_session_projection::units::u038a::SessionLogOffset,
    ) -> Value {
        projection_init(header.get("agentPreset").and_then(Value::as_str))
            .map_or(Value::Null, Value::String)
    }

    fn apply(
        &self,
        state: &Value,
        event: &dsh_session_session_projection::units::u038a::ProjectionEvent,
    ) -> Value {
        let current = state.as_str().map(str::to_owned);
        projection_apply(current, &event.kind, &event.data).map_or(Value::Null, Value::String)
    }

    fn validate_state(&self, state: &Value) -> bool {
        state.is_null() || state.as_str().is_some_and(|value| !value.is_empty())
    }

    fn validate_view(&self, view: &Value) -> bool {
        self.validate_state(view)
    }
    fn has_wire_view(&self) -> bool {
        true
    }
    fn wire_view(&self, state: &Value) -> Option<Value> {
        self.validate_state(state).then(|| state.clone())
    }
    fn wire_summary(&self) -> bool {
        true
    }
}

/// The first turn *after* a preset is recorded fixes the composition. Turns
/// imported without a preset do not make a later choice irreversible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetCommitment {
    Unrecorded,
    Recorded,
    Started,
}

impl PresetCommitment {
    pub fn from_header(preset: Option<&str>) -> Self {
        if preset.is_some() { Self::Recorded } else { Self::Unrecorded }
    }

    pub fn after(self, event: &str) -> Self {
        match (self, event) {
            (Self::Started, _) => Self::Started,
            (_, "agent-preset/selected") => Self::Recorded,
            (Self::Recorded, "turn/start") => Self::Started,
            _ => self,
        }
    }

    fn parse(value: &Value) -> Option<Self> {
        match value.as_str()? {
            "unrecorded" => Some(Self::Unrecorded),
            "recorded" => Some(Self::Recorded),
            "started" => Some(Self::Started),
            _ => None,
        }
    }

    fn value(self) -> Value {
        Value::String(match self {
            Self::Unrecorded => "unrecorded",
            Self::Recorded => "recorded",
            Self::Started => "started",
        }.into())
    }
}

/// A boolean summary view over the durable three-state commitment.
pub struct AgentPresetSelectableProjection;

impl dsh_session_session_projection::units::u038a::SessionProjection for AgentPresetSelectableProjection {
    fn id(&self) -> &str { "agentPresetSelectable" }
    fn version(&self) -> u32 { 1 }
    fn initial_state(&self) -> Value { PresetCommitment::Unrecorded.value() }
    fn init(
        &self,
        header: &Value,
        _: dsh_session_session_projection::units::u038a::SessionLogOffset,
    ) -> Value {
        PresetCommitment::from_header(header["agentPreset"].as_str()).value()
    }
    fn apply(
        &self,
        state: &Value,
        event: &dsh_session_session_projection::units::u038a::ProjectionEvent,
    ) -> Value {
        PresetCommitment::parse(state).unwrap_or(PresetCommitment::Unrecorded)
            .after(&event.kind).value()
    }
    fn validate_state(&self, state: &Value) -> bool { PresetCommitment::parse(state).is_some() }
    fn validate_view(&self, view: &Value) -> bool { view.is_boolean() }
    fn has_wire_view(&self) -> bool { true }
    fn wire_view(&self, state: &Value) -> Option<Value> {
        Some(Value::Bool(PresetCommitment::parse(state)? != PresetCommitment::Started))
    }
}

#[cfg(test)]
mod selectable_tests {
    use super::*;
    use dsh_session_session_projection::units::u038a::{ProjectionEvent, SessionProjection};

    #[test]
    fn selectable_until_a_turn_starts_under_a_recorded_preset() {
        let unit = AgentPresetSelectableProjection;
        let event = |kind: &str| ProjectionEvent {
            kind: kind.into(), seq: 0, time: 0, data: json!({"agentPreset":"a"}).into(), surface_op: None,
        };
        assert!(unit.wire_summary() && unit.has_wire_view());
        let turn = event("turn/start");
        let select = event("agent-preset/selected");
        let imported = unit.apply(&unit.init(&json!({}), 0), &turn);
        assert_eq!(unit.wire_view(&imported), Some(json!(true)));
        let chosen = unit.apply(&imported, &select);
        assert_eq!(chosen, unit.init(&json!({"agentPreset":"a"}), 0));
        assert_eq!(unit.wire_view(&chosen), Some(json!(true)));
        let fixed = unit.apply(&chosen, &turn);
        assert_eq!(unit.wire_view(&fixed), Some(json!(false)));
        assert_eq!(unit.apply(&fixed, &select), fixed);
        assert!(!unit.validate_state(&json!(false)));
    }
}
