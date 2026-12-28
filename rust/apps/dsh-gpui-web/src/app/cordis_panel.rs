//! The frame-wide Cordis plugin panel above the sidebar foot (oracle
//! `ui-cordis` `CordisPanel`, mounted in `sidebar.footer.action`).
//!
//! The panel reads the Host's `dynamicCordisRunner` inventory, re-reads it on
//! the Cordis lifecycle events, and stops or removes plugins through the
//! panel Remote calls. It also stands in for the oracle Client runner's
//! orchestrator (`cordis-client-runner` `CordisRunOrchestrator`): Decline
//! rejects a request, and Run starts a Host-only Package. This client cannot
//! evaluate a Package's Client half, so Approve, an automatic Client
//! activation, and Run of a Package with a Client half answer the Host with a
//! `client-half-failed` resolution that says so, instead of leaving the
//! request pending.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use dsh_extensions_ui_cordis::units::u098a::{
    ApprovalRequestId, CordisActionResult, CordisDynamicPluginId, CordisInventorySnapshot,
    CordisPanelView, CordisRunStatus, CordisUserRunRequest, DynamicCordisInventoryRow,
    DynamicCordisStopResponse, DynamicCordisUndefineReceipt, OrderedMap, PanelIntent, SessionId,
    configure_panel_view, fold_remove_response, fold_stop_response, ordered_row_views,
    project_panel_rows,
};
use dsh_ui_prelude::Catalog;
use gpui::{AnyElement, App, AppContext as _, AsyncApp, Entity, IntoElement as _};
use serde_json::{Value, json};

use super::settings_host::rpc;

/// Cordis events after which the oracle re-reads the inventory.
pub(super) const REFRESH_EVENTS: [&str; 4] = [
    "cordis/dynamic-package",
    "cordis/dynamic-retract",
    "cordis/request-run",
    "cordis/request-run-resolved",
];

thread_local! {
    static PANEL: RefCell<Option<Entity<CordisPanelView>>> = const { RefCell::new(None) };
    static STATE: RefCell<State> = RefCell::default();
}

#[derive(Default)]
struct State {
    inventory: CordisInventorySnapshot,
    /// Plugins with a Stop or Remove in flight.
    pending: BTreeSet<CordisDynamicPluginId>,
    action_errors: HashMap<CordisDynamicPluginId, String>,
    /// Requests this client already answered; the Host settles each once.
    answered: BTreeSet<ApprovalRequestId>,
    reading: bool,
}

/// Why this client fails a Client activation: it has no evaluator for a
/// Package's Client half. The Host steers the Agent with this text.
const CLIENT_HALF_UNAVAILABLE: &str = "this DeepSeek Harness client cannot load Cordis Client halves \
(Client code runs only in the browser Client runner); define a Host-only Package without client code, \
or open the session in the web client to run this Package";

/// The `client-half-failed` resolution this client answers for a Client
/// activation it cannot load.
fn client_half_unavailable() -> Value {
    json!({ "ok": false, "reason": "client-half-failed", "message": CLIENT_HALF_UNAVAILABLE })
}

/// Model requests the oracle orchestrator starts without asking the user:
/// Client activations of a Plugin whose Client half is already authorized
/// (`reconcileApprovals`). Only `starting-host` qualifies here: the runner
/// moves a request to `client-pending` once some client's `runHostHalf`
/// started its Host half, which this client never does for a Client
/// Package, so that client owns the request. Answered requests are left out.
fn automatic_requests(
    rows: &[DynamicCordisInventoryRow],
    answered: &BTreeSet<ApprovalRequestId>,
) -> Vec<ApprovalRequestId> {
    rows.iter()
        .filter_map(|row| row.latest_run.as_ref())
        .filter(|attempt| {
            attempt.status == CordisRunStatus::StartingHost
                && attempt.requires_approval != Some(true)
        })
        .filter_map(|attempt| attempt.approval_request_id.clone())
        .filter(|request| !answered.contains(request))
        .collect()
}

/// The panel seat; it draws nothing until the inventory lists a plugin.
pub(super) fn seat(wide: bool, session: Option<String>, cx: &mut App) -> AnyElement {
    let panel = PANEL.with_borrow(Clone::clone).unwrap_or_else(|| {
        let language = cx.global::<Catalog>().locale().into();
        let panel = cx.new(|cx| {
            let mut view = CordisPanelView::new(language, wide);
            let async_cx = cx.to_async();
            view.on_refresh = Some(Rc::new(move || refresh(&async_cx)));
            view
        });
        PANEL.with_borrow_mut(|seat| *seat = Some(panel.clone()));
        refresh(&cx.to_async());
        panel
    });
    let language = cx.global::<Catalog>().locale().into();
    let session = session.map(SessionId::from);
    panel.update(cx, |view, cx| {
        if view.wide != wide || view.current_session != session || view.language != language {
            view.wide = wide;
            view.current_session = session;
            view.language = language;
            cx.notify();
        }
    });
    panel.into_any_element()
}

