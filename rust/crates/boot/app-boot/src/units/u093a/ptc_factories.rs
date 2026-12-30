//! Native composition of PTC execution: `@deepseek-ai/dsh-tool-registry-ptc`
//! selects `run_code` execution in the mounting scope over a Node process
//! runtime it builds from the composition's `sandbox` and `sandboxPolicy`
//! services. The legacy `@deepseek-ai/dsh-ptc-runtime-node` row keeps providing
//! the TypeScript `ptcRuntime` for legacy JavaScript plugins such as
//! `workflow-ptc`. A missing `sandboxPolicy` fails the call with the oracle's
//! context error, and an unusable sandbox backend settles as a
//! `sandbox-unavailable` run failure.

use std::path::PathBuf;
use std::sync::Arc;

use dsh_attachment_attachment::units::u009a::store::{
    ATTACHMENTS_SERVICE_KEY, AttachmentStore, AttachmentStoreProvider,
};
use dsh_attachment_attachment_local::units::u009b::canonical_store::LocalAttachmentStore;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsBridge, JsCompatFacade};
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_llm_llm::units::u085b::ImageAttachmentRef;
use dsh_core_agent::Agent;
use dsh_core_system_prompt::units::u042a::{ContributionText, PromptSection, SystemPrompt};
use dsh_core_tool_executor_ptc::dispatch_log::{PtcDispatchLog, PtcDispatchLogOutput};
use dsh_core_tool_executor_ptc::executor::{PtcExecutor, PLUGIN_NAME};
use dsh_core_tool_executor_ptc::run_code::{PtcHost, RunCodeConfig, context_unavailable};
use dsh_core_tools::units::u022a::js_hooks::{DISPATCH_LOG, shape_dispatch_log};
use dsh_core_tools::units::u022a::{TOOL_REGISTRATION_SCOPE_SERVICE, ToolRegistry};
use dsh_core_tools::units::u022b::{
    BoxFuture, HarnessError, Next, ToolExecutor, ToolPromptSectionText, ToolRunContext, WaterfallListener,
};
use dsh_interaction_user_approval::units::u009c::ApprovalService as UserApprovalService;
use dsh_prelude::serde_json::{Value, json};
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
use dsh_shell_shell_env::units::u114a::DSH_NODE_EXECUTABLE_KEY;
use dsh_spill_spill_policy::plugin::{ImagePathsFactory, SpillPolicyConfig, SpillPolicyPlugin};
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};

use super::factories::has_only;
use super::sandbox_factories::{ComposedEscalationApprover, escalation_failure_to_harness};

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
            .ok_or_else(|| anyhow!("{PLUGIN_NAME}: runtime.{key} must be positive and finite")),
    }
}

/// Program-visible paths for finalized result images.
///
/// Mirrors the oracle's `resolveImageAttachmentAccess(attachments, fs.processPathFromHostPath)`:
/// the mounted `attachments` service locates the normalized copy on the host,
/// and the local filesystem maps an absolute host path to itself. Without a
/// mounted store the local content-addressed store under `DSH_HOME` is read,
/// which is the layout every local attachment backend writes.
pub(crate) struct ComposedImageAccess {
    services: WeakServices,
    fallback: Arc<dyn AttachmentStore>,
}

impl ComposedImageAccess {
    pub(crate) fn new(services: WeakServices, fallback: Arc<dyn AttachmentStore>) -> Self {
        Self { services, fallback }
    }

    /// Local store rooted below `dsh_home`.
    pub(crate) fn local(services: WeakServices, dsh_home: &std::path::Path) -> Self {
        Self::new(services, Arc::new(LocalAttachmentStore::open(dsh_home)))
    }

    /// The mounted store, or the local one without a mount.
    pub(crate) fn store(&self) -> Arc<dyn AttachmentStore> {
        self.services
            .get::<AttachmentStoreProvider>(ATTACHMENTS_SERVICE_KEY)
            .map_or_else(|| self.fallback.clone(), |provider| provider.0.clone())
    }

    /// Readonly program path for `reference`, or `None` when no store can
    /// locate it or the path is not absolute.
    pub(crate) fn readable_path(&self, reference: &ImageAttachmentRef) -> Option<String> {
        let host_path = self.store().image_host_path(reference)?;
        std::path::Path::new(&host_path)
            .is_absolute()
            .then_some(host_path)
    }
}

