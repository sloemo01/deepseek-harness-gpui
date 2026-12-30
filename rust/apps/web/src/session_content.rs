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
use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_core_agent_loop::{Failure, PreStepDecision, PreStepHookInput};
use dsh_core_scope::units::u041a::ScopeKey;
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_system_prompt::units::u042a::render::{
    APPROVAL_POLICY_CONTEXT_ORDER, HARNESS_SOURCE_CONTEXT_ORDER, SUBAGENT_DELEGATION_CONTEXT_ORDER,
    WEB_SURFACE_CONTEXT_ORDER, WORKING_DIRECTORY_CONTEXT_ORDER,
};
use dsh_core_system_prompt::units::u042a::{
    ContributionText, PromptContext, PromptSection, SystemPrompt,
};
use dsh_interaction_user_approval::units::u009c::{ASK_SENTENCE, ApprovalAgent, ApprovalService};
use dsh_sandbox_sandbox_policy::units::u106c::service::{
    ComposedSandboxPolicy, SandboxMode, SandboxPolicyService,
};
use dsh_skill_skill::units::u031c::{self as skill_registry, escape_text};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
struct OracleSection {
    name: String,
    order: i64,
    text: String,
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

/// The open chats, for the folder each one works in now.
pub type SessionCwdByScope = Arc<SyncMutex<HashMap<ScopeKey, LiveSession>>>;
pub type SessionWebUrl = Arc<SyncMutex<String>>;

/// The folder the chat of `scope` works in, also after it moved to a worktree.
pub fn cwd_for_scope(
    cwd_by_scope: &SessionCwdByScope,
    scope: Option<ScopeKey>,
    fallback: &str,
) -> String {
    let session = scope.and_then(|key| {
        cwd_by_scope
            .lock()
            .expect("session cwd map poisoned")
            .get(&key)
            .cloned()
    });
    session
        .and_then(|session| session.working_directory())
        .unwrap_or_else(|| fallback.to_owned())
}

/// Where a session's permissions are read for what the model is told. Without
/// services the session is described with the default preset.
#[derive(Default)]
pub struct SessionPolicies {
    pub agents: Option<LiveAgentRegistry>,
    pub sandbox: Option<Arc<SandboxPolicyService>>,
    pub approval: Option<Arc<ApprovalService>>,
}

impl SessionPolicies {
    fn agent(&self, scope: Option<ScopeKey>) -> Option<Arc<Agent>> {
        self.agents.as_ref()?.get_by_scope(scope?)
    }

    fn sandbox_text(&self, scope: Option<ScopeKey>, cwd: &str) -> Result<String, String> {
        let (policy, folders) = match &self.sandbox {
            Some(service) => service.resolve_with_session_roots(self.agent(scope).as_ref(), None)?,
            None => (ComposedSandboxPolicy {
                mode: SandboxMode::WorkspaceWrite,
                workspace_root: cwd.into(),
                additional_writable_roots: Vec::new(),
                session_id: None,
            }, Vec::new()),
        };
        let text = policy.render_context();
        if folders.is_empty() {
            return Ok(text);
        }
        // Said in every mode; only a writing one names them in the policy.
        let folders: Vec<_> = folders.iter().map(|folder| folder.to_string_lossy()).collect();
        let folders = dsh_prelude::serde_json::to_string(&folders).map_err(|error| error.to_string())?;
        Ok(format!("Other directories of this session: {folders}.\n\n{text}"))
    }

