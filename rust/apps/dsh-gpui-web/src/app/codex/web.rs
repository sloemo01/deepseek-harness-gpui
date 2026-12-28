//! The connectors and page-reading cards of the Web & tools page
//! (client-preferences.jsx:100–212, client-fetch-order.jsx, fetch-order.js).
use super::{
    controls::{Choice, Ui},
    page::mask,
    settings::{PREF, READERS, SAVE, STATUS, rpc},
};
use super::super::Hero;
use dsh_ui_prelude::ActiveTheme;
use gpui::{AnyElement, Context, Window, div, prelude::*};
use serde_json::{Value, json};

impl Hero {
    /// Open one settings page and read what only that page shows.
    pub(super) fn open_subscription_tab(
        &mut self,
        tab: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.subscription.go(tab);
        // The next tab can be shorter than the place this one was scrolled to.
        self.reset_settings_scroll();
        self.load_readers(window, cx);
        self.load_prediction_models(window, cx);
        self.load_subtasks(window, cx);
        self.load_phones(window, cx);
        self.hush_voice(window, cx);
        self.load_voices(window, cx);
        if tab == "more" {
            self.read_storage(false, window, cx);
        }
        cx.notify();
    }

    /// DSH's own web card changed a source this page shows too.
    pub(in crate::app) fn subscription_web_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.subscription.tab() == "tools" {
            self.subscription_request(PREF, json!({}), window, cx);
        }
    }

    /// The page-reading sources live in the plugin worker, so they are read only
    /// while their page is open.
    pub(in crate::app) fn load_readers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.subscription.tab() != "tools" {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let (readers, providers) =
                futures::join!(rpc(READERS, json!({})), rpc("web/listProviders", json!({})));
            let _ = this.update(cx, |hero, cx| {
                hero.subscription.readers = readers.unwrap_or_else(|_| json!({}));
                hero.subscription.searchers =
                    providers.map_or(Value::Null, |mut providers| providers["search"].take());
                cx.notify();
            });
        })
        .detach();
    }
}

/// Which side searches: `codex`, `auto` or `dsh`.
pub(super) fn search_mode(prefs: &Value) -> &'static str {
    match prefs["webSearchProvider"].as_str() {
        Some("codex-subscription") => "codex",
        Some("codex-subscription-auto") => "auto",
        _ => "dsh",
    }
}
const AUTOMATIC: &str = "";
/// The search sources to offer, and whether each is registered. The plugin's own
/// DSH source only repeats DSH's, so it appears while it is in use or alone.
fn search_sources(registered: &Value, current: &str) -> Vec<(String, bool)> {
    const FIRST: [&str; 5] = [
        "deepseek-official",
        "deepseek-search-api",
        "codex-subscription",
        "codex-subscription-auto",
        DSH_SOURCE,
    ];
    const DSH_SOURCE: &str = "codex-subscription-dsh";
    let known: Vec<&str> =
        registered.as_array().into_iter().flatten().filter_map(|source| source["id"].as_str()).collect();
    let native = known.iter().any(|id| !FIRST[2..].contains(id));
    let first = FIRST.into_iter().filter(|id| known.contains(id));
    let mut ids = vec![AUTOMATIC];
    for id in first.chain(known.iter().copied()).chain([current]) {
        if !ids.contains(&id) && (id != DSH_SOURCE || id == current || !native) {
            ids.push(id);
        }
    }
    ids.into_iter().map(|id| (id.to_owned(), id == AUTOMATIC || known.contains(&id))).collect()
}
/// The search source, the same setting DSH's own web card edits
/// (client-web-provider-settings.jsx).
pub(super) fn search_source(ui: &Ui) -> gpui::Div {
    let current = ui.s.prefs["webSearchProvider"].as_str().unwrap_or(AUTOMATIC);
    let describe = |id: &str| -> (String, &'static str) {
        let (label, detail) = match id {
            AUTOMATIC => (ui.t("searchAuto"), ""),
            "deepseek-official" => (ui.t("searchDeepSeekLegacy"), ui.t("searchLegacyCost")),
            "deepseek-search-api" => ("DeepSeek Search API", ui.t("searchApiCost")),
            "codex-subscription" => ("Codex", ui.t("searchCodexHint")),
            "codex-subscription-auto" => {
                return (format!("Codex · {}", ui.t("searchAuto")), ui.t("searchAutoHint"));
            }
            "codex-subscription-dsh" => (ui.t("searchDsh"), ui.t("searchDshHint")),
            _ => {
                let sources = ui.s.searchers.as_array();
                let source = sources.into_iter().flatten().find(|source| source["id"] == id);
                return (source.and_then(|source| source["title"].as_str()).unwrap_or(id).into(), "");
            }
        };
        (label.into(), detail)
    };
    let choices = search_sources(&ui.s.searchers, current)
        .into_iter()
        .map(|(id, registered)| {
            let (label, detail) = describe(&id);
            Choice {
                label,
                detail: detail.into(),
                selected: id == current,
                disabled: !registered,
                method: if id == current { "" } else { SAVE },
                payload: json!({"patch":{"webSearchProvider":id}}),
                ..Default::default()
            }
        })
        .collect();
    let (label, detail) = describe(current);
    ui.row(
        ui.copy("search-source", ui.t("searchTitle"), false, (!detail.is_empty()).then_some(detail), None),
        ui.dropdown("searchProvider", &label, choices),
    )
}