/// Reads composition services on each call; held by the executor for its lifetime.
struct ComposedPtcHost {
    services: WeakServices,
    runtime: Arc<dyn ptc::PtcRuntime>,
    images: ComposedImageAccess,
}

#[async_trait]
impl PtcHost for ComposedPtcHost {
    fn runtime(&self) -> Result<Arc<dyn ptc::PtcRuntime>, HarnessError> {
        Ok(self.runtime.clone())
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

    fn readable_image_path(&self, reference: &ImageAttachmentRef) -> Option<String> {
        self.images.readable_path(reference)
    }

    fn lend_execution_mode(&self, exec: &ToolRunContext, mode: ptc::SandboxMode) -> Box<dyn Send> {
        // What a plugin allowed covers the program itself, never the calls it makes.
        if exec.agent.as_ref().is_some_and(|agent| plugin_allowed(agent, &exec.call_id)) {
            return Box::new(());
        }
        match (self.services.get::<SandboxPolicyService>("sandboxPolicy"), &exec.agent) {
            (Some(service), Some(agent)) => Box::new(service.register_execution_mode(
                &agent.session(),
                exec.token,
                sandbox_mode(mode),
            )),
            _ => Box::new(()),
        }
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

/// Whether a plugin, not the person, answered the last approval asked for `call_id`.
fn plugin_allowed(agent: &Arc<Agent>, call_id: &str) -> bool {
    let events = agent.session().events();
    let Some(asked) = events.iter().rev().find(|event| event.kind == "approval/asked" && event.data["callId"] == call_id)
    else {
        return false;
    };
    events.iter().rev().any(|event| {
        event.kind == "approval/decided"
            && event.data["id"] == asked.data["id"]
            && event.data.get("answeredBy").is_some()
    })
}

/// Whether native `run_code` keeps program memory for an Agent across calls.
/// [`NodePtcRuntime`] runs each program in a fresh Node process, so the
/// executor's runtime never retains state, whatever the legacy `ptc-runtime`
/// row's `executionMode` says. Hosts report this as the PTC execution mode.
pub const NATIVE_RUN_CODE_RETAINS_STATE: bool = false;

struct ToolExecutorPtcPlugin {
    config: RunCodeConfig,
    runtime: NodeRuntimeConfig,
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
        let sandbox = ctx
            .get::<LocalSandboxProvider>("sandbox")
            .ok_or_else(|| anyhow!("{PLUGIN_NAME}: missing required service sandbox"))?;
        let policy = ctx
            .get::<SandboxPolicyService>("sandboxPolicy")
            .ok_or_else(|| anyhow!("{PLUGIN_NAME}: missing required service sandboxPolicy"))?;
        let mut runtime_config = self.runtime.clone();
        runtime_config.default_mode = ptc_mode(policy.default_mode());
        let runtime: Arc<dyn ptc::PtcRuntime> = Arc::new(NodePtcRuntime::new(runtime_config, sandbox));
        let images = ComposedImageAccess::local(ctx.weak_services(), &super::env::dsh_home());
        let host = Arc::new(ComposedPtcHost { services: ctx.weak_services(), runtime, images });
        let executor = PtcExecutor::new(registry.clone(), host, self.config)
            .map_err(|error| anyhow!(error.to_string()))?;
        for section in executor.sections() {
            let text = match &section.text {
                ToolPromptSectionText::Static(text) => ContributionText::Static(text.clone()),
                ToolPromptSectionText::Dynamic(_) => {
                    let section_text = section.text.clone();
                    let registry = registry.clone();
                    ContributionText::Dynamic(Arc::new(move |context| {
                        Ok(section_text.render(&registry.prompt_definitions(context.scope)))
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
        let calls = executor.calls().clone();
        // Plugins reshape the durable copy of nested calls through this service.
        ctx.provide("ptcDispatchLog", executor.dispatch_log().clone())?;
        let plugins = ctx.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY).map(|facade| {
            let (bridge, asked) = (facade.bridge().clone(), facade.bridge().clone());
            executor
                .dispatch_log()
                .register_while(Arc::new(PluginDispatchLog(bridge)), move || asked.listens_to(DISPATCH_LOG))
        });
        let registration = registry
            .set_executor(scope, Arc::new(executor))
            .map_err(|error| anyhow!(error.to_string()))?;
        ctx.effect(move || async move {
            drop((registration, plugins));
            calls.dispose().await;
        })?;
        Ok(())
    }
}

/// The worker's plugins as one listener of the dispatch log.
struct PluginDispatchLog(Arc<dyn JsBridge>);

impl WaterfallListener<PtcDispatchLog, PtcDispatchLogOutput> for PluginDispatchLog {
    fn call<'a>(
        &'a self,
        dispatch: &'a PtcDispatchLog,
        _next: Next<'a, PtcDispatchLogOutput>,
    ) -> BoxFuture<'a, PtcDispatchLogOutput> {
        Box::pin(shape_dispatch_log(
            &self.0,
            &dispatch.exec,
            json!({
                "subCallId": dispatch.sub_call_id,
                "name": dispatch.name,
                "isError": dispatch.is_error,
                "content": dispatch.content,
            }),
        ))
    }
}

struct ToolExecutorPtcFactory([String; 4]);

impl NativeFactory for ToolExecutorPtcFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn covers(&self, config: &Value) -> bool {
        has_only(config, &["maxSubCallsPerMinute", "maxParallelSubCalls", "runtime"])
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
            runtime: runtime_config(&config)?,
            config: RunCodeConfig {
                max_sub_calls_per_minute: natural("maxSubCallsPerMinute", defaults.max_sub_calls_per_minute)?,
                max_parallel_sub_calls: natural("maxParallelSubCalls", defaults.max_parallel_sub_calls)?,
            },
        }))
    }
}

/// The Node that DSH ships, named by its launcher, or the one on `PATH`. An app
/// started from the Dock has none on `PATH`.
fn node_executable(shipped: Option<std::ffi::OsString>) -> PathBuf {
    match shipped.filter(|node| !node.is_empty()) {
        Some(node) => std::fs::canonicalize(&node).unwrap_or_else(|_| node.into()),
        None => NodeRuntimeConfig::default().executable,
    }
}

/// Node runtime limits from the executor row's optional `runtime` object.
fn runtime_config(config: &Value) -> Result<NodeRuntimeConfig> {
    let row = config.get("runtime").cloned().unwrap_or(Value::Null);
    let defaults = NodeRuntimeConfig::default();
    let mut parsed = NodeRuntimeConfig {
        executable: node_executable(std::env::var_os(DSH_NODE_EXECUTABLE_KEY)),
        timeout_ms: number(&row, "timeoutMs", defaults.timeout_ms)?,
        max_timeout_ms: number(&row, "maxTimeoutMs", defaults.max_timeout_ms)?,
        max_output_bytes: number(&row, "maxOutputBytes", defaults.max_output_bytes as f64)? as usize,
        max_old_generation_size_mb: number(
            &row,
            "maxOldGenerationSizeMb",
            f64::from(defaults.max_old_generation_size_mb),
        )? as u32,
        grace_ms: number(&row, "graceMs", defaults.grace_ms as f64)? as u64,
        ..defaults
    };
    if let Some(executable) = row.get("executable").and_then(Value::as_str) {
        parsed.executable = executable.into();
    }
    if parsed.max_output_bytes < 4 {
        return Err(anyhow!("{PLUGIN_NAME}: runtime.maxOutputBytes must be at least 4"));
    }
    Ok(parsed)
}

struct SpillPolicyFactory([String; 1]);

impl NativeFactory for SpillPolicyFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let max_inline_tokens = match config.get("maxInlineTokens") {
            None | Some(Value::Null) => None,
            Some(value) => Some(value.as_u64().ok_or_else(|| {
                anyhow!("spill-policy: maxInlineTokens must be a non-negative integer (got {value})")
            })?),
        };
        let home = super::env::dsh_home();
        let image_paths: ImagePathsFactory = Arc::new(move |services| {
            let access = ComposedImageAccess::local(services, &home);
            Arc::new(move |reference| access.readable_path(reference))
        });
        Ok(Arc::new(
            SpillPolicyPlugin::new(SpillPolicyConfig { max_inline_tokens }, image_paths)
                .map_err(|message| anyhow!(message))?,
        ))
    }
}

