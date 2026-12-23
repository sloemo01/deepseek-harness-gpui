//! Cordis face of `@deepseek-ai/dsh-experimental-auto-review`.
//!
//! The oracle plugin is a function plugin: it registers the current-session-only
//! Auto permission preset through the existing preset service, installs one
//! `tools/pre-execute` waterfall listener, and withdraws both on disposal. This
//! module owns that lifecycle and the gate's decision mapping; the fixed policy,
//! the closed risk/decision protocol and the denial text live in
//! [`crate::units::u076a`].
//!
//! The Session history projection and the model call are host ports: the reviewer
//! input is the whole action history, which the Session owns, and the review
//! request must never enter a Session log.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use dsh_cordis::{Context, Plugin};
use dsh_core_tools::units::u022b::{
    BoxFuture, Next, PreExecuteOutput, PreToolDecision, ToolErrorInfo, ToolRunContext, ToolSignal,
    WaterfallListener,
};
use dsh_interaction_permission_presets::units::u006b::service::PermissionPresetService;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};

use crate::units::u076a::{
    AutoReviewDecision, PreToolDecision as ReviewedDecision, REVIEW_POLICY, ReviewFinish,
    ReviewSnapshot, ReviewStreamBlock, ShownSchemas, ask_user, denied, failed, read_decision,
    review_messages,
};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "experimental-auto-review";

/// Model request purpose of one review.
pub const AUTO_REVIEW_PURPOSE: &str = "auto-review";

/// The preset the gate protects.
pub const AUTO_PRESET: &str = "auto";

/// Service key of the tool registry this listener joins.
pub const TOOLS_SERVICE_KEY: &str = "tools";

/// Service key of the permission preset service that publishes Auto.
pub const PERMISSION_PRESETS_SERVICE_KEY: &str = "permissionPresets";

/// One pending tool call, as the gate and the reviewer input see it.
///
/// `signal` is the pending call's own cancellation; a port that awaits must
/// observe it so a cancelled call does not wait for the reviewer.
#[derive(Clone, Debug)]
pub struct PendingCall {
    pub session_id: String,
    pub call_id: String,
    pub root_call_id: String,
    pub name: String,
    pub arguments: Value,
    /// Whether this call was dispatched inside a `run_code` body.
    pub ptc_inner: bool,
    pub signal: ToolSignal,
}

impl PendingCall {
    /// Project one native execution context.
    pub fn of(exec: &ToolRunContext, session_id: &str) -> Self {
        Self {
            session_id: session_id.to_owned(),
            call_id: exec.call_id.clone(),
            root_call_id: exec.root_call_id.clone(),
            name: exec.name.clone(),
            arguments: exec.arguments.clone(),
            ptc_inner: exec.parent.is_some(),
            signal: exec.signal(),
        }
    }
}

/// One reviewer stream: its assembled blocks and terminal state.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewStream {
    pub blocks: Vec<ReviewStreamBlock>,
    pub finish: ReviewFinish,
}

/// Session facts the gate cannot answer from one execution context.
pub trait AutoReviewSessions: Send + Sync {
    /// Whether this Session currently selects the Auto preset.
    fn selects_auto(&self, session_id: &str) -> bool;
    /// Whether a reviewer denial is final for this Session instead of an ask.
    fn denies_ask(&self, session_id: &str) -> bool;
    /// Freeze the reviewer input for one pending call and record the schema it showed.
    fn snapshot(
        &self,
        call: &PendingCall,
        shown: &mut ShownSchemas,
    ) -> std::result::Result<ReviewSnapshot, String>;
    /// Return every Session that selects Auto to the preset it falls back to.
    fn withdraw_auto(&self);
}

/// One review request: the fixed policy plus one message per retained item.
#[derive(Clone, Debug)]
pub struct ReviewRequest {
    pub provider: String,
    pub model: String,
    pub system: String,
    pub messages: Vec<String>,
    pub session_id: String,
    pub purpose: String,
    /// The pending call's cancellation, which the route must observe.
    pub signal: ToolSignal,
}

