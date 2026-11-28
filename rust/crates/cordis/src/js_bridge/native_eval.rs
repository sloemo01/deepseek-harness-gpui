//! Native evaluation fast path for the exact deployment expressions shipped in
//! the first-party base and web-app bundle patches.
//!
//! Oracle behavior remains the Node.js worker in `node_worker.rs`: every
//! unrecognized expression falls through to that evaluator unchanged. The
//! recognized forms below are total, deterministic JSON/environment/path
//! expressions whose JavaScript semantics are represented exactly here. This
//! keeps the standard desktop boot from spawning a tens-of-MiB V8 process only
//! to evaluate static deployment wiring, while arbitrary user/profile `!!js`
//! expressions keep the full JavaScript evaluator.

use super::{EvalScope, EvalValue};
use serde_json::Value;
use std::path::PathBuf;

fn truthy(value: &EvalValue) -> bool {
    value.is_truthy()
}

fn nullish(value: &EvalValue) -> bool {
    matches!(value, EvalValue::Undefined | EvalValue::Value(Value::Null))
}

fn env_value<'a>(scope: &'a EvalScope, name: &str) -> EvalValue {
    scope.env.get(name).map_or(EvalValue::Undefined, |value| {
        EvalValue::Value(Value::String(value.clone()))
    })
}

fn service_value(scope: &EvalScope, name: &str) -> EvalValue {
    if let Some(value) = scope.services.get(name) {
        return EvalValue::Value(value.clone());
    }
    if scope.service_names.iter().any(|service| service == name) {
        // `EvalScope::merge_context` represents a native non-JSON service as
        // present but opaque. The worker exposes `{}` for that same case.
        return EvalValue::Value(Value::Object(serde_json::Map::new()));
    }
    EvalValue::Undefined
}

fn property(value: &EvalValue, key: &str) -> EvalValue {
    match value {
        EvalValue::Value(Value::Object(map)) => {
            map.get(key).map_or(EvalValue::Undefined, |value| {
                EvalValue::Value(value.clone())
            })
        }
        _ => EvalValue::Undefined,
    }
}

fn profile_context(scope: &EvalScope) -> EvalValue {
    service_value(scope, "profileContext")
}

fn profile_name_is_desktop(scope: &EvalScope) -> bool {
    matches!(
        property(&profile_context(scope), "name"),
        EvalValue::Value(Value::String(ref name)) if name == "desktop"
    )
}

fn platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "freebsd") {
        "freebsd"
    } else {
        // Node reports lowercase platform names. The shipped deployment
        // expressions distinguish only win32/darwin; unsupported unix variants
        // need a stable non-matching value rather than a fallback spawn.
        "unknown"
    }
}

fn expand_tilde(input: &str, home: Option<&str>) -> String {
    if input == "~" {
        return home.unwrap_or(input).to_owned();
    }
    for prefix in ["~/", "~\\"] {
        if let Some(rest) = input.strip_prefix(prefix) {
            if let Some(home) = home {
                return format!("{home}/{rest}");
            }
        }
    }
    input.to_owned()
}

fn resolve_configured_home(raw: &str, env_home: Option<&str>) -> PathBuf {
    let expanded = expand_tilde(raw.trim(), env_home);
    let path = PathBuf::from(expanded);
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("/"))
            .join(path)
    }
}

fn resolve_dsh_home(scope: &EvalScope) -> PathBuf {
    if let Some(home) = &scope.dsh_home {
        return resolve_configured_home(
            &home.to_string_lossy(),
            scope.env.get("HOME").map(String::as_str),
        );
    }
    if let Some(raw) = scope
        .env
        .get("DSH_HOME")
        .filter(|value| !value.trim().is_empty())
    {
        return resolve_configured_home(raw, scope.env.get("HOME").map(String::as_str));
    }
    scope
        .env
        .get("HOME")
        .map_or_else(std::env::temp_dir, |home| PathBuf::from(home).join(".dsh"))
}

fn dsh_home_path(scope: &EvalScope, segments: &[&str]) -> EvalValue {
    let mut path = resolve_dsh_home(scope);
    for segment in segments {
        path.push(segment);
    }
    EvalValue::Value(Value::String(path.to_string_lossy().into_owned()))
}

fn cwd(scope: &EvalScope) -> EvalValue {
    let path = scope
        .cwd
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));
    EvalValue::Value(Value::String(path.to_string_lossy().into_owned()))
}

fn env_or_else(scope: &EvalScope, name: &str, fallback: &str) -> EvalValue {
    let value = env_value(scope, name);
    if truthy(&value) {
        value
    } else {
        EvalValue::Value(Value::String(fallback.to_owned()))
    }
}