/// Re-read the inventory (`inventory.refresh()`); a read already in flight
/// covers this one.
pub(super) fn refresh(cx: &AsyncApp) {
    let started = STATE.with_borrow_mut(|state| !std::mem::replace(&mut state.reading, true));
    if !started {
        return;
    }
    cx.spawn(async move |cx| {
        let answer = rpc("dynamicCordisRunner/inventory", json!({})).await;
        let read = match answer {
            // The runner row is off or asleep: it holds no Plugins.
            Err(error) if error.code == "gateway/service-unavailable" => Ok(Vec::new()),
            answer => answer.map_err(|error| error.to_string()).and_then(|value| {
                serde_json::from_value::<Vec<DynamicCordisInventoryRow>>(value)
                    .map_err(|error| error.to_string())
            }),
        };
        let automatic = cx.update(|cx| {
            let automatic = STATE.with_borrow_mut(|state| {
                state.reading = false;
                adopt(&mut state.inventory, read);
                let automatic = automatic_requests(&state.inventory.rows, &state.answered);
                state.answered.extend(automatic.iter().cloned());
                automatic
            });
            publish(cx);
            automatic
        });
        for request in automatic.unwrap_or_default() {
            log::warn!("[ui-cordis] failing Client activation {request}: no Client runner");
            if let Err(error) = answer_request(&request, client_half_unavailable()).await {
                // The next inventory read tries again.
                STATE.with_borrow_mut(|state| state.answered.remove(&request));
                log::warn!("[ui-cordis] answering run request {request} failed: {error}");
            }
        }
    })
    .detach();
}

/// Fold one inventory read into the snapshot: a failure keeps the last good
/// rows beside its message.
fn adopt(
    inventory: &mut CordisInventorySnapshot,
    read: Result<Vec<DynamicCordisInventoryRow>, String>,
) {
    match read {
        Ok(rows) => {
            // Cards of a plugin the Host no longer lists say it was removed.
            let gone = inventory.rows.iter().map(|row| &row.plugin_id);
            let gone = gone.filter(|id| !rows.iter().any(|row| row.plugin_id == **id)).cloned();
            inventory.removed.extend(gone.collect::<Vec<_>>());
            inventory.rows = rows;
            inventory.error = None;
        }
        Err(error) => {
            log::warn!("[ui-cordis] reading the Cordis inventory failed: {error}");
            inventory.error = Some(error);
        }
    }
    inventory.read = true;
}

/// Push the current state into the transcript cards and the panel.
fn publish(cx: &mut App) {
    let (inventory, pending, action_errors) = STATE.with_borrow(|state| {
        (
            state.inventory.clone(),
            state.pending.clone(),
            state.action_errors.clone(),
        )
    });
    super::cordis_cards::set_inventory(inventory.clone());
    let Some(panel) = PANEL.with_borrow(Clone::clone) else {
        return;
    };
    panel.update(cx, |view, cx| {
        let rows = ordered_row_views(&inventory.rows, &OrderedMap::new());
        let models = project_panel_rows(
            &rows,
            &view.selected,
            &[],
            &pending,
            &OrderedMap::new(),
            &OrderedMap::new(),
            &action_errors,
            view.language,
        );
        let async_cx = cx.to_async();
        let invoke: Rc<dyn Fn(PanelIntent)> = Rc::new(move |intent| act(intent, &async_cx));
        configure_panel_view(view, rows, &models, invoke, cx);
        view.loading = !inventory.read;
        view.read_error = inventory.error.clone();
        cx.notify();
    });
    // The transcript reads the inventory at paint.
    cx.refresh_windows();
}

