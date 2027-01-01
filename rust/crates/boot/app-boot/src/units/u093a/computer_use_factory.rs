//! The computer-use rows of the official bundle on macOS, run by trycua's
//! Cua Driver SDK instead of the original's JavaScript provider.
//!
//! The bundle names `@deepseek-ai/dsh-cua-macos`, so switching it on and off
//! keeps working with a profile that was made by the original application.

use std::sync::Arc;

use dsh_attachment_attachment::units::u009a::store::AttachmentStore;
use dsh_cordis::{Context, EVENT_PLANE_SERVICE_KEY, EventPlane, Plugin};
use dsh_cordis::WeakServices;
use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_core_system_prompt::units::u042a::{
    ContributionText, PromptSection, SystemPrompt, section_order,
};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::{HarnessError, TOOL_ABORTED, ToolRunContext};
use dsh_experimental_computer_use_cua_driver_native::access::{ApplicationAccess, AskFailure, first_use_question};
use dsh_experimental_computer_use_cua_driver_native::catalog::{MODEL_3D, GUIDANCE, PREFIX};
use dsh_experimental_computer_use_cua_driver_native::helper::{self, Helper};
use dsh_experimental_computer_use_cua_driver_native::modelling;
use dsh_experimental_computer_use_cua_driver_native::provider::{ComputerUse, Host, SERVICE};
use dsh_experimental_cua::units::u045b::CuaPermissionStore;
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};

use super::ptc_factories::ComposedImageAccess;
use super::user_questions::{Unanswered, ask, ask_with_timeout, has_native_timeout_service};
use super::{NativeFactory, Registry};

const NAME: &str = "@deepseek-ai/dsh-cua-macos";
/// The same engine under the name of the original's separate plugin.
const DRIVER: &str = "@deepseek-ai/dsh-experimental-computer-use-cua-driver-native";

pub(super) fn register(registry: &mut Registry) {
    for name in [NAME, DRIVER] {
        registry.register_default(
            name,
            Arc::new(Factory(["tools", "systemPrompt", "agents"].map(str::to_owned))),
        );
    }
}

struct Factory([String; 3]);

impl NativeFactory for Factory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn defers_config_interpolation(&self) -> bool {
        // Read only the literal approval timeout, never evaluate other legacy options.
        true
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ComputerUsePlugin(ApprovalTimeout::parse(&config)?)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ApprovalTimeout {
    Default,
    Disabled,
    Explicit(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ApprovalPolicy {
    Untimed,
    Timed(u32),
    Unsupported,
}

impl ApprovalTimeout {
    fn parse(config: &Value) -> Result<Self> {
        match config.get("approvalTimeoutMs") {
            None => Ok(Self::Default),
            Some(Value::Bool(false)) => Ok(Self::Disabled),
            Some(value) => match value.as_f64() {
                Some(ms) if ms.fract() == 0.0 && (1.0..=f64::from(i32::MAX)).contains(&ms) => {
                    Ok(Self::Explicit(ms as u32))
                }
                _ => Err(anyhow!("approvalTimeoutMs must be false or an integer from 1 to 2147483647")),
            },
        }
    }

    // A JS preference alone cannot expose a native deadline to its owner.
    // Choose the default before issuing the question, never after a failure.
    fn resolve(self, preference: bool, native: bool) -> ApprovalPolicy {
        match self {
            Self::Disabled => ApprovalPolicy::Untimed,
            Self::Default if preference && native => ApprovalPolicy::Timed(30_000),
            Self::Default => ApprovalPolicy::Untimed,
            Self::Explicit(ms) if preference && native => ApprovalPolicy::Timed(ms),
            Self::Explicit(_) => ApprovalPolicy::Unsupported,
        }
    }
}

struct ComputerUsePlugin(ApprovalTimeout);

#[async_trait]
impl Plugin for ComputerUsePlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let tools = required::<ToolRegistry>(ctx, "tools")?;
        let prompt = required::<SystemPrompt>(ctx, "systemPrompt")?;
        let home = super::env::dsh_home();
        let directory = home.join("computer-use");
        let store = CuaPermissionStore::persistent(directory.join("applications.json"), &[])?;
        let provider = Arc::new(ComputerUse::new(
            Helper::new(helper::program(), directory.join("driver")),
            ApplicationAccess::new(store),
            Arc::new(Composition {
                agents: required(ctx, "agents")?,
                services: ctx.weak_services(),
                timeout: self.0,
                approvals: self.0.resolve(
                    ctx.has("cuaInputPreference"),
                    has_native_timeout_service(&ctx.weak_services()),
                ),
                events: ctx.get(EVENT_PLANE_SERVICE_KEY),
                images: ComposedImageAccess::local(ctx.weak_services(), &home),
            }),
        ));
        for tool in provider.tools()? {
            if tool.name.strip_prefix(PREFIX) == Some(MODEL_3D) && !modelling::installed() {
                continue;
            }
            let registration = tools.register_in_context(ctx, Arc::new(tool))?;
            ctx.effect(move || async move { drop(registration) })?;
        }
        prompt
            .section(
                ctx,
                None,
                PromptSection {
                    name: "computer-use:cua-driver-native".into(),
                    order: section_order("TOOL_COMPUTER_USE").expect("a known section"),
                    text: ContributionText::Static(GUIDANCE.into()),
                    interpolate: None,
                    complete: None,
                    replacement: None,
                    retirement: None,
                },
            )
            .map_err(|error| anyhow!("{error}"))?;
        let stopped = provider.clone();
        ctx.effect(move || async move { stopped.stop().await })?;
        ctx.provide(SERVICE, provider)?;
        Ok(())
    }
}

fn required<T: Send + Sync + 'static>(ctx: &Context, key: &'static str) -> Result<Arc<T>> {
    ctx.get(key).ok_or_else(|| anyhow!("computer use requires {key}"))
}

