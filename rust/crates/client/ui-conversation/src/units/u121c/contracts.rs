//! Canonical context-meter projection selectors.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::BTreeMap;

#[cfg(not(target_arch = "wasm32"))]
use dsh_llm_token_meter::units::u090b::{
    ContextBreakdownProjection, ContextBreakdownProjectionDefinition, ContextPressureProjection,
    ContextPressureProjectionDefinition,
};
#[cfg(not(target_arch = "wasm32"))]
use serde_json::Value;

/// Browser/native gesture offered to text-interaction consumers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextInteractionTrigger {
    Selection,
    Contextmenu,
}

/// Canonical projection keys for shells copying only bounded composer state.
#[cfg(not(target_arch = "wasm32"))]
pub const CONTEXT_PRESSURE_KEY: &str = ContextPressureProjectionDefinition::KEY;
#[cfg(not(target_arch = "wasm32"))]
pub const CONTEXT_BREAKDOWN_KEY: &str = ContextBreakdownProjectionDefinition::KEY;

/// Decode one client-safe `contextPressure` wire value.
#[cfg(not(target_arch = "wasm32"))]
pub fn decode_context_pressure(value: &Value) -> Option<ContextPressureProjection> {
    serde_json::from_value(value.clone()).ok()
}

/// Decode one client-safe `contextBreakdown` wire value.
#[cfg(not(target_arch = "wasm32"))]
pub fn decode_context_breakdown(value: &Value) -> Option<ContextBreakdownProjection> {
    serde_json::from_value(value.clone()).ok()
}

/// Select the latest context-pressure frame by its canonical projection key.
#[cfg(not(target_arch = "wasm32"))]
pub fn select_context_pressure(
    values: &BTreeMap<String, Value>,
) -> Option<ContextPressureProjection> {
    values
        .get(ContextPressureProjectionDefinition::KEY)
        .and_then(decode_context_pressure)
}

/// Select the latest context-breakdown frame by its canonical projection key.
#[cfg(not(target_arch = "wasm32"))]
pub fn select_context_breakdown(
    values: &BTreeMap<String, Value>,
) -> Option<ContextBreakdownProjection> {
    values
        .get(ContextBreakdownProjectionDefinition::KEY)
        .and_then(decode_context_breakdown)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn selectors_decode_canonical_camel_case_frames() {
        let values = BTreeMap::from([
            (
                "contextPressure".to_owned(),
                json!({
                    "pressureTokens": 32_000,
                    "projectedTokens": 3_000,
                    "contextWindow": 128_000
                }),
            ),
            (
                "contextBreakdown".to_owned(),
                json!({
                    "systemTokens": 1_000,
                    "toolsTokens": 500,
                    "messageTokens": 1_500
                }),
            ),
        ]);
        assert_eq!(
            select_context_pressure(&values).unwrap().projected_tokens,
            Some(3_000)
        );
        assert_eq!(
            select_context_breakdown(&values).unwrap().message_tokens,
            1_500
        );
    }
}