/// The model route the review runs on.
#[async_trait]
pub trait AutoReviewModel: Send + Sync {
    async fn review(&self, request: ReviewRequest) -> std::result::Result<ReviewStream, String>;
}

/// Publishes the Auto preset and the `tools/pre-execute` review gate.
pub struct AutoReviewPlugin {
    sessions: Arc<dyn AutoReviewSessions>,
    model: Arc<dyn AutoReviewModel>,
}

impl AutoReviewPlugin {
    /// Build from the host ports.
    pub fn new(sessions: Arc<dyn AutoReviewSessions>, model: Arc<dyn AutoReviewModel>) -> Self {
        Self { sessions, model }
    }
}

#[async_trait]
impl Plugin for AutoReviewPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let tools = ctx
            .get::<dsh_core_tools::units::u022a::ToolRegistry>(TOOLS_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{NAME}: missing required service {TOOLS_SERVICE_KEY}"))?;
        let presets = ctx
            .get::<PermissionPresetService>(PERMISSION_PRESETS_SERVICE_KEY)
            .ok_or_else(|| {
                anyhow!("{NAME}: missing required service {PERMISSION_PRESETS_SERVICE_KEY}")
            })?;
        let accepting = Arc::new(AtomicBool::new(true));
        let admit = {
            let accepting = Arc::clone(&accepting);
            Arc::new(move || {
                if accepting.load(Ordering::SeqCst) {
                    Ok(())
                } else {
                    Err("auto-review: integration is closing".to_owned())
                }
            })
        };
        let registration = presets
            .register_auto(admit)
            .map_err(|error| anyhow!("{NAME}: {error}"))?;
        let listener = Arc::new(AutoReviewListener {
            accepting: Arc::clone(&accepting),
            sessions: Arc::clone(&self.sessions),
            model: Arc::clone(&self.model),
            shown: Mutex::new(ShownSchemas::new()),
        });
        // The native registry keeps pre-execute entries for its lifetime, so the
        // listener becomes inert rather than being removed.
        tools.add_pre_execute_listener(listener);
        let sessions = Arc::clone(&self.sessions);
        ctx.effect(move || async move {
            accepting.store(false, Ordering::SeqCst);
            sessions.withdraw_auto();
            drop(registration);
        })?;
        Ok(())
    }
}

/// The `tools/pre-execute` waterfall listener guarding the Auto preset.
pub struct AutoReviewListener {
    accepting: Arc<AtomicBool>,
    sessions: Arc<dyn AutoReviewSessions>,
    model: Arc<dyn AutoReviewModel>,
    shown: Mutex<ShownSchemas>,
}

impl AutoReviewListener {
    fn accepting(&self) -> bool {
        self.accepting.load(Ordering::SeqCst)
    }

    async fn classify(
        &self,
        call: &PendingCall,
    ) -> std::result::Result<AutoReviewDecision, String> {
        let snapshot = {
            let mut shown = self.shown.lock().expect("auto-review schemas poisoned");
            self.sessions.snapshot(call, &mut shown)?
        };
        let messages = review_messages(&snapshot);
        // The review prompt is sent only through the model route and never enters a
        // Session log; the Session id supplies provider routing and request identity.
        let stream = self
            .model
            .review(ReviewRequest {
                provider: snapshot.provider.clone(),
                model: snapshot.model.clone(),
                system: REVIEW_POLICY.to_owned(),
                messages,
                session_id: call.session_id.clone(),
                purpose: AUTO_REVIEW_PURPOSE.to_owned(),
                signal: call.signal.clone(),
            })
            .await?;
        read_decision(&stream.blocks, &stream.finish)
    }
}

