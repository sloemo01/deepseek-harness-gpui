//! Independent subtasks in the subscription's Codex CLI: what the engine needs
//! from DSH, and the engine as DSH's subagent service sees it
//! (subagent-backend.js:36–123, runtime-management.js).
use super::*;
use dsh_boot_app_boot::units::u093a::outside_subagents::{
    OutsideRun, OutsideSubagents, OutsideTask,
};
use dsh_experimental_codex_subscription::{
    RunningSubtask, SUBTASK_PROVIDER, Subscription, Subtask, SubtaskHost, preferences::NS,
};
use dsh_sandbox_sandbox_policy::units::u106c::service::SandboxPolicyService;
use TokioCancellationToken as CancellationToken;
use dsh_subagent_subagent::units::u021a::{SubagentResult, SubagentStopReason};

struct Desk(std::sync::Weak<BrowserBackend>);

pub(super) struct Engine {
    subscription: Arc<Subscription>,
    settings: SettingsBackend,
}

/// Offer the engine to the subscription's settings and to the subagent service.
pub(super) fn install(backend: &Arc<BrowserBackend>) {
    if let Some(subscription) = &backend.codex_subscription {
        subscription.on_subtasks(Arc::new(Desk(Arc::downgrade(backend))));
        bind(subscription, &backend.settings);
    }
}

/// A profile can provide its subagent service after the backend opened, so this
/// also runs before every request; only the first call that finds it counts.
pub(super) fn bind(subscription: &Arc<Subscription>, settings: &SettingsBackend) {
    if let Some(service) = settings.subagents() {
        let _ = service.bind_outside(Arc::new(Engine {
            subscription: subscription.clone(),
            settings: settings.clone(),
        }));
    }
}

/// What a model must know about its subtasks while they leave DSH. The original
/// rewrites the `subagent` tool instead; here the tool keeps its text.
pub(super) fn note(subscription: &Subscription) -> Option<String> {
    chosen(subscription).then(|| {
        "Independent tasks started with the subagent tool run in Codex with the user's ChatGPT subscription, not in DSH. Each one works alone in the same folder under the same sandbox, sees only the prompt you give it, and reports its result to you when it finishes. It takes no follow-up messages, so put everything it needs in the prompt. Only openai-codex models can be requested for it.".to_owned()
    })
}

fn chosen(subscription: &Subscription) -> bool {
    subscription.tool_settings()["subagentBackend"] == "codex"
}

pub(super) fn setting(settings: &SettingsBackend, namespace: &str) -> Value {
    let rows = settings.state.lock().map(|rows| rows[namespace]["value"].clone());
    rows.unwrap_or_default()
}

#[async_trait]
impl SubtaskHost for Desk {
    fn profile(&self) -> Option<PathBuf> {
        Some(self.0.upgrade()?.plugin_detail_manager()?.profile_dir().to_owned())
    }
    fn node(&self) -> PathBuf {
        std::env::var_os("DSH_NODE_EXECUTABLE")
            .filter(|path| !path.is_empty())
            .map_or_else(|| "node".into(), PathBuf::from)
    }
    fn allowed(&self) -> Value {
        self.0
            .upgrade()
            .map(|backend| setting(&backend.settings, "subagent-model-selection-settings"))
            .unwrap_or_default()
    }
    async fn packages(&self, args: Vec<String>, cancel: CancellationToken) -> bool {
        let manager = self.0.upgrade().and_then(|backend| backend.plugin_detail_manager());
        let Some(manager) = manager else { return false };
        match manager.change_package(&args, cancel.cancelled()).await {
            Ok(done) => done,
            Err(error) => {
                tracing::warn!("codex-subscription: subtask CLI change failed: {error}");
                false
            }
        }
    }
    async fn use_dsh(&self) -> bool {
        let Some(backend) = self.0.upgrade() else { return false };
        let written = backend
            .settings
            .write(NS.into(), None, |profile| {
                use dsh_experimental_codex_subscription::preferences::update;
                update(profile, None, &json!({"subagentBackend":"dsh"}))
                    .then_some(())
                    .ok_or_else(|| failure("settings/rejected", NS))
            })
            .await;
        written.is_ok()
    }
}

struct Run {
    running: RunningSubtask,
    cancel: CancellationToken,
}

#[async_trait]
impl OutsideSubagents for Engine {
    fn provider(&self) -> &str {
        SUBTASK_PROVIDER
    }
    fn chosen(&self) -> bool {
        chosen(&self.subscription)
    }
    async fn start(&self, task: OutsideTask) -> Result<Box<dyn OutsideRun>, String> {
        let sandbox = self
            .settings
            .profile_service::<SandboxPolicyService>("sandboxPolicy")
            .ok_or("DSH subagent sandbox policy is unavailable")?
            .resolve(Some(&task.parent), None)?
            .mode
            .as_str()
            .to_owned();
        let options = task.parent.options();
        let route = task.parent.request_header_config().unwrap_or_else(|| {
            json!({"provider":options.provider,"model":options.model,"reasoningEffort":options.reasoning_effort})
        });
        let running = self
            .subscription
            .start_subtask(Subtask {
                prompt: task.prompt,
                cwd: task.cwd,
                parent: task.parent.id().to_string(),
                route,
                sandbox,
                options: task.options,
                cancel: task.cancel.clone(),
            })
            .await?;
        Ok(Box::new(Run { running, cancel: task.cancel }))
    }
}

#[async_trait]
impl OutsideRun for Run {
    async fn finish(self: Box<Self>) -> SubagentResult {
        shared(&self.running.finish(self.cancel).await)
    }
}

/// The Codex engine names its result after the same wire form as DSH.
fn shared(result: &impl Serialize) -> SubagentResult {
    serde_json::to_value(result).and_then(serde_json::from_value).unwrap_or(SubagentResult {
        output: Vec::new(),
        structured: None,
        diagnostic: None,
        stop_reason: SubagentStopReason::Error,
    })
}

#[test]
fn a_codex_result_keeps_its_text_and_reason() {
    use dsh_experimental_codex_subscription::{SubtaskOutput, SubtaskStop, SubtaskText};
    let mut result = SubtaskOutput::new(vec![SubtaskText::text("done")], SubtaskStop::MaxTokens);
    result.diagnostic = Some("cut".into());
    let shared = shared(&result);
    assert_eq!(serde_json::to_value(&shared.output).unwrap(), json!([{"type":"text","text":"done"}]));
    assert_eq!((shared.stop_reason, shared.diagnostic.as_deref()), (SubagentStopReason::MaxTokens, Some("cut")));
}
