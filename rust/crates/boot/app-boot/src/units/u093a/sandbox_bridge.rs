//! Worker projection owner for the oracle `ctx.sandbox` service.
//!
//! Legacy rows (worktree, forge, the Node PTC runtime) call
//! `ctx.sandbox.confine(argv, policy, signal)`. Inside the worker the service is
//! a projection whose `confine` crosses the transport here; this handler
//! resolves the native `sandbox` provider from a weak service view at call
//! time and returns the oracle `ConfinedArgv` shape. Failures cross as the
//! `{code, message}` envelope the worker rebuilds into the oracle error
//! classes.

use std::path::PathBuf;
use std::str::FromStr;

use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::tokio;
use dsh_sandbox_sandbox::units::u110b::{Enforcement, SandboxMode};
use dsh_sandbox_sandbox_local::units::u110b::{
    LocalSandboxError, LocalSandboxPolicy, LocalSandboxProvider, RunnerFailureRule,
};

const PREFIX: &str = "sandbox/";

/// Host-side owner of worker `sandbox` projection operations.
pub struct SandboxBridgeHandler {
    services: WeakServices,
}

impl SandboxBridgeHandler {
    pub fn new(services: WeakServices) -> Self {
        Self { services }
    }

    async fn confine(&self, params: Value) -> Result<Value, String> {
        let provider = self
            .services
            .get::<LocalSandboxProvider>("sandbox")
            .ok_or_else(|| coded("SANDBOX_UNAVAILABLE", "sandbox service is not available"))?;
        let argv = params
            .get("argv")
            .and_then(Value::as_array)
            .ok_or_else(|| coded("TypeError", "sandbox.confine expects an argv array"))?
            .iter()
            .map(|arg| arg.as_str().map(std::ffi::OsString::from))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| coded("TypeError", "sandbox.confine argv entries must be strings"))?;
        let policy = policy_of(params.get("policy"))?;
        let confined = tokio::task::spawn_blocking(move || provider.confine_detailed(&argv, &policy, None))
            .await
            .map_err(|error| coded("SANDBOX_PREPARATION_FAILED", &error.to_string()))?
            .map_err(|error| local_error(&error))?;
        Ok(confined_json(
            &confined.argv,
            confined.enforcement,
            confined.denial_signatures,
            confined.runner_failure_rules,
        ))
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for SandboxBridgeHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        match method {
            "confine" => self.confine(params).await.map(Some),
            "describe" => Ok(Some(
                self.services
                    .get::<LocalSandboxProvider>("sandbox")
                    .and_then(|provider| provider.describe())
                    .map_or(Value::Null, |(runner, enforcement)| {
                        json!({ "runner": runner.name(), "enforcement": enforcement_name(enforcement) })
                    }),
            )),
            other => Err(format!("unknown sandbox operation {other}")),
        }
    }
}

fn coded(code: &str, message: &str) -> String {
    json!({ "code": code, "message": message }).to_string()
}

fn local_error(error: &LocalSandboxError) -> String {
    coded(error.code(), &error.to_string())
}

fn policy_of(value: Option<&Value>) -> Result<LocalSandboxPolicy, String> {
    let policy = value
        .and_then(Value::as_object)
        .ok_or_else(|| coded("TypeError", "sandbox.confine expects a policy object"))?;
    let mode = policy
        .get("mode")
        .and_then(Value::as_str)
        .and_then(|mode| SandboxMode::from_str(mode).ok())
        .ok_or_else(|| coded("TypeError", "sandbox.confine policy.mode is not a sandbox mode"))?;
    let workspace_root = policy
        .get("workspaceRoot")
        .and_then(Value::as_str)
        .ok_or_else(|| coded("TypeError", "sandbox.confine policy.workspaceRoot must be a string"))?;
    let additional_writable_roots = match policy.get("additionalWritableRoots") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(roots)) => roots
            .iter()
            .map(|root| root.as_str().map(PathBuf::from))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                coded(
                    "TypeError",
                    "sandbox.confine policy.additionalWritableRoots entries must be strings",
                )
            })?,
        Some(_) => {
            return Err(coded(
                "TypeError",
                "sandbox.confine policy.additionalWritableRoots must be an array",
            ));
        }
    };
    Ok(LocalSandboxPolicy {
        mode,
        workspace_root: PathBuf::from(workspace_root),
        additional_writable_roots,
        session_id: policy
            .get("sessionId")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

fn enforcement_name(enforcement: Enforcement) -> &'static str {
    match enforcement {
        Enforcement::Full => "full",
        Enforcement::Partial => "partial",
    }
}

fn confined_json(
    argv: &[std::ffi::OsString],
    enforcement: Enforcement,
    denial_signatures: Vec<String>,
    runner_failure_rules: Vec<RunnerFailureRule>,
) -> Value {
    let enforcement = enforcement_name(enforcement);
    let rules = runner_failure_rules
        .into_iter()
        .map(|rule| {
            let mut entry = json!({ "fatalSignatures": rule.fatal_signatures });
            if let Some(codes) = rule.allowed_exit_codes {
                entry["allowedExitCodes"] = json!(codes);
            }
            if let Some(lines) = rule.informational_lines {
                entry["informationalLines"] = json!(lines);
            }
            entry
        })
        .collect::<Vec<_>>();
    json!({
        "argv": argv
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
        "enforcement": enforcement,
        "denialSignatures": denial_signatures,
        "runnerFailureRules": rules,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_parses_the_oracle_wire_shape() {
        let policy = policy_of(Some(&json!({
            "mode": "workspace-write",
            "workspaceRoot": "/work",
            "additionalWritableRoots": ["/extra"],
            "sessionId": "s1",
        })))
        .unwrap();
        assert_eq!(policy.mode, SandboxMode::WorkspaceWrite);
        assert_eq!(policy.workspace_root, PathBuf::from("/work"));
        assert_eq!(policy.additional_writable_roots, vec![PathBuf::from("/extra")]);
        assert_eq!(policy.session_id.as_deref(), Some("s1"));
        let error = policy_of(Some(&json!({ "mode": "bogus", "workspaceRoot": "/w" }))).unwrap_err();
        assert!(error.contains("\"code\":\"TypeError\""), "{error}");
    }

    #[test]
    fn confined_result_uses_the_oracle_field_names() {
        let value = confined_json(
            &["sandbox-exec".into(), "--".into(), "git".into()],
            Enforcement::Full,
            vec!["operation not permitted".into()],
            vec![RunnerFailureRule {
                allowed_exit_codes: Some(vec![71]),
                fatal_signatures: vec!["sandbox_apply".into()],
                informational_lines: None,
            }],
        );
        assert_eq!(
            value,
            json!({
                "argv": ["sandbox-exec", "--", "git"],
                "enforcement": "full",
                "denialSignatures": ["operation not permitted"],
                "runnerFailureRules": [{ "allowedExitCodes": [71], "fatalSignatures": ["sandbox_apply"] }],
            })
        );
    }
}
