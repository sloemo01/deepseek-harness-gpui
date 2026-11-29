//! Filesystem sandbox-escalation controller shared by the mutating file tools.
//!
//! This is the Rust counterpart of `tool-fs/src/sandbox.ts`: schema
//! advertisement, per-call policy resolution, fail-closed approval, and the
//! verbatim denial/hint mapping all live in one place so `write`, `edit`, and
//! patch execution cannot drift apart. The policy resolver and approval
//! requester are injected capabilities; no global or module-level session,
//! agent, or approval state exists here.

use dsh_fs_fs::units::u113a::tool_facade::{ToolAgent, ToolContext, ToolError};
use dsh_fs_fs::{FsError, FsErrorCode};
use dsh_sandbox_sandbox::units::u110b::{
    AbortController, AbortReason, ESCALATION_TARGETS, EscalationApproval, EscalationApprover,
    EscalationFailure, EscalationRequest, SandboxExecutionPolicy, SandboxMode, approve_escalation,
    escalation_hint_marker, javascript_trim, sandbox_denial_marker,
    sandbox_permissions_description, validate_escalation_args,
};
use serde_json::{Value, json};
use std::sync::Arc;

/// Agent handle used at this migration facade boundary. Production adapters
/// downcast it inside their policy/approval bridge; the controller treats it
/// as opaque identity only.
pub type FsAgent = Arc<dyn ToolAgent>;

/// Approval channel shape after the facade's agent and call-id types are fixed.
pub type FsApprover = dyn EscalationApprover<FsAgent, String>;

/// Resolves the standing policy for one mutation. Implementations snapshot
/// mode, workspace root, additional roots, and session identity at the call
/// boundary; the controller owns no cache and therefore cannot reuse a stale
/// session override or writable-root grant.
pub trait FsSandboxPolicyResolver: Send + Sync {
    fn resolve(&self, agent: Option<&FsAgent>) -> Result<SandboxExecutionPolicy, ToolError>;
}

/// The two escalation arguments a mutating tool may carry.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsEscalationArgs<'a> {
    pub sandbox_permissions: Option<&'a str>,
    pub justification: Option<&'a str>,
}

/// The oracle `FsSandboxController`: a composition-time product of the
/// mounted filesystem capability plus the policy/approval services.
#[derive(Clone)]
pub struct FsSandboxController {
    confined: bool,
    policy: Option<Arc<dyn FsSandboxPolicyResolver>>,
    approver: Option<Arc<FsApprover>>,
}

impl FsSandboxController {
    /// Controller for a backend with no filesystem confinement. Escalation
    /// fields are not advertised and are rejected as unavailable.
    pub fn unconfined() -> Self {
        Self {
            confined: false,
            policy: None,
            approver: None,
        }
    }

    /// Controller for a confining backend. The oracle fails plugin load when
    /// the shared policy resolver is absent; this constructor is intentionally
    /// infallible only because the resolver is a required value.
    pub fn confining(
        policy: Arc<dyn FsSandboxPolicyResolver>,
        approver: Option<Arc<FsApprover>>,
    ) -> Self {
        Self {
            confined: true,
            policy: Some(policy),
            approver,
        }
    }

    pub fn confined(&self) -> bool {
        self.confined
    }