struct Composition {
    services: WeakServices,
    timeout: ApprovalTimeout,
    approvals: ApprovalPolicy,
    agents: Arc<LiveAgentRegistry>,
    events: Option<Arc<EventPlane>>,
    images: ComposedImageAccess,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ApprovalKind {
    Application,
    SystemInput,
    Other,
}

impl ApprovalKind {
    fn of(question: &Value) -> Self {
        match question.pointer("/questions/0/id").and_then(Value::as_str) {
            Some("cua-app-access") => Self::Application,
            Some("cua-system-input") => Self::SystemInput,
            _ => Self::Other,
        }
    }

    fn timeout_ms(self, configured: ApprovalPolicy) -> Result<Option<u32>, AskFailure> {
        // Full control and other native-only confirmations are independent.
        match (self, configured) {
            (Self::Other, _) | (_, ApprovalPolicy::Untimed) => Ok(None),
            (_, ApprovalPolicy::Timed(ms)) => Ok(Some(ms)),
            (_, ApprovalPolicy::Unsupported) => Err(AskFailure::Failed(HarnessError::harness(
                "Timed approval requires the Computer Use preference and native question deadlines. No approval was requested.",
                "CUA_APPROVAL_TIMEOUT_UNAVAILABLE",
            ))),
        }
    }

