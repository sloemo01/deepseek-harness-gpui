//! Mirror the worker-local forge projections on the Session runtime serving
//! list rows, archived rows, and live control frames. Replay never runs a CLI.

use std::sync::Arc;

use dsh_experimental_client_ui_forge::units::{
    u044::{
        types::{ForgeSessionWorktree, ForgeWorktreeState},
        worktree::{CREATED_RECORD, STATE_VERSION, WORKTREE_RECORD},
    },
    u054a::projection::WorktreeProjection,
};
use dsh_experimental_forge_github::commands::gh_command_rule;
use dsh_experimental_forge_gitlab::commands::glab_command_rule;
use dsh_experimental_forge_session::units::u082a::{
    BINDING_RECORD, BindingState, CommandRules, ForgeChangeRequestsState,
    apply_forge_change_request_event,
};
use dsh_prelude::serde_json::{self, Value, json};
use dsh_session_session_projection::{
    integration::SessionProjectionRuntime,
    units::u038a::{ProjectionEvent, SessionLogOffset, SessionProjection},
};

/// Install both client-visible units when the forge bundle is selected.
pub fn register(runtime: &SessionProjectionRuntime) -> Result<(), String> {
    runtime.register_projection(Arc::new(Bindings::new()?))?;
    runtime.register_projection(Arc::new(Worktree))?;
    Ok(())
}

struct Bindings(CommandRules);

impl Bindings {
    fn new() -> Result<Self, String> {
        // The providers describe paths as regexp sources; the native replay
        // scanner takes literal substrings. Check the numeric tail below.
        let mut gh = gh_command_rule();
        gh.change_request_path = "/pull/".into();
        let mut glab = glab_command_rule();
        glab.change_request_path = "/-/merge_requests/".into();
        CommandRules::compile(vec![Arc::new(gh), Arc::new(glab)]).map(Self)
    }
}

fn page_url(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    !rest.is_empty() && !rest.contains(char::is_whitespace)
}

impl SessionProjection for Bindings {
    fn id(&self) -> &str {
        "forgeChangeRequests"
    }
    fn version(&self) -> u32 {
        self.0.state_version()
    }
    fn initial_state(&self) -> Value {
        json!(ForgeChangeRequestsState::default())
    }

    fn apply(&self, state: &Value, event: &ProjectionEvent) -> Value {
        match event.kind.as_str() {
            BINDING_RECORD if event.data["url"].as_str().is_some_and(page_url) => {}
            "tool/call" | "tool/ptc-dispatch"
                if matches!(event.data["name"].as_str(), Some("bash" | "pwsh")) => {}
            "tool/result" | "turn/end"
                if state["pending"]
                    .as_array()
                    .is_some_and(|calls| !calls.is_empty()) => {}
            _ => return state.clone(),
        }
        let previous: ForgeChangeRequestsState =
            serde_json::from_value(state.clone()).unwrap_or_default();
        let known = previous.bindings.len();
        let mut next = apply_forge_change_request_event(previous, &json!(event), &self.0);
        if event.kind != BINDING_RECORD && next.bindings.len() > known {
            // A provider's unresolved lookup is an instruction for its live
            // service, not a URL to expose on a Session row.
            let mut additions = next.bindings.split_off(known);
            additions.retain(|binding| {
                let url = &binding.url;
                page_url(url)
                    && ["/pull/", "/-/merge_requests/"].iter().any(|suffix| {
                        url.rsplit_once(*suffix).is_some_and(|(_, tail)| {
                            let number = tail.split(['?', '#', '/']).next().unwrap_or_default();
                            !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
                        })
                    })
            });
            next.bindings.extend(additions);
        }
        json!(next)
    }

    fn validate_state(&self, state: &Value) -> bool {
        serde_json::from_value::<ForgeChangeRequestsState>(state.clone()).is_ok()
    }
    fn validate_view(&self, view: &Value) -> bool {
        serde_json::from_value::<Vec<BindingState>>(view.clone()).is_ok()
    }
    fn has_wire_view(&self) -> bool {
        true
    }
    fn wire_view(&self, state: &Value) -> Option<Value> {
        Some(state["bindings"].clone())
    }
}

struct Worktree;