impl WaterfallListener<ToolRunContext, PreExecuteOutput> for AutoReviewListener {
    fn call<'a>(
        &'a self,
        exec: &'a ToolRunContext,
        next: Next<'a, PreExecuteOutput>,
    ) -> BoxFuture<'a, PreExecuteOutput> {
        Box::pin(async move {
            let Some(agent) = &exec.agent else {
                return next.run().await;
            };
            // The outer `run_code` transport is deliberately excluded; its started
            // inner calls are reviewed individually.
            if exec.parent.is_none() && exec.name == dsh_core_tools::units::u022b::RUN_CODE_NAME {
                return next.run().await;
            }
            let session_id = agent.id().as_str().to_owned();
            if !self.sessions.selects_auto(&session_id) {
                return next.run().await;
            }
            if !self.accepting() {
                return Ok(PreToolDecision::Cancel);
            }
            let call = PendingCall::of(exec, &session_id);
            let review = self.classify(&call).await;
            if !self.accepting() {
                return Ok(PreToolDecision::Cancel);
            }
            let decision = match review {
                Ok(decision) => decision,
                Err(error) => return Ok(failed_decision(&exec.name, &error)),
            };
            let denial_is_final = !decision.is_allow() && self.sessions.denies_ask(&session_id);
            if denial_is_final {
                return Ok(mapped(denied(&exec.name, denial_reason(&decision))));
            }
            let downstream = next.run().await;
            if !self.accepting() {
                return Ok(PreToolDecision::Cancel);
            }
            match downstream {
                Err(error) => Err(error),
                Ok(PreToolDecision::Allow) if !decision.is_allow() => {
                    Ok(mapped(ask_user(&exec.name, denial_reason(&decision))))
                }
                Ok(decision) => Ok(decision),
            }
        })
    }
}

fn denial_reason(decision: &AutoReviewDecision) -> Option<&str> {
    match decision {
        AutoReviewDecision::Deny { reason, .. } => reason.as_deref(),
        AutoReviewDecision::Allow { .. } => None,
    }
}

fn failed_decision(tool_name: &str, error: &str) -> PreToolDecision {
    mapped(failed(tool_name, error))
}

/// Project one unit decision onto the tool pipeline's protocol.
fn mapped(decision: ReviewedDecision) -> PreToolDecision {
    match decision {
        // The gate never materializes a bare delegate: callers use `next.run()` so
        // the pipeline's own fallback applies.
        ReviewedDecision::Next | ReviewedDecision::Allow => PreToolDecision::Allow,
        ReviewedDecision::Cancel => PreToolDecision::Cancel,
        ReviewedDecision::Deny {
            reason,
            name,
            code,
            denial_reason,
        } => PreToolDecision::Deny {
            reason,
            info: Some(ToolErrorInfo {
                name: name.to_owned(),
                code: code.to_owned(),
                reason: denial_reason,
            }),
        },
        ReviewedDecision::Ask {
            reason,
            display_reason,
        } => PreToolDecision::Ask {
            reason: Some(reason),
            display_reason: Some(display_reason_value(&display_reason)),
        },
    }
}