    fn failure(self, unanswered: Unanswered) -> AskFailure {
        match unanswered {
            Unanswered::NoUser => AskFailure::Unavailable(
                "Application approval is unavailable in delegated tasks; ask the main task to perform this operation".into(),
            ),
            Unanswered::NoAnswerer => AskFailure::Unavailable(
                "No human answerer is available for application access".into(),
            ),
            Unanswered::Dismissed => AskFailure::Dismissed,
            Unanswered::Aborted => AskFailure::Failed(HarnessError::abort("tool call aborted", TOOL_ABORTED)),
            Unanswered::Failed(error) => {
                let timed_out = error.code.as_deref() == Some("ASK_TIMED_OUT");
                let failure = match (self, timed_out) {
                    (Self::Application, true) => HarnessError::harness(
                        "Application approval timed out. Access was not granted. Do not retry on your own; wait for the user or use an alternative without Computer Use.",
                        "APP_ACCESS_TIMED_OUT",
                    ),
                    (Self::SystemInput, true) => HarnessError::harness(
                        "System input approval timed out. No input was sent. Do not request system input again unless the user asks.",
                        "SYSTEM_INPUT_APPROVAL_TIMED_OUT",
                    ),
                    (Self::SystemInput, false) => HarnessError::harness(error.to_string(), "SYSTEM_INPUT_APPROVAL_UNAVAILABLE"),
                    _ => HarnessError::harness(error.to_string(), "APP_APPROVAL_UNAVAILABLE"),
                };
                AskFailure::Failed(failure)
            }
        }
    }
}

/// This result records only who saw the notice, never an application grant.
/// In particular a timeout or absent answerer leaves the notice due.
fn notice_outcome(reply: Result<Value, Unanswered>) -> Result<bool, AskFailure> {
    match reply {
        Ok(value) => Ok(value == json!({"answers":[{"id":"cua-first-use","selected":["Got it"]}]})),
        Err(Unanswered::Dismissed) => Ok(true),
        Err(Unanswered::NoAnswerer) => Ok(false),
        Err(Unanswered::Failed(error)) => match error.code.as_deref() {
            Some("NO_PROVIDER" | "DELEGATED_CALLER" | "ASK_TIMED_OUT") => Ok(false),
            _ => Err(AskFailure::Failed(HarnessError::harness(
                error.message, error.code.unwrap_or_else(|| "CUA_FIRST_USE_FAILED".into()),
            ))),
        },
        Err(error) => Err(ApprovalKind::Other.failure(error)),
    }
}

impl ApprovalTimeout {
    fn notice_policy(self, installed: ApprovalPolicy, preference: bool, native: bool) -> Option<ApprovalPolicy> {
        if !preference || !native { return None; }
        match (self, installed) {
            (_, ApprovalPolicy::Timed(_)) | (Self::Disabled, ApprovalPolicy::Untimed) => Some(installed),
            _ => None,
        }
    }

    /// Only the provider can attest to attendance, and only for the following
    /// application prompt. A required, explicitly configured timer survives.
    fn application_policy(self, installed: ApprovalPolicy, attended: bool) -> ApprovalPolicy {
        if attended && self == Self::Default && matches!(installed, ApprovalPolicy::Timed(_)) {
            ApprovalPolicy::Untimed
        } else {
            installed
        }
    }
}

impl Composition {
    async fn dispatch_question(
        &self,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        question: Value,
        timeout_ms: Option<u32>,
    ) -> Result<Value, Unanswered> {
        let events = self.events.as_ref().ok_or(Unanswered::NoAnswerer)?;
        let Value::Object(fields) = question else { return Err(Unanswered::NoAnswerer) };
        let signal = exec.signal();
        super::agent_waits::while_waiting(&self.services, agent, || signal.aborted(), async {
            match timeout_ms {
                Some(ms) => ask_with_timeout(
                    &self.services, events, &self.agents, agent, exec.signal(), fields, f64::from(ms),
                ).await,
                None => ask(events, &self.agents, agent, exec.signal(), fields).await,
            }
        })
        .await
    }
}

#[async_trait]
impl Host for Composition {
    fn timed_foreground(&self) -> bool {
        matches!(self.approvals, ApprovalPolicy::Timed(_))
    }

    async fn first_use(
        &self,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        question: Value,
    ) -> Result<bool, AskFailure> {
        if exec.signal().aborted() { return Err(ApprovalKind::Other.failure(Unanswered::Aborted)); }
        if agent.is_subagent() { return Ok(false); }
        // The worker publishes the ui-cua presence marker. A worker-only
        // question registry cannot service a native timeout handle.
        let preference = self.services.get::<dsh_cordis::js_bridge::JsServiceValue>("cuaInputPreference").is_some();
        let Some(policy) = self.timeout.notice_policy(
            self.approvals, preference, has_native_timeout_service(&self.services),
        ) else { return Ok(false) };
        if question != first_use_question() {
            return Err(AskFailure::Unavailable("Invalid computer use notice".into()));
        }
        let timeout = ApprovalKind::Application.timeout_ms(policy)?;
        notice_outcome(self.dispatch_question(agent, exec, question, timeout).await)
    }