fn env_nullish_or_else(scope: &EvalScope, name: &str, fallback: &str) -> EvalValue {
    let value = env_value(scope, name);
    if nullish(&value) {
        EvalValue::Value(Value::String(fallback.to_owned()))
    } else {
        value
    }
}

fn web_startup(scope: &EvalScope) -> Option<EvalValue> {
    let value = service_value(scope, "webStartup");
    // `ctx.webStartup.property` throws in JavaScript when the service value is
    // nullish. Leave that error behavior to the worker rather than converting
    // it into a successful undefined/default result here.
    (!matches!(value, EvalValue::Undefined | EvalValue::Value(Value::Null))).then_some(value)
}

fn web_startup_property(scope: &EvalScope, key: &str) -> Option<EvalValue> {
    web_startup(scope).map(|startup| property(&startup, key))
}

fn web_startup_nullish_or_else(scope: &EvalScope, key: &str, fallback: Value) -> Option<EvalValue> {
    web_startup_property(scope, key).map(|value| {
        if nullish(&value) {
            EvalValue::Value(fallback)
        } else {
            value
        }
    })
}

fn direct_env_expression(expr: &str, scope: &EvalScope) -> Option<EvalValue> {
    let name = expr.strip_prefix("process.env.")?;
    if name.is_empty()
        || !name
            .chars()
            .all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(env_value(scope, name))
}