impl SessionProjection for Worktree {
    fn id(&self) -> &str {
        "forgeWorktree"
    }
    fn version(&self) -> u32 {
        STATE_VERSION
    }
    fn initial_state(&self) -> Value {
        json!(WorktreeProjection.init(&Value::Null))
    }
    fn init(&self, header: &Value, _: SessionLogOffset) -> Value {
        json!(WorktreeProjection.init(header))
    }
    fn apply(&self, state: &Value, event: &ProjectionEvent) -> Value {
        let record = matches!(event.kind.as_str(), CREATED_RECORD | WORKTREE_RECORD);
        if !record
            && !matches!(
                event.kind.as_str(),
                "turn/start" | "step/start" | "workspace-root/change"
            )
        {
            return state.clone();
        }
        // ProjectionEvent omits the ignorable flag of committed plugin records.
        let mut input = json!(event);
        if record {
            input["ignorable"] = Value::Bool(true);
        }
        let Ok(previous) = serde_json::from_value(state.clone()) else {
            return state.clone();
        };
        json!(WorktreeProjection.apply(&previous, &input))
    }
    fn validate_state(&self, state: &Value) -> bool {
        serde_json::from_value::<ForgeWorktreeState>(state.clone()).is_ok()
    }
    fn validate_view(&self, view: &Value) -> bool {
        serde_json::from_value::<Option<ForgeSessionWorktree>>(view.clone()).is_ok()
    }
    fn has_wire_view(&self) -> bool {
        true
    }
    fn wire_view(&self, state: &Value) -> Option<Value> {
        let state = serde_json::from_value(state.clone()).ok()?;
        Some(json!(WorktreeProjection.wire(&state)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::{ids::SessionId, session_header::SessionHeader};
    use dsh_core_session::units::u023a::{LiveSession, append_plugin_record};

    #[test]
    fn forge_summary_replays_records_and_tracks_live_dismissal() {
        let mut header =
            SessionHeader::new(SessionId::from("018f4f3c-9b7a-7c8a-8f3a-2c9a1b4d5e99"), 0);
        header.cwd = Some("/repo/topic/src".into());
        let session = LiveSession::new(header, vec![]).unwrap();
        let url = "https://example.test/org/project/pull/1";
        append_plugin_record(
            &session,
            BINDING_RECORD,
            json!({"action":"track", "url":url}),
        )
        .unwrap();
        append_plugin_record(
            &session,
            WORKTREE_RECORD,
            json!({"action":"request","from":"origin/main"}),
        )
        .unwrap();
        append_plugin_record(&session, CREATED_RECORD, json!({"path":"/repo/topic","branch":"topic","baseCommit":"0123456789","repositoryRoot":"/repo"})).unwrap();
        let runtime = SessionProjectionRuntime::new();
        register(&runtime).unwrap();
        let live = runtime.attach(&session);
        let registry = runtime.registry();
        let summary = registry.summary_keys();
        let row = || {
            registry
                .snapshot(live.facade().as_ref(), Some(&summary))
                .values
        };
        let values = row();
        assert_eq!(
            values["forgeChangeRequests"],
            json!([{"url":url,"origin":"tracked","dismissed":false}])
        );
        assert_eq!(values["forgeWorktree"]["from"], "origin/main");
        assert_eq!(values["forgeWorktree"]["branch"], "topic");
        append_plugin_record(
            &session,
            BINDING_RECORD,
            json!({"action":"dismiss", "url":url}),
        )
        .unwrap();
        assert_eq!(row()["forgeChangeRequests"][0]["dismissed"], true);
    }

    #[test]
    fn forge_summary_replays_provider_results_without_running_commands() {
        let unit = Bindings::new().unwrap();
        for (command, url) in [
            ("gh pr create", "https://example.test/org/repo/pull/10"),
            (
                "glab mr create",
                "https://example.test/org/repo/-/merge_requests/3",
            ),
        ] {
            let dispatch = ProjectionEvent {kind:"tool/ptc-dispatch".into(),seq:0,time:0,surface_op:None,
                data: json!({"name":"bash","arguments":{"command":command},"isError":false,"content":[{"type":"text","text":url}]}).into()};
            let state = unit.apply(&unit.initial_state(), &dispatch);
            assert_eq!(
                unit.wire_view(&state),
                Some(json!([{"url":url,"origin":"created","dismissed":false}]))
            );
        }
    }
}
