//! Which model each auxiliary task uses: the shared default with a row per task
//! on the Models page, and a task's own row on the page of its plugin. Both
//! edit the same saved values.

mod texts;

/// The name and one-liner of the built-in chat titles in the Plugins area.
pub fn builtin_titles(locale: dsh_ui_prelude::Locale) -> (&'static str, &'static str) {
    let texts = texts::texts(locale);
    (texts.titles, texts.titles_summary)
}

use dsh_ui_prelude::{
    ActiveTheme, Catalog, Locale, div,
    gpui::prelude::*,
    gpui::{self, App, Context, Entity, FocusHandle, FontWeight, Render, Window},
    metrics::radius,
    px,
    serde_json::{self, Value, json},
};
use texts::Texts;

use crate::section::{HostRpc, HostRpcFailure};
use crate::units::u150c::controls::{SelectInput, Selected, control, error};

const SHARED_NS: &str = "auxiliary-model";
const PRIMARY: &str = "primary";
const AUXILIARY: &str = "auxiliary";
const AUTOMATIC: &str = "automatic";
/// A provider that answers chats only, so it cannot be asked for a task.
const CHATS_ONLY: &str = "claude-code";
/// What Automatic asks for, in this order.
const CANDIDATES: [(&str, &str); 2] = [("deepseek-account", "deepseek-flash"), ("deepseek-official", "deepseek-flash")];

/// One task and what it does without a choice of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Task {
    id: &'static str,
    ns: &'static str,
    /// Whether it follows the shared default once that is set.
    follows_shared: bool,
    /// Whether it takes the shared default's effort; titles take the lowest.
    inherits_effort: bool,
}

const TITLES: Task = Task {
    id: "session-title",
    ns: "auxiliary-model-session-title",
    follows_shared: true,
    inherits_effort: false,
};
const TASKS: [Task; 3] = [
    TITLES,
    Task { id: "timeline-report", ns: "auxiliary-model-timeline-report", follows_shared: true, inherits_effort: true },
    Task { id: "auto-review", ns: "auxiliary-model-auto-review", follows_shared: false, inherits_effort: true },
];

/// Only the translator package serves this row, so without one it shares the
/// default of that package: the shared model, which starts as Automatic.
const TRANSLATION: Task = Task {
    id: "translation",
    ns: "auxiliary-model-translation",
    follows_shared: true,
    inherits_effort: false,
};

/// The shared default, or one task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Shared,
    Task(Task),
}

impl Kind {
    fn ns(self) -> &'static str {
        match self {
            Self::Shared => SHARED_NS,
            Self::Task(task) => task.ns,
        }
    }
}

/// Which rows a card shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The Models page.
    Page,
    /// The page of the plugin that owns this task.
    Task(&'static str),
}

/// What the Host answered last.
struct Loaded {
    catalog: Value,
    /// The settings views of the rows, by namespace.
    views: Vec<Value>,
}

impl Loaded {
    fn view(&self, ns: &str) -> Option<&Value> {
        self.views.iter().find(|view| view["ns"] == ns)
    }

    fn shared(&self) -> &Value {
        self.view(SHARED_NS).map_or(&Value::Null, |view| &view["value"])
    }
}

#[derive(Clone)]
enum Trouble {
    Conflict,
    Unconfirmed,
    Refused(String),
}

struct Row {
    kind: Kind,
    model: Entity<SelectInput>,
    effort: Entity<SelectInput>,
    saving: bool,
    /// A save that failed, and the revision it was made against.
    trouble: Option<(Trouble, Option<u64>)>,
    retry: FocusHandle,
}

pub struct AuxiliaryModelCard {
    rpc: HostRpc,
    scope: Scope,
    loaded: Option<Loaded>,
    /// Set by the first draw: the model lists are not read before the page is open.
    shown: bool,
    loading: bool,
    /// What to read again once the read under way is back: `true` for the models too.
    stale: Option<bool>,
    load_failed: bool,
    rows: Vec<Row>,
    retry: FocusHandle,
}

