//! Where independent subtasks run, and the CLI that runs them in Codex
//! (client-pages.jsx:201–253, client-runtime-management.jsx).
use super::{
    super::Hero,
    controls::{Choice, Ui},
    page::problem,
    settings::{MODELS, SAVE, options, rpc},
};
use gpui::{AnyElement, Context, Div, Window, prelude::*};
use serde_json::{Value, json};
use std::time::Duration;

const STATUS: &str = "codexSubscription/runtime.status";
const INSTALL: &str = "codexSubscription/runtime.install";
const CANCEL: &str = "codexSubscription/runtime.cancel";
const POLL: Duration = Duration::from_millis(1500);

/// The state of the CLI as the host last reported it.
#[derive(Default)]
pub(crate) struct Subtasks {
    status: Value,
    failed: bool,
    sending: bool,
    /// The newest request; an older answer is dropped.
    run: u64,
}

fn changing(status: &Value) -> bool {
    matches!(status["phase"].as_str(), Some("installing" | "removing"))
}

impl Hero {
    /// What the Tools page shows of subtasks, read when it opens.
    pub(super) fn load_subtasks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.subscription.tab() == "tools" {
            // The allowed models are set on another page.
            self.subscription_request(MODELS, json!({"cached":true}), window, cx);
            self.subtask_request(STATUS, window, cx);
        }
    }

    /// Sends one request, then follows a change until it ends.
    fn subtask_request(&mut self, method: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.subscription.subtasks;
        state.run += 1;
        state.sending = method != STATUS;
        let run = state.run;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let mut method = method;
            loop {
                let result = rpc(method, json!({})).await;
                let follow = this.update(cx, |hero, cx| {
                    let open = hero.subscription_visible() && hero.subscription.tab() == "tools";
                    let state = &mut hero.subscription.subtasks;
                    if state.run != run {
                        return false;
                    }
                    state.sending = false;
                    state.failed = result.is_err();
                    if let Ok(status) = result {
                        state.status = status;
                    }
                    cx.notify();
                    open && changing(&state.status)
                });
                if !follow.unwrap_or(false) {
                    return;
                }
                cx.background_executor().timer(POLL).await;
                method = STATUS;
            }
        })
        .detach();
    }
}

pub(super) fn card(ui: &Ui) -> AnyElement {
    let available = ui.s.catalog["subagentBackendAvailable"] == true;
    let on = ui.s.prefs["subagentBackend"] == "codex";
    let installed = ui.s.subtasks.status["installed"] == true;
    let mut rows = vec![ui.row(
        ui.copy(
            "subagentBackend",
            ui.t("subagentBackendTitle"),
            true,
            Some(ui.t("subagentBackendHint")),
            (!available && !ui.s.catalog.is_null()).then(|| ui.t("subagentBackendUnavailable").into()),
        ),
        // Codex can be left, but not chosen, while its CLI is missing.
        ui.segments_where("subagentBackend", |value| {
            available && (value == "dsh" || installed || on)
        }),
    )];
    if on {
        rows.extend(defaults(ui));
    }
    if available {
        rows.extend(runtime(ui));
    }
    ui.card(None, rows)
}