/// Register the PTC executor factory and the spill policy that shapes its dispatch log.
pub fn register_ptc_factories(registry: &mut Registry) {
    registry.register_default(
        "@deepseek-ai/dsh-spill-policy",
        Arc::new(SpillPolicyFactory(["tools".into()])),
    );
    // Plugins still compose rows of the name the package had before rc.4.
    for name in ["@deepseek-ai/dsh-tool-registry-ptc", "@deepseek-ai/dsh-tool-executor-ptc"] {
        registry.register_default(
            name,
            Arc::new(ToolExecutorPtcFactory([
                "tools".into(),
                "systemPrompt".into(),
                "sandbox".into(),
                "sandboxPolicy".into(),
            ])),
        );
    }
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
    fn registers_the_native_executor_factory_and_leaves_the_legacy_runtime_row() {
        let registry = registry();
        assert!(!registry.has_native("@deepseek-ai/dsh-ptc-runtime-node"));
        assert!(registry.has_native("@deepseek-ai/dsh-spill-policy"));
    }

    /// A setting the factories do not know, such as a list of allowed tools,
    /// belongs to the package's own module.
    #[test]
    fn a_tool_registry_row_is_native_only_with_settings_the_factory_knows() {
        let mut registry = Registry::default();
        super::super::register_builtin_factories(&mut registry);
        for name in ["registry", "executor"] {
            let native = |config| registry.native_factory(&format!("@deepseek-ai/dsh-tool-{name}-native"), &config).is_some();
            let ptc = |config| registry.native_factory(&format!("@deepseek-ai/dsh-tool-{name}-ptc"), &config).is_some();
            assert!(native(json!({})) && native(Value::Null) && !native(json!({ "allow": ["read"] })));
            assert!(ptc(json!({})) && ptc(json!({ "maxParallelSubCalls": 2 })) && !ptc(json!({ "allow": ["read"] })));
        }
    }

    #[test]
    fn programs_run_on_the_shipped_node() {
        assert_eq!(node_executable(Some("/missing/runtime/node".into())), PathBuf::from("/missing/runtime/node"));
        assert_eq!(node_executable(Some("/bin/../bin/sh".into())), PathBuf::from("/bin/sh"));
        assert_eq!(node_executable(Some("".into())), PathBuf::from("node"));
        assert_eq!(node_executable(None), PathBuf::from("node"));
    }

    #[test]
    fn spill_policy_budget_must_be_a_non_negative_integer() {
        let factory = SpillPolicyFactory(["tools".into()]);
        assert!(factory.create(json!({"maxInlineTokens": 12500})).is_ok());
        assert!(factory.create(json!({})).is_ok(), "no budget disables retention");
        let error = factory.create(json!({"maxInlineTokens": -1})).err().expect("negative rejected");
        assert_eq!(error.to_string(), "spill-policy: maxInlineTokens must be a non-negative integer (got -1)");
    }

    #[test]
    fn reported_retention_matches_the_executor_runtime() {
        let runtime = NodePtcRuntime::new(
            NodeRuntimeConfig::default(),
            Arc::new(LocalSandboxProvider::for_host(None)),
        );
        assert_eq!(ptc::PtcRuntime::retains_state(&runtime), NATIVE_RUN_CODE_RETAINS_STATE);
    }

    #[test]
    fn what_a_plugin_allowed_is_told_apart_from_what_the_person_allowed() {
        use dsh_core_agent::units::u031b::AgentOptions;
        use dsh_core_session::units::u023a::LiveSession;
        let session = LiveSession::new(
            dsh_core::session_header::SessionHeader::new(dsh_core::ids::SessionId::from("asking"), 0),
            Vec::new(),
        )
        .expect("live session");
        let agent = Agent::compose(session, AgentOptions::default()).expect("live agent");
        let answer = |id: &str, decided: Value| {
            agent.append_event("approval/asked", json!({ "id": id, "toolName": "run_code", "callId": "call-1" })).unwrap();
            agent.append_event("approval/decided", decided).unwrap();
        };
        answer("first", json!({ "id": "first", "outcome": "allowed-once", "answeredBy": "a-plugin" }));
        assert!(plugin_allowed(&agent, "call-1"));
        // The same call id in a later turn, answered by the person.
        answer("second", json!({ "id": "second", "outcome": "allowed-once" }));
        assert!(!plugin_allowed(&agent, "call-1"));
    }

    #[test]
    fn executor_limits_must_be_natural_numbers() {
        let factory = ToolExecutorPtcFactory(["tools".into(), "systemPrompt".into(), "sandbox".into(), "sandboxPolicy".into()]);
        assert!(factory.create(json!({"maxParallelSubCalls": 4})).is_ok());
        let error = factory.create(json!({"maxSubCallsPerMinute": 0})).err().expect("zero rejected");
        assert_eq!(error.to_string(), "ptc-tool-executor: maxSubCallsPerMinute must be a natural number of at least 1");
    }

    #[test]
    fn runtime_limits_are_validated_when_the_row_loads() {
        let factory = ToolExecutorPtcFactory(["tools".into(), "systemPrompt".into(), "sandbox".into(), "sandboxPolicy".into()]);
        assert!(factory.create(json!({"runtime": {"timeoutMs": 5000, "executable": "node"}})).is_ok());
        let error = factory.create(json!({"runtime": {"timeoutMs": -1}})).err().expect("negative rejected");
        assert_eq!(error.to_string(), "ptc-tool-executor: runtime.timeoutMs must be positive and finite");
    }

    struct Capture {
        slot: Arc<std::sync::Mutex<Option<WeakServices>>>,
        store: Option<Arc<dyn AttachmentStore>>,
    }

    #[async_trait]
    impl Plugin for Capture {
        fn name(&self) -> &'static str {
            "capture"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            if let Some(store) = &self.store {
                ctx.provide(ATTACHMENTS_SERVICE_KEY, Arc::new(AttachmentStoreProvider(store.clone())))?;
            }
            *self.slot.lock().unwrap() = Some(ctx.weak_services());
            Ok(())
        }
    }

    fn image(id: &str) -> ImageAttachmentRef {
        serde_json::from_value(json!({
            "attachmentId": id,
            "mediaType": "image/png",
            "bytes": 4,
            "width": 2,
            "height": 2
        }))
        .expect("image reference")
    }

    async fn services(store: Option<Arc<dyn AttachmentStore>>) -> (dsh_cordis::Runtime, WeakServices) {
        let slot = Arc::new(std::sync::Mutex::new(None));
        let mut runtime = dsh_cordis::Runtime::new();
        runtime.mount(&Capture { slot: slot.clone(), store }).await.unwrap();
        let weak = slot.lock().unwrap().take().unwrap();
        (runtime, weak)
    }

    #[dsh_prelude::tokio::test]
    async fn result_images_resolve_through_the_local_store_without_a_mounted_service() {
        let home = tempfile::tempdir().unwrap();
        let (runtime, weak) = services(None).await;
        let access = ComposedImageAccess::local(weak, home.path());
        let digest = "a".repeat(64);
        let path = access
            .readable_path(&image(&format!("sha256:{digest}")))
            .expect("local store locates the normalized copy");
        assert!(path.starts_with(&home.path().join("attachments").join("v1").display().to_string()));
        assert!(path.contains(&digest));
        assert_eq!(access.readable_path(&image("not-a-digest")), None);
        runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn a_mounted_attachments_service_takes_precedence_over_the_local_store() {
        let mounted_home = tempfile::tempdir().unwrap();
        let fallback_home = tempfile::tempdir().unwrap();
        let mounted: Arc<dyn AttachmentStore> = Arc::new(LocalAttachmentStore::open(mounted_home.path()));
        let (runtime, weak) = services(Some(mounted)).await;
        let access = ComposedImageAccess::local(weak, fallback_home.path());
        let path = access
            .readable_path(&image(&format!("sha256:{}", "b".repeat(64))))
            .expect("mounted store locates the copy");
        assert!(path.starts_with(&mounted_home.path().display().to_string()));
        runtime.shutdown().await;
    }
}