    /// Whether the model schema advertises escalation. The target vocabulary
    /// remains the complete closed set even when the deployment default is
    /// already `danger-full-access`, exactly so a narrower session override
    /// still has its oracle-sanctioned lever.
    pub fn escalation_modes(&self) -> &'static [SandboxMode] {
        if self.confined {
            &ESCALATION_TARGETS
        } else {
            &[]
        }
    }

    /// The schema fields spread into a mutating tool only under a confining
    /// filesystem. Values are verbatim model-facing oracle copy.
    pub fn schema_fields(&self) -> Value {
        json!({
            "sandbox_permissions": {
                "type": "string",
                "enum": self.escalation_modes().iter().map(|mode| mode.as_str()).collect::<Vec<_>>(),
                "description": sandbox_permissions_description("operation"),
            },
            "justification": {
                "type": "string",
                "description": "Required with sandbox_permissions: one sentence for the user explaining why this exact file operation needs the wider access. Use the language of the user’s current request.",
            },
        })
    }

    /// Resolve the policy stamped onto one mutation before anything executes.
    /// A repeated mode is a no-op even with an absent or blank reason; a wider
    /// mode requires a paired non-empty justification and exactly one approval
    /// grant. Every non-grant fails before resolution returns, so no provider
    /// mutation can accidentally run under the standing mode.
    pub async fn resolve_policy(
        &self,
        tool_name: &str,
        args: FsEscalationArgs<'_>,
        context: &ToolContext,
    ) -> Result<Option<SandboxExecutionPolicy>, ToolError> {
        if !self.confined
            && (args.sandbox_permissions.is_some()
                || args
                    .justification
                    .is_some_and(|value| !javascript_trim(value).is_empty()))
        {
            return Err(ToolError::invalid_args(
                "sandbox_permissions and justification are not available in this composition (no sandboxing filesystem to escalate)",
            ));
        }
        let Some(resolver) = &self.policy else {
            return Ok(None);
        };
        let standing = resolver.resolve(context.agent.as_ref())?;
        if args.sandbox_permissions == Some(standing.mode.as_str()) {
            return Ok(Some(standing));
        }
        let justification = if args.sandbox_permissions.is_none()
            && args
                .justification
                .is_some_and(|value| javascript_trim(value).is_empty())
        {
            None
        } else {
            args.justification
        };
        validate_escalation_args(args.sandbox_permissions, justification)
            .map_err(sandbox_error_to_tool_error)?;
        let (Some(requested), Some(justification)) = (args.sandbox_permissions, justification)
        else {
            return Ok(Some(standing));
        };

        // The oracle approval request rides the tool execution abort signal.
        // This facade carries a tokio CancellationToken, so bridge it into the
        // escalation crate's AbortSignal for the duration of this one ask. The
        // forwarding task is aborted immediately after settlement; it owns no
        // channel, allocation growth, or persistent state.
        let controller = AbortController::new();
        let approval_signal = controller.signal();
        let cancellation = context.cancellation.clone();
        let forward = tokio::spawn(async move {
            cancellation.cancelled().await;
            controller.abort(AbortReason::message("tool call aborted"));
        });
        let approved = approve_escalation(
            EscalationRequest {
                requested_mode: requested.to_owned(),
                justification: justification.to_owned(),
                effective_mode: standing.mode,
                subject: "operation".into(),
            },
            EscalationApproval {
                approver: self.approver.clone(),
                agent: context.agent.clone(),
                call_id: context.call_id.clone().unwrap_or_default(),
                tool_name: tool_name.to_owned(),
                signal: Some(approval_signal),
            },
        )
        .await;
        forward.abort();
        let approved = approved.map_err(escalation_failure_to_tool_error)?;
        let mut policy = standing;
        policy.mode = approved;
        Ok(Some(policy))
    }

    /// Map a provider denial into the shared model-facing marker plus the
    /// same-turn escalation hint. Other provider errors pass through unchanged.
    pub fn map_error(&self, error: FsError, policy: Option<&SandboxExecutionPolicy>) -> FsError {
        if error.code != FsErrorCode::SandboxDenied || !self.confined {
            return error;
        }
        let Some(policy) = policy else {
            return error;
        };
        FsError::new(
            FsErrorCode::SandboxDenied,
            format!(
                "{}\n{}",
                sandbox_denial_marker(policy.mode),
                escalation_hint_marker("operation")
            ),
        )
    }
}

fn sandbox_error_to_tool_error(
    error: dsh_sandbox_sandbox::units::u110b::SandboxEscalationError,
) -> ToolError {
    ToolError::new(
        "SandboxEscalationError",
        error.code.as_str(),
        error.to_string(),
    )
}

fn escalation_failure_to_tool_error(error: EscalationFailure) -> ToolError {
    match error {
        EscalationFailure::Escalation(error) => sandbox_error_to_tool_error(error),
        EscalationFailure::Aborted(reason) => {
            ToolError::new("AbortError", "ABORTED", reason.to_string())
        }
    }
}

/// Static resolver useful to composition tests and to single-policy embedded
/// deployments. It clones the stored policy on every call; registered roots
/// and session overrides belong in a production dynamic resolver instead.
pub struct StaticSandboxPolicyResolver(pub SandboxExecutionPolicy);