impl AuxiliaryModelCard {
    pub fn new(rpc: HostRpc, scope: Scope, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let kinds: Vec<Kind> = match scope {
            Scope::Page => std::iter::once(Kind::Shared)
                .chain(TASKS.into_iter().chain([TRANSLATION]).map(Kind::Task))
                .collect(),
            Scope::Task(id) => TASKS
                .into_iter()
                .chain([TRANSLATION])
                .filter(|task| task.id == id)
                .map(Kind::Task)
                .collect(),
        };
        let rows = kinds
            .into_iter()
            .map(|kind| {
                let model = cx.new(|cx| SelectInput::new(window, cx));
                let effort = cx.new(|cx| SelectInput::new(window, cx));
                cx.subscribe(&model, move |card: &mut Self, _, Selected(value), cx| {
                    card.save(kind, model_edits(kind, value), cx);
                })
                .detach();
                cx.subscribe(&effort, move |card: &mut Self, _, Selected(value), cx| {
                    card.save(kind, effort_ops(value), cx);
                })
                .detach();
                for menu in [&model, &effort] {
                    menu.update(cx, |menu, _| menu.fill());
                }
                Row { kind, model, effort, saving: false, trouble: None, retry: cx.focus_handle().tab_stop(true) }
            })
            .collect();
        Self {
            rpc,
            scope,
            loaded: None,
            shown: false,
            loading: false,
            stale: None,
            load_failed: false,
            rows,
            retry: cx.focus_handle().tab_stop(true),
        }
    }