    async fn ask_application(
        &self,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        question: Value,
        attended: bool,
    ) -> Result<Value, AskFailure> {
        let kind = ApprovalKind::Application;
        if ApprovalKind::of(&question) != kind {
            return Err(AskFailure::Unavailable("Invalid application approval question".into()));
        }
        let timeout = kind.timeout_ms(self.timeout.application_policy(self.approvals, attended))?;
        self.dispatch_question(agent, exec, question, timeout).await.map_err(|error| kind.failure(error))
    }

    async fn ask(
        &self,
        agent: &Arc<Agent>,
        exec: &ToolRunContext,
        question: Value,
    ) -> Result<Value, AskFailure> {
        let kind = ApprovalKind::of(&question);
        let timeout = kind.timeout_ms(self.approvals)?;
        self.dispatch_question(agent, exec, question, timeout).await.map_err(|error| kind.failure(error))
    }

    fn root_chat(&self, agent: &Arc<Agent>) -> Option<String> {
        let mut at = agent.clone();
        let mut root = None;
        // Delegation is a few levels deep; a longer chain is a broken one.
        for _ in 0..32 {
            let Some(parent) = at.header().parent_session.filter(|_| at.is_subagent()) else { break };
            root = Some(parent.to_string());
            let Some(next) = self.agents.get(&parent) else { break };
            at = next;
        }
        root
    }