/// ChatGPT connectors: what models may do with them, and whose apps they use.
pub(super) fn connectors(ui: &Ui) -> AnyElement {
    let mode = match ui.s.prefs["connectors"].as_str() {
        Some("read") => "connectorsMode_read",
        Some("ask") => "connectorsMode_ask",
        Some("write") => "connectorsMode_write",
        _ => "connectorsMode_off",
    };
    let direct = mode == "connectorsMode_write";
    let writes = direct || mode == "connectorsMode_ask";
    let fixed = ui.s.prefs["connectorAccount"].as_str().unwrap_or_default();
    let mode = div()
        .flex()
        .flex_col()
        .pb(gpui::px(8.))
        .child(ui.choice_row(
            "connectors",
            "connectors",
            Some("connectorsHint"),
            None,
            false,
            true,
        ))
        .child(ui.note(ui.t(mode)).when(direct, |note| {
            note.text_color(ui.cx.theme().palette.alias_state_error_primary)
        }))
        .when(writes && !fixed.is_empty(), |column| {
            column.child(ui.note(ui.t("connectorAccountWriteDestination")))
        });
    ui.card(None, vec![mode, account(ui, fixed)])
}

fn account(ui: &Ui, fixed: &str) -> gpui::Div {
    let known = ui.s.status["accounts"].as_array();
    let rows: Vec<&Value> = known.into_iter().flatten().collect();
    let label = |row: &Value| row["label"].as_str().unwrap_or(ui.t("connectorAccountUnknown")).to_owned();
    let choices: Vec<(&str, bool, String)> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            let mut name = label(row);
            if rows.iter().filter(|other| label(other) == name).count() > 1 {
                name = ui
                    .t("connectorAccountOrdinal")
                    .replace("{number}", &(index + 1).to_string())
                    .replace("{label}", &name);
            }
            if let Some(email) = row["email"].as_str() {
                name += &format!(" · {}", mask(email));
            }
            Some((row["id"].as_str()?, row["active"] == true, name))
        })
        .collect();
    let follow = ui.t("connectorAccountFollow");
    let chosen = choices.iter().find(|(id, ..)| *id == fixed);
    let (value, warning) = match chosen {
        _ if fixed.is_empty() => (follow.to_owned(), None),
        Some((.., name)) => (name.clone(), None),
        None if known.is_some() => (
            ui.t("connectorAccountMissing").to_owned(),
            Some("connectorAccountMissingHint"),
        ),
        None => (
            ui.t("connectorAccountSaved").to_owned(),
            Some("connectorAccountUnknownHint"),
        ),
    };
    let current = choices.iter().find(|(_, active, _)| *active).map_or(
        ui.t(if ui.s.status["authenticated"] == true {
            "connectorAccountUnknown"
        } else {
            "disconnected"
        })
        .to_owned(),
        |(.., name)| name.clone(),
    );
    let save = |id: &str| json!({"patch":{"connectorAccount":id}});
    let mut items = vec![Choice {
        label: follow.into(),
        selected: fixed.is_empty(),
        method: SAVE,
        payload: save(""),
        ..Default::default()
    }];
    items.extend(choices.iter().map(|(id, active, name)| Choice {
        label: if *active {
            ui.t("connectorAccountActiveOption").replace("{label}", name)
        } else {
            name.clone()
        },
        selected: *id == fixed,
        method: SAVE,
        payload: save(id),
        ..Default::default()
    }));
    if !fixed.is_empty() && chosen.is_none() {
        items.push(Choice { label: value.clone(), selected: true, disabled: true, ..Default::default() });
    }
    let unreadable = ui.s.unreadable.clone();
    div()
        .flex()
        .flex_col()
        .pb(gpui::px(8.))
        .child(ui.row(
            ui.copy(
                "connector-account",
                ui.t("connectorAccountTitle"),
                false,
                None,
                Some(ui.t("connectorAccountCurrent").replace("{account}", &current)),
            ),
            ui.dropdown("connectorAccount", &value, items),
        ))
        .children(warning.filter(|_| unreadable.is_none()).map(|key| ui.note(ui.t(key))))
        .children(unreadable.map(|reason| {
            let running = ui.s.running(STATUS);
            let label = ui.t(if running { "accountRetrying" } else { "accountRetry" });
            ui.row(ui.note(reason), ui.button("connector-account-retry", label, !running, STATUS, json!({})))
        }))
        .child(ui.note(ui.t("connectorAccountDisclosure")))
}