    fn approval_text(&self, scope: Option<ScopeKey>) -> String {
        let Some(service) = &self.approval else {
            return ASK_SENTENCE.into();
        };
        let agent = self.agent(scope).map(|agent| agent as Arc<dyn ApprovalAgent>);
        service.system_prompt_context(agent.as_ref()).text.into()
    }
}

pub struct SessionSystemPromptComposition {
    pub system_prompt: Arc<SystemPrompt>,
    pub runtime: dsh_cordis::Runtime,
}

/// Compose the system-prompt registry content: the oracle web profile's
/// sections, with DSH's own text where they name the product.
///
/// `advertised_url` is empty while no server has published an address.
///
/// The registry object is shared by every agent in this backend. Its Cordis
/// owner is deliberately process-lifetime composition state: backend shutdown
/// is process shutdown in the browser host, matching the oracle profile tree.
///
/// With `profile`, the booted profile's registry and its worker own every
/// section their plugins declare; this composition adds DSH's own texts and
/// the contexts the profile cannot render without this backend's chats.
pub async fn compose_system_prompt(
    cwd: &str,
    advertised_url: &str,
    cwd_by_scope: SessionCwdByScope,
    web_url: SessionWebUrl,
    policies: SessionPolicies,
    profile: Option<Arc<SystemPrompt>>,
) -> Result<SessionSystemPromptComposition, String> {
    *web_url.lock().expect("session web url poisoned") = advertised_url.to_owned();
    let booted = profile.is_some();
    let system_prompt =
        Arc::new(profile.map_or_else(SystemPrompt::new, SystemPrompt::layered_on));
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
        if booted && crate::product::section_text(&section.name).is_none() {
            continue;
        }
        let text = if section.name == "deployment:persona-prefix" {
            // Each turn fills the placeholder with the session's own model.
            "You are a coding agent powered by the {{model}} model.".to_owned()
        } else {
            crate::product::section_text(&section.name).map_or(section.text, str::to_owned)
        };
        let mut definition = PromptSection::static_text(section.name, section.order, "");
        if definition.name == dsh_core_system_prompt::units::u042a::render::PROGRESS_UPDATES_DETAIL_SECTION {
            let agents = policies.agents.clone();
            let sessions = cwd_by_scope.clone();
            definition.interpolate = Some(false);
            definition.text = ContributionText::Dynamic(Arc::new(move |assembly| {
                let header = assembly.scope.and_then(|scope| {
                    agents.as_ref().and_then(|agents| agents.get_by_scope(scope)).map(|agent| agent.header())
                        .or_else(|| sessions.lock().expect("session cwd map poisoned").get(&scope).map(LiveSession::header))
                });
                if header.is_some_and(|header| {
                    header.origin == Some(dsh_core::session_header::SessionOrigin::Subagent)
                        || matches!(header.agent_preset.as_deref(), Some("chat" | "minimal" | "claude" | "claude-code"))
                }) {
                    return Ok(String::new());
                }
                Ok(text.clone())
            }));
        } else {
            definition.text = ContributionText::Static(text);
        }
        system_prompt
            .section(&ctx, None, definition)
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
    let policies = Arc::new(policies);
    let sandbox_policies = policies.clone();
    let approval_policy = PromptContext {
        name: "approval:policy".into(),
        order: APPROVAL_POLICY_CONTEXT_ORDER,
        text: ContributionText::Dynamic(Arc::new(move |context| {
            Ok(policies.approval_text(context.scope))
        })),
        interpolate: Some(false),
        required: Some(false),
    };
    let sandbox_policy = PromptContext {
        name: "sandbox:policy".into(),
        order: 110,
        text: ContributionText::Dynamic(Arc::new(move |context| {
            let cwd = cwd_for_scope(&sandbox_cwds, context.scope, &fallback_cwd);
            sandbox_policies.sandbox_text(context.scope, &cwd)
        })),
        interpolate: Some(false),
        required: Some(false),
    };
    let web_surface_url = web_url.clone();
    let application = std::env::current_exe()
        .ok()
        .and_then(|executable| crate::product::application_of(&executable));
    let web_surface = PromptContext {
        name: "app:web-surface".into(),
        order: WEB_SURFACE_CONTEXT_ORDER,
        text: ContributionText::Dynamic(Arc::new(move |_context| {
            let url = web_surface_url
                .lock()
                .expect("session web url poisoned")
                .clone();
            Ok(crate::product::interface_context(&url, application.as_deref()))
        })),
        interpolate: Some(false),
        required: Some(false),
    };
    let mut registrations = vec![
        working_directory,
        sandbox_policy,
        approval_policy,
        context(
            "harness:source",
            HARNESS_SOURCE_CONTEXT_ORDER,
            crate::product::source_context(crate::product::source_checkout().as_deref()),
            false,
        ),
        web_surface,
    ];
    if !booted {
        registrations.push(context(
            "subagent:identity",
            SUBAGENT_DELEGATION_CONTEXT_ORDER,
            "You are the root agent. Your name is \"lead\".\n\nTo message other agents, use send_message({ agent: \"<agent-name>\", message: \"...\" }).\nUse list_agents({}) to find your collaborator agents and their names.".into(),
            false,
        ));
    }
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

fn user_text_message(text: String, source: Value) -> Message {
    Message {
        role: MessageRole::User,
        content: json!([{ "type": "text", "text": text }]),
        id: Some(uuid::Uuid::new_v4().to_string()),
        source: Some(source),
        name: None,
    }
}

/// JavaScript `\s`: ASCII whitespace, Unicode space separators, line
/// terminators, and zero-width no-break space.
fn is_js_regex_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{000b}' | '\u{000c}' | '\r' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// `/name` gesture tokens inside one user text, deduplicated in first-seen
/// order. Direct port of the oracle whitespace-bounded global regular
/// expression, including its lookahead.
fn scan_invoked_skill_names(text: &str) -> Vec<String> {
    let mut names = Vec::<String>::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (position, (byte, c)) in chars.iter().enumerate() {
        if *c != '/' {
            continue;
        }
        let boundary_before = position == 0
            || chars
                .get(position.wrapping_sub(1))
                .is_some_and(|(_, previous)| is_js_regex_whitespace(*previous));
        if !boundary_before {
            continue;
        }
        let mut end = position + 1;
        let mut last_hyphen = false;
        while end < chars.len() {
            let ch = chars[end].1;
            if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
                last_hyphen = false;
                end += 1;
            } else if ch == '-' && !last_hyphen && end > position + 1 {
                last_hyphen = true;
                end += 1;
            } else {
                break;
            }
        }
        if end == position + 1 || last_hyphen {
            continue;
        }
        let boundary_after = end == chars.len() || is_js_regex_whitespace(chars[end].1);
        if !boundary_after {
            continue;
        }
        let byte_end = if end == chars.len() {
            text.len()
        } else {
            chars[end].0
        };
        let name = &text[*byte + 1..byte_end];
        if skill_registry::is_skill_name(name) && !names.iter().any(|existing| existing == name) {
            names.push(name.to_owned());
        }
    }
    names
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
    cwd_by_scope: SessionCwdByScope,
    fallback_cwd: String,
    skills: Option<Arc<skill_registry::SkillRegistry>>,
}

/// Oracle `tool-skill` catalog description normalization: whitespace-folded,
/// capped at the configured maximum with an exact three-dot truncation.
fn catalog_description(value: &str, max_length: usize) -> String {
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.chars().count() <= max_length {
        normalized
    } else {
        let kept = normalized
            .chars()
            .take(max_length.saturating_sub(3))
            .collect::<String>();
        format!("{kept}...")
    }
}

/// Canonical durable identity of one catalog publication. The oracle hashes
/// this exact concatenation; equality is all the pre-step boundary needs, so
/// the comparison reads the canonical rows directly.
fn catalog_canonical(entries: &[(String, String)], incomplete: bool) -> String {
    let mut canonical = String::new();
    if incomplete {
        canonical.push_str("incomplete\n");
    }
    for (name, description) in entries {
        canonical.push_str(
            &serde_json::to_string(&json!([name, description])).unwrap_or_else(|_| "[]".into()),
        );
        canonical.push('\n');
    }
    canonical
}

fn render_catalog_entries(entries: &[(String, String)]) -> Vec<String> {
    entries
        .iter()
        .map(|(name, description)| format!("- `{name}`: {}", escape_text(description)))
        .collect()
}

fn incomplete_catalog_notice() -> &'static str {
    "Some skills could not be checked. Only confirmed skills are listed; a lower-priority definition of the same name may be selected when a preferred source is unavailable. Discovery will be retried on the next request."
}