/// Evaluate one recognized first-party deployment expression.
///
/// `None` is not an error; it means the expression is outside the exactly
/// represented subset and must use the JavaScript worker.
pub(crate) fn evaluate_first_party_expression(expr: &str, scope: &EvalScope) -> Option<EvalValue> {
    let expr = expr.trim();
    if let Some(value) = direct_env_expression(expr, scope) {
        return Some(value);
    }
    match expr {
        "!ctx.get('profileContext')" => Some(EvalValue::Value(Value::Bool(!truthy(
            &profile_context(scope),
        )))),
        "ctx.get('profileContext')?.name === 'desktop' && ['darwin', 'win32'].includes(process.platform) ? process.platform : null" =>
        {
            let desktop_platform = matches!(platform(), "darwin" | "win32");
            Some(if profile_name_is_desktop(scope) && desktop_platform {
                EvalValue::Value(Value::String(platform().to_owned()))
            } else {
                EvalValue::Value(Value::Null)
            })
        }
        "dshHomePath('sessions')" => Some(dsh_home_path(scope, &["sessions"])),
        "dshHomePath('storages')" => Some(dsh_home_path(scope, &["storages"])),
        "dshHomePath('office-kit', 'outputs')" => {
            Some(dsh_home_path(scope, &["office-kit", "outputs"]))
        }
        "dshHomePath('dsh-runtimes', 'dsh-primary-runtime')" => Some(dsh_home_path(
            scope,
            &["dsh-runtimes", "dsh-primary-runtime"],
        )),
        "process.env.DSH_TELEMETRY_MODE || 'FEEDBACK_ONLY'" => {
            Some(env_or_else(scope, "DSH_TELEMETRY_MODE", "FEEDBACK_ONLY"))
        }
        "process.env.DSH_TELEMETRY_OTLP_URL ?? 'https://dsh-otel-collector.deepseeksvc.com/v1/logs'" => {
            Some(env_nullish_or_else(
                scope,
                "DSH_TELEMETRY_OTLP_URL",
                "https://dsh-otel-collector.deepseeksvc.com/v1/logs",
            ))
        }
        "process.env.DSH_PERMISSION_MODE ?? 'workspace-write'" => Some(env_nullish_or_else(
            scope,
            "DSH_PERMISSION_MODE",
            "workspace-write",
        )),
        "process.cwd()" => Some(cwd(scope)),
        "process.platform === 'win32'" => {
            Some(EvalValue::Value(Value::Bool(platform() == "win32")))
        }
        "process.platform !== 'win32'" => {
            Some(EvalValue::Value(Value::Bool(platform() != "win32")))
        }
        "(process.env.DSH_PERMISSION_MODE ?? 'workspace-write') === 'danger-full-access' ? 'never' : 'ask'" =>
        {
            let mode = env_nullish_or_else(scope, "DSH_PERMISSION_MODE", "workspace-write");
            let danger = matches!(mode, EvalValue::Value(Value::String(ref value)) if value == "danger-full-access");
            Some(EvalValue::Value(Value::String(
                if danger { "never" } else { "ask" }.to_owned(),
            )))
        }
        "ctx.get('profileContext')?.name !== 'desktop'" => Some(EvalValue::Value(Value::Bool(
            !profile_name_is_desktop(scope),
        ))),
        "ctx.get('profileContext')?.name !== 'desktop' || !process.env.DSH_PRIMARY_RUNTIME" => {
            let primary_runtime = env_value(scope, "DSH_PRIMARY_RUNTIME");
            Some(EvalValue::Value(Value::Bool(
                !profile_name_is_desktop(scope) || !truthy(&primary_runtime),
            )))
        }
        "ctx.get('profileContext')?.name === 'desktop' && process.env.DSH_PRIMARY_RUNTIME ? 'workspace-dependencies' : 'user'" =>
        {
            let primary_runtime = env_value(scope, "DSH_PRIMARY_RUNTIME");
            Some(EvalValue::Value(Value::String(
                if profile_name_is_desktop(scope) && truthy(&primary_runtime) {
                    "workspace-dependencies"
                } else {
                    "user"
                }
                .to_owned(),
            )))
        }
        "ctx.webStartup.host ?? '127.0.0.1'" => {
            web_startup_nullish_or_else(scope, "host", Value::String("127.0.0.1".to_owned()))
        }
        "ctx.webStartup.port ?? 3080" => web_startup_nullish_or_else(
            scope,
            "port",
            Value::Number(serde_json::Number::from(3080)),
        ),
        "ctx.webStartup.tls" => web_startup_property(scope, "tls"),
        "ctx.webStartup.publicUrl" => web_startup_property(scope, "publicUrl"),
        "ctx.webStartup.openBrowser" => web_startup_property(scope, "openBrowser"),
        "ctx.webStartup.trustedHosts" => web_startup_property(scope, "trustedHosts"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn desktop_scope() -> EvalScope {
        EvalScope::new()
            .with_dsh_home("/tmp/dsh-home")
            .with_cwd("/tmp/project")
            .with_service("profileContext", json!({"name":"desktop"}))
            .with_service(
                "webStartup",
                json!({"host":"0.0.0.0","port":null,"tls":null,"publicUrl":null,"openBrowser":false,"trustedHosts":[]}),
            )
    }

    fn json(value: EvalValue) -> Value {
        value.into_json()
    }

    #[test]
    fn first_party_profile_and_platform_expressions_match_node_semantics() {
        let scope = desktop_scope();
        assert_eq!(
            json(evaluate_first_party_expression("!ctx.get('profileContext')", &scope).unwrap()),
            json!(false)
        );
        assert_eq!(
            json(
                evaluate_first_party_expression(
                    "ctx.get('profileContext')?.name !== 'desktop'",
                    &scope
                )
                .unwrap()
            ),
            json!(false)
        );
        assert_eq!(
            json(evaluate_first_party_expression("process.platform !== 'win32'", &scope).unwrap()),
            json!(cfg!(not(target_os = "windows")))
        );
    }

    #[test]
    fn first_party_environment_nullish_and_truthy_distinction_is_preserved() {
        let scope = desktop_scope().with_env("DSH_PERMISSION_MODE", "");
        assert_eq!(
            json(
                evaluate_first_party_expression(
                    "process.env.DSH_PERMISSION_MODE ?? 'workspace-write'",
                    &scope
                )
                .unwrap()
            ),
            json!("")
        );
        assert_eq!(
            json(
                evaluate_first_party_expression(
                    "process.env.DSH_TELEMETRY_MODE || 'FEEDBACK_ONLY'",
                    &scope
                )
                .unwrap()
            ),
            json!("FEEDBACK_ONLY")
        );
    }

    #[test]
    fn first_party_paths_and_web_startup_values_do_not_spawn_worker() {
        let scope = desktop_scope();
        assert_eq!(
            json(evaluate_first_party_expression("dshHomePath('sessions')", &scope).unwrap()),
            json!("/tmp/dsh-home/sessions")
        );
        assert_eq!(
            json(evaluate_first_party_expression("process.cwd()", &scope).unwrap()),
            json!("/tmp/project")
        );
        assert_eq!(
            json(
                evaluate_first_party_expression("ctx.webStartup.host ?? '127.0.0.1'", &scope)
                    .unwrap()
            ),
            json!("0.0.0.0")
        );
        assert_eq!(
            json(evaluate_first_party_expression("ctx.webStartup.port ?? 3080", &scope).unwrap()),
            json!(3080)
        );
        assert_eq!(
            json(evaluate_first_party_expression("ctx.webStartup.trustedHosts", &scope).unwrap()),
            json!([])
        );
    }

    #[test]
    fn unrecognized_expressions_fall_back_to_javascript() {
        let scope = desktop_scope();
        assert!(evaluate_first_party_expression("20 + 22", &scope).is_none());
        assert!(
            evaluate_first_party_expression(
                "ctx.webStartup.host ?? '127.0.0.1'",
                &EvalScope::new()
            )
            .is_none()
        );
    }
}