/// The order after choosing `next` in row `index`; `None` stops there. Choosing
/// a source already in use swaps the two rows.
fn reorder(order: &[String], index: usize, next: Option<&str>) -> Vec<String> {
    let mut order = order.to_vec();
    let Some(next) = next else {
        order.truncate(index);
        return order;
    };
    if index >= order.len() {
        order.push(next.to_owned());
        return order;
    }
    if let Some(other) = order.iter().position(|id| id == next) {
        order.swap(index, other);
    } else {
        order[index] = next.to_owned();
    }
    order
}

/// The page-reading sources, tried from the top until one answers.
pub(super) fn reading(ui: &Ui) -> AnyElement {
    let title = |id: &str| match id {
        "http" => "HTTP".to_owned(),
        "deepseek-fetch-api" => "DeepSeek Fetch API".to_owned(),
        "codex-subscription-fetch" => "Codex".to_owned(),
        _ => ui.s.readers["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|source| source["id"] == id)
            .and_then(|source| source["title"].as_str())
            .unwrap_or(id)
            .to_owned(),
    };
    let cost = |id: &str| match id {
        "http" => Some("fetchHttpCost"),
        "deepseek-fetch-api" => Some("fetchDeepSeekCost"),
        "codex-subscription-fetch" => Some("fetchCodexCost"),
        _ => None,
    };
    let sources: Vec<(&str, bool)> = ui.s.readers["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|source| Some((source["id"].as_str()?, source["available"] == true)))
        .collect();
    let ids = |list: &Value| -> Vec<String> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| id.as_str().map(str::to_owned))
            .collect()
    };
    let mut order = ids(&ui.s.prefs["fetchProviderOrder"]);
    if order.is_empty() {
        order = ids(&ui.s.readers["order"]);
    }
    let heading = ui
        .copy(
            "fetch-order",
            ui.t("fetchTitle"),
            false,
            Some(ui.t("fetchOrderEditHint")),
            Some(ui.t("fetchOrderHint").into()),
        )
        // The shared copy block is sized for a row; in this column its basis
        // would be a height.
        .flex_none()
        .flex_basis(gpui::auto())
        .py(gpui::px(8.));
    let mut rows = Vec::new();
    if sources.is_empty() {
        let key = match &ui.s.readers {
            Value::Null => "fetchOrderLoading",
            read if read["sources"].is_array() => "fetchOrderEmpty",
            _ => "fetchOrderLoadFailed",
        };
        return ui.card(None, vec![heading.child(ui.note(ui.t(key)))]);
    }
    let unused = sources.iter().any(|(id, _)| !order.iter().any(|used| used == id));
    for index in 0..order.len() + usize::from(unused || order.is_empty()) {
        let current = order.get(index);
        let state = |id: &str| sources.iter().find(|(source, _)| *source == id).map(|(_, on)| *on);
        let name = |id: &str| match state(id) {
            Some(true) => title(id),
            Some(false) => ui.t("fetchOrderUnavailableSource").replace("{title}", &title(id)),
            None => ui.t("fetchOrderMissingSource").replace("{title}", &title(id)),
        };
        let mut choices: Vec<Choice> = sources
            .iter()
            // One that cannot answer now is shown, with the reason.
            .filter(|(id, _)| {
                current.is_some() || !order.iter().any(|used| used == id)
            })
            .map(|(id, available)| {
                let swap = order
                    .iter()
                    .position(|used| used == id)
                    .filter(|at| *at != index)
                    .map(|at| ui.t("fetchOrderSwap").replace("{number}", &(at + 1).to_string()));
                let about = cost(id).map(|key| ui.t(key).to_owned()).or_else(|| {
                    let sources = ui.s.readers["sources"].as_array()?;
                    let source = sources.iter().find(|source| source["id"] == *id)?;
                    source["description"].as_str().map(str::to_owned)
                });
                let detail: Vec<String> = swap.into_iter().chain(about).collect();
                Choice {
                    label: name(id),
                    disabled: !available,
                    detail: if *available {
                        detail.join(" ")
                    } else {
                        ui.t("fetchOrderSourceUnavailableHint").into()
                    },
                    selected: current.is_some_and(|current| current == id),
                    method: SAVE,
                    payload: json!({"patch":{"fetchProviderOrder":reorder(&order, index, Some(id))}}),
                    ..Default::default()
                }
            })
            .collect();
        if index > 0 {
            choices.push(Choice {
                label: ui.t("fetchOrderStop").into(),
                detail: ui
                    .t(if current.is_some() { "fetchOrderStopHint" } else { "fetchOrderAppendHint" })
                    .into(),
                selected: current.is_none(),
                method: if current.is_some() { SAVE } else { "" },
                payload: json!({"patch":{"fetchProviderOrder":reorder(&order, index, None)}}),
                ..Default::default()
            });
        }
        let value = match current {
            Some(id) => name(id),
            None if index == 0 => ui.t("fetchOrderChoose").to_owned(),
            None => ui.t("fetchOrderStop").to_owned(),
        };
        let problem = current.and_then(|id| match state(id) {
            Some(true) => None,
            Some(false) => Some(ui.t("fetchOrderSourceUnavailableHint").to_owned()),
            None => Some(ui.t("fetchOrderMissingHint").to_owned()),
        });
        rows.push(ui.row(
            ui.copy(
                &format!("fetch-{index}"),
                &ui.t("fetchOrderPosition").replace("{number}", &(index + 1).to_string()),
                false,
                None,
                problem,
            ),
            ui.dropdown(format!("fetch-{index}"), &value, choices),
        ));
    }
    rows[0] = div().flex().flex_col().child(heading).child(std::mem::replace(&mut rows[0], div()));
    ui.card(None, rows)
}