    fn attachments(&self) -> Arc<dyn AttachmentStore> {
        self.images.store()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cua_first_use_is_not_an_app_grant_or_a_required_timer_bypass() {
        let default = ApprovalTimeout::Default;
        let pinned = ApprovalTimeout::Explicit(30_000);
        let timed = ApprovalPolicy::Timed(30_000);
        for (preference, native) in [(false, false), (false, true), (true, false)] {
            assert_eq!(default.notice_policy(timed, preference, native), None);
            assert_eq!(pinned.notice_policy(ApprovalPolicy::Unsupported, preference, native), None);
        }
        assert_eq!(default.notice_policy(ApprovalPolicy::Untimed, true, true), None);
        assert_eq!(default.notice_policy(timed, true, true), Some(timed));
        assert_eq!(ApprovalTimeout::Disabled.notice_policy(ApprovalPolicy::Untimed, true, true),
            Some(ApprovalPolicy::Untimed));
        assert_eq!(default.application_policy(timed, false), timed);
        assert_eq!(default.application_policy(timed, true), ApprovalPolicy::Untimed);
        assert_eq!(pinned.application_policy(timed, true), timed);
        assert_eq!(pinned.application_policy(ApprovalPolicy::Unsupported, true), ApprovalPolicy::Unsupported);
    }

    #[test]
    fn cua_first_use_only_acknowledges_the_exact_answer_or_user_dismissal() {
        use dsh_api_remotes::units::u010b::events::HostWaterfallError;
        let ack = json!({"id":"cua-first-use","selected":["Got it"]});
        assert!(matches!(notice_outcome(Ok(json!({"answers":[ack]}))), Ok(true)));
        assert!(matches!(notice_outcome(Err(Unanswered::Dismissed)), Ok(true)));
        for answers in [
            json!([]), json!([ack, ack]),
            json!([{"id":"cua-first-use","selected":["Got it"],"custom":"no"}]),
            json!([{"id":"cua-app-access","selected":["Got it"]}]),
            json!([{"id":"cua-first-use","selected":["Allow for this session"]}]),
        ] {
            assert!(matches!(notice_outcome(Ok(json!({"answers":answers}))), Ok(false)));
        }
        assert!(matches!(notice_outcome(Err(Unanswered::NoAnswerer)), Ok(false)));
        for code in ["ASK_TIMED_OUT", "NO_PROVIDER", "DELEGATED_CALLER"] {
            let mut error = HostWaterfallError::error("skipped");
            error.code = Some(code.into());
            assert!(matches!(notice_outcome(Err(Unanswered::Failed(error))), Ok(false)));
        }
        assert!(matches!(notice_outcome(Err(Unanswered::Aborted)),
            Err(AskFailure::Failed(error)) if error.code.as_deref() == Some(TOOL_ABORTED)));
        let mut error = HostWaterfallError::error("answerer failed");
        error.code = Some("PROVIDER_ERROR".into());
        assert!(matches!(notice_outcome(Err(Unanswered::Failed(error))),
            Err(AskFailure::Failed(error)) if error.code.as_deref() == Some("PROVIDER_ERROR")));
    }

    #[test]
    fn cua_approval_timeout_requires_both_capabilities_before_issuance() {
        let default = ApprovalTimeout::parse(&json!({})).unwrap();
        let off = ApprovalTimeout::parse(&json!({"approvalTimeoutMs":false})).unwrap();
        let pinned = ApprovalTimeout::parse(&json!({"approvalTimeoutMs":1250})).unwrap();
        for (preference, native) in [(false, false), (true, false), (false, true), (true, true)] {
            let enabled = preference && native;
            assert_eq!(off.resolve(preference, native), ApprovalPolicy::Untimed);
            assert_eq!(default.resolve(preference, native), if enabled {
                ApprovalPolicy::Timed(30_000)
            } else { ApprovalPolicy::Untimed });
            assert_eq!(pinned.resolve(preference, native), if enabled {
                ApprovalPolicy::Timed(1250)
            } else { ApprovalPolicy::Unsupported });
        }
        for bad in [json!(true), json!(null), json!(0), json!(-1), json!(1.5), json!("1"), json!(2147483648_u64)] {
            assert!(ApprovalTimeout::parse(&json!({"approvalTimeoutMs":bad})).is_err());
        }
        for ms in [1_u32, i32::MAX as u32] {
            assert_eq!(ApprovalTimeout::parse(&json!({"approvalTimeoutMs":ms})).unwrap(), ApprovalTimeout::Explicit(ms));
        }
    }

    #[test]
    fn cua_approval_expiry_is_not_a_denial_or_full_control_decision() {
        use dsh_api_remotes::units::u010b::events::HostWaterfallError;
        for (id, code) in [("cua-app-access", "APP_ACCESS_TIMED_OUT"),
            ("cua-system-input", "SYSTEM_INPUT_APPROVAL_TIMED_OUT")] {
            let kind = ApprovalKind::of(&json!({"questions":[{"id":id}]}));
            assert!(matches!(kind.timeout_ms(ApprovalPolicy::Timed(42)), Ok(Some(42))));
            assert!(matches!(kind.timeout_ms(ApprovalPolicy::Unsupported),
                Err(AskFailure::Failed(error)) if error.code.as_deref() == Some("CUA_APPROVAL_TIMEOUT_UNAVAILABLE")));
            let mut error = HostWaterfallError::error("expired");
            error.code = Some("ASK_TIMED_OUT".into());
            let AskFailure::Failed(failure) = kind.failure(Unanswered::Failed(error)) else {
                panic!("expiry must propagate as a failure");
            };
            assert_eq!(failure.code.as_deref(), Some(code));
            assert!(matches!(kind.failure(Unanswered::Dismissed), AskFailure::Dismissed));
        }
        let other = ApprovalKind::of(&json!({"questions":[{"id":"cua-full-control"}]}));
        assert!(matches!(other.timeout_ms(ApprovalPolicy::Timed(42)), Ok(None)));
        assert!(matches!(other.timeout_ms(ApprovalPolicy::Unsupported), Ok(None)));
    }

    #[test]
    fn the_bundle_row_is_native_without_the_ports() {
        let mut registry = Registry::default();
        super::super::register_builtin_factories_without_ports(&mut registry);
        assert!(registry.has_native(NAME) && registry.has_native(DRIVER));
        // The original's MCP provider still uses this module.
        assert!(!registry.has_native("@deepseek-ai/dsh-computer-use"));
    }
}