    /// Read the choices and the models again, once the card has been shown.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.load(true, cx);
    }

    /// Follow what the Host says has changed, so two open places stay alike.
    pub fn host_event(&mut self, name: &str, ns: Option<&str>, cx: &mut Context<Self>) {
        match name {
            "settings/document-updated" if ns.is_none_or(|ns| ns.starts_with(SHARED_NS)) => self.load(false, cx),
            "llm/adapters-updated" | "llm/models-updated" | "plugin-manager/changed" | "connection/reset" => {
                self.load(true, cx);
            }
            _ => {}
        }
    }

    fn load(&mut self, models: bool, cx: &mut Context<Self>) {
        if !self.shown {
            return;
        }
        if self.loading {
            self.stale = Some(models || self.stale == Some(true));
            return;
        }
        self.loading = true;
        let rpc = self.rpc.clone();
        let catalog = self.loaded.as_ref().filter(|_| !models).map(|loaded| loaded.catalog.clone());
        cx.spawn(async move |card, cx| {
            let loaded = load(&rpc, catalog).await;
            let _ = card.update(cx, |card, cx| {
                card.loading = false;
                card.load_failed = loaded.is_err();
                if let Ok(loaded) = loaded {
                    card.loaded = loaded;
                    card.drop_outdated_trouble();
                }
                if let Some(models) = card.stale.take() {
                    card.load(models, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A newer value answers a failed save.
    fn drop_outdated_trouble(&mut self) {
        let Some(loaded) = &self.loaded else { return };
        for row in &mut self.rows {
            let now = loaded.view(row.kind.ns()).and_then(|view| view["revision"].as_u64());
            if row.trouble.as_ref().is_some_and(|(_, failed)| now > *failed) {
                row.trouble = None;
            }
        }
    }

    fn save(&mut self, kind: Kind, ops: Value, cx: &mut Context<Self>) {
        let Some(view) = self.loaded.as_ref().and_then(|loaded| loaded.view(kind.ns())) else {
            return;
        };
        let revision = view["revision"].as_u64();
        let Some(row) = self.rows.iter_mut().find(|row| row.kind == kind) else {
            return;
        };
        if row.saving {
            return;
        }
        row.saving = true;
        row.trouble = None;
        let mut args = json!({ "ns": kind.ns(), "ops": ops });
        if let Some(revision) = revision {
            args["expectedRevision"] = json!(revision);
        }
        let answer = (self.rpc)("settings/mutate", args);
        cx.spawn(async move |card, cx| {
            let answer = answer.await;
            let _ = card.update(cx, |card, cx| {
                let Some(row) = card.rows.iter_mut().find(|row| row.kind == kind) else {
                    return;
                };
                row.saving = false;
                match answer {
                    Ok(saved) => {
                        let view = card.loaded.as_mut().and_then(|loaded| {
                            loaded.views.iter_mut().find(|view| view["ns"] == kind.ns())
                        });
                        if let Some(view) = view {
                            view["value"] = saved["value"].clone();
                            view["revision"] = saved["revision"].clone();
                        }
                        // A read under way may hold the value from before.
                        if card.loading {
                            card.stale.get_or_insert(false);
                        }
                    }
                    Err(failure) => row.trouble = Some((trouble(failure), revision)),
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

/// `None` when the Host has none of the settings. `catalog` is kept when given.
async fn load(rpc: &HostRpc, catalog: Option<Value>) -> Result<Option<Loaded>, HostRpcFailure> {
    let settings = rpc("settings/describe", json!({})).await?;
    let views: Vec<Value> = entries(&settings["namespaces"])
        .filter(|view| view["ns"].as_str().is_some_and(|ns| ns.starts_with(SHARED_NS)))
        .cloned()
        .collect();
    if views.is_empty() {
        return Ok(None);
    }
    let catalog = match catalog {
        Some(catalog) => catalog,
        None => rpc("session/modelCatalog", json!({})).await?,
    };
    Ok(Some(Loaded { catalog, views }))
}

/// The level menu of a row, and whether it is switched off: with the primary
/// model and no saved level, or with a model that has none.
fn level_menu(
    chosen: &str,
    levels: Option<(String, Vec<(String, String)>)>,
    texts: &Texts,
) -> (String, Vec<(String, String)>, bool) {
    match levels {
        Some((value, options)) if chosen != PRIMARY || !value.is_empty() => (value, options, false),
        _ => (String::new(), vec![(String::new(), texts.default.to_owned())], true),
    }
}

/// Whether the Models page lists this task: its plugin is on.
fn listed(catalog: &Value, task: Task) -> bool {
    match catalog["auxiliaryTasks"].as_array() {
        Some(tasks) => tasks.iter().any(|id| id == task.id),
        None => task == TITLES,
    }
}

/// Choosing another model also drops the effort of the one before.
fn model_ops(value: &str) -> Value {
    let model = serde_json::from_str::<(String, String)>(value).map_or_else(
        |_| json!(value),
        |(provider, model)| json!({ "provider": provider, "model": model }),
    );
    json!([
        { "op": "set", "path": ["model"], "value": model },
        { "op": "unset", "path": ["reasoningEffort"] },
    ])
}

/// The shared default has no primary model to name: it is unset instead.
fn model_edits(kind: Kind, value: &str) -> Value {
    if kind == Kind::Shared && value == PRIMARY {
        json!([{ "op": "unset", "path": ["model"] }, { "op": "unset", "path": ["reasoningEffort"] }])
    } else {
        model_ops(value)
    }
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

fn named(value: &Value) -> Option<(&str, &str)> {
    value["provider"].as_str().zip(value["model"].as_str())
}

/// What the row's menu shows for the saved value.
fn chosen_value(kind: Kind, saved: &Value, shared: &Value) -> String {
    if let Some((provider, model)) = named(&saved["model"]) {
        return option_value(provider, model);
    }
    if let Some(choice) = saved["model"].as_str() {
        return choice.to_owned();
    }
    match kind {
        Kind::Task(task) if task.follows_shared && (task == TRANSLATION || !shared["model"].is_null()) => {
            AUXILIARY.to_owned()
        }
        _ => PRIMARY.to_owned(),
    }
}

/// The chosen value and the model menu.
fn model_menu(
    catalog: &Value,
    kind: Kind,
    saved: &Value,
    shared: &Value,
    texts: &Texts,
) -> (String, Vec<(String, String)>) {
    let own = |value: &str, label: &str| (value.to_owned(), label.to_owned());
    let mut options = match kind {
        Kind::Shared => vec![own(PRIMARY, texts.primary), own(AUTOMATIC, texts.automatic)],
        Kind::Task(_) => vec![own(AUXILIARY, texts.auxiliary), own(PRIMARY, texts.primary)],
    };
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
    let value = chosen_value(kind, saved, shared);
    if let Some((provider, model)) = named(&saved["model"])
        && !options.iter().any(|(known, _)| *known == value)
    {
        options.push((
            value.clone(),
            format!("{} · {provider}/{model}", texts.unavailable),
        ));
    }
    (value, options)
}

/// The model Automatic would take now, going by the lists already read.
fn automatic(catalog: &Value) -> Option<(&str, &str)> {
    for (provider, model) in CANDIDATES {
        if entries(&catalog["failures"]).any(|failure| failure["id"] == provider) {
            return None;
        }
        let listed = entries(&catalog["groups"])
            .filter(|group| group["id"] == provider)
            .flat_map(|group| entries(&group["models"]))
            .any(|entry| entry["id"] == model);
        if listed {
            return Some((provider, model));
        }
    }
    named(&catalog["default"])
}

/// The model a menu value stands for. Outside a chat the default model stands
/// for the primary one.
fn preview<'a>(catalog: &'a Value, value: &str, saved: &'a Value, shared: &'a Value) -> Option<(&'a str, &'a str)> {
    match value {
        PRIMARY => named(&catalog["default"]),
        AUTOMATIC => automatic(catalog),
        AUXILIARY if shared["model"] == AUTOMATIC => automatic(catalog),
        AUXILIARY => named(&shared["model"]).or_else(|| named(&catalog["default"])),
        _ => named(&saved["model"]),
    }
}

/// The chosen value and the effort menu; `None` when there is nothing to choose.
fn effort_menu(
    catalog: &Value,
    kind: Kind,
    saved: &Value,
    shared: &Value,
    texts: &Texts,
) -> Option<(String, Vec<(String, String)>)> {
    let model = chosen_value(kind, saved, shared);
    // An unset shared default changes nothing, its effort included.
    if kind == Kind::Shared && model == PRIMARY {
        return None;
    }
    let automatic_shared = json!({ "model": AUTOMATIC });
    let shared = match kind {
        Kind::Task(TRANSLATION) if shared["model"].is_null() => &automatic_shared,
        _ => shared,
    };
    let efforts = preview(catalog, &model, saved, shared)
        .and_then(|(provider, model)| {
            entries(&catalog["groups"])
                .filter(|group| group["id"] == provider)
                .flat_map(|group| entries(&group["models"]))
                .find(|entry| entry["id"] == model)
        })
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
    let value = saved["reasoningEffort"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    if labelled.is_empty() && value.is_empty() {
        return None;
    }
    let level = |name: &str| texts.default_of.replace("{mode}", name);
    let default = match kind {
        // These take the lowest level unless the person names one.
        Kind::Task(task) if !task.inherits_effort => labelled.first().map(|(_, name)| level(name)),
        Kind::Task(_) if model == AUXILIARY => shared["reasoningEffort"].as_str().map(|inherited| {
            labelled.iter().find(|(id, _)| id == inherited).map_or_else(
                || format!("{} · {inherited}", texts.unavailable),
                |(_, name)| level(name),
            )
        }),
        _ => None,
    };
    let mut options = vec![(String::new(), default.unwrap_or_else(|| texts.default.to_owned()))];
    options.extend(labelled);
    if !options.iter().any(|(known, _)| *known == value) {
        options.push((value.clone(), format!("{} · {value}", texts.unavailable)));
    }
    Some((value, options))
}

fn task_label(kind: Kind, texts: &Texts) -> &'static str {
    match kind {
        Kind::Shared => texts.shared,
        Kind::Task(TITLES) => texts.titles,
        Kind::Task(TRANSLATION) => texts.translation,
        Kind::Task(task) if task.follows_shared => texts.timeline,
        Kind::Task(_) => texts.review,
    }
}

/// What the person should know about where a task's request goes.
fn notice(task: Task, texts: &Texts) -> &'static str {
    match task {
        TITLES => texts.privacy,
        task if task.follows_shared => texts.history,
        _ => texts.full_access,
    }
}

fn muted(text: impl Into<gpui::SharedString>, cx: &App) -> gpui::Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(text.into())
}

fn retry_button(
    id: String,
    focus: &FocusHandle,
    label: &'static str,
    cx: &App,
    fire: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Div {
    let p = cx.theme().palette;
    let button = control(id, focus, false, cx, fire)
        .h(px(32.))
        .px(px(12.))
        .rounded(px(radius::MD))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l3)
        .text_size(px(14.))
        .child(label);
    div().flex().child(button)
}

impl Render for AuxiliaryModelCard {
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
        let page = self.scope == Scope::Page;
        let mut card = div().flex().flex_col().gap(px(10.));
        if self.loaded.is_none() && !self.load_failed {
            return card;
        }
        // A plugin page has no card while nothing serves its task's row.
        if let (Scope::Task(_), Some(loaded)) = (self.scope, &self.loaded)
            && self.rows.iter().all(|row| loaded.view(row.kind.ns()).is_none())
        {
            return card;
        }
        let (title, hint) = if page { (texts.heading, texts.hint) } else { (texts.models, texts.task_hint) };
        // The Models page sets its rows a step larger than a plugin's page.
        let size = px(if page { 14. } else { 13. });
        card = card
            .when(page, |card| card.mt(px(24.)))
            .border(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l4)
            .bg(p.alias_bg_layer_2)
            .rounded(px(radius::XL))
            .py(px(12.))
            .px(px(14.))
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(size)
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(title),
                    )
                    .child(muted(hint, cx)),
            );
        if let Some(loaded) = &self.loaded {
            let shared = loaded.shared();
            for row in &self.rows {
                let Some(view) = loaded.view(row.kind.ns()) else { continue };
                if let Kind::Task(task) = row.kind
                    && page
                    && !listed(&loaded.catalog, task)
                {
                    continue;
                }
                let saved = &view["value"];
                // After a failed save the value on screen may be out of date.
                let disabled = row.saving
                    || matches!(row.trouble, Some((Trouble::Conflict | Trouble::Unconfirmed, _)));
                let (value, options) = model_menu(&loaded.catalog, row.kind, saved, shared, texts);
                let chosen = value.clone();
                row.model.update(cx, |select, cx| {
                    select.configure(value, options, disabled, cx)
                });
                let name = task_label(row.kind, texts);
                let effort = effort_menu(&loaded.catalog, row.kind, saved, shared, texts);
                let (value, options, off) = level_menu(&chosen, effort, texts);
                row.effort.update(cx, |select, cx| {
                    select.configure(value, options, disabled || off, cx)
                });
                let line = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .text_size(size)
                    .line_height(px(20.))
                    .child(div().flex_1().min_w(px(120.)).child(task_label(row.kind, texts)))
                    .child({
                        let mut model = div().flex_1().min_w(px(160.)).child(row.model.clone());
                        model.style().flex_grow = Some(1.55);
                        model
                    })
                    .child(div().w(px(136.)).flex_none().child(row.effort.clone()));
                let mut block = div().flex().flex_col().gap(px(10.)).child(line);
                if row.kind == Kind::Shared && chosen == AUTOMATIC {
                    block = block.child(muted(texts.automatic_hint, cx));
                }
                if let Kind::Task(task) = row.kind
                    && task != TRANSLATION
                    && (!page || chosen != PRIMARY)
                {
                    block = block.child(muted(notice(task, texts), cx));
                }
                if row.saving {
                    block = block.child(muted(texts.applying, cx));
                }
                if let Some((trouble, _)) = &row.trouble {
                    let message = match trouble {
                        Trouble::Conflict => texts.conflict.to_owned(),
                        Trouble::Unconfirmed => texts.unconfirmed.to_owned(),
                        Trouble::Refused(message) => message.clone(),
                    };
                    let weak = cx.weak_entity();
                    let kind = row.kind;
                    let id = format!("auxiliary-retry-{}", kind.ns());
                    block = block
                        .child(error(message, cx))
                        .child(retry_button(id, &row.retry, texts.retry, cx, move |_, cx| {
                            let _ = weak.update(cx, |card, cx| {
                                if let Some(row) = card.rows.iter_mut().find(|row| row.kind == kind) {
                                    row.trouble = None;
                                }
                                card.refresh(cx);
                                cx.notify();
                            });
                        }));
                }
                card = card.child(block);
            }
            let failed: Vec<&str> = entries(&loaded.catalog["failures"])
                .filter_map(|failure| failure["name"].as_str().or_else(|| failure["id"].as_str()))
                .collect();
            if !failed.is_empty() {
                card = card.child(error(format!("{} · {}", texts.partial, failed.join(", ")), cx));
            }
        }
        if self.load_failed {
            let weak = cx.weak_entity();
            card = card.child(error(texts.load_failed.to_owned(), cx)).child(retry_button(
                "auxiliary-reload".to_owned(),
                &self.retry,
                texts.retry,
                cx,
                move |_, cx| {
                    let _ = weak.update(cx, |card, cx| {
                        card.load_failed = false;
                        card.refresh(cx);
                        cx.notify();
                    });
                },
            ));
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

    const TITLE_ROW: Kind = Kind::Task(TITLES);

    #[test]
    fn the_menu_starts_with_the_primary_model_and_keeps_a_gone_choice_visible() {
        let texts = texts::texts(Locale::En);
        let (value, options) = model_menu(&catalog(), TITLE_ROW, &json!({}), &Value::Null, texts);
        assert_eq!(value, PRIMARY);
        let labels = options
            .iter()
            .map(|(_, label)| label.as_str())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["Use auxiliary model", "Use primary model", "Small · Example"]);
        assert!(effort_menu(&catalog(), TITLE_ROW, &json!({}), &Value::Null, texts).is_none());

        let gone = json!({ "model": { "provider": "removed", "model": "m" } });
        let (value, options) = model_menu(&catalog(), TITLE_ROW, &gone, &Value::Null, texts);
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
        let texts = texts::texts(Locale::En);
        let (value, options) = effort_menu(&catalog(), TITLE_ROW, &saved, &Value::Null, texts).unwrap();
        assert_eq!(value, "high");
        assert_eq!(options[0], (String::new(), "Default (Off)".to_owned()));
    }

    const TIMELINE_ROW: Kind = Kind::Task(TASKS[1]);
    const REVIEW_ROW: Kind = Kind::Task(TASKS[2]);

    #[test]
    fn a_row_without_a_choice_says_which_model_it_uses() {
        let unset = json!({});
        let shared = json!({ "model": "automatic" });
        for (kind, before, after) in [
            (TITLE_ROW, PRIMARY, AUXILIARY),
            (TIMELINE_ROW, PRIMARY, AUXILIARY),
            (REVIEW_ROW, PRIMARY, PRIMARY),
        ] {
            assert_eq!(chosen_value(kind, &unset, &unset), before);
            assert_eq!(chosen_value(kind, &unset, &shared), after);
        }
        assert_eq!(chosen_value(Kind::Shared, &unset, &unset), PRIMARY);
        // Both places work out a row from the same saved values.
        let saved = json!({ "model": { "provider": "example", "model": "small" } });
        assert_eq!(chosen_value(REVIEW_ROW, &saved, &unset), option_value("example", "small"));
    }

    #[test]
    fn the_shared_row_offers_automatic_and_unsets_for_the_primary_model() {
        let texts = texts::texts(Locale::En);
        let (value, options) = model_menu(&catalog(), Kind::Shared, &json!({}), &json!({}), texts);
        assert_eq!(value, PRIMARY);
        assert_eq!(options[1], (AUTOMATIC.to_owned(), "Automatic".to_owned()));
        assert_eq!(model_edits(Kind::Shared, PRIMARY)[0], json!({ "op": "unset", "path": ["model"] }));
        assert_eq!(model_edits(Kind::Shared, AUTOMATIC)[0]["value"], AUTOMATIC);
        assert_eq!(model_edits(REVIEW_ROW, PRIMARY)[0]["value"], PRIMARY);
    }

    #[test]
    fn the_level_menu_is_off_while_the_primary_model_is_chosen() {
        let texts = texts::texts(Locale::En);
        let saved = json!({ "model": "primary" });
        let levels = effort_menu(&catalog(), TITLE_ROW, &saved, &Value::Null, texts);
        let (value, options, off) = level_menu(PRIMARY, levels, texts);
        assert!(off && value.is_empty());
        assert_eq!(options, [(String::new(), "Default".to_owned())]);

        // A level saved with the primary model can still be taken back.
        let kept = Some(("high".to_owned(), vec![("high".to_owned(), "High".to_owned())]));
        assert!(!level_menu(PRIMARY, kept, texts).2);
    }

    #[test]
    fn a_task_that_inherits_names_the_shared_level() {
        let texts = texts::texts(Locale::En);
        let shared = json!({ "model": { "provider": "example", "model": "small" }, "reasoningEffort": "high" });
        let (_, options) = effort_menu(&catalog(), TIMELINE_ROW, &json!({}), &shared, texts).unwrap();
        assert_eq!(options[0].1, "Default (High)");
        let (_, options) = effort_menu(&catalog(), TITLE_ROW, &json!({}), &shared, texts).unwrap();
        assert_eq!(options[0].1, "Default (Off)", "titles take the lowest level");
    }

    #[test]
    fn translation_without_a_choice_uses_the_shared_model() {
        let texts = texts::texts(Locale::En);
        let row = Kind::Task(TRANSLATION);
        let (value, options) = model_menu(&catalog(), row, &json!({}), &Value::Null, texts);
        assert_eq!(value, AUXILIARY);
        assert_eq!(options[0].1, "Use auxiliary model");
        assert_eq!(task_label(row, texts), "Translation");
        let saved = json!({ "model": { "provider": "example", "model": "small" } });
        let (_, options) = effort_menu(&catalog(), row, &saved, &Value::Null, texts).unwrap();
        assert_eq!(options[0].1, "Default (Off)", "translations take the lowest level");
        assert!(listed(&json!({ "auxiliaryTasks": ["translation"] }), TRANSLATION));
        assert!(!listed(&json!({}), TRANSLATION));
    }

    #[test]
    fn the_models_page_lists_the_tasks_whose_plugin_is_on() {
        let catalog = json!({ "auxiliaryTasks": ["session-title", "auto-review"] });
        assert_eq!(TASKS.map(|task| listed(&catalog, task)), [true, false, true]);
    }
}