/// The route of a subtask for which the model asked for none.
fn defaults(ui: &Ui) -> Vec<Div> {
    let models = ui.s.catalog["subagentModels"].as_array().map_or(&[][..], Vec::as_slice);
    let model = ui.s.prefs["subagentDefaultModel"].as_str().unwrap_or_default();
    let effort = ui.s.prefs["subagentDefaultEffort"].as_str().unwrap_or("auto");
    let chosen = models.iter().find(|row| row["id"] == model);
    let save = |label: String, selected: bool, patch: Value| Choice {
        label,
        selected,
        method: SAVE,
        payload: json!({"patch":patch}),
        ..Default::default()
    };
    let name = |row: &Value| row["name"].as_str().or(row["id"].as_str()).unwrap_or_default().to_owned();
    let follow = ui.t("subagentFollowParent");
    let mut names = vec![save(follow.into(), model.is_empty(), json!({"subagentDefaultModel":""}))];
    names.extend(models.iter().map(|row| {
        let mut patch = json!({"subagentDefaultModel":row["id"]});
        if effort != "auto" && !efforts(row).any(|id| id == effort) {
            patch["subagentDefaultEffort"] = json!("auto");
        }
        save(name(row), row["id"] == model, patch)
    }));
    let label = |id: &str| match id {
        "auto" if model.is_empty() => follow,
        "auto" => ui.t("subagentModelEffort"),
        id => options("defaultReasoningEffort")
            .iter()
            .find(|(name, _)| *name == id)
            .map_or("", |(_, key)| ui.t(key)),
    };
    let offered = offered(models, model);
    let levels = std::iter::once("auto")
        .chain(offered)
        .map(|id| save(label(id).into(), id == effort, json!({"subagentDefaultEffort":id})))
        .collect();
    let shown = match chosen {
        _ if model.is_empty() => follow.to_owned(),
        Some(row) => name(row),
        None => model.to_owned(),
    };
    vec![
        ui.row(
            ui.copy(
                "subagentDefaultModel",
                ui.t("subagentDefaultModel"),
                false,
                Some(ui.t("subagentDefaultHint")),
                (!model.is_empty() && chosen.is_none()).then(|| ui.t("subagentDefaultUnavailable").into()),
            ),
            ui.dropdown("subagentDefaultModel", &shown, names),
        ),
        ui.row(
            ui.copy("subagentDefaultEffort", ui.t("subagentDefaultEffort"), false, None, None),
            ui.dropdown("subagentDefaultEffort", label(effort), levels),
        ),
    ]
}

fn efforts(row: &Value) -> impl Iterator<Item = &str> {
    row["efforts"].as_array().into_iter().flatten().filter_map(Value::as_str)
}

/// The efforts of `model`, or those any model has while subtasks follow their
/// parent.
fn offered<'a>(models: &'a [Value], model: &str) -> Vec<&'a str> {
    let mut found = Vec::new();
    for row in models.iter().filter(|row| model.is_empty() || row["id"] == model) {
        for id in efforts(row) {
            if !found.contains(&id) {
                found.push(id);
            }
        }
    }
    found
}

/// The CLI while it is missing or being changed.
fn runtime(ui: &Ui) -> Vec<Div> {
    let state = &ui.s.subtasks;
    if state.status.is_null() {
        return vec![if state.failed {
            problem(ui, "runtimeFailed")
        } else {
            ui.note(ui.t("runtimeLoading")).py(gpui::px(8.))
        }];
    }
    let phase = state.status["phase"].as_str().unwrap_or("idle");
    if state.status["installed"] == true && phase != "removing" {
        return Vec::new();
    }
    let text = match phase {
        "installing" => "runtime_installing",
        "removing" => "runtime_removing",
        _ if state.status["available"] == true => "runtimeUpdateRequired",
        _ => "runtimeUnavailable",
    };
    let act = |label: &'static str, enabled: bool, method: &'static str| {
        ui.plain(
            label,
            ui.t(label),
            enabled && !state.sending,
            move |hero, window, cx| hero.subtask_request(method, window, cx),
            ui.owner.clone(),
        )
    };
    let button = match phase {
        "installing" => Some(act("runtimeCancel", true, CANCEL)),
        "removing" => None,
        _ => (state.status["installable"] == true)
            .then(|| act("runtimeInstall", state.status["active"] == 0, INSTALL)),
    };
    let copy = ui.copy(
        "subtask-runtime",
        ui.t(text),
        false,
        (phase != "installing").then(|| ui.t("runtimeInstallHint")),
        None,
    );
    let mut rows = vec![ui.row(copy, gpui::div().children(button))];
    if state.failed || phase == "failed" {
        rows.push(problem(ui, "runtimeFailed"));
    }
    rows
}

#[test]
fn efforts_follow_the_chosen_model() {
    let models = [
        json!({"id":"a","efforts":["off","low"]}),
        json!({"id":"b","efforts":["low","high"]}),
    ];
    assert_eq!(offered(&models, ""), ["off", "low", "high"]);
    assert_eq!(offered(&models, "b"), ["low", "high"]);
    assert!(offered(&models, "gone").is_empty());
    assert!(changing(&json!({"phase":"installing"})) && !changing(&Value::Null));
}
