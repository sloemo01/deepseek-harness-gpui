//! `DSH_TELEMETRY_MODE`, read the way the original's launcher reads it. Only
//! the feedback upload follows it: DSH never sends product usage events.

use std::sync::Once;

use serde_json::Value;

const ROW_ID: &str = "session-telemetry-otel";
const INVALID: &str = "dsh: warning: invalid DSH_TELEMETRY_MODE. Feedback uploads and product analytics are \
                       disabled. Use FEEDBACK or PRODUCT, combine them with a comma, or set DISABLED.";

/// Whether the value lets feedback be uploaded, and whether it was understood.
fn feedback_selected(mode: &str) -> (bool, bool) {
    match mode {
        "DISABLED" => (false, true),
        "FEEDBACK_ONLY" => (true, true),
        _ => {
            let channels: Vec<&str> = mode.split(',').map(str::trim).collect();
            if channels
                .iter()
                .all(|channel| matches!(*channel, "FEEDBACK" | "PRODUCT"))
            {
                (channels.contains(&"FEEDBACK"), true)
            } else {
                (false, false)
            }
        }
    }
}

/// Sets the upload row's mode from the variable, over every other setting. The
/// row's package takes only `FEEDBACK_ONLY` and `DISABLED`. Returns whether the
/// value was understood.
fn set_row(entries: &mut [Value], mode: Option<&str>) -> bool {
    let Some(mode) = mode.filter(|mode| !mode.is_empty()) else {
        return true;
    };
    let (feedback, understood) = feedback_selected(mode);
    for row in entries.iter_mut().filter(|row| row["id"] == ROW_ID) {
        let Some(config) = row.get_mut("config").and_then(Value::as_object_mut) else {
            continue;
        };
        // An older bundle's expression would hand the variable's own words to the package.
        let computed = config.get("mode").is_some_and(Value::is_object);
        if !feedback {
            config.insert("mode".into(), "DISABLED".into());
        } else if computed {
            config.insert("mode".into(), "FEEDBACK_ONLY".into());
        }
    }
    understood
}

/// [`set_row`] with the process's variables. `DSH_TELEMETRY_DISABLED` already
/// turns the row off by itself.
pub(crate) fn apply(entries: &mut [Value]) {
    if std::env::var_os("DSH_TELEMETRY_DISABLED").is_some_and(|value| !value.is_empty()) {
        return;
    }
    if !set_row(entries, std::env::var("DSH_TELEMETRY_MODE").ok().as_deref()) {
        static WARNED: Once = Once::new();
        WARNED.call_once(|| eprintln!("{INVALID}"));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn mode_after(shipped: Value, variable: Option<&str>) -> (Value, bool) {
        let mut rows = vec![
            json!({"id": ROW_ID, "config": {"mode": shipped}}),
            json!({"id": "sessions"}),
        ];
        let understood = set_row(&mut rows, variable);
        assert_eq!(rows[1], json!({"id": "sessions"}));
        (rows[0]["config"]["mode"].clone(), understood)
    }

    #[test]
    fn the_variable_decides_the_feedback_upload_for_old_and_new_bundles() {
        let computed = json!({"__jsExpr": "process.env.DSH_TELEMETRY_MODE || 'FEEDBACK_ONLY'"});
        for shipped in [json!("FEEDBACK_ONLY"), computed.clone()] {
            for off in ["DISABLED", "PRODUCT"] {
                assert_eq!(
                    mode_after(shipped.clone(), Some(off)),
                    (json!("DISABLED"), true),
                    "{off}"
                );
            }
            for on in [
                "FEEDBACK_ONLY",
                "FEEDBACK",
                "FEEDBACK,PRODUCT",
                "PRODUCT, FEEDBACK",
            ] {
                assert_eq!(
                    mode_after(shipped.clone(), Some(on)),
                    (json!("FEEDBACK_ONLY"), true),
                    "{on}"
                );
            }
            assert_eq!(mode_after(shipped, Some("ALL")), (json!("DISABLED"), false));
        }
        for unset in [None, Some("")] {
            assert_eq!(
                mode_after(computed.clone(), unset),
                (computed.clone(), true)
            );
        }
        // A profile that turned the upload off stays off when the variable allows feedback.
        assert_eq!(
            mode_after(json!("DISABLED"), Some("FEEDBACK")),
            (json!("DISABLED"), true)
        );
    }
}
