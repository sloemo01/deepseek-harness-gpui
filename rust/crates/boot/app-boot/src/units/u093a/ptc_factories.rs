//! Native composition of PTC execution: `@deepseek-ai/dsh-ptc-runtime-node`
//! provides the `ptcRuntime` service and `@deepseek-ai/dsh-tool-executor-ptc`
//! selects `run_code` execution in the mounting scope. Both reuse the
//! composition's `sandbox`, `sandboxPolicy`, and `approval` services; a missing
//! `sandboxPolicy` fails the call with the same context error as the oracle,
//! and an unusable sandbox backend settles as a `sandbox-unavailable` run failure.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_core_agent::Agent;
use dsh_core_system_prompt::units::u042a::{ContributionText, PromptSection, SystemPrompt};
use dsh_core_tool_executor_ptc::executor::{PtcExecutor, PLUGIN_NAME};
use dsh_core_tool_executor_ptc::run_code::{PtcHost, RunCodeConfig, context_unavailable};
use dsh_core_tools::units::u022a::{TOOL_REGISTRATION_SCOPE_SERVICE, ToolRegistry};
use dsh_core_tools::units::u022b::{
    HarnessError, ToolExecutor, ToolPromptSectionText, ToolRunContext,
};
use dsh_interaction_user_approval::units::u009c::ApprovalService as UserApprovalService;
use dsh_prelude::serde_json::Value;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
};
use dsh_ptc_runtime_ptc_runtime::units::u107b as ptc;
use dsh_ptc_runtime_ptc_runtime_node::node_runtime::{NodePtcRuntime, NodeRuntimeConfig};
use dsh_sandbox_sandbox::units::u110b::{
    AbortController, AbortReason, EscalationApproval, EscalationApprover, EscalationRequest,
    SandboxMode, approve_escalation,
};
use dsh_sandbox_sandbox_local::units::u110b::LocalSandboxProvider;
use dsh_sandbox_sandbox_policy::units::u106c::service::SandboxPolicyService;
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};

use super::sandbox_factories::{ComposedEscalationApprover, escalation_failure_to_harness};

/// `ptcRuntime` service value; `Arc<dyn PtcRuntime>` cannot be stored by concrete type.
pub struct PtcRuntimeService(pub Arc<dyn ptc::PtcRuntime>);

fn ptc_mode(mode: SandboxMode) -> ptc::SandboxMode {
    match mode {
        SandboxMode::ReadOnly => ptc::SandboxMode::ReadOnly,
        SandboxMode::WorkspaceWrite => ptc::SandboxMode::WorkspaceWrite,
        SandboxMode::DangerFullAccess => ptc::SandboxMode::DangerFullAccess,
    }
}

fn sandbox_mode(mode: ptc::SandboxMode) -> SandboxMode {
    match mode {
        ptc::SandboxMode::ReadOnly => SandboxMode::ReadOnly,
        ptc::SandboxMode::WorkspaceWrite => SandboxMode::WorkspaceWrite,
        ptc::SandboxMode::DangerFullAccess => SandboxMode::DangerFullAccess,
    }
}

fn number(config: &Value, key: &str, default: f64) -> Result<f64> {
    match config.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_f64()
            .filter(|number| number.is_finite() && *number > 0.0)
            .ok_or_else(|| anyhow!("ptc-runtime-node: {key} must be positive and finite")),
    }
}

struct PtcRuntimeNodePlugin {
    config: NodeRuntimeConfig,
}

#[async_trait]
impl Plugin for PtcRuntimeNodePlugin {
    fn name(&self) -> &'static str {
        "ptc-runtime-node"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let sandbox = ctx
            .get::<LocalSandboxProvider>("sandbox")
            .ok_or_else(|| anyhow!("ptc-runtime-node: missing required service sandbox"))?;
        let policy = ctx.get::<SandboxPolicyService>("sandboxPolicy").ok_or_else(|| {
            anyhow!("ptc-runtime-node: missing required service sandboxPolicy")
        })?;
        let mut config = self.config.clone();
        config.default_mode = ptc_mode(policy.default_mode());
        let runtime: Arc<dyn ptc::PtcRuntime> = Arc::new(NodePtcRuntime::new(config, sandbox));
        ctx.provide("ptcRuntime", Arc::new(PtcRuntimeService(runtime)))?;
        Ok(())
    }
}

struct PtcRuntimeNodeFactory([String; 2]);

