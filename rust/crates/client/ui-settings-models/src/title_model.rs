//! The card on the Models page that chooses which model writes the chat titles.

mod texts;

use dsh_ui_prelude::{
    ActiveTheme, Catalog, Locale, div,
    gpui::prelude::*,
    gpui::{self, Context, Entity, FocusHandle, Render, Window},
    metrics::radius,
    px,
    serde_json::{self, Value, json},
};
use texts::Texts;

use crate::section::{HostRpc, HostRpcFailure};
use crate::units::u150c::controls::{SelectInput, Selected, control, error, field};

const NAMESPACE: &str = "auxiliary-model-session-title";
const PRIMARY: &str = "primary";
/// A provider that answers chats only, so it cannot be asked for a title.
const CHATS_ONLY: &str = "claude-code";

/// What the Host answered last.
struct Loaded {
    catalog: Value,
    saved: Value,
    revision: Option<u64>,
}

enum Trouble {
    Load,
    Conflict,
    Unconfirmed,
    Refused(String),
}

pub(crate) struct TitleModelCard {
    rpc: HostRpc,
    loaded: Option<Loaded>,
    /// Set by the first draw: the model lists are not read before the page is open.
    shown: bool,
    loading: bool,
    stale: bool,
    saving: bool,
    trouble: Option<Trouble>,
    model: Entity<SelectInput>,
    effort: Entity<SelectInput>,
    retry: FocusHandle,
}

impl TitleModelCard {
    pub(crate) fn new(rpc: HostRpc, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.new(|cx| SelectInput::new(window, cx));
        let effort = cx.new(|cx| SelectInput::new(window, cx));
        cx.subscribe(&model, |card: &mut Self, _, Selected(value), cx| {
            card.save(model_ops(value), cx);
        })
        .detach();
        cx.subscribe(&effort, |card: &mut Self, _, Selected(value), cx| {
            card.save(effort_ops(value), cx);
        })
        .detach();
        Self {
            rpc,
            loaded: None,
            shown: false,
            loading: false,
            stale: false,
            saving: false,
            trouble: None,
            model,
            effort,
            retry: cx.focus_handle().tab_stop(true),
        }
    }