fn catalog_user_message(entries: &[(String, String)], incomplete: bool, update: bool) -> Message {
    let mut lines = Vec::new();
    lines.push("<system-reminder>".to_owned());
    if update {
        lines.push(
            if incomplete {
                "Skill discovery is incomplete. This catalog of currently available skills replaces every earlier available-skills list in this session:"
            } else {
                "The available skill catalog changed. This complete catalog replaces every earlier available-skills list in this session:"
            }
            .to_owned(),
        );
    } else {
        lines.push(
            if entries.is_empty() {
                "No skills could be confirmed in this discovery attempt."
            } else {
                "A skill is a reusable set of task-specific instructions. The following skills are available in this session:"
            }
            .to_owned(),
        );
    }
    lines.push(String::new());
    lines.push("<available_skills>".to_owned());
    lines.extend(render_catalog_entries(entries));
    lines.push("</available_skills>".to_owned());
    lines.push(String::new());
    if incomplete {
        lines.push(incomplete_catalog_notice().to_owned());
        lines.push(String::new());
    }
    if update {
        if entries.is_empty() {
            lines.push(
                if incomplete {
                    "No skills could be confirmed in this discovery attempt. Do not use names from earlier skill catalogs."
                } else {
                    "No skills are currently available through the `skill` tool. Do not use names from earlier skill catalogs."
                }
                .to_owned(),
            );
            lines.push("A user may still invoke a skill directly; its <skill_content> block then appears in this conversation. Follow it, and do not call the `skill` tool for it.".to_owned());
        } else {
            lines.push("Use only names in this replacement catalog. If the user names a listed skill, or the task clearly matches its description, call the `skill` tool with the exact name before acting.".to_owned());
            lines.push("A user may also invoke a skill directly; its <skill_content> block then appears in this conversation. Follow it, and do not call the `skill` tool again for that skill.".to_owned());
        }
    } else {
        lines.push(
            if entries.is_empty() {
                "Wait for an updated catalog before calling the `skill` tool. Do not infer skill instructions from an empty catalog."
            } else {
                "If the user names a skill, or the task clearly matches a skill's description, call the `skill` tool with the exact skill name before taking task actions. Load all applicable skills, then follow their full instructions. This catalog contains summaries only; do not infer or follow a skill's instructions until it has been loaded."
            }
            .to_owned(),
        );
        lines.push("A user may also invoke a skill directly; its <skill_content> block then appears in this conversation. Follow it, and do not call the `skill` tool again for that skill.".to_owned());
    }
    lines.push("</system-reminder>".to_owned());
    let text = lines.join("\n");
    let entries_json = entries
        .iter()
        .map(|(name, description)| json!({ "name": name, "description": description }))
        .collect::<Vec<_>>();
    let mut source = json!({
        "kind": "skill-catalog",
        "form": "catalog",
        "entries": entries_json,
    });
    if update {
        source["update"] = json!(true);
    }
    if incomplete {
        source["incomplete"] = json!(true);
    }
    user_text_message(text, source)
}