/// Run one panel intent.
fn act(intent: PanelIntent, cx: &AsyncApp) {
    let (method, plugin_id, session_id) = match intent {
        PanelIntent::Stop {
            plugin_id,
            session_id,
        } => ("dynamicCordisRunner/stopFromPanel", plugin_id, session_id),
        PanelIntent::Remove {
            plugin_id,
            session_id,
        } => (
            "dynamicCordisRunner/undefineFromPanel",
            plugin_id,
            session_id,
        ),
        PanelIntent::Approve {
            plugin_id,
            request_id,
            ..
        } => {
            // Every approval is for a Package with a Client half.
            respond(plugin_id, request_id, client_half_unavailable(), cx);
            return;
        }
        PanelIntent::Decline {
            plugin_id,
            request_id,
        } => {
            respond(
                plugin_id,
                request_id,
                json!({ "ok": false, "reason": "rejected" }),
                cx,
            );
            return;
        }
        PanelIntent::Run { plugin_id, request } => {
            run(plugin_id, request, cx);
            return;
        }
    };
    let remove = method.ends_with("undefineFromPanel");
    STATE.with_borrow_mut(|state| {
        state.pending.insert(plugin_id.clone());
        state.action_errors.remove(&plugin_id);
    });
    let _ = cx.update(publish);
    let args = json!({ "agentId": session_id.as_str(), "pluginId": plugin_id.as_str() });
    cx.spawn(async move |cx| {
        let answer = rpc(method, args).await;
        let result = fold(remove, answer.map_err(|error| error.to_string()));
        let _ = cx.update(|cx| {
            STATE.with_borrow_mut(|state| {
                state.pending.remove(&plugin_id);
                match &result {
                    CordisActionResult::Ok if remove => {
                        state.inventory.removed.insert(plugin_id.clone());
                        state
                            .inventory
                            .rows
                            .retain(|row| row.plugin_id != plugin_id);
                    }
                    CordisActionResult::Ok => {}
                    CordisActionResult::Err { message, .. } => {
                        state
                            .action_errors
                            .insert(plugin_id.clone(), message.clone());
                    }
                }
            });
            publish(cx);
            refresh(&cx.to_async());
        });
    })
    .detach();
}