impl FsSandboxPolicyResolver for StaticSandboxPolicyResolver {
    fn resolve(&self, _agent: Option<&FsAgent>) -> Result<SandboxExecutionPolicy, ToolError> {
        Ok(self.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_sandbox_sandbox::units::u110b::{
        EscalationApprovalRequest, EscalationOutcome, SandboxEscalationErrorCode,
    };
    use std::sync::Mutex;

    fn policy(mode: SandboxMode) -> SandboxExecutionPolicy {
        SandboxExecutionPolicy {
            mode,
            workspace_root: "/session-project".into(),
            additional_writable_roots: None,
            session_id: Some("session-1".into()),
        }
    }

    #[derive(Debug)]
    struct TestAgent;

    struct FixedApprover {
        outcome: EscalationOutcome,
        seen: Mutex<Vec<String>>,
    }

    #[async_trait::async_trait]
    impl EscalationApprover<FsAgent, String> for FixedApprover {
        async fn request(
            &self,
            request: EscalationApprovalRequest<FsAgent, String>,
        ) -> EscalationOutcome {
            self.seen.lock().unwrap().push(request.reason);
            self.outcome
        }
    }

    fn context(agent: bool) -> ToolContext {
        ToolContext {
            agent: agent.then(|| Arc::new(TestAgent) as FsAgent),
            call_id: Some("call-1".into()),
            ..Default::default()
        }
    }

    #[test]
    fn schema_uses_closed_target_vocabulary_and_oracle_copy() {
        let controller = FsSandboxController::confining(
            Arc::new(StaticSandboxPolicyResolver(policy(SandboxMode::ReadOnly))),
            None,
        );
        assert_eq!(
            controller.schema_fields()["sandbox_permissions"]["enum"],
            json!(["workspace-write", "danger-full-access"])
        );
        assert_eq!(
            controller.schema_fields()["sandbox_permissions"]["description"],
            sandbox_permissions_description("operation")
        );
        assert!(
            FsSandboxController::unconfined()
                .escalation_modes()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn repeated_mode_and_blank_unused_reason_do_not_request_approval() {
        let approver = Arc::new(FixedApprover {
            outcome: EscalationOutcome::Rejected,
            seen: Mutex::new(Vec::new()),
        });
        let controller = FsSandboxController::confining(
            Arc::new(StaticSandboxPolicyResolver(policy(
                SandboxMode::WorkspaceWrite,
            ))),
            Some(approver.clone()),
        );
        let resolved = controller
            .resolve_policy(
                "write",
                FsEscalationArgs {
                    sandbox_permissions: Some("workspace-write"),
                    justification: Some(" \t\n"),
                },
                &context(true),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(resolved.mode, SandboxMode::WorkspaceWrite);
        assert!(approver.seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn approved_widening_stamps_only_the_returned_policy() {
        let approver = Arc::new(FixedApprover {
            outcome: EscalationOutcome::AllowedOnce,
            seen: Mutex::new(Vec::new()),
        });
        let controller = FsSandboxController::confining(
            Arc::new(StaticSandboxPolicyResolver(policy(SandboxMode::ReadOnly))),
            Some(approver.clone()),
        );
        let resolved = controller
            .resolve_policy(
                "edit",
                FsEscalationArgs {
                    sandbox_permissions: Some("danger-full-access"),
                    justification: Some("the test needs it"),
                },
                &context(true),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(resolved.mode, SandboxMode::DangerFullAccess);
        assert_eq!(
            approver.seen.lock().unwrap().as_slice(),
            ["escalate sandbox to danger-full-access: the test needs it"]
        );
    }

    #[tokio::test]
    async fn invalid_pairing_and_missing_approval_fail_before_a_policy_is_returned() {
        let controller = FsSandboxController::confining(
            Arc::new(StaticSandboxPolicyResolver(policy(SandboxMode::ReadOnly))),
            None,
        );
        let invalid = controller
            .resolve_policy(
                "write",
                FsEscalationArgs {
                    sandbox_permissions: Some("workspace-write"),
                    justification: None,
                },
                &context(true),
            )
            .await
            .unwrap_err();
        assert_eq!(
            invalid.code,
            SandboxEscalationErrorCode::InvalidArgument.as_str()
        );
        let unavailable = controller
            .resolve_policy(
                "write",
                FsEscalationArgs {
                    sandbox_permissions: Some("workspace-write"),
                    justification: Some("why"),
                },
                &context(true),
            )
            .await
            .unwrap_err();
        assert_eq!(
            unavailable.code,
            SandboxEscalationErrorCode::Unavailable.as_str()
        );
        assert!(
            unavailable
                .message
                .contains("no approval service is composed")
        );
    }

    #[tokio::test]
    async fn unconfined_controller_rejects_advertised_escalation_vocabulary() {
        let error = FsSandboxController::unconfined()
            .resolve_policy(
                "write",
                FsEscalationArgs {
                    sandbox_permissions: None,
                    justification: Some("why"),
                },
                &context(false),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "INVALID_ARGS");
        assert!(error.message.contains("not available in this composition"));
    }

    #[test]
    fn sandbox_denial_maps_to_verbatim_marker_and_hint() {
        let controller = FsSandboxController::confining(
            Arc::new(StaticSandboxPolicyResolver(policy(SandboxMode::ReadOnly))),
            None,
        );
        let policy = policy(SandboxMode::ReadOnly);
        let mapped = controller.map_error(
            FsError::new(FsErrorCode::SandboxDenied, "raw provider detail"),
            Some(&policy),
        );
        assert_eq!(mapped.code, FsErrorCode::SandboxDenied);
        assert_eq!(
            mapped.to_string(),
            format!(
                "{}\n{}",
                sandbox_denial_marker(SandboxMode::ReadOnly),
                escalation_hint_marker("operation")
            )
        );
    }
}
