//! One settings controller shared with the native inventory details page.
//! client-section.jsx, client-account.jsx, client-pages.jsx:118–127, settings-contract.js:8–80.
use super::{
    super::{Hero, plugin_document::PluginDocument, settings::Section, transport},
    t,
};
use dsh_client_ui_primitives::units::u146c::{TextInput, text_input::TextInputEvent};
use dsh_ui_prelude::{
    Catalog,
    composer::{ComposerInput, ComposerInputEvent, Draft},
};
use gpui::{App, Context, Entity, SharedString, Window, prelude::*, px};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock},
    time::Duration,
};
pub(crate) fn title(cx: &App) -> String {
    t(cx, "title").into()
}
pub(crate) fn icon() -> impl IntoElement {
    static IMAGE: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
        Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Webp,
            include_bytes!("icon-subscription.webp").to_vec(),
        ))
    });
    gpui::img(IMAGE.clone()).size(px(22.)).flex_none()
}
fn markdown(lang: &str) -> &'static str {
    match lang {
        "zh" => include_str!("detail/DETAIL.zh.md"),
        "de" => include_str!("detail/DETAIL.de.md"),
        "es" => include_str!("detail/DETAIL.es.md"),
        "fr" => include_str!("detail/DETAIL.fr.md"),
        "ja" => include_str!("detail/DETAIL.ja.md"),
        "pt" => include_str!("detail/DETAIL.pt.md"),
        "ru" => include_str!("detail/DETAIL.ru.md"),
        _ => include_str!("detail/DETAIL.md"),
    }
}
const ACCOUNTS: &str = "codexSubscription/usage.accounts";
pub(super) const READERS: &str = "codexSubscription/fetch.sources";
pub(super) const REPORT: &str = "codexSubscription/diagnostics";
const STORAGE: &str = "codexSubscription/storage.status";
const CLEAR_STORAGE: &str = "codexSubscription/storage.clear-forecast";
pub(super) const STATUS: &str = "codexSubscription/status";
/// How long the account status may take (account-status-controller.js).
const STATUS_LIMIT: Duration = Duration::from_secs(10);
/// How often the accounts are checked while their card shows.
const ROWS_EVERY: Duration = Duration::from_secs(60);
pub(super) const START: &str = "codexSubscription/login.start";
const POLL: &str = "codexSubscription/login.status";
pub(super) const CANCEL: &str = "codexSubscription/login.cancel";
pub(super) const SUBMIT: &str = "codexSubscription/login.submit";
pub(super) const SWITCH: &str = "codexSubscription/account.select";
pub(super) const REMOVE: &str = "codexSubscription/account.remove";
pub(super) const OUT: &str = "codexSubscription/logout";
pub(super) const PREF: &str = "codexSubscription/preferences.status";
pub(super) const SAVE: &str = "codexSubscription/preferences.update";
pub(super) const MODELS: &str = "codexSubscription/preferences.models";
pub(super) const RESET_MODEL: &str = "codexSubscription/default-model.reset";
pub(super) const MODEL: &str = "codexSubscription/default-model.select";
const CURRENT: &str = "codexSubscription/default-model.status";
/// The saved values of a preference, with the copy key of each.
pub(super) fn options(field: &str) -> &'static [(&'static str, &'static str)] {
    FIELDS
        .iter()
        .find(|(name, ..)| *name == field)
        .map_or(&[], |(.., options)| *options)
}
pub(super) const FIELDS: &[(&str, &str, &[(&str, &str)])] = &[
    (
        "contextMode",
        "contextTitle",
        &[
            ("standard", "contextStandard"),
            ("extended", "contextExtended"),
            ("custom", "contextCustom"),
        ],
    ),
    (
        "searchMode",
        "searchMode",
        &[
            ("live", "searchMode_live"),
            ("cached", "searchMode_cached"),
            ("disabled", "searchMode_disabled"),
        ],
    ),
    (
        "connectors",
        "connectors",
        &[
            ("off", "connectors_off"),
            ("read", "connectors_read"),
            ("ask", "connectors_ask"),
            ("write", "connectors_write"),
        ],
    ),
    (
        "defaultReasoningEffort",
        "defaultReasoningEffort",
        &[
            ("auto", "defaultReasoningEffort_auto"),
            ("off", "defaultReasoningEffort_off"),
            ("minimal", "defaultReasoningEffort_minimal"),
            ("low", "defaultReasoningEffort_low"),
            ("medium", "defaultReasoningEffort_medium"),
            ("high", "defaultReasoningEffort_high"),
            ("xhigh", "defaultReasoningEffort_xhigh"),
            ("max", "defaultReasoningEffort_max"),
            ("ultra", "defaultReasoningEffort_ultra"),
        ],
    ),
    (
        "speedMode",
        "speedTitle",
        &[
            ("standard", "speedStandard"),
            ("fast", "speedFast"),
            ("ultrafast", "speedUltrafast"),
        ],
    ),
    (
        "speedShortcut",
        "speedShortcutTitle",
        &[
            ("off", "speedShortcut_off"),
            ("icon", "speedShortcut_icon"),
            ("hover", "speedShortcut_hover"),
            ("label", "speedShortcut_label"),
        ],
    ),
    (
        "outputVerbosity",
        "verbosityTitle",
        &[
            ("default", "verbosityDefault"),
            ("low", "verbosityLow"),
            ("medium", "verbosityMedium"),
            ("high", "verbosityHigh"),
        ],
    ),
    (
        "reasoningSummary",
        "reasoningSummary",
        &[
            ("auto", "reasoningSummary_auto"),
            ("concise", "reasoningSummary_concise"),
            ("detailed", "reasoningSummary_detailed"),
            ("none", "reasoningSummary_none"),
        ],
    ),
    (
        "retryPolicy",
        "retryPolicy",
        &[
            ("default", "retryPolicy_default"),
            ("off", "retryPolicy_off"),
            ("10", "retryPolicy_10"),
            ("20", "retryPolicy_20"),
            ("unlimited", "retryPolicy_unlimited"),
        ],
    ),
    (
        "connectionMode",
        "connectionTitle",
        &[
            ("sse", "connection_sse"),
            ("websocket", "connection_websocket"),
        ],
    ),
    (
        "subagentBackend",
        "subagentBackendTitle",
        &[
            ("dsh", "subagentBackend_dsh"),
            ("codex", "subagentBackend_codex"),
        ],
    ),
    (
        "reviewModel",
        "reviewModelTitle",
        &[
            ("session", "reviewModel_session"),
            ("official", "reviewModel_official"),
        ],
    ),
    (
        "streamIdleTimeoutMinutes",
        "streamIdleTimeoutTitle",
        &[
            ("2", "streamIdleTimeout_2"),
            ("5", "streamIdleTimeout_5"),
            ("10", "streamIdleTimeout_10"),
            ("20", "streamIdleTimeout_20"),
            ("30", "streamIdleTimeout_30"),
        ],
    ),
    (
        "inputImageDetail",
        "inputImageDetail",
        &[
            ("low", "inputImageDetail_low"),
            ("high", "inputImageDetail_high"),
            ("original", "inputImageDetail_original"),
            ("auto", "inputImageDetail_auto"),
        ],
    ),
    (
        "quickQuotaMode",
        "quickQuotaSetting",
        &[
            ("off", "quickQuotaOff"),
            ("percent", "quickQuotaPercent"),
            ("bar", "quickQuotaBar"),
            ("forecast", "quickQuotaForecast"),
        ],
    ),
    (
        "quotaAlerts",
        "quotaAlerts",
        &[
            ("off", "quotaAlerts_off"),
            ("important", "quotaAlerts_important"),
            ("early", "quotaAlerts_early"),
            ("custom", "quotaAlerts_custom"),
        ],
    ),
];
pub(super) struct BudgetRow {
    pub key: String,
    pub label: String,
    pub maximum: u64,
    /// What applies until the user enters a size; a fixed model has no field.
    standard: u64,
    pub fixed: bool,
}
impl BudgetRow {
    pub fn minimum(&self) -> u64 {
        self.maximum.min(128_000)
    }
}
/// A text field and the saved value it last showed. Typed text stays until that
/// value changes (context-draft-state.js).
pub(super) struct Field {
    pub input: Entity<TextInput>,
    shown: String,
    pub invalid: bool,
}
/// The field of one model's context size.
pub(super) fn budget_field(key: &str) -> String {
    format!("context:{key}")
}
pub(super) const THRESHOLDS: [&str; 2] = ["quotaShortThreshold", "quotaLongThreshold"];
/// Independent strands of work with at most one request each: a slow model list
/// never holds up a setting, nor a setting a sign-in.
#[derive(Clone, Copy)]
enum Lane {
    Account,
    Login,
    Settings,
    Default,
    Models,
    Report,
}
fn lane(method: &str) -> usize {
    (match method {
        START | POLL | CANCEL | SUBMIT => Lane::Login,
        PREF => Lane::Settings,
        CURRENT | MODEL | RESET_MODEL => Lane::Default,
        MODELS => Lane::Models,
        REPORT => Lane::Report,
        _ => Lane::Account,
    }) as usize
}
/// The request under way, empty for none, and the number of the last one.
#[derive(Clone, Copy, Default)]
struct Strand {
    method: &'static str,
    run: u64,
}
/// Puts the fields of `patch` over `value`.
fn overlay(value: &mut Value, patch: &Value) {
    if value.is_null() {
        *value = json!({});
    }
    if let (Some(value), Some(patch)) = (value.as_object_mut(), patch.as_object()) {
        value.extend(patch.clone());
    }
}
#[derive(Default)]
pub(crate) struct State {
    pub(super) status: Value,
    pub(super) login: Value,
    /// The preferences to show: the saved ones, with changes on their way.
    pub(super) prefs: Value,
    /// The preferences as the host last reported them.
    saved: Value,
    /// Changes made while another save is running; they go out after it.
    unsent: Value,
    saving: bool,
    /// A change the host did not take, for another try.
    pub(super) refused: Value,
    /// Whether the preferences could not be read.
    pub(super) unloaded: bool,
    /// The last model catalog the host reported, and why a newer one is missing.
    pub(super) catalog: Value,
    pub(super) catalog_failed: bool,
    pub(super) budgets: Vec<BudgetRow>,
    pub(super) models: Vec<(String, String)>,
    pub(super) reset_available: bool,
    /// Provider and model a new chat starts with; empty until read.
    pub(super) provider: String,
    pub(super) current: String,
    strands: [Strand; 6],
    /// The quota and accounts are read once account and settings are known.
    unsettled: bool,
    /// A sign-in finished, so even the same account may have new rights.
    renewed: bool,
    pub(super) confirm: String,
    pub(super) error: String,
    /// The open dropdown.
    pub(super) expanded: String,
    /// The open collapsibles.
    pub(super) open: HashSet<&'static str>,
    /// The chosen page; empty until one is picked.
    pub(super) tab: &'static str,
    /// How far the strip of pages is scrolled where it is wider than the window.
    pub(super) tabs_scroll: gpui::ScrollHandle,
    /// Whether account emails are shown in full.
    pub(super) email: bool,
    /// Whether the sign-in choice for another account is open.
    pub(super) adding: bool,
    pub(super) manual: Option<Entity<TextInput>>,
    /// Fields that save by themselves, by preference name or [`budget_field`].
    pub(super) fields: HashMap<String, Field>,
    /// The custom instructions and the saved text they last showed.
    pub(super) instructions: Option<(Entity<ComposerInput>, String)>,
    /// The sign-in and quota of every account, as last read.
    pub(super) account_rows: Value,
    pub(super) rows_busy: bool,
    /// The running account check; a newer one replaces it.
    rows_poll: u64,
    /// The account being signed in again, while that is under way.
    pub(super) renew: Value,
    /// Why the account status could not be read.
    pub(super) unreadable: Option<String>,
    /// What the forecast keeps on disk: `bytes` and `limit`.
    pub(super) storage: Value,
    pub(super) storage_busy: bool,
    pub(super) storage_failed: bool,
    /// Page-reading sources and the order in effect; null until first read.
    pub(super) readers: Value,
    /// DSH's registered search sources; null until they are read.
    pub(super) searchers: Value,
    /// Models that can suggest the next message, by name; empty until read.
    pub(super) predictors: String,
    pub(super) report: Option<SharedString>,
    pub(super) doc: Option<PluginDocument>,
    pub(super) subtasks: super::subtasks::Subtasks,
    pub(super) remote: super::remote::Remote,
    pub(super) voice: super::voice::Voice,
}
pub(super) async fn rpc(method: &'static str, payload: Value) -> Result<Value, String> {
    let mut raw = transport::unary::<Value>(method, json!({"payload":payload}))
        .await
        .map_err(|_| String::new())?;
    if raw["ok"] == true {
        Ok(raw["value"].take())
    } else {
        Err(raw["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string())
    }
}
/// Like [`rpc`], with the code of a failure.
pub(super) async fn call(method: &'static str, payload: Value) -> Result<Value, String> {
    let sent = transport::unary::<Value>(method, json!({"payload":payload})).await;
    let mut raw = sent.map_err(|_| String::new())?;
    if raw["ok"] == true {
        return Ok(raw["value"].take());
    }
    Err(raw["error"]["code"].as_str().unwrap_or_default().to_owned())
}
impl State {
    /// Whether `method` is under way.
    pub(super) fn running(&self, method: &str) -> bool {
        self.strands[lane(method)].method == method
    }
    /// Whether an account is being read or changed.
    pub(super) fn account_busy(&self) -> bool {
        !self.strands[Lane::Account as usize].method.is_empty()
    }
    /// The saved context size of a model, or its standard one.
    fn budget(&self, row: &BudgetRow) -> u64 {
        self.prefs["customContextModels"][&row.key]
            .as_u64()
            .unwrap_or(row.standard)
            .clamp(row.minimum(), row.maximum)
    }
}
impl Hero {
    /// Whether the subscription's pages are on screen.
    pub(super) fn subscription_visible(&self) -> bool {
        self.settings.open && self.settings.section == Section::Subscription
    }
    /// Checks every account, and again each minute while the card shows
    /// (client-account-quota.jsx useAccountQuotas).
    pub(super) fn read_account_rows(
        &mut self,
        force: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let s = &mut self.subscription;
        if s.status["authenticated"] != true || s.rows_busy && !force {
            return;
        }
        s.rows_busy = true;
        s.rows_poll += 1;
        let poll = s.rows_poll;
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = rpc(ACCOUNTS, json!({"force":force})).await;
            let current = this.update(cx, |h, cx| {
                let s = &mut h.subscription;
                if s.rows_poll != poll {
                    return false;
                }
                s.rows_busy = false;
                // After a failed check the accounts are unverified, not as before.
                s.account_rows = result.unwrap_or_default();
                cx.notify();
                true
            });
            if !current.unwrap_or(false) {
                return;
            }
            cx.background_executor().timer(ROWS_EVERY).await;
            let _ = this.update_in(cx, |h, w, cx| {
                if h.subscription.rows_poll == poll && h.subscription_visible() {
                    h.read_account_rows(false, w, cx);
                }
            });
        })
        .detach();
    }
    /// Reads, or empties, what the forecast keeps on disk (client-storage.jsx).
    pub(super) fn read_storage(&mut self, clear: bool, w: &Window, cx: &mut Context<Self>) {
        let s = &mut self.subscription;
        if s.storage_busy {
            return;
        }
        s.storage_busy = true;
        s.storage_failed = false;
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let method = if clear { CLEAR_STORAGE } else { STORAGE };
            let result = rpc(method, json!({})).await;
            let _ = this.update_in(cx, |h, w, cx| {
                let s = &mut h.subscription;
                s.storage_busy = false;
                match result {
                    Ok(value) => {
                        s.storage = value;
                        s.confirm.clear();
                        if clear {
                            h.read_quota(false, w, cx);
                        }
                    }
                    Err(_) => s.storage_failed = true,
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(crate) fn visit_subscription(
        &mut self,
        detail: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.section = Section::Subscription;
        let s = &mut self.subscription;
        s.doc = detail
            .then(|| PluginDocument::embedded(markdown(cx.global::<Catalog>().locale().code())));
        s.confirm.clear();
        s.expanded.clear();
        if s.manual.is_none() {
            let manual = cx.new(|cx| TextInput::new("", 13., w, cx));
            // Submit is offered as soon as something has been typed.
            cx.observe(&manual, |_, _, cx| cx.notify()).detach();
            s.manual = Some(manual);
        }
        s.error.clear();
        for method in [STATUS, PREF, CURRENT] {
            self.subscription_request(method, json!({}), w, cx);
        }
        // The saved list shows while the online one loads.
        self.subscription_request(MODELS, json!({"cached":true}), w, cx);
        self.load_subtasks(w, cx);
        self.load_phones(w, cx);
        self.load_voices(w, cx);
        cx.notify();
    }
    /// Shows the saved values in fields whose saved value changed.
    fn sync_fields(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let s = &mut self.subscription;
        if s.prefs.is_null() {
            return;
        }
        let domains = s.prefs["searchDomains"].as_array();
        let domains: Vec<_> = domains.into_iter().flatten().filter_map(Value::as_str).collect();
        let mut values = vec![("searchDomains".to_owned(), domains.join(", "))];
        values.extend(THRESHOLDS.map(|field| {
            (field.to_owned(), s.prefs[field].as_u64().unwrap_or(20).to_string())
        }));
        let budgets = s.budgets.iter().filter(|row| !row.fixed);
        values.extend(budgets.map(|row| (budget_field(&row.key), s.budget(row).to_string())));
        for (key, value) in values {
            let field = s.fields.entry(key.clone()).or_insert_with(|| {
                let input = cx.new(|cx| TextInput::new("", 13., w, cx));
                if key == "searchDomains" {
                    input.update(cx, |input, cx| {
                        input.configure("example.com, example.org".into(), false, cx);
                    });
                }
                cx.subscribe_in(&input, w, move |h, _, event, w, cx| {
                    if matches!(event, TextInputEvent::Enter | TextInputEvent::Blur) {
                        h.commit_field(&key, w, cx);
                    }
                })
                .detach();
                Field {
                    input,
                    shown: String::new(),
                    invalid: false,
                }
            });
            if field.shown != value {
                field.input.update(cx, |input, cx| input.set_value(&value, cx));
                field.shown = value;
                field.invalid = false;
            }
        }
        let text = s.prefs["customInstructions"].as_str().unwrap_or_default();
        let (input, shown) = s.instructions.get_or_insert_with(|| {
            let input = cx.new(|cx| {
                let mut input = ComposerInput::new(Draft::new(""), "", cx);
                input.inherit_text_size();
                input.set_can_submit(|_| true);
                input
            });
            cx.subscribe(&input, |_, input, event, cx| {
                // Enter starts a line here; the button saves.
                if matches!(event, ComposerInputEvent::Submit { .. }) {
                    input.update(cx, |input, cx| input.insert_text("\n", cx));
                }
                cx.notify();
            })
            .detach();
            (input, String::new())
        });
        if shown != text {
            input.update(cx, |input, cx| input.set_draft(Draft::new(text), cx));
            *shown = text.into();
        }
    }
    /// Saves a field when the user is done with it. A size moves into its range
    /// and text that is no number goes back to the saved one; the other fields
    /// keep the text and say what is wrong.
    fn commit_field(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let s = &mut self.subscription;
        let Some(field) = s.fields.get(key) else {
            return;
        };
        let text = field.input.read(cx).value().trim().to_owned();
        let mut invalid = false;
        let mut patch = None;
        if key == "searchDomains" {
            let names: Vec<_> = text
                .split(|c: char| c.is_whitespace() || matches!(c, ',' | '，'))
                .filter(|name| !name.is_empty())
                .collect();
            if json!(names) != s.prefs[key] {
                patch = Some(json!({(key):names}));
            }
        } else if let Some(row) = key
            .strip_prefix("context:")
            .and_then(|key| s.budgets.iter().find(|row| row.key == key))
        {
            let saved = s.budget(row);
            let size = text.parse::<u64>().map_or(saved, |n| n.clamp(row.minimum(), row.maximum));
            field.input.update(cx, |input, cx| input.set_value(&size.to_string(), cx));
            if size != saved {
                let mut sizes = s.prefs["customContextModels"].clone();
                overlay(&mut sizes, &json!({(row.key.as_str()):size}));
                patch = Some(json!({"customContextModels":sizes}));
            }
        } else {
            match text.parse::<u64>().ok().filter(|n| (1..=100).contains(n)) {
                Some(n) if s.prefs[key] != n => patch = Some(json!({(key):n})),
                Some(_) => {}
                None => invalid = true,
            }
        }
        if let Some(field) = s.fields.get_mut(key) {
            field.invalid = invalid;
        }
        if let Some(patch) = patch {
            self.save_subscription(json!({"patch":patch}), w, cx);
        }
        cx.notify();
    }
    /// Reads the quota and the accounts once both the account and the settings
    /// have been read.
    fn subscription_settled(&mut self, w: &Window, cx: &mut Context<Self>) {
        let s = &mut self.subscription;
        if !s.unsettled || s.account_busy() || s.running(PREF) {
            return;
        }
        s.unsettled = false;
        if s.status["authenticated"] == true {
            self.read_quota(false, w, cx);
            self.read_account_rows(true, w, cx);
        }
    }
    /// Another account is in use, with models of its own.
    fn account_replaced(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.forget_predictions();
        self.load_model_names(w, cx);
        self.subscription_request(MODELS, json!({}), w, cx);
    }
    pub(super) fn subscription_request(
        &mut self,
        method: &'static str,
        mut payload: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if method == SAVE {
            return self.save_subscription(payload, w, cx);
        }
        let s = &mut self.subscription;
        let held = s.strands[lane(method)].method;
        // A change or a report runs to its end; a read gives way to a newer one.
        if matches!(held, SWITCH | OUT | REMOVE | MODEL | RESET_MODEL | REPORT)
            || method == PREF && s.saving
        {
            return;
        }
        // Signing out or removing an account takes a second press.
        if matches!(method, OUT | REMOVE) {
            let key = payload["id"].as_str().unwrap_or(OUT).to_owned();
            if s.confirm != key {
                s.confirm = key;
                cx.notify();
                return;
            }
        }
        if method == SUBMIT {
            if let Some(input) = &s.manual {
                payload["value"] = json!(input.read(cx).value().trim());
            }
        }
        if method == START {
            s.renew = payload["renewId"].clone();
            s.login = Value::Null;
        }
        let flow = s.login["id"].clone();
        let cached = payload["cached"] == true;
        if lane(method) == Lane::Account as usize {
            s.unsettled = true;
            s.report = None;
        }
        if !matches!(method, STATUS | PREF | CURRENT | MODELS | POLL) {
            s.error.clear();
            s.expanded.clear();
            s.confirm.clear();
        }
        let strand = &mut s.strands[lane(method)];
        strand.run += 1;
        strand.method = method;
        let run = strand.run;
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = if method == STATUS {
                let limit = cx.background_executor().timer(STATUS_LIMIT);
                let read = Box::pin(rpc(method, payload));
                match futures::future::select(read, limit).await {
                    futures::future::Either::Left((result, _)) => result,
                    _ => Err("accountStatusTimeout".into()),
                }
            } else {
                rpc(method, payload).await
            };
            let mut next = None;
            let _ = this.update_in(cx, |h, w, cx| {
                let s = &mut h.subscription;
                let strand = &mut s.strands[lane(method)];
                if strand.run != run {
                    return;
                }
                strand.method = "";
                let v = match result {
                    Ok(v) => v,
                    Err(e) if method == STATUS => {
                        s.unreadable = Some(match e.as_str() {
                            "" => t(cx, "accountStatusTransport").into(),
                            "accountStatusTimeout" => t(cx, "accountStatusTimeout").into(),
                            _ => e,
                        });
                        cx.notify();
                        return;
                    }
                    Err(_) if matches!(method, PREF | CURRENT | MODELS) => {
                        s.unloaded |= method == PREF;
                        s.catalog_failed |= method == MODELS;
                        h.subscription_settled(w, cx);
                        cx.notify();
                        return;
                    }
                    Err(e) => {
                        if method == REPORT {
                            s.report = super::diagnostics::pretty(&super::diagnostics::local());
                        }
                        s.error = if e.is_empty() {
                            t(
                                cx,
                                match method {
                                    REPORT => "diagnosticsFailed",
                                    MODEL | RESET_MODEL => "defaultModelFailed",
                                    _ => "accountStatusTransport",
                                },
                            )
                            .into()
                        } else {
                            e
                        };
                        // One failed check does not end a sign-in in progress.
                        if matches!(method, POLL | SUBMIT) && !flow.is_null() {
                            next = Some((POLL, json!({"id":flow})));
                        } else if method == CANCEL {
                            s.login = Value::Null;
                            s.renew = Value::Null;
                        }
                        cx.notify();
                        return;
                    }
                };
                match method {
                    REPORT => s.report = super::diagnostics::pretty(&v),
                    START | POLL | SUBMIT => {
                        s.error.clear();
                        if method == SUBMIT
                            && let Some(input) = &s.manual
                        {
                            input.update(cx, |i, cx| i.set_value("", cx));
                        }
                        if method == START {
                            if let Some(url) = v["authUrl"]
                                .as_str()
                                .or_else(|| v["deviceCode"]["verificationUri"].as_str())
                                .filter(|u| u.starts_with("https://auth.openai.com/"))
                            {
                                crate::platform::open_url(url);
                            }
                        }
                        match v["phase"].as_str() {
                            Some("authenticated") => {
                                s.login = Value::Null;
                                s.renew = Value::Null;
                                s.adding = false;
                                s.renewed = true;
                                next = Some((STATUS, json!({})));
                            }
                            Some("failed" | "cancelled") => {
                                s.login = Value::Null;
                                s.error = super::locale::text(
                                    cx.global::<Catalog>().locale().code(),
                                    v["error"].as_str().unwrap_or("failed"),
                                )
                                .to_string();
                            }
                            _ => {
                                next = Some((POLL, json!({"id":v["id"]})));
                                s.login = v;
                            }
                        }
                    }
                    CANCEL => {
                        s.login = Value::Null;
                        s.renew = Value::Null;
                        s.adding = false;
                        // The browser may have finished just before.
                        next = Some((STATUS, json!({})));
                    }
                    STATUS | SWITCH | OUT | REMOVE => {
                        s.unreadable = None;
                        let renewed = std::mem::take(&mut s.renewed);
                        if renewed || s.status != v {
                            s.account_rows = Value::Null;
                            s.rows_poll += 1;
                            s.rows_busy = false;
                            s.adding = false;
                            s.email = false;
                            s.status = v;
                            h.invalidate_quota();
                        }
                        if renewed || method != STATUS {
                            h.account_replaced(w, cx);
                        }
                        h.subscription_settled(w, cx);
                    }
                    PREF => {
                        h.accept_preferences(v, w, cx);
                        h.load_readers(w, cx);
                        h.subscription_settled(w, cx);
                    }
                    CURRENT | MODEL | RESET_MODEL => {
                        let text = |key: &str| v[key].as_str().unwrap_or_default().to_owned();
                        s.reset_available = v["resetAvailable"] == true;
                        s.provider = text("provider");
                        s.current = text("model");
                        if method != CURRENT {
                            h.load_model_names(w, cx);
                        }
                    }
                    MODELS => {
                        let rows = |key: &str| v[key].as_array().into_iter().flatten();
                        s.budgets = rows("contextModels")
                            .take(64)
                            .filter_map(|g| {
                                let maximum = g["maximum"].as_u64()?.max(1);
                                Some(BudgetRow {
                                    key: g["key"].as_str()?.to_owned(),
                                    label: g["label"].as_str()?.to_owned(),
                                    maximum,
                                    standard: g["default"].as_u64().unwrap_or(maximum),
                                    fixed: g["fixed"] == true,
                                })
                            })
                            .collect();
                        s.models = rows("availableModels")
                            .filter_map(|m| {
                                Some((m["id"].as_str()?.to_owned(), m["name"].as_str()?.to_owned()))
                            })
                            .collect();
                        s.catalog_failed = false;
                        s.catalog = v;
                        if cached {
                            next = Some((MODELS, json!({})));
                        }
                        h.sync_fields(w, cx);
                        h.load_prediction_models(w, cx);
                    }
                    _ => (),
                }
                cx.notify();
            });
            if let Some((method, payload)) = next {
                // Another request of that kind since then makes this one moot.
                let since = this
                    .read_with(cx, |h, _| h.subscription.strands[lane(method)].run)
                    .unwrap_or_default();
                if method == POLL {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
                let _ = this.update_in(cx, |h, w, cx| {
                    if h.subscription.strands[lane(method)].run == since {
                        h.subscription_request(method, payload, w, cx);
                    }
                });
            }
        })
        .detach();
    }
    /// Shows a change at once and saves it, after any save still running.
    pub(super) fn save_subscription(
        &mut self,
        mut payload: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = &mut self.subscription;
        if s.saved.is_null() {
            return;
        }
        let patch = payload["patch"].take();
        s.refused = Value::Null;
        s.error.clear();
        s.expanded.clear();
        s.confirm.clear();
        s.report = None;
        overlay(&mut s.prefs, &patch);
        overlay(&mut s.unsent, &patch);
        cx.notify();
        // A voice or a language is heard as soon as it is chosen.
        if patch.get("voiceVoice").or(patch.get("voiceLanguage")).is_some() {
            self.play_voice(w, cx);
        }
        let s = &mut self.subscription;
        if std::mem::replace(&mut s.saving, true) {
            return;
        }
        cx.spawn_in(w, async move |this, cx| {
            loop {
                let next = this.update(cx, |h, _| {
                    let patch = h.subscription.unsent.take();
                    h.subscription.saving = !patch.is_null();
                    patch
                });
                let Some(patch) = next.ok().filter(|patch| !patch.is_null()) else {
                    return;
                };
                let result = rpc(SAVE, json!({"patch":patch})).await;
                let _ = this.update_in(cx, |h, w, cx| h.preferences_saved(patch, result, w, cx));
            }
        })
        .detach();
    }
    fn preferences_saved(
        &mut self,
        mut patch: Value,
        result: Result<Value, String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(value) => {
                self.accept_preferences(value, w, cx);
                // Alerts are worked out with the reading, so it is taken again.
                let alerts = ["quotaAlerts", THRESHOLDS[0], THRESHOLDS[1]];
                if alerts.iter().any(|field| patch.get(field).is_some())
                    && self.subscription.status["authenticated"] == true
                {
                    self.read_quota(true, w, cx);
                }
                self.load_model_names(w, cx);
            }
            Err(_) => {
                let s = &mut self.subscription;
                if let Some(field) = s.fields.get_mut("searchDomains") {
                    field.invalid |= patch.get("searchDomains").is_some();
                }
                let later = s.unsent.take();
                overlay(&mut patch, &later);
                s.refused = patch;
                s.prefs = s.saved.clone();
            }
        }
        cx.notify();
    }
    /// Takes the host's preferences, keeping changes that are still to be sent.
    fn accept_preferences(&mut self, value: Value, w: &mut Window, cx: &mut Context<Self>) {
        let s = &mut self.subscription;
        s.unloaded = false;
        s.prefs = value.clone();
        s.saved = value;
        overlay(&mut s.prefs, &s.unsent);
        let mode = s.prefs["quickQuotaMode"].as_str().unwrap_or("off").to_owned();
        self.sync_fields(w, cx);
        self.quota_mode(mode, w, cx);
        self.load_voices(w, cx);
        self.sync_codex_choices(w, cx);
    }
    /// Sends a refused change again, or reads the preferences again.
    pub(super) fn retry_preferences(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        match self.subscription.refused.take() {
            Value::Null => self.subscription_request(PREF, json!({}), w, cx),
            patch => self.save_subscription(json!({"patch":patch}), w, cx),
        }
    }
}
#[test]
fn a_change_goes_over_the_saved_values() {
    let mut prefs = json!({"speedMode":"fast","searchMode":"live"});
    overlay(&mut prefs, &json!({"searchMode":"cached"}));
    overlay(&mut prefs, &Value::Null);
    assert_eq!(prefs, json!({"speedMode":"fast","searchMode":"cached"}));
    let mut unsent = Value::Null;
    overlay(&mut unsent, &json!({"a":1}));
    overlay(&mut unsent, &json!({"b":2}));
    assert_eq!(unsent, json!({"a":1,"b":2}));
}
#[test]
fn strands_do_not_hold_each_other_up() {
    let mut state = State::default();
    state.strands[lane(MODELS)].method = MODELS;
    assert!(state.running(MODELS) && !state.running(PREF) && !state.account_busy());
    state.strands[lane(SWITCH)].method = SWITCH;
    assert!(state.account_busy() && !state.running(STATUS) && !state.running(POLL));
}