/// Read the durable catalog publication state of one session: the latest
/// skill-catalog row's canonical content, whether any catalog was published,
/// and whether that latest row was a replacement update.
fn catalog_history(events: &[EventEnvelope]) -> (bool, Option<String>) {
    for event in events.iter().rev() {
        if event.kind != "user/message" {
            continue;
        }
        let source = event.data.get("source");
        if source
            .and_then(|source| source.get("kind"))
            .and_then(Value::as_str)
            != Some("skill-catalog")
        {
            continue;
        }
        let entries = source
            .and_then(|source| source.get("entries"))
            .and_then(Value::as_array)
            .map(|rows| {
                rows.iter()
                    .filter_map(|row| {
                        Some((
                            row.get("name")?.as_str()?.to_owned(),
                            row.get("description")?.as_str()?.to_owned(),
                        ))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let incomplete = source
            .and_then(|source| source.get("incomplete"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        return (true, Some(catalog_canonical(&entries, incomplete)));
    }
    (false, None)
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

impl SessionContentPreStepListener {
    fn scope_cwd(&self) -> String {
        cwd_for_scope(&self.cwd_by_scope, Some(self.agent.scope_key()), &self.fallback_cwd)
    }

    /// Oracle `tool-skill` pre-step catalog producer. The catalog publishes on
    /// its first nonempty complete observation and republishes as a replacement
    /// update whenever the visible entries or discovery completeness change;
    /// an unchanged catalog is never repeated.
    async fn skill_catalog_message(&self) -> Option<Message> {
        let registry = self.skills.clone()?;
        let cwd = self.scope_cwd();
        let snapshot = registry
            .snapshot(&skill_registry::SkillViewOptions {
                cwd: Some(cwd),
                ..Default::default()
            })
            .await
            .ok()?;
        let entries = snapshot
            .skills
            .iter()
            .filter(|skill| skill_registry::is_model_invocable(&skill.invocation))
            .map(|skill| {
                (
                    skill.name.clone(),
                    catalog_description(&skill.description, 500),
                )
            })
            .collect::<Vec<_>>();
        let incomplete = !snapshot.complete;
        let canonical = catalog_canonical(&entries, incomplete);
        let (published, visible) = catalog_history(&self.agent.events());
        if visible.as_deref() == Some(canonical.as_str()) {
            return None;
        }
        if !published && entries.is_empty() && !incomplete {
            return None;
        }
        Some(catalog_user_message(&entries, incomplete, published))
    }
}

impl SessionContentPreStepListener {
    /// Oracle `tool-skill` user-explicit invocation producer. Only the claimed
    /// user batch is scanned — never externally sourced or downstream-injected
    /// text — and each user-invocable skill body is appended after every
    /// already-resolved background injection.
    async fn skill_invocation_messages(&self, input: &PreStepHookInput) -> Vec<Message> {
        let Some(registry) = self.skills.clone() else {
            return Vec::new();
        };
        let mut names = Vec::<String>::new();
        for message in &input.messages {
            let Some(source) = message.source.as_ref() else {
                continue;
            };
            if source.get("kind").and_then(Value::as_str) != Some("user") {
                continue;
            }
            let Some(blocks) = message.content.as_array() else {
                continue;
            };
            for block in blocks {
                if block.get("type").and_then(Value::as_str) != Some("text") {
                    continue;
                }
                let Some(text) = block.get("text").and_then(Value::as_str) else {
                    continue;
                };
                for name in scan_invoked_skill_names(text) {
                    if !names.iter().any(|existing| *existing == name) {
                        names.push(name);
                    }
                }
            }
        }
        if names.is_empty() {
            return Vec::new();
        }
        let cwd = self.scope_cwd();
        let options = skill_registry::SkillViewOptions {
            cwd: Some(cwd),
            ..Default::default()
        };
        let mut injections = Vec::new();
        for name in names {
            let skill = match registry.get(&name, &options).await {
                Ok(Some(skill)) => skill,
                _ => continue,
            };
            if !skill.summary.invocation.user_invocable {
                continue;
            }
            let text = skill_registry::render_skill_content(
                &skill.summary.name,
                &skill.summary.provider,
                skill.summary.resource_base.as_ref(),
                &skill.content,
            );
            injections.push(user_text_message(
                text,
                serde_json::to_value(skill_registry::SkillInvocationSource::new(name))
                    .unwrap_or_else(|_| json!({"kind":"skill-invocation","form":"instructions"})),
            ));
        }
        injections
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

        // Oracle row order inside one step: runtime-context, skill-catalog,
        // then time-context.
        if let Some(catalog) = self.skill_catalog_message().await {
            messages.push(catalog);
        }
        if let Some(time) = self.time_message(&input)? {
            messages.push(time);
        }
        for invocation in self.skill_invocation_messages(&input).await {
            messages.push(invocation);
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
    native_time_context: bool,
    skills: Option<Arc<skill_registry::SkillRegistry>>,
}

impl SessionContentHooks {
    pub fn new(
        cwd_by_scope: SessionCwdByScope,
        web_url: SessionWebUrl,
        native_time_context: bool,
        skills: Option<Arc<skill_registry::SkillRegistry>>,
    ) -> Self {
        Self {
            registrations: SyncMutex::new(HashMap::new()),
            cwd_by_scope,
            web_url,
            native_time_context,
            skills,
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
        self.cwd_by_scope
            .lock()
            .expect("session cwd map poisoned")
            .insert(agent.scope_key(), agent.session());
        {
            let registrations = self
                .registrations
                .lock()
                .expect("session content hooks poisoned");
            if registrations.contains_key(&session_id) {
                return;
            }
        }
        if !self.native_time_context {
            return;
        }
        let registration = hooks.register_pre_step(
            None,
            Arc::new(SessionContentPreStepListener {
                agent,
                cwd_by_scope: self.cwd_by_scope.clone(),
                fallback_cwd: std::env::current_dir()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|_| "/".to_owned()),
                skills: self.skills.clone(),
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
        use dsh_core::session_header::{SessionHeader, SessionOrigin};
        use dsh_core_system_prompt::units::u042a::render::{PROGRESS_UPDATES_DETAIL_SECTION, PROGRESS_UPDATES_DETAIL_TEXT};
        let cwd_by_scope: SessionCwdByScope = Arc::new(SyncMutex::new(HashMap::new()));
        let scope = ScopeKey::new();
        let mut header = SessionHeader::new(dsh_core::ids::SessionId::from("s"), 1);
        header.cwd = Some("/tmp/v41-session-cwd".into());
        let session = LiveSession::new(header, vec![]).expect("fresh session");
        cwd_by_scope
            .lock()
            .expect("session cwd map poisoned")
            .insert(scope, session.clone());
        let composition = compose_system_prompt(
            "/fallback-cwd",
            "http://127.0.0.1:3080",
            cwd_by_scope.clone(),
            Arc::new(SyncMutex::new(String::new())),
            SessionPolicies::default(),
            None,
        )
        .await
        .expect("compose system prompt");
        let assembly = composition
            .system_prompt
            .assemble(Some(scope))
            .expect("assemble scoped prompt");
        assert_eq!(assembly.sections.len(), 21);
        assert_eq!(assembly.sections[0].name, "harness:identity");
        assert_eq!(assembly.sections[1].name, "deployment:persona-prefix");
        assert_eq!(
            assembly.sections[1].text,
            "You are a coding agent powered by the {{model}} model."
        );
        assert_eq!(assembly.sections[2].name, "behavior:progress-updates");
        assert_eq!(assembly.sections[2].order, 100);
        assert!(assembly.sections[2].text.contains("a 1–2 sentence update"));
        assert_eq!(assembly.sections[3].name, PROGRESS_UPDATES_DETAIL_SECTION);
        assert_eq!(assembly.sections[3].order, 101);
        assert_eq!(assembly.sections[3].text, PROGRESS_UPDATES_DETAIL_TEXT);
        for (key, preset, is_worker) in [
            ("chat", "chat", false), ("minimal", "minimal", false),
            ("claude", "claude-code", false), ("worker", "standard", true),
        ] {
            let scope = ScopeKey::new();
            let mut header = SessionHeader::new(key.into(), 1);
            header.agent_preset = Some(preset.into());
            if is_worker {
                header.origin = Some(SessionOrigin::Subagent);
                header.parent_session = Some("parent".into());
            }
            cwd_by_scope.lock().unwrap().insert(scope, LiveSession::new(header, vec![]).unwrap());
            let excluded = composition.system_prompt.assemble(Some(scope)).unwrap();
            assert!(excluded.sections.iter().all(|part| part.name != PROGRESS_UPDATES_DETAIL_SECTION || part.text.is_empty()), "extra guidance leaked into {key}");
        }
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
        // In a worktree the model is told the folder its commands run in.
        session
            .append(dsh_core_session::units::u023a::SessionEventInput {
                kind: "workspace-root/change".into(),
                data: json!({ "cwd": "/tmp/v41-worktree" }),
                time: None,
                surface_op: None,
                ignorable: None,
                source_event_seqs: None,
            })
            .expect("append");
        let moved = composition.system_prompt.assemble(Some(scope)).expect("assemble in the worktree");
        assert_eq!(moved.sections[3].text, assembly.sections[3].text);
        assert_eq!(moved.contexts[0].text, "Current working directory: \"/tmp/v41-worktree\".");
        assert!(moved.contexts[1].text.contains("/tmp/v41-worktree"));
        let told = assembly
            .sections
            .iter()
            .map(|section| section.text.as_str())
            .chain(assembly.contexts.iter().map(|context| context.text.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        for original in ["Web GUI", "pnpm", "apps/web", "__DSH_BOOT__", "HMR", "implementation checkout"] {
            assert!(!told.contains(original), "the model is told about the original's {original}");
        }
        assert!(assembly.sections[0].text.contains("native Rust rewrite"));
        assert!(assembly.contexts[5].text.contains("DSH web address: \"http://127.0.0.1:3080\"."));
        composition.runtime.shutdown().await;
    }

    /// The model is told each session's own permissions, also after a change.
    #[tokio::test]
    async fn contexts_describe_the_permissions_of_their_session() {
        use dsh_core::ids::SessionId;
        use dsh_core::session_header::SessionHeader;
        use dsh_core_agent::units::u031b::AgentOptions;
        use dsh_core_session::units::u023a::{LiveSession, SessionEventInput};
        use dsh_interaction_user_approval::units::u009c::{ApprovalConfig, NEVER_SENTENCE};
        use dsh_sandbox_sandbox_policy::units::u106c::service::sandbox_mode_projection_definition;
        use dsh_session_session_projection::integration::SessionProjectionRuntime;

        let projections = SessionProjectionRuntime::new();
        projections.register(sandbox_mode_projection_definition()).expect("sandbox projection");
        let agents = LiveAgentRegistry::new();
        let agent = |id: &str| {
            let mut header = SessionHeader::new(SessionId::from(id), 1);
            header.cwd = Some("/work".into());
            let session = LiveSession::new(header, vec![]).expect("fresh session");
            agents.activate(session, AgentOptions::default()).expect("activation")
        };
        let set = |agent: &Agent, mode: &str, policy: &str| {
            for (kind, data) in
                [("sandbox/mode", json!({"mode": mode})), ("approval/policy", json!({"policy": policy}))]
            {
                agent
                    .session()
                    .append(SessionEventInput {
                        kind: kind.into(),
                        data,
                        time: None,
                        surface_op: None,
                        ignorable: None,
                        source_event_seqs: None,
                    })
                    .expect("append");
            }
        };
        let (plain, reading, full) = (agent("plain"), agent("reading"), agent("full"));
        set(&reading, "read-only", "ask");
        set(&full, "danger-full-access", "never");
        let composition = compose_system_prompt(
            "/fallback-cwd",
            "http://127.0.0.1:3080",
            Arc::new(SyncMutex::new(HashMap::new())),
            Arc::new(SyncMutex::new(String::new())),
            SessionPolicies {
                agents: Some(agents.clone()),
                sandbox: Some(Arc::new(
                    SandboxPolicyService::new(
                        SandboxMode::WorkspaceWrite,
                        "/".into(),
                        Vec::new(),
                        projections,
                    )
                    .expect("sandbox policy"),
                )),
                approval: Some(Arc::new(ApprovalService::new(ApprovalConfig::default()))),
            },
            None,
        )
        .await
        .expect("compose system prompt");
        let told = |agent: &Agent| {
            let contexts = composition
                .system_prompt
                .assemble(Some(agent.scope_key()))
                .expect("assemble")
                .contexts;
            let text = |name: &str| {
                contexts.iter().find(|context| context.name == name).expect(name).text.clone()
            };
            (text("sandbox:policy"), text("approval:policy"))
        };
        let (files, approval) = told(&plain);
        assert!(files.contains("policy: workspace-write.") && files.contains("\"/work\""), "{files}");
        assert_eq!(approval, ASK_SENTENCE);
        let (files, approval) = told(&reading);
        assert!(files.contains("policy: read-only."), "{files}");
        assert_eq!(approval, ASK_SENTENCE);
        let (files, approval) = told(&full);
        assert!(files.contains("policy: danger-full-access."), "{files}");
        assert_eq!(approval, NEVER_SENTENCE);
        set(&full, "read-only", "ask");
        let (files, approval) = told(&full);
        assert!(files.contains("policy: read-only."), "{files}");
        assert_eq!(approval, ASK_SENTENCE);
        composition.runtime.shutdown().await;
    }
}
