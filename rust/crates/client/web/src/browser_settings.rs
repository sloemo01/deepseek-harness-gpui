//! Preview Notice settings contract mirrored from the TypeScript welcome store.

use serde_json::{Value, json};

pub const WELCOME_NOTICE_SETTINGS_NAMESPACE: &str = "ui-settings-general";
pub const WELCOME_NOTICE_ACK_FIELD: &str = "welcomeNoticeVersion";
pub const WELCOME_NOTICE_VERSION: &str = "2026-09-28.1";

/// Read `(namespace available, exact-version acknowledged, revision)` from a
/// `settings/describe` value.
pub fn welcome_projection(value: &Value) -> (bool, bool, Option<u64>) {
    let Some(namespace) =
        value
            .get("namespaces")
            .and_then(Value::as_array)
            .and_then(|namespaces| {
                namespaces.iter().find(|namespace| {
                    namespace.get("ns").and_then(Value::as_str)
                        == Some(WELCOME_NOTICE_SETTINGS_NAMESPACE)
                })
            })
    else {
        return (false, false, None);
    };
    let acknowledged = namespace
        .get("value")
        .and_then(|value| value.get(WELCOME_NOTICE_ACK_FIELD))
        .and_then(Value::as_str)
        == Some(WELCOME_NOTICE_VERSION);
    let revision = namespace.get("revision").and_then(Value::as_u64);
    (true, acknowledged, revision)
}

/// Arguments passed as the single `args` object to `settings/mutate`.
pub fn welcome_acknowledge_args(expected_revision: Option<u64>) -> Value {
    let mut args = json!({
        "ns": WELCOME_NOTICE_SETTINGS_NAMESPACE,
        "ops": [{
            "op": "set",
            "path": [WELCOME_NOTICE_ACK_FIELD],
            "value": WELCOME_NOTICE_VERSION,
        }],
    });
    if let Some(revision) = expected_revision {
        args["expectedRevision"] = json!(revision);
    }
    args
}

/// Exact-version readback required before the notice may close.
pub fn welcome_acknowledgement_persisted(namespace: &Value) -> bool {
    namespace
        .get("value")
        .and_then(|value| value.get(WELCOME_NOTICE_ACK_FIELD))
        .and_then(Value::as_str)
        == Some(WELCOME_NOTICE_VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_requires_exact_version_and_namespace() {
        assert_eq!(
            welcome_projection(&json!({"namespaces": []})),
            (false, false, None)
        );
        assert_eq!(
            welcome_projection(
                &json!({"namespaces": [{"ns": WELCOME_NOTICE_SETTINGS_NAMESPACE, "revision": 7, "value": {"welcomeNoticeVersion": "old"}}]})
            ),
            (true, false, Some(7))
        );
        assert_eq!(
            welcome_projection(
                &json!({"namespaces": [{"ns": WELCOME_NOTICE_SETTINGS_NAMESPACE, "revision": 7, "value": {"welcomeNoticeVersion": WELCOME_NOTICE_VERSION}}]})
            ),
            (true, true, Some(7))
        );
    }

    #[test]
    fn mutation_args_match_settings_wire_contract() {
        assert_eq!(
            welcome_acknowledge_args(Some(7)),
            json!({
                "ns": "ui-settings-general",
                "ops": [{"op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1"}],
                "expectedRevision": 7,
            })
        );
        assert_eq!(welcome_acknowledge_args(None).get("expectedRevision"), None);
    }

    #[test]
    fn http_success_is_not_acknowledgement_without_exact_readback() {
        assert!(!welcome_acknowledgement_persisted(&json!({"value": {}})));
        assert!(welcome_acknowledgement_persisted(
            &json!({"value": {"welcomeNoticeVersion": WELCOME_NOTICE_VERSION}})
        ));
    }
}
