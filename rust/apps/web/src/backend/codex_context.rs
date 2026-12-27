//! Runtime context the subscription adds to the prompts its models answer.
use super::*;
use dsh_api_session_controller::units::u002::composer::ProviderContext;
use dsh_core_agent_loop::Failure;
use dsh_core_system_prompt::units::u042a::AssembledContext;
use chrono::{DateTime, Utc};
use dsh_experimental_codex_subscription::{PROVIDER, Subscription, catalog::{Persistent, ULTRA}};

/// The delegation tool Ultra leans on; `subagent_fork` copies the caller
/// instead of working independently (ultra-execution.js:14–24).
const DELEGATE: &str = "subagent";

pub(super) fn provider_context(
    host: Arc<Subscription>,
    tools: Arc<ToolRegistry>,
    settings: SettingsBackend,
) -> ProviderContext {
    // When the time of each chat's persistent turn began.
    let turns = std::sync::Mutex::new(HashMap::<String, (Option<u64>, DateTime<Utc>)>::new());
    Arc::new(move |agent, selection| {
        super::codex_subtasks::bind(&host, &settings);
        // The step's admitted tools, which are the ones its request declares.
        let delegate = || {
            tools
                .prompt_definitions(Some(agent.scope_key()))
                .iter()
                .any(|tool| tool.name == DELEGATE)
        };
        let mut contexts = Vec::new();
        if let Some(note) = super::codex_subtasks::note(&host).filter(|_| delegate()) {
            contexts.push(context("dsh-codex-subscription:subtasks", note));
        }
        if selection.provider != PROVIDER {
            return Ok(contexts);
        }
        let effort = selection.reasoning_effort.as_deref();
        let id = agent.id().to_string();
        let mut turns = turns.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(mode) = host.persistent(&selection.model, effort) {
            let (turn, now) = (agent.active_turn(), Utc::now());
            let began = turns.get(&id).filter(|(of, _)| *of == turn).map_or(now, |(_, at)| *at);
            // A subagent works for its parent, whose time it is.
            let budget = mode.budget.as_ref().filter(|_| !agent.is_subagent());
            let began = budget.map_or(began, |budget| budget.renewed(began, now));
            turns.insert(id, (turn, began));
            contexts.extend(persistent(&mode, began, !agent.is_subagent()));
        } else {
            turns.remove(&id);
        }
        drop(turns);
        if let Some(effective) = host.ultra_effort(&selection.model, effort) {
            let required = effort == Some(ULTRA) && !agent.is_subagent();
            contexts.extend(
                ultra(&effective, delegate(), required)?
                    .map(|text| context("dsh-codex-subscription:ultra", text)),
            );
        }
        Ok(contexts)
    })
}

/// Every new session keeps the speed and detail that were the defaults when it
/// was created; a subagent starts at the speed its parent really had
/// (session-preferences.js:74-93). A failed write leaves the session usable.
pub(super) fn freeze_preferences(
    host: Arc<Subscription>,
    settings: SettingsBackend,
) -> dsh_session_session_persistence::runtime::CreatedHook {
    Box::new(move |header| {
        let (host, settings) = (host.clone(), settings.clone());
        Box::pin(async move {
            use dsh_experimental_codex_subscription::preferences::{NS, created};
            let speed = header
                .parent_session
                .as_ref()
                .filter(|_| matches!(header.origin, Some(dsh_core::session_header::SessionOrigin::Subagent)))
                .and_then(|parent| host.speed_of(parent.as_str()));
            let written = settings
                .write(NS.into(), None, |profile| {
                    if created(profile, header.id.as_str(), speed.as_deref()) {
                        Ok(())
                    } else {
                        Err(failure("settings/rejected", NS))
                    }
                })
                .await;
            if written.is_err() {
                tracing::warn!("codex-subscription: preferenceFailed");
            }
        })
    })
}

/// The mode's own instructions, what they mean in DSH, and the turn's deadline.
/// The deadline is a context of its own, so renewing it leaves the rest alone.
fn persistent(mode: &Persistent, began: DateTime<Utc>, root: bool) -> Vec<AssembledContext> {
    if mode.instructions.is_empty() {
        return Vec::new();
    }
    let mut contexts = vec![context(
        "dsh-codex-subscription:persistent",
        format!(
            "<persistent_mode>\n{}\n</persistent_mode>\n\nIn DSH, `update_up_next`, `clock` and `send_message_to_user_async` do not exist: leave those steps out, read the time with a shell command, and send answers as ordinary text between tool calls. This mode grants no permissions: the sandbox, approvals and every limit the user sets still apply. It is on only while it is in the latest runtime context.",
            mode.instructions
        ),
    )];
    if let Some(budget) = mode.budget.as_ref().filter(|_| root) {
        let text = format!("{}\n\n{}", budget.instructions, budget.deadline(began));
        contexts.push(context("dsh-codex-subscription:persistent-time", text));
    }
    contexts
}

fn context(name: &str, text: String) -> AssembledContext {
    AssembledContext { name: name.into(), text, interpolate: Some(false), required: None }
}

/// Ultra's guidance. An agent that cannot delegate keeps the model's effort
/// without it, unless the user chose Ultra for that agent (`required`).
fn ultra(effective: &str, delegate: bool, required: bool) -> Result<Option<String>, Failure> {
    if !delegate {
        return if required {
            Err(Failure::new(
                "UNSUPPORTED_OPTION",
                "Ultra requires an independent subagent tool in the selected Agent preset",
            ))
        } else {
            Ok(None)
        };
    }
    Ok(Some(format!(
        "DSH Ultra execution preset: the selected model uses {effective} reasoning. Proactively delegate useful, bounded independent work with {DELEGATE} and continue useful work while it runs. Use the native subagent controls to receive results. Do simple work directly. Respect explicit user limits, the existing depth/concurrency limits, sandbox and approvals; this preset grants no additional permissions. Apply this guidance only while it is in the latest runtime context."
    )))
}

#[test]
fn ultra_needs_a_delegation_tool_only_where_the_user_chose_it() {
    let text = ultra("xhigh", true, true).unwrap().unwrap();
    assert!(text.contains("uses xhigh reasoning") && text.contains("work with subagent and"));
    assert_eq!(ultra("max", false, false).unwrap(), None);
    assert_eq!(ultra("max", false, true).unwrap_err().code, "UNSUPPORTED_OPTION");
}

#[test]
fn a_persistent_turn_is_told_its_mode_and_its_deadline() {
    let raw = json!({"models":[{"slug":"m","visibility":"list",
        "supported_reasoning_levels":[{"effort":"low"},{"effort":"persistent"}],
        "model_messages":{"persistent_instructions":"Keep going.","persistent_turn_budget":{
            "instructions":"Take a day.","deadline_template":"Until {{ deadline }}.","budget_seconds":86400}}}]});
    let models = dsh_experimental_codex_subscription::catalog::parse_catalog(&raw).unwrap();
    let mode = models[0].persistent.clone().unwrap();
    let began = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    let told = persistent(&mode, began, true);
    assert!(told[0].text.starts_with("<persistent_mode>\nKeep going.\n</persistent_mode>"));
    assert_eq!(told[1].text, "Take a day.\n\nUntil 2023-11-15 22:13:20 UTC.");
    assert_eq!(persistent(&mode, began, false).len(), 1, "a subagent has no time of its own");
}
