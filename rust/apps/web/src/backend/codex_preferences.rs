//! The tool that reads and, once the user approves, changes the default answer
//! detail and reasoning summary (subscription-preferences-tool.js).
use super::super::*;
use super::{Bindings, Subscription, serves};
use dsh_core::ids::ToolCallId;
use dsh_experimental_codex_subscription::preferences::{NS, update};
use dsh_interaction_user_approval::units::u009c::{
    ApprovalAgent, ApprovalOutcome, ApprovalRequest, ApprovalService,
};

const NAME: &str = "codex_subscription_preferences";
const FIELDS: [(&str, &[&str]); 2] = [
    ("outputVerbosity", &["default", "low", "medium", "high"]),
    ("reasoningSummary", &["auto", "concise", "detailed", "none"]),
];

fn refused(message: &str) -> HarnessError {
    HarnessError::named("PreferenceError", message, "PREFERENCES_FAILED")
}

/// The fields to change, none for a read. Anything else in the call refuses it.
fn changes(args: &Value) -> Option<Vec<(&'static str, String)>> {
    let args = args.as_object()?;
    let mut out = Vec::new();
    for (key, value) in args.iter().filter(|(key, _)| *key != "action") {
        let (name, choices) = FIELDS.into_iter().find(|(name, _)| name == key)?;
        out.push((name, value.as_str().filter(|value| choices.contains(value))?.to_owned()));
    }
    match args.get("action")?.as_str()? {
        "read" if out.is_empty() => Some(out),
        "update" if !out.is_empty() => Some(out),
        _ => None,
    }
}

pub(super) fn register(
    registry: &ToolRegistry,
    host: &Arc<Subscription>,
    approval: Option<Arc<ApprovalService>>,
    settings: SettingsBackend,
) -> Result<Bindings, String> {
    if registry.get(NAME, None).is_some() {
        return Ok(Vec::new());
    }
    let live = host.clone();
    let definition = define_tool(DefineToolOptions {
        name: NAME.into(),
        description: "Read the Codex subscription response preferences. Update the saved defaults only when the user asks to change these settings. DSH asks for approval before saving.".into(),
        parameters: json!({
            "action":{"type":"string","enum":["read","update"],"required":true,"description":"Read current settings or save new defaults."},
            "outputVerbosity":{"type":"string","enum":FIELDS[0].1,"description":"Default answer detail on supported Codex models."},
            "reasoningSummary":{"type":"string","enum":FIELDS[1].1,"description":"Default reasoning summary on supported Codex models."},
        }),
        output_schema: json!({"type":"object","additionalProperties":true}),
        defer_loading: None,
        // An update waits for a person.
        timeout_ms: None,
        is_concurrency_safe: Some(Arc::new(|args| args["action"] == "read")),
        render: Arc::new(|_, value| {
            Ok(vec![ContentBlock::Text {
                text: value.to_string(),
                extra: Default::default(),
            }])
        }),
        presentation_meta: None,
        execute: Arc::new(move |args, exec| {
            let (host, approval, settings) = (live.clone(), approval.clone(), settings.clone());
            Box::pin(async move {
                let patch = changes(&args)
                    .ok_or_else(|| refused("Invalid Codex subscription preference request"))?;
                if !patch.is_empty() {
                    let (Some(approval), Some(agent)) = (approval, exec.agent.clone()) else {
                        return Err(refused("DSH approval is unavailable"));
                    };
                    let list: Vec<_> = patch.iter().map(|(key, value)| format!("{key} = {value}")).collect();
                    let request = ApprovalRequest::new(agent as Arc<dyn ApprovalAgent>, NAME.to_owned())
                        .with_call_id(ToolCallId::from(exec.call_id.to_string()))
                        .with_reason(format!("Save Codex subscription defaults: {}", list.join(", ")))
                        .with_signal(exec.signal());
                    if !matches!(approval.request(request).await, Ok(ApprovalOutcome::AllowedOnce)) {
                        return Err(refused("DSH did not approve the preference change"));
                    }
                    let patch: serde_json::Map<String, Value> =
                        patch.into_iter().map(|(key, value)| (key.to_owned(), value.into())).collect();
                    settings
                        .write(NS.into(), None, |profile| {
                            if update(profile, None, &Value::Object(patch)) {
                                Ok(())
                            } else {
                                Err(failure("settings/rejected", NS))
                            }
                        })
                        .await
                        .map_err(|_| refused("Could not save the Codex subscription preferences"))?;
                }
                let now = host.tool_settings();
                Ok(json!({"outputVerbosity":now["outputVerbosity"],
                    "reasoningSummary":now["reasoningSummary"],"writable":true}))
            })
        }),
        project_content: None,
        finalize_content: None,
        present_call: None,
        present_result: None,
    })
    .map_err(|e| e.to_string())?;
    let registration = registry.register(Arc::new(definition)).map_err(|e| e.to_string())?;
    let gate = host.clone();
    let guard = registry.register_condition(NAME, move |agent| serves(&gate, agent));
    Ok(vec![(registration, guard)])
}

#[test]
fn codex_preference_calls_are_checked() {
    assert_eq!(changes(&json!({"action":"read"})), Some(vec![]));
    assert_eq!(
        changes(&json!({"action":"update","outputVerbosity":"low"})),
        Some(vec![("outputVerbosity", "low".to_owned())])
    );
    for bad in [
        json!({"action":"read","outputVerbosity":"low"}),
        json!({"action":"update"}),
        json!({"action":"update","outputVerbosity":"tiny"}),
        json!({"action":"update","speedMode":"fast"}),
        json!({}),
    ] {
        assert_eq!(changes(&bad), None);
    }
}