#[cfg(test)]
mod tests {
    use super::{reorder, search_sources};
    use serde_json::json;

    // client-web-provider-settings.jsx:48-72
    #[test]
    fn search_sources_start_with_the_known_ones() {
        let ids = |registered: serde_json::Value, current: &str| {
            search_sources(&registered, current).into_iter().map(|(id, on)| format!("{id}{}", if on { "" } else { "!" })).collect::<Vec<_>>()
        };
        let all = json!([{"id":"other"},{"id":"codex-subscription"},{"id":"codex-subscription-dsh"},{"id":"codex-subscription-auto"},{"id":"deepseek-official"}]);
        assert_eq!(ids(all.clone(), ""), ["", "deepseek-official", "codex-subscription", "codex-subscription-auto", "other"]);
        assert_eq!(ids(all, "gone").last().unwrap(), "gone!");
        assert_eq!(ids(json!([{"id":"codex-subscription-dsh"}]), ""), ["", "codex-subscription-dsh"]);
    }

    #[test]
    fn choosing_a_source_swaps_appends_or_stops() {
        let order = ["a".to_owned(), "b".to_owned(), "c".to_owned()];
        assert_eq!(reorder(&order, 0, Some("c")), ["c", "b", "a"]);
        assert_eq!(reorder(&order, 1, Some("d")), ["a", "d", "c"]);
        assert_eq!(reorder(&order, 3, Some("d")), ["a", "b", "c", "d"]);
        assert_eq!(reorder(&order, 1, None), ["a"]);
    }
}
