//! Session system-prompt and context-injection composition for the browser backend.
//!
//! The turn composer owns durable admission. This module wires the oracle's
//! prompt registry content and the pre-step context producers into that
//! composition root.

use std::collections::HashMap;
use std::sync::{Arc, Mutex as SyncMutex};

use async_trait::async_trait;
use dsh_api_session_controller::units::u002::composer::{
    HookRegistration, PreStepListener, PreStepNext,
};
use dsh_context_time_context::units::u031a::{
    BrowserTimeZoneContext, DEFAULT_REFRESH_INTERVAL_MS, TimeContextState, TimeEvent, baseline_of,
    derive_browser_time_zone_context, format_timestamp, injection_suppressed,
    render_browser_time_zone_context, render_text, time_context_projection_apply,
};
use dsh_core::events::{EventEnvelope, Message, MessageRole};
use dsh_core_agent::Agent;
use dsh_core_agent_loop::{Failure, PreStepDecision, PreStepHookInput};
use dsh_core_scope::units::u041a::ScopeKey;
use dsh_core_system_prompt::units::u042a::render::{
    APPROVAL_POLICY_CONTEXT_ORDER, HARNESS_SOURCE_CONTEXT_ORDER, SUBAGENT_DELEGATION_CONTEXT_ORDER,
    WEB_SURFACE_CONTEXT_ORDER, WORKING_DIRECTORY_CONTEXT_ORDER,
};
use dsh_core_system_prompt::units::u042a::{
    ContributionText, PromptContext, PromptSection, SystemPrompt,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
struct OracleSection {
    name: String,
    order: i64,
    text: String,
}

#[derive(Debug, Deserialize, serde::Serialize, Clone)]
struct OracleSkillEntry {
    name: String,
    description: String,
}

struct CaptureContext(SyncMutex<Option<dsh_cordis::Context>>);

#[async_trait]
impl dsh_cordis::Plugin for CaptureContext {
    fn name(&self) -> &'static str {
        "session-content-context-capture"
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
        *self.0.lock().expect("context capture poisoned") = Some(ctx.clone());
        Ok(())
    }
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

fn implementation_source_root() -> String {
    if let Ok(configured) = std::env::var("DSH_SOURCE_ROOT") {
        if !configured.is_empty() {
            return configured;
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap_or_else(|| std::path::Path::new("/"));
    let mut text = root.display().to_string();
    if !text.ends_with('/') {
        text.push('/');
    }
    text
}

pub type SessionCwdByScope = Arc<SyncMutex<HashMap<ScopeKey, String>>>;
pub type SessionWebUrl = Arc<SyncMutex<String>>;

fn cwd_for_scope(
    cwd_by_scope: &SessionCwdByScope,
    scope: Option<ScopeKey>,
    fallback: &str,
) -> String {
    scope
        .and_then(|key| {
            cwd_by_scope
                .lock()
                .expect("session cwd map poisoned")
                .get(&key)
                .cloned()
        })
        .unwrap_or_else(|| fallback.to_owned())
}

pub struct SessionSystemPromptComposition {
    pub system_prompt: Arc<SystemPrompt>,
    pub runtime: dsh_cordis::Runtime,
}

/// Compose the oracle web profile's system-prompt registry content.
///
/// The registry object is shared by every agent in this backend. Its Cordis
/// owner is deliberately process-lifetime composition state: backend shutdown
/// is process shutdown in the browser host, matching the oracle profile tree.
pub async fn compose_system_prompt(
    cwd: &str,
    model: &str,
    advertised_url: &str,
    cwd_by_scope: SessionCwdByScope,
    web_url: SessionWebUrl,
) -> Result<SessionSystemPromptComposition, String> {
    *web_url.lock().expect("session web url poisoned") = advertised_url.to_owned();
    let system_prompt = Arc::new(SystemPrompt::new());
    let capture = Arc::new(CaptureContext(SyncMutex::new(None)));
    let mut runtime = dsh_cordis::Runtime::new();
    runtime
        .mount(capture.as_ref())
        .await
        .map_err(|error| format!("session content context capture failed: {error}"))?;
    let ctx = capture
        .0
        .lock()
        .expect("context capture poisoned")
        .clone()
        .ok_or_else(|| "session content context capture produced no context".to_owned())?;

    let sections: Vec<OracleSection> =
        serde_json::from_str(include_str!("oracle_system_sections.json"))
            .map_err(|error| format!("oracle system section data is invalid: {error}"))?;
    for section in sections {
        let text = if section.name == "deployment:persona-prefix" {
            format!("You are a coding agent powered by the {model} model.")
        } else {
            section.text
        };
        system_prompt
            .section(
                &ctx,
                None,
                PromptSection::static_text(section.name, section.order, text),
            )
            .map_err(|error| format!("system prompt section registration failed: {error}"))?;
    }

    let context = |name: &str, order: i64, text: String, required: bool| PromptContext {
        name: name.into(),
        order,
        text: ContributionText::Static(text),
        interpolate: Some(false),
        required: Some(required),
    };
    let fallback_cwd = cwd.to_owned();
    let working_directory_cwds = cwd_by_scope.clone();
    let sandbox_cwds = cwd_by_scope.clone();
    let working_directory = PromptContext {
        name: "working-directory:current".into(),
        order: WORKING_DIRECTORY_CONTEXT_ORDER,
        text: ContributionText::Dynamic(Arc::new(move |context| {
            let cwd = cwd_for_scope(&working_directory_cwds, context.scope, &fallback_cwd);
            Ok(format!("Current working directory: {}.", json_string(&cwd)))
        })),
        interpolate: Some(false),
        required: Some(true),
    };
    let fallback_cwd = cwd.to_owned();
    let sandbox_policy = PromptContext {
        name: "sandbox:policy".into(),
        order: 110,
        text: ContributionText::Dynamic(Arc::new(move |context| {
            let cwd = cwd_for_scope(&sandbox_cwds, context.scope, &fallback_cwd);
            Ok(format!(
                "Current DSH file policy: workspace-write. Any available operation enforced by the DSH file sandbox may modify files under the session workspace: {}. Some platform temporary areas may also be writable.",
                json_string(&cwd)
            ))
        })),
        interpolate: Some(false),
        required: Some(false),
    };
    let web_surface_url = web_url.clone();
    let web_surface = PromptContext {
        name: "app:web-surface".into(),
        order: WEB_SURFACE_CONTEXT_ORDER,
        text: ContributionText::Dynamic(Arc::new(move |_context| {
            let url = web_surface_url
                .lock()
                .expect("session web url poisoned")
                .clone();
            Ok(format!(
                "Current DeepSeek Harness Web GUI URL: {}.",
                json_string(&url)
            ))
        })),
        interpolate: Some(false),
        required: Some(false),
    };
    let registrations = [
        working_directory,
        sandbox_policy,
        context(
            "approval:policy",
            APPROVAL_POLICY_CONTEXT_ORDER,
            "Approval prompts are enabled in this session: operations that require approval may ask through the configured answerers; without an available answerer, the request fails closed.".into(),
            false,
        ),
        context(
            "subagent:identity",
            SUBAGENT_DELEGATION_CONTEXT_ORDER,
            "You are the root agent. Your name is \"lead\".\n\nTo message other agents, use send_message({ agent: \"<agent-name>\", message: \"...\" }).\nUse list_agents({}) to find your collaborator agents and their names.".into(),
            false,
        ),
        context(
            "harness:source",
            HARNESS_SOURCE_CONTEXT_ORDER,
            format!(
                "Current DeepSeek Harness implementation checkout: {}.",
                json_string(&implementation_source_root())
            ),
            false,
        ),
        web_surface,
    ];
    for registration in registrations {
        system_prompt
            .context(&ctx, None, registration)
            .map_err(|error| format!("system prompt context registration failed: {error}"))?;
    }

    Ok(SessionSystemPromptComposition {
        system_prompt,
        runtime,
    })
}

fn escape_catalog_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn user_text_message(text: String, source: Value) -> Message {
    Message {
        role: MessageRole::User,
        content: json!([{ "type": "text", "text": text }]),
        id: Some(uuid::Uuid::new_v4().to_string()),
        source: Some(source),
        name: None,
    }
}

fn catalog_message(entries: &[OracleSkillEntry]) -> Message {
    let lines = entries
        .iter()
        .map(|entry| {
            format!(
                "- `{}`: {}",
                entry.name,
                escape_catalog_text(&entry.description)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let text = format!(
        "<system-reminder>\nA skill is a reusable set of task-specific instructions. The following skills are available in this session:\n\n<available_skills>\n{lines}\n</available_skills>\n\nIf the user names a skill, or the task clearly matches a skill's description, call the `skill` tool with the exact skill name before taking task actions. Load all applicable skills, then follow their full instructions. This catalog contains summaries only; do not infer or follow a skill's instructions until it has been loaded.\nA user may also invoke a skill directly; its <skill_content> block then appears in this conversation. Follow it, and do not call the `skill` tool again for that skill.\n</system-reminder>"
    );
    user_text_message(
        text,
        json!({
            "kind": "skill-catalog",
            "form": "catalog",
            "entries": entries,
        }),
    )
}

fn same_catalog_entries(a: &[OracleSkillEntry], value: Option<&Value>) -> bool {
    let Some(value) = value else {
        return false;
    };
    serde_json::to_value(a).ok().as_ref() == Some(value)
}

fn catalog_already_visible(agent: &Agent, entries: &[OracleSkillEntry]) -> bool {
    let visible = agent
        .session()
        .surface_nodes()
        .map(|nodes| {
            nodes
                .into_iter()
                .map(|seq| seq.get())
                .collect::<std::collections::HashSet<_>>()
        })
        .unwrap_or_default();
    agent.events().iter().rev().any(|event| {
        event.kind == "user/message"
            && visible.contains(&event.seq.get())
            && event
                .data
                .get("source")
                .and_then(|source| source.get("kind"))
                .and_then(Value::as_str)
                == Some("skill-catalog")
            && same_catalog_entries(
                entries,
                event
                    .data
                    .get("source")
                    .and_then(|source| source.get("entries")),
            )
    })
}

fn fold_time_state(events: &[EventEnvelope]) -> TimeContextState {
    let mut state = TimeContextState::default();
    for event in events {
        let folded = match event.kind.as_str() {
            "turn/start" => TimeEvent::TurnStart {
                turn: event.data.get("turn").and_then(Value::as_u64).unwrap_or(0),
            },
            "turn/end" => TimeEvent::TurnEnd,
            "user/message" => {
                let source = event.data.get("source");
                TimeEvent::UserMessage {
                    time: event.time as f64,
                    source_kind: source
                        .and_then(|source| source.get("kind"))
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                    client_time_zone: source
                        .and_then(|source| source.get("clientTimeZone"))
                        .and_then(Value::as_str),
                }
            }
            "assistant/message" => TimeEvent::AssistantMessage {
                time: event.time as f64,
            },
            "tool/result" => TimeEvent::ToolResult {
                time: event.time as f64,
            },
            _ => TimeEvent::Other,
        };
        state = time_context_projection_apply(&state, &folded);
    }
    state
}

struct SessionContentPreStepListener {
    agent: Arc<Agent>,
    skill_entries: Arc<Vec<OracleSkillEntry>>,
}

impl SessionContentPreStepListener {
    fn time_message(&self, input: &PreStepHookInput) -> Result<Option<Message>, Failure> {
        let events = self.agent.events();
        let state = fold_time_state(&events);
        let now = dsh_prelude::chrono::Utc::now().timestamp_millis() as f64;
        if injection_suppressed(&state, DEFAULT_REFRESH_INTERVAL_MS, now) {
            return Ok(None);
        }
        let reported_strings = input
            .messages
            .iter()
            .filter_map(|message| {
                let source = message.source.as_ref()?;
                if source.get("kind").and_then(Value::as_str) != Some("user") {
                    return None;
                }
                source
                    .get("clientTimeZone")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>();
        let reported = reported_strings
            .iter()
            .map(|zone| Some(zone.as_str()))
            .collect::<Vec<_>>();
        let browser = derive_browser_time_zone_context(&reported, &state.browser_time_zones)
            .map_err(|error| Failure::new("TIME_CONTEXT_INVALID", error))?;
        let selected = match &browser {
            BrowserTimeZoneContext::Resolved { time_zone } => time_zone.clone(),
            _ => "UTC".into(),
        };
        let timestamp = format_timestamp(now, &selected);
        let browser_text = render_browser_time_zone_context(&browser);
        let text = render_text(
            input.position.turn,
            input.position.step,
            baseline_of(&state, input.position.step),
            now,
            &timestamp,
            &browser_text,
        );
        Ok(Some(user_text_message(
            text.clone(),
            json!({
                "kind": "time-context",
                "form": "snapshot",
                "sections": [{ "name": "time-context", "text": text }],
            }),
        )))
    }
}

#[async_trait]
impl PreStepListener for SessionContentPreStepListener {
    async fn call(
        &self,
        input: PreStepHookInput,
        next: PreStepNext,
    ) -> Result<PreStepDecision, Failure> {
        let decision = next.run().await?;
        let PreStepDecision::Enter {
            mut messages,
            starts_request_series,
        } = decision
        else {
            return Ok(decision);
        };

        if !catalog_already_visible(&self.agent, &self.skill_entries) {
            messages.push(catalog_message(&self.skill_entries));
        }
        if let Some(time) = self.time_message(&input)? {
            messages.push(time);
        }
        Ok(PreStepDecision::Enter {
            messages,
            starts_request_series,
        })
    }
}

/// Process-backend ownership of per-agent pre-step registrations. Keeping the
/// handles here prevents RAII removal while the owning composer is live.
pub struct SessionContentHooks {
    registrations: SyncMutex<HashMap<String, HookRegistration>>,
    cwd_by_scope: SessionCwdByScope,
    web_url: SessionWebUrl,
}

impl SessionContentHooks {
    pub fn new(cwd_by_scope: SessionCwdByScope, web_url: SessionWebUrl) -> Self {
        Self {
            registrations: SyncMutex::new(HashMap::new()),
            cwd_by_scope,
            web_url,
        }
    }

    pub fn publish_web_url(&self, url: String) {
        *self.web_url.lock().expect("session web url poisoned") = url;
    }

    pub fn drop_agent(&self, agent: &Agent) {
        self.cwd_by_scope
            .lock()
            .expect("session cwd map poisoned")
            .remove(&agent.scope_key());
        self.registrations
            .lock()
            .expect("session content hooks poisoned")
            .remove(agent.id().as_str());
    }

    /// Install the oracle pre-step context producers once for one composed agent.
    pub fn install(
        &self,
        agent: Arc<Agent>,
        hooks: &dsh_api_session_controller::units::u002::composer::AgentHookDispatcher,
    ) {
        let session_id = agent.id().as_str().to_owned();
        if let Some(cwd) = agent.header().cwd {
            self.cwd_by_scope
                .lock()
                .expect("session cwd map poisoned")
                .insert(agent.scope_key(), cwd);
        }
        {
            let registrations = self
                .registrations
                .lock()
                .expect("session content hooks poisoned");
            if registrations.contains_key(&session_id) {
                return;
            }
        }
        let skill_entries = Arc::new(
            serde_json::from_str::<Vec<OracleSkillEntry>>(include_str!(
                "oracle_skill_catalog_entries.json"
            ))
            .unwrap_or_default(),
        );
        if skill_entries.is_empty() {
            return;
        }
        let registration = hooks.register_pre_step(
            None,
            Arc::new(SessionContentPreStepListener {
                agent,
                skill_entries,
            }),
        );
        self.registrations
            .lock()
            .expect("session content hooks poisoned")
            .insert(session_id, registration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn composed_prompt_has_oracle_sections_and_scoped_working_directory() {
        let cwd_by_scope: SessionCwdByScope = Arc::new(SyncMutex::new(HashMap::new()));
        let scope = ScopeKey::new();
        cwd_by_scope
            .lock()
            .expect("session cwd map poisoned")
            .insert(scope, "/tmp/v41-session-cwd".to_owned());
        let composition = compose_system_prompt(
            "/fallback-cwd",
            "nvidia/nemotron-3.5-bolt-e4b",
            "http://127.0.0.1:3080",
            cwd_by_scope,
            Arc::new(SyncMutex::new(String::new())),
        )
        .await
        .expect("compose system prompt");
        let assembly = composition
            .system_prompt
            .assemble(Some(scope))
            .expect("assemble scoped prompt");
        assert_eq!(assembly.sections.len(), 19);
        assert_eq!(assembly.sections[0].name, "harness:identity");
        assert_eq!(assembly.sections[1].name, "deployment:persona-prefix");
        assert_eq!(
            assembly.sections[1].text,
            "You are a coding agent powered by the nvidia/nemotron-3.5-bolt-e4b model."
        );
        assert_eq!(
            assembly.sections.last().expect("last section").name,
            "app:web-surface"
        );
        assert_eq!(
            assembly
                .contexts
                .iter()
                .map(|context| context.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "working-directory:current",
                "sandbox:policy",
                "approval:policy",
                "subagent:identity",
                "harness:source",
                "app:web-surface",
            ]
        );
        assert_eq!(
            assembly.contexts[0].text,
            "Current working directory: \"/tmp/v41-session-cwd\"."
        );
        assert!(assembly.contexts[1].text.contains("/tmp/v41-session-cwd"));
        composition.runtime.shutdown().await;
    }
}