    /// Read the choice and the models again, once the card has been shown.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.shown {
            return;
        }
        if self.loading {
            self.stale = true;
            return;
        }
        self.loading = true;
        let rpc = self.rpc.clone();
        cx.spawn(async move |card, cx| {
            let loaded = load(&rpc).await;
            let _ = card.update(cx, |card, cx| {
                card.loading = false;
                match loaded {
                    Ok(loaded) => {
                        card.loaded = loaded;
                        if matches!(card.trouble, Some(Trouble::Load)) {
                            card.trouble = None;
                        }
                    }
                    Err(_) => card.trouble = Some(Trouble::Load),
                }
                if std::mem::take(&mut card.stale) {
                    card.refresh(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save(&mut self, ops: Value, cx: &mut Context<Self>) {
        let Some(revision) = self.loaded.as_ref().map(|loaded| loaded.revision) else {
            return;
        };
        if self.saving {
            return;
        }
        self.saving = true;
        self.trouble = None;
        let mut args = json!({ "ns": NAMESPACE, "ops": ops });
        if let Some(revision) = revision {
            args["expectedRevision"] = json!(revision);
        }
        let answer = (self.rpc)("settings/mutate", args);
        cx.spawn(async move |card, cx| {
            let answer = answer.await;
            let _ = card.update(cx, |card, cx| {
                card.saving = false;
                match answer {
                    Ok(view) => {
                        if let Some(loaded) = &mut card.loaded {
                            loaded.saved = view["value"].clone();
                            loaded.revision = view["revision"].as_u64();
                        }
                    }
                    Err(failure) => card.trouble = Some(trouble(failure)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

fn trouble(failure: HostRpcFailure) -> Trouble {
    match failure.code.as_str() {
        "settings/conflict" => Trouble::Conflict,
        "settings/rejected" => Trouble::Refused(failure.message),
        _ => Trouble::Unconfirmed,
    }
}

/// `None` when the Host does not have the setting.
async fn load(rpc: &HostRpc) -> Result<Option<Loaded>, HostRpcFailure> {
    let settings = rpc("settings/describe", json!({})).await?;
    let Some(view) = settings["namespaces"]
        .as_array()
        .and_then(|views| views.iter().find(|view| view["ns"] == NAMESPACE))
    else {
        return Ok(None);
    };
    Ok(Some(Loaded {
        catalog: rpc("session/modelCatalog", json!({})).await?,
        saved: view["value"].clone(),
        revision: view["revision"].as_u64(),
    }))
}

/// Choosing another model also drops the effort of the one before.
fn model_ops(value: &str) -> Value {
    let model = serde_json::from_str::<(String, String)>(value).map_or_else(
        |_| json!(PRIMARY),
        |(provider, model)| json!({ "provider": provider, "model": model }),
    );
    json!([
        { "op": "set", "path": ["model"], "value": model },
        { "op": "unset", "path": ["reasoningEffort"] },
    ])
}

fn effort_ops(value: &str) -> Value {
    if value.is_empty() {
        json!([{ "op": "unset", "path": ["reasoningEffort"] }])
    } else {
        json!([{ "op": "set", "path": ["reasoningEffort"], "value": value }])
    }
}

fn option_value(provider: &str, model: &str) -> String {
    json!([provider, model]).to_string()
}

fn entries(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// The chosen value and the model menu.
fn model_menu(catalog: &Value, saved: &Value, texts: &Texts) -> (String, Vec<(String, String)>) {
    let mut options = vec![(PRIMARY.to_owned(), texts.primary.to_owned())];
    for group in entries(&catalog["groups"]).filter(|group| group["id"] != CHATS_ONLY) {
        let provider = group["id"].as_str().unwrap_or_default();
        let provider_name = group["name"].as_str().unwrap_or(provider);
        for model in entries(&group["models"]) {
            let id = model["id"].as_str().unwrap_or_default();
            let name = model["name"].as_str().unwrap_or(id);
            options.push((
                option_value(provider, id),
                format!("{name} · {provider_name}"),
            ));
        }
    }
    let chosen = &saved["model"];
    let Some((provider, model)) = chosen["provider"].as_str().zip(chosen["model"].as_str()) else {
        return (PRIMARY.to_owned(), options);
    };
    let value = option_value(provider, model);
    if !options.iter().any(|(known, _)| *known == value) {
        options.push((
            value.clone(),
            format!("{} · {provider}/{model}", texts.unavailable),
        ));
    }
    (value, options)
}

/// The chosen value and the effort menu; `None` for the chat's own model,
/// which has no fixed list of levels.
fn effort_menu(
    catalog: &Value,
    saved: &Value,
    texts: &Texts,
) -> Option<(String, Vec<(String, String)>)> {
    let chosen = &saved["model"];
    let (provider, model) = chosen["provider"].as_str().zip(chosen["model"].as_str())?;
    let efforts = entries(&catalog["groups"])
        .filter(|group| group["id"] == provider)
        .flat_map(|group| entries(&group["models"]))
        .find(|entry| entry["id"] == model)
        .map(|entry| entries(&entry["reasoning"]["efforts"]).collect::<Vec<_>>())
        .unwrap_or_default();
    let labelled = efforts.iter().filter_map(|effort| {
        let id = effort["id"].as_str()?;
        Some((
            id.to_owned(),
            effort["name"].as_str().unwrap_or(id).to_owned(),
        ))
    });
    let labelled = labelled.collect::<Vec<_>>();
    // Titles take the lowest level unless the person names one.
    let default = labelled.first().map_or_else(
        || texts.default.to_owned(),
        |(_, name)| format!("{} ({name})", texts.default),
    );
    let mut options = vec![(String::new(), default)];
    options.extend(labelled);
    let value = saved["reasoningEffort"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    if !options.iter().any(|(known, _)| *known == value) {
        options.push((value.clone(), format!("{} · {value}", texts.unavailable)));
    }
    Some((value, options))
}

impl Render for TitleModelCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shown {
            self.shown = true;
            self.refresh(cx);
        }
        let locale = cx
            .try_global::<Catalog>()
            .map_or(Locale::En, Catalog::locale);
        let texts = texts::texts(locale);
        let p = cx.theme().palette;
        let mut card = div().flex().flex_col().gap(px(8.)).max_w(px(720.)).w_full();
        if self.loaded.is_none() && self.trouble.is_none() {
            return card;
        }
        card = card
            .mt(px(24.))
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .child(texts.title),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(22.))
                    .text_color(p.alias_label_tertiary)
                    .child(texts.hint),
            );
        if let Some(loaded) = &self.loaded {
            let (value, options) = model_menu(&loaded.catalog, &loaded.saved, texts);
            let chosen = value != PRIMARY;
            let saving = self.saving;
            self.model.update(cx, |select, cx| {
                select.configure(value, options, saving, cx)
            });
            let mut row = div().flex().flex_wrap().gap(px(16.)).child(field(
                texts.model.to_owned(),
                self.model.clone(),
                cx,
            ));
            if let Some((value, options)) = effort_menu(&loaded.catalog, &loaded.saved, texts) {
                self.effort.update(cx, |select, cx| {
                    select.configure(value, options, saving, cx)
                });
                row = row.child(field(texts.effort.to_owned(), self.effort.clone(), cx));
            }
            card = card.child(row);
            if chosen {
                card = card.child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(p.alias_label_tertiary)
                        .child(texts.privacy),
                );
            }
            if entries(&loaded.catalog["failures"]).next().is_some() {
                card = card.child(error(texts.partial.to_owned(), cx));
            }
        }
        if let Some(trouble) = &self.trouble {
            let message = match trouble {
                Trouble::Load => texts.load_failed.to_owned(),
                Trouble::Conflict => texts.conflict.to_owned(),
                Trouble::Unconfirmed => texts.unconfirmed.to_owned(),
                Trouble::Refused(message) => message.clone(),
            };
            let weak = cx.weak_entity();
            let retry = control("title-model-retry", &self.retry, false, cx, move |_, cx| {
                let _ = weak.update(cx, |card, cx| {
                    card.trouble = None;
                    card.refresh(cx);
                    cx.notify();
                });
            })
            .h(px(32.))
            .px(px(12.))
            .rounded(px(radius::MD))
            .border(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l3)
            .text_size(px(14.))
            .child(texts.retry);
            card = card
                .child(error(message, cx))
                .child(div().flex().child(retry));
        }
        card
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Value {
        json!({ "groups": [
            { "id": "example", "name": "Example", "models": [
                { "id": "small", "name": "Small", "reasoning": { "efforts": [
                    { "id": "off", "name": "Off" }, { "id": "high", "name": "High" }
                ] } }
            ] },
            { "id": CHATS_ONLY, "name": "Chats", "models": [{ "id": "c", "name": "C" }] },
        ] })
    }

    #[test]
    fn the_menu_starts_with_the_primary_model_and_keeps_a_gone_choice_visible() {
        let texts = texts::texts(Locale::En);
        let (value, options) = model_menu(&catalog(), &json!({}), texts);
        assert_eq!(value, PRIMARY);
        let labels = options
            .iter()
            .map(|(_, label)| label.as_str())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["Use primary model", "Small · Example"]);
        assert!(effort_menu(&catalog(), &json!({}), texts).is_none());

        let gone = json!({ "model": { "provider": "removed", "model": "m" } });
        let (value, options) = model_menu(&catalog(), &gone, texts);
        assert_eq!(value, option_value("removed", "m"));
        assert_eq!(options.last().unwrap().1, "Unavailable · removed/m");
    }

    #[test]
    fn another_model_drops_the_effort_and_the_default_names_the_lowest_level() {
        let ops = model_ops(&option_value("example", "small"));
        assert_eq!(
            ops[0]["value"],
            json!({ "provider": "example", "model": "small" })
        );
        assert_eq!(
            ops[1],
            json!({ "op": "unset", "path": ["reasoningEffort"] })
        );
        assert_eq!(model_ops(PRIMARY)[0]["value"], PRIMARY);

        let saved = json!({ "model": { "provider": "example", "model": "small" }, "reasoningEffort": "high" });
        let (value, options) = effort_menu(&catalog(), &saved, texts::texts(Locale::En)).unwrap();
        assert_eq!(value, "high");
        assert_eq!(options[0], (String::new(), "Default (Off)".to_owned()));
    }
}