impl NativeFactory for PtcRuntimeNodeFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let defaults = NodeRuntimeConfig::default();
        let launch = config.get("launch").cloned().unwrap_or(Value::Null);
        let mut parsed = NodeRuntimeConfig {
            timeout_ms: number(&config, "timeoutMs", defaults.timeout_ms)?,
            max_timeout_ms: number(&config, "maxTimeoutMs", defaults.max_timeout_ms)?,
            max_output_bytes: number(&config, "maxOutputBytes", defaults.max_output_bytes as f64)?
                as usize,
            max_old_generation_size_mb: number(
                &config,
                "maxOldGenerationSizeMb",
                f64::from(defaults.max_old_generation_size_mb),
            )? as u32,
            grace_ms: number(&config, "graceMs", defaults.grace_ms as f64)? as u64,
            ..defaults
        };
        if let Some(executable) = launch.get("executable").and_then(Value::as_str) {
            parsed.executable = executable.into();
        }
        if parsed.max_output_bytes < 4 {
            return Err(anyhow!("ptc-runtime-node: maxOutputBytes must be an integer of at least 4"));
        }
        Ok(Arc::new(PtcRuntimeNodePlugin { config: parsed }))
    }
}

/// Reads composition services on each call; held by the executor for its lifetime.
struct ComposedPtcHost {
    services: WeakServices,
}

#[async_trait]
impl PtcHost for ComposedPtcHost {
    fn runtime(&self) -> Result<Arc<dyn ptc::PtcRuntime>, HarnessError> {
        self.services
            .get::<PtcRuntimeService>("ptcRuntime")
            .map(|service| service.0.clone())
            .ok_or_else(|| {
                context_unavailable("dsh-tools: mode \"ptc\" requires a PTC runtime — load a ctx.ptcRuntime implementation (e.g. @deepseek-ai/dsh-ptc-runtime-node) or load @deepseek-ai/dsh-tool-executor-native")
            })
    }

    fn sandbox_policy(
        &self,
        agent: Option<&Arc<Agent>>,
    ) -> Result<ptc::SandboxExecutionPolicy, HarnessError> {
        let service = self
            .services
            .get::<SandboxPolicyService>("sandboxPolicy")
            .ok_or_else(|| context_unavailable("dsh-tools: confined PTC runtime requires sandboxPolicy"))?;
        let policy = service
            .resolve(agent, None)
            .map_err(|message| HarnessError::harness(message, "SANDBOX_POLICY_UNAVAILABLE"))?;
        Ok(ptc::SandboxExecutionPolicy {
            mode: ptc_mode(policy.mode),
            workspace_root: policy.workspace_root.to_string_lossy().into_owned(),
            additional_writable_roots: Some(
                policy
                    .additional_writable_roots
                    .iter()
                    .map(|root| root.to_string_lossy().into_owned())
                    .collect(),
            ),
            session_id: policy.session_id.map(ptc::SessionId::new),
        })
    }

    async fn approve_escalation(
        &self,
        exec: &ToolRunContext,
        requested_mode: &str,
        justification: &str,
        effective_mode: ptc::SandboxMode,
    ) -> Result<ptc::SandboxMode, HarnessError> {
        let controller = AbortController::new();
        let approval_signal = controller.signal();
        let tool_signal = exec.signal();
        let forward = dsh_prelude::tokio::spawn(async move {
            tool_signal.wait().await;
            let reason = tool_signal.reason().unwrap_or_else(|| {
                HarnessError::abort(
                    "tool call aborted",
                    dsh_core_tools::units::u022b::TOOL_ABORTED,
                )
            });
            controller.abort(AbortReason::new(reason));
        });
        let approved = approve_escalation(
            EscalationRequest {
                requested_mode: requested_mode.to_owned(),
                justification: justification.to_owned(),
                effective_mode: sandbox_mode(effective_mode),
                subject: "program".into(),
            },
            EscalationApproval {
                approver: self
                    .services
                    .get::<UserApprovalService>("approval")
                    .map(|service| {
                        Arc::new(ComposedEscalationApprover { service })
                            as Arc<dyn EscalationApprover<Arc<Agent>, String>>
                    }),
                agent: exec.agent.clone(),
                call_id: exec.call_id.clone(),
                tool_name: dsh_core_tools::units::u022b::RUN_CODE_NAME.into(),
                signal: Some(approval_signal),
            },
        )
        .await;
        forward.abort();
        let approved = approved.map_err(escalation_failure_to_harness)?;
        Ok(ptc_mode(approved))
    }
}

struct ToolExecutorPtcPlugin {
    config: RunCodeConfig,
}