/// The Client's localized-text resolver value.
fn display_reason_value(display_reason: &crate::units::u076a::LocalizedText) -> Value {
    let mut map = serde_json::Map::new();
    for (language, text) in display_reason {
        map.insert((*language).to_owned(), Value::String(text.clone()));
    }
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u076a::{
        AUTO_REVIEW_DENIED_CODE, AUTO_REVIEW_DENIED_ERROR_NAME, AUTO_REVIEW_FAILED_CODE,
        AUTO_REVIEW_FAILED_ERROR_NAME, AutoReviewRisk, HistoricalEntry, HistoricalToolSchema,
        ReviewCallMode, ReviewSourceRole,
    };
    use dsh_prelude::serde_json::json;

    struct FakeSessions {
        auto: bool,
        never: bool,
        snapshot: std::result::Result<ReviewSnapshot, String>,
        withdrawn: AtomicBool,
        shown_seen: Mutex<usize>,
    }

    impl FakeSessions {
        fn new(auto: bool, never: bool) -> Arc<Self> {
            Arc::new(Self {
                auto,
                never,
                snapshot: Ok(snapshot()),
                withdrawn: AtomicBool::new(false),
                shown_seen: Mutex::new(0),
            })
        }

        fn failing() -> Arc<Self> {
            let sessions = FakeSessions::new(true, false);
            Arc::new(Self {
                snapshot: Err("auto-review: no complete request-header route is available".into()),
                ..FakeSessions {
                    auto: sessions.auto,
                    never: sessions.never,
                    snapshot: Ok(snapshot()),
                    withdrawn: AtomicBool::new(false),
                    shown_seen: Mutex::new(0),
                }
            })
        }
    }

    impl AutoReviewSessions for FakeSessions {
        fn selects_auto(&self, _session_id: &str) -> bool {
            self.auto
        }

        fn denies_ask(&self, _session_id: &str) -> bool {
            self.never
        }

        fn snapshot(
            &self,
            _call: &PendingCall,
            shown: &mut ShownSchemas,
        ) -> std::result::Result<ReviewSnapshot, String> {
            *self.shown_seen.lock().unwrap() += 1;
            let snapshot = self.snapshot.clone()?;
            shown.insert(
                snapshot.pending_key.clone(),
                snapshot.pending_schema.clone(),
            );
            Ok(snapshot)
        }

        fn withdraw_auto(&self) {
            self.withdrawn.store(true, Ordering::SeqCst);
        }
    }

    fn snapshot() -> ReviewSnapshot {
        ReviewSnapshot {
            provider: "deepseek".into(),
            model: "deepseek-chat".into(),
            cwd: "/repo".into(),
            history: vec![
                HistoricalEntry::UserMessage {
                    role: ReviewSourceRole::UserInstruction,
                    source: json!({"kind": "user"}),
                    content: json!([{"type": "text", "text": "clean the build"}]),
                },
                HistoricalEntry::ToolCall {
                    role: ReviewSourceRole::Fact,
                    mode: ReviewCallMode::Native,
                    name: "bash".into(),
                    arguments: "{\"command\":\"rm -rf build\"}".into(),
                },
            ],
            pending_key: "native\u{0}1\u{0}0\u{0}call-2".into(),
            pending_schema: HistoricalToolSchema {
                mode: ReviewCallMode::Native,
                name: "bash".into(),
                description: "Run a command".into(),
                parameters: json!({"type": "object"}),
            },
        }
    }

    struct FakeModel {
        stream: std::result::Result<ReviewStream, String>,
        seen: Mutex<Vec<ReviewRequest>>,
    }

    impl FakeModel {
        fn text(text: &str) -> Arc<Self> {
            Arc::new(Self {
                stream: Ok(ReviewStream {
                    blocks: vec![ReviewStreamBlock::Text(text.into())],
                    finish: ReviewFinish::Stop,
                }),
                seen: Mutex::new(Vec::new()),
            })
        }

        fn failing(message: &str) -> Arc<Self> {
            Arc::new(Self {
                stream: Err(message.into()),
                seen: Mutex::new(Vec::new()),
            })
        }
    }

    #[async_trait]
    impl AutoReviewModel for FakeModel {
        async fn review(
            &self,
            request: ReviewRequest,
        ) -> std::result::Result<ReviewStream, String> {
            self.seen.lock().unwrap().push(request);
            self.stream.clone()
        }
    }

    #[test]
    fn the_review_request_carries_the_fixed_policy_and_one_message_per_item() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let model = FakeModel::text(r#"{"risk":"low","decision":"allow"}"#);
                let listener = AutoReviewListener {
                    accepting: Arc::new(AtomicBool::new(true)),
                    sessions: FakeSessions::new(true, false),
                    model: model.clone(),
                    shown: Mutex::new(ShownSchemas::new()),
                };
                let decision = listener
                    .classify(&PendingCall {
                        session_id: "session".into(),
                        call_id: "call-2".into(),
                        root_call_id: "call-2".into(),
                        name: "bash".into(),
                        arguments: json!({"command": "rm -rf build"}),
                        ptc_inner: false,
                        signal: ToolSignal::new(),
                    })
                    .await
                    .expect("allows");
                assert!(decision.is_allow());
                let seen = model.seen.lock().unwrap();
                assert_eq!(seen[0].system, REVIEW_POLICY);
                assert_eq!(seen[0].purpose, AUTO_REVIEW_PURPOSE);
                assert_eq!(seen[0].session_id, "session");
                assert_eq!(seen[0].messages.len(), 3);
                assert_eq!(
                    seen[0].messages[0],
                    "ENVIRONMENT\n{\n  \"cwd\": \"/repo\"\n}"
                );
                assert!(seen[0].messages[1].starts_with("{\n  \"kind\": \"user-message\""));
                assert!(seen[0].messages[2].contains("\"kind\": \"tool-call\""));
            });
    }

    #[test]
    fn a_reviewer_failure_becomes_its_own_error_not_a_denial() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let listener = AutoReviewListener {
                    accepting: Arc::new(AtomicBool::new(true)),
                    sessions: FakeSessions::new(true, false),
                    model: FakeModel::failing("route unavailable"),
                    shown: Mutex::new(ShownSchemas::new()),
                };
                let error = listener
                    .classify(&PendingCall {
                        session_id: "session".into(),
                        call_id: "call".into(),
                        root_call_id: "call".into(),
                        name: "bash".into(),
                        arguments: json!({}),
                        ptc_inner: false,
                        signal: ToolSignal::new(),
                    })
                    .await
                    .expect_err("fails");
                assert_eq!(error, "route unavailable");
                assert_eq!(
                    mapped(failed("bash", &error)),
                    PreToolDecision::Deny {
                        reason:
                            "Auto review of tool \"bash\" failed; its body was not executed: route unavailable"
                                .into(),
                        info: Some(ToolErrorInfo {
                            name: AUTO_REVIEW_FAILED_ERROR_NAME.into(),
                            code: AUTO_REVIEW_FAILED_CODE.into(),
                            reason: None,
                        }),
                    }
                );
            });
    }

    #[test]
    fn a_snapshot_failure_is_reported_without_reviewing() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let model = FakeModel::text(r#"{"risk":"low","decision":"allow"}"#);
                let listener = AutoReviewListener {
                    accepting: Arc::new(AtomicBool::new(true)),
                    sessions: FakeSessions::failing(),
                    model: model.clone(),
                    shown: Mutex::new(ShownSchemas::new()),
                };
                let error = listener
                    .classify(&PendingCall {
                        session_id: "session".into(),
                        call_id: "call".into(),
                        root_call_id: "call".into(),
                        name: "bash".into(),
                        arguments: json!({}),
                        ptc_inner: false,
                        signal: ToolSignal::new(),
                    })
                    .await
                    .expect_err("no route");
                assert_eq!(
                    error,
                    "auto-review: no complete request-header route is available"
                );
                assert!(model.seen.lock().unwrap().is_empty());
            });
    }

    #[test]
    fn a_denial_projects_its_codes_and_optional_reason() {
        assert_eq!(
            mapped(denied("bash", Some("force push"))),
            PreToolDecision::Deny {
                reason: "Auto review rejected tool \"bash\"; its body was not executed".into(),
                info: Some(ToolErrorInfo {
                    name: AUTO_REVIEW_DENIED_ERROR_NAME.into(),
                    code: AUTO_REVIEW_DENIED_CODE.into(),
                    reason: Some("force push".into()),
                }),
            }
        );
        assert_eq!(
            mapped(denied("bash", None)),
            PreToolDecision::Deny {
                reason: "Auto review rejected tool \"bash\"; its body was not executed".into(),
                info: Some(ToolErrorInfo {
                    name: AUTO_REVIEW_DENIED_ERROR_NAME.into(),
                    code: AUTO_REVIEW_DENIED_CODE.into(),
                    reason: None,
                }),
            }
        );
    }

    #[test]
    fn an_ask_carries_every_locale_of_the_display_reason() {
        let PreToolDecision::Ask {
            reason,
            display_reason,
        } = mapped(ask_user("bash", Some("force push")))
        else {
            panic!("ask expected");
        };
        assert_eq!(
            reason.as_deref(),
            Some("Auto review denied tool \"bash\": force push")
        );
        let display = display_reason.expect("display reason");
        assert_eq!(
            display["en"],
            json!("Auto review denied this call: force push")
        );
        assert_eq!(display["zh"], json!("Auto review 拒绝了此调用：force push"));
        assert_eq!(display.as_object().map(|object| object.len()), Some(8));
    }

    struct NoSessions;

    impl dsh_interaction_permission_presets::units::u006b::session::LiveSessions for NoSessions {
        fn get(
            &self,
            _id: &dsh_core::ids::SessionId,
        ) -> Option<
            Arc<dyn dsh_interaction_permission_presets::units::u006b::session::PermissionSession>,
        > {
            None
        }
    }

    fn preset_service() -> Arc<PermissionPresetService> {
        use dsh_interaction_permission_presets::units::u006b::service::PermissionPresetsConfig;
        use dsh_interaction_permission_presets::units::u006b::types::{
            ApprovalPolicy, SandboxMode,
        };
        Arc::new(
            PermissionPresetService::new(
                PermissionPresetsConfig::empty(),
                Some(SandboxMode::WorkspaceWrite),
                Some(ApprovalPolicy::Ask),
                Arc::new(NoSessions),
            )
            .expect("preset service builds"),
        )
    }

    #[test]
    fn mounting_publishes_auto_and_unloading_withdraws_it() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let presets = preset_service();
                let sessions = FakeSessions::new(true, false);
                let mut runtime = dsh_cordis::Runtime::new();
                runtime
                    .mount(&Provider {
                        key: PERMISSION_PRESETS_SERVICE_KEY,
                        value: presets.clone(),
                    })
                    .await
                    .unwrap();
                runtime
                    .mount(&Provider {
                        key: TOOLS_SERVICE_KEY,
                        value: Arc::new(dsh_core_tools::units::u022a::ToolRegistry::new()),
                    })
                    .await
                    .unwrap();
                let plugin = AutoReviewPlugin::new(sessions.clone(), FakeModel::text("{}"));
                runtime.mount(&plugin).await.unwrap();
                assert!(presets.resolve(AUTO_PRESET).is_ok());
                let second = runtime
                    .mount(&AutoReviewPlugin::new(
                        sessions.clone(),
                        FakeModel::text("{}"),
                    ))
                    .await
                    .expect_err("Auto is published once");
                assert!(
                    format!("{second:#}").contains("is already registered"),
                    "{second:#}"
                );
                runtime.shutdown().await;
                assert!(presets.resolve(AUTO_PRESET).is_err());
                assert!(sessions.withdrawn.load(Ordering::SeqCst));
            });
    }

    #[test]
    fn a_host_that_never_wired_the_services_fails_loud() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let mut runtime = dsh_cordis::Runtime::new();
                let error = runtime
                    .mount(&AutoReviewPlugin::new(
                        FakeSessions::new(true, false),
                        FakeModel::text("{}"),
                    ))
                    .await
                    .expect_err("missing services");
                assert!(
                    format!("{error:#}").contains("missing required service"),
                    "{error:#}"
                );
            });
    }

    /// Exactly-typed service provider used to seed the runtime.
    struct Provider<T: Send + Sync + 'static> {
        key: &'static str,
        value: Arc<T>,
    }

    #[async_trait]
    impl<T: Send + Sync + 'static> Plugin for Provider<T> {
        fn name(&self) -> &'static str {
            "auto-review-test-provider"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(self.key, Arc::clone(&self.value))?;
            Ok(())
        }
    }

    #[test]
    fn deny_rules_follow_the_closed_protocol() {
        let deny = AutoReviewDecision::Deny {
            risk: AutoReviewRisk::High,
            reason: Some("secrets".into()),
        };
        assert_eq!(denial_reason(&deny), Some("secrets"));
        let allow = AutoReviewDecision::Allow {
            risk: AutoReviewRisk::Low,
        };
        assert_eq!(denial_reason(&allow), None);
    }
}