/// Settle one model request (`resolveRequestRun`).
async fn answer_request(request_id: &ApprovalRequestId, resolution: Value) -> Result<(), String> {
    let args = json!({ "requestId": request_id.as_str(), "resolution": resolution });
    rpc("dynamicCordisRunner/resolveRequestRun", args)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Answer an approval row, holding the row's actions until the Host settles.
fn respond(
    plugin_id: CordisDynamicPluginId,
    request_id: ApprovalRequestId,
    resolution: Value,
    cx: &AsyncApp,
) {
    let fresh = STATE.with_borrow_mut(|state| {
        if !state.answered.insert(request_id.clone()) {
            return false;
        }
        state.pending.insert(plugin_id.clone());
        state.action_errors.remove(&plugin_id);
        true
    });
    if !fresh {
        return;
    }
    let _ = cx.update(publish);
    cx.spawn(async move |cx| {
        let answered = answer_request(&request_id, resolution).await;
        let _ = cx.update(|cx| {
            STATE.with_borrow_mut(|state| {
                state.pending.remove(&plugin_id);
                if let Err(error) = answered {
                    // The row's Approve and Decline stay available to retry.
                    state.answered.remove(&request_id);
                    state.action_errors.insert(plugin_id.clone(), error);
                }
            });
            publish(cx);
            refresh(&cx.to_async());
        });
    })
    .detach();
}

/// A direct panel Run (`startUserRun`): the user gesture authorizes it. A
/// Host-only Package starts with `runHostHalf` and needs no settlement; a
/// Package with a Client half cannot load here.
fn run(plugin_id: CordisDynamicPluginId, request: CordisUserRunRequest, cx: &AsyncApp) {
    if request.has_client_half {
        STATE.with_borrow_mut(|state| {
            state
                .action_errors
                .insert(plugin_id.clone(), CLIENT_HALF_UNAVAILABLE.to_owned());
        });
        let _ = cx.update(publish);
        return;
    }
    let started = STATE.with_borrow_mut(|state| {
        if !state.pending.insert(plugin_id.clone()) {
            return false;
        }
        state.action_errors.remove(&plugin_id);
        true
    });
    if !started {
        return;
    }
    let _ = cx.update(publish);
    let args = run_host_half_args(&request);
    cx.spawn(async move |cx| {
        let answer = rpc("dynamicCordisRunner/runHostHalf", args).await;
        let failure = host_half_failure(answer.map_err(|error| error.to_string()));
        let _ = cx.update(|cx| {
            STATE.with_borrow_mut(|state| {
                state.pending.remove(&plugin_id);
                if let Some(message) = failure {
                    state.action_errors.insert(plugin_id.clone(), message);
                }
            });
            publish(cx);
            refresh(&cx.to_async());
        });
    })
    .detach();
}

/// `runHostHalf` arguments of a direct run: no request, no future approval.
fn run_host_half_args(request: &CordisUserRunRequest) -> Value {
    json!({
        "agentId": request.agent_id.as_str(),
        "pluginId": request.plugin_id.as_str(),
        "packageId": request.package_id.as_str(),
        "mode": request.mode,
        "requestId": null,
        "approveFutureVersions": false,
    })
}

/// The message of a failed Host start, or `None` when it started.
fn host_half_failure(answer: Result<Value, String>) -> Option<String> {
    match answer {
        Ok(value) if value["ok"] == true => None,
        Ok(value) => Some(
            value["message"]
                .as_str()
                .unwrap_or("the Host half did not start")
                .to_owned(),
        ),
        Err(message) => Some(message),
    }
}

/// The oracle port's folding of a Stop or Remove answer.
fn fold(remove: bool, answer: Result<Value, String>) -> CordisActionResult {
    let value = match answer {
        Ok(value) => value,
        Err(message) => return CordisActionResult::error(message),
    };
    let parsed = if remove {
        serde_json::from_value::<DynamicCordisUndefineReceipt>(value).map(fold_remove_response)
    } else {
        serde_json::from_value::<DynamicCordisStopResponse>(value).map(fold_stop_response)
    };
    parsed.unwrap_or_else(|error| CordisActionResult::error(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_read_keeps_the_last_rows_beside_its_message() {
        let mut inventory = CordisInventorySnapshot::default();
        let row: DynamicCordisInventoryRow = serde_json::from_value(json!({
            "pluginId": "abc-1", "agentId": "s1", "packages": [],
        }))
        .unwrap();
        adopt(&mut inventory, Ok(vec![row]));
        assert!(inventory.read && inventory.error.is_none());
        adopt(&mut inventory, Err("gateway/http: 500".into()));
        assert_eq!(inventory.rows.len(), 1);
        assert_eq!(inventory.error.as_deref(), Some("gateway/http: 500"));
    }

    fn row_with(latest: Value) -> DynamicCordisInventoryRow {
        serde_json::from_value(json!({
            "pluginId": "abc-1", "agentId": "s1", "packages": [], "latestRun": latest,
        }))
        .unwrap()
    }

    fn attempt(status: &str, requires_approval: Option<bool>) -> Value {
        let mut attempt = json!({
            "pluginRunId": "run-1", "packageId": "pkg-1", "mode": "run", "status": status,
            "approvalRequestId": "req-1",
            "host": { "status": "pending", "waitingFor": [] },
            "client": { "status": "pending", "waitingFor": [] },
        });
        if let Some(requires) = requires_approval {
            attempt["requiresApproval"] = json!(requires);
        }
        attempt
    }

    #[test]
    fn only_authorized_client_activations_are_answered_automatically_and_once() {
        let none = BTreeSet::new();
        let automatic = automatic_requests(&[row_with(attempt("starting-host", Some(false)))], &none);
        assert_eq!(automatic, vec![ApprovalRequestId::new("req-1")]);
        // Another client started the Host half and owns the request.
        assert!(automatic_requests(&[row_with(attempt("client-pending", None))], &none).is_empty());
        // A request awaiting the user waits for Approve or Decline.
        assert!(automatic_requests(&[row_with(attempt("awaiting-approval", Some(true)))], &none).is_empty());
        assert!(automatic_requests(&[row_with(attempt("running", None))], &none).is_empty());
        let answered = BTreeSet::from([ApprovalRequestId::new("req-1")]);
        assert!(automatic_requests(&[row_with(attempt("starting-host", Some(false)))], &answered).is_empty());
    }

    #[test]
    fn a_failed_client_activation_names_the_failed_half() {
        let resolution = client_half_unavailable();
        assert_eq!(resolution["ok"], false);
        assert_eq!(resolution["reason"], "client-half-failed");
        assert!(resolution.get("pluginRunId").is_none());
        assert!(resolution["message"].as_str().unwrap().contains("cannot load Cordis Client halves"));
    }

    #[test]
    fn a_direct_run_sends_lookup_ids_and_an_explicit_null_request() {
        let request: CordisUserRunRequest = serde_json::from_value(json!({
            "agentId": "s1", "pluginId": "abc-1", "packageId": "pkg-2", "mode": "update",
            "hasClientHalf": false,
        }))
        .unwrap();
        assert_eq!(
            run_host_half_args(&request),
            json!({
                "agentId": "s1", "pluginId": "abc-1", "packageId": "pkg-2", "mode": "update",
                "requestId": null, "approveFutureVersions": false,
            })
        );
        assert_eq!(host_half_failure(Ok(json!({ "ok": true, "pluginRunId": "r" }))), None);
        assert_eq!(
            host_half_failure(Ok(json!({ "ok": false, "message": "no such package" }))).as_deref(),
            Some("no such package")
        );
        assert_eq!(host_half_failure(Err("gateway/http".into())).as_deref(), Some("gateway/http"));
    }

    #[test]
    fn stopping_a_stopped_plugin_succeeds_and_other_refusals_fail() {
        assert!(fold(false, Ok(json!({ "ok": true }))).is_ok());
        assert!(
            fold(
                false,
                Ok(json!({ "ok": false, "reason": "not-running", "message": "x" }))
            )
            .is_ok()
        );
        assert!(
            !fold(
                false,
                Ok(json!({ "ok": false, "reason": "plugin-missing", "message": "gone" }))
            )
            .is_ok()
        );
        assert!(!fold(true, Err("remote/failed: no".into())).is_ok());
    }
}