#[async_trait]
impl Plugin for ToolExecutorPtcPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = ctx
            .get::<ToolRegistry>("tools")
            .ok_or_else(|| anyhow!("{PLUGIN_NAME}: missing required service tools"))?;
        let system_prompt = ctx
            .get::<SystemPrompt>("systemPrompt")
            .ok_or_else(|| anyhow!("{PLUGIN_NAME}: missing required service systemPrompt"))?;
        let scope = ctx
            .get::<dsh_core_scope::units::u041a::ScopeKey>(TOOL_REGISTRATION_SCOPE_SERVICE)
            .as_deref()
            .copied();
        let host = Arc::new(ComposedPtcHost { services: ctx.weak_services() });
        let executor = PtcExecutor::new(registry.clone(), host, self.config)
            .map_err(|error| anyhow!(error.to_string()))?;
        for section in executor.sections() {
            let text = match &section.text {
                ToolPromptSectionText::Static(text) => ContributionText::Static(text.clone()),
                ToolPromptSectionText::Dynamic(_) => {
                    let section_text = section.text.clone();
                    let registry = registry.clone();
                    ContributionText::Dynamic(Arc::new(move |context| {
                        Ok(section_text.render(&registry.definitions(context.scope)))
                    }))
                }
            };
            let mut prompt = PromptSection::static_text(section.name.clone(), section.order as i64, "");
            prompt.text = text;
            prompt.interpolate = section.interpolate;
            system_prompt
                .section(ctx, scope, prompt)
                .map_err(|error| anyhow!(error.to_string()))?;
        }
        let registration = registry
            .set_executor(scope, Arc::new(executor))
            .map_err(|error| anyhow!(error.to_string()))?;
        ctx.effect(move || async move {
            drop(registration);
        })?;
        Ok(())
    }
}

struct ToolExecutorPtcFactory([String; 3]);

impl NativeFactory for ToolExecutorPtcFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let defaults = RunCodeConfig::default();
        let natural = |key: &str, default: usize| -> Result<usize> {
            match config.get(key) {
                None | Some(Value::Null) => Ok(default),
                Some(value) => value
                    .as_u64()
                    .filter(|number| *number >= 1)
                    .map(|number| number as usize)
                    .ok_or_else(|| anyhow!("{PLUGIN_NAME}: {key} must be a natural number of at least 1")),
            }
        };
        Ok(Arc::new(ToolExecutorPtcPlugin {
            config: RunCodeConfig {
                max_sub_calls_per_minute: natural("maxSubCallsPerMinute", defaults.max_sub_calls_per_minute)?,
                max_parallel_sub_calls: natural("maxParallelSubCalls", defaults.max_parallel_sub_calls)?,
            },
        }))
    }
}

/// Register the PTC runtime and executor factories.
pub fn register_ptc_factories(registry: &mut Registry) {
    registry.register_default(
        "@deepseek-ai/dsh-ptc-runtime-node",
        Arc::new(PtcRuntimeNodeFactory(["sandbox".into(), "sandboxPolicy".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-tool-executor-ptc",
        Arc::new(ToolExecutorPtcFactory([
            "tools".into(),
            "systemPrompt".into(),
            "ptcRuntime".into(),
        ])),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    fn registry() -> Registry {
        let mut registry = Registry::default();
        register_ptc_factories(&mut registry);
        registry
    }

    #[test]
    fn registers_native_factories_for_the_runtime_and_the_executor() {
        let registry = registry();
        assert!(registry.has_native("@deepseek-ai/dsh-ptc-runtime-node"));
        assert!(registry.has_native("@deepseek-ai/dsh-tool-executor-ptc"));
    }

    #[test]
    fn executor_limits_must_be_natural_numbers() {
        let factory = ToolExecutorPtcFactory(["tools".into(), "systemPrompt".into(), "ptcRuntime".into()]);
        assert!(factory.create(json!({"maxParallelSubCalls": 4})).is_ok());
        let error = factory.create(json!({"maxSubCallsPerMinute": 0})).err().expect("zero rejected");
        assert_eq!(error.to_string(), "ptc-tool-executor: maxSubCallsPerMinute must be a natural number of at least 1");
    }

    #[test]
    fn runtime_limits_are_validated_when_the_row_loads() {
        let factory = PtcRuntimeNodeFactory(["sandbox".into(), "sandboxPolicy".into()]);
        assert!(factory.create(json!({"timeoutMs": 5000, "launch": {"executable": "node"}})).is_ok());
        let error = factory.create(json!({"timeoutMs": -1})).err().expect("negative rejected");
        assert_eq!(error.to_string(), "ptc-runtime-node: timeoutMs must be positive and finite");
    }
}
