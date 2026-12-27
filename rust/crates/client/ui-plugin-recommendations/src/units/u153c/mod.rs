//! The card that offers an official plugin below an answer: which text and which
//! buttons it shows, and its drawing.

pub mod locales;
mod lookup;

use std::{collections::HashMap, rc::Rc};

use dsh_ui_prelude::gpui::{AnyElement, App, Div, FontWeight, SharedString, Stateful, Window, prelude::*};
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, components::hairline, div, icon, metrics::radius, px, serde_json::Value, touch};

pub const ACTION: &str = "enable_official_plugin";
pub const NAMESPACE: &str = "pluginRecommendations";

/// What is known of each plugin, by package name. A card shows it before its own
/// lookup answers.
#[derive(Default)]
pub struct Catalog(HashMap<String, CatalogDetails>);

/// Text the plugin's author wrote, in one or several languages.
#[derive(Clone, Debug, PartialEq)]
pub enum LocalizedText {
    Plain(String),
    Localized {
        english: String,
        translations: HashMap<String, String>,
    },
}

impl LocalizedText {
    /// The text in the language `code`, else in English.
    pub fn resolve(&self, code: &str) -> &str {
        match self {
            Self::Plain(text) => text,
            Self::Localized { english, translations } => translations.get(code).unwrap_or(english),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Installed { enabled: bool, connector: bool },
    /// An official connector the profile does not hold yet.
    Installable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CatalogDetails {
    pub title: LocalizedText,
    pub description: LocalizedText,
    /// Address or data URL of the plugin's picture.
    pub icon: Option<String>,
    pub availability: Availability,
}

/// An answer of `pluginRecommendations/describe`.
#[derive(Clone, Debug, PartialEq)]
pub enum Description {
    Known(CatalogDetails),
    Refused(Reason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Unknown,
    Unavailable,
    AccessDenied,
    NotLiveRoot,
    Closing,
}

impl Reason {
    /// A reason this version does not know reads as unavailable.
    fn from_wire(reason: &str) -> Self {
        match reason {
            "unknown" => Self::Unknown,
            "access-denied" => Self::AccessDenied,
            "not-live-root" => Self::NotLiveRoot,
            "closing" => Self::Closing,
            _ => Self::Unavailable,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Unavailable => "unavailable",
            Self::AccessDenied => "access-denied",
            Self::NotLiveRoot => "not-live-root",
            Self::Closing => "closing",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Lookup {
    Loading,
    /// The answer did not arrive.
    Lost,
    /// The catalog holds the answer.
    Known,
    Refused(Reason),
}

/// The latest recorded decision of a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub phase: String,
    pub restart_required: bool,
    pub error_code: Option<String>,
    pub pending_builds: Vec<String>,
}

impl Decision {
    /// One malformed field makes all of `data` count as missing.
    pub fn from_record(phase: String, data: Option<&Value>) -> Self {
        let mut decision = Self { phase, restart_required: false, error_code: None, pending_builds: Vec::new() };
        let Some(data) = data.and_then(Value::as_object) else { return decision };
        let (application, error, builds) = (data.get("application"), data.get("errorCode"), data.get("pendingBuilds"));
        let builds_valid = |builds: &Value| {
            builds.as_array().is_some_and(|names| !names.is_empty() && names.iter().all(Value::is_string))
        };
        if application.is_none_or(|value| value.as_str() == Some("restart-required"))
            && error.is_none_or(Value::is_string)
            && builds.is_none_or(builds_valid)
        {
            decision.restart_required = application.is_some();
            decision.error_code = error.and_then(Value::as_str).map(str::to_owned);
            let names = builds.and_then(Value::as_array).into_iter().flatten();
            decision.pending_builds = names.filter_map(Value::as_str).map(str::to_owned).collect();
        }
        decision
    }

    fn incompatible(&self) -> bool {
        self.phase == "failed" && self.error_code.as_deref() == Some("incompatible-version")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Enable,
    /// Install again and let the named packages run their scripts.
    Approve,
    Dismiss,
}

impl Verb {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Enable => "enable",
            Self::Approve => "approve",
            Self::Dismiss => "dismiss",
        }
    }
}

/// How an action ended, as far as this client knows.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Accepted,
    Settled(Decision),
    Refused(String),
    Unconfirmed,
    /// No answer arrived. The action may still have happened.
    Lost,
}

/// What follows the end of an action.
#[derive(Debug, PartialEq, Eq)]
pub struct Finished {
    /// The plugin is read again under this number.
    pub lookup: Option<u64>,
    /// Key of a message shown for a moment.
    pub toast: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Open the plugin's own page.
    OpenDetails(String),
    /// Open the page of a connector that is not installed.
    OpenConnector(String),
    RetryLookup,
    Act(Verb),
}

pub type Dispatch = Rc<dyn Fn(Gesture, &mut Window, &mut App)>;

struct Pending {
    verb: Verb,
    failed: &'static str,
    incompatible: bool,
}

struct Problem {
    key: &'static str,
    /// The first lookup whose answer takes the message away.
    until: Option<u64>,
}

/// One card's state between its lookups and actions.
pub struct Card {
    name: Option<String>,
    title: String,
    connector: bool,
    decision: Option<Decision>,
    lookup: Lookup,
    /// The buttons wait for the lookup although the catalog knows the plugin.
    recovering: bool,
    generation: u64,
    pending: Option<Pending>,
    problem: Option<Problem>,
}

impl Card {
    /// `is_connector` tells the official connectors by package name.
    pub fn new(title: String, details: &Value, decision: Option<Decision>, is_connector: impl Fn(&str) -> bool) -> Self {
        let name = details.get("name").and_then(Value::as_str).filter(|name| !name.is_empty()).map(str::to_owned);
        Self {
            connector: name.as_deref().is_some_and(is_connector),
            name,
            title,
            decision,
            lookup: Lookup::Loading,
            recovering: false,
            generation: 0,
            pending: None,
            problem: None,
        }
    }

    /// The package the card offers; `None` if its details are malformed.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn icon<'a>(&self, catalog: &'a Catalog) -> Option<&'a str> {
        self.info(catalog)?.icon.as_deref()
    }

    /// Starts a lookup and returns its number for [`Card::finish_lookup`].
    pub fn begin_lookup(&mut self) -> Option<u64> {
        self.name.as_ref()?;
        self.generation += 1;
        Some(self.generation)
    }

    /// Takes over the recorded decision. A new phase starts a lookup.
    pub fn set_decision(&mut self, decision: Option<Decision>) -> Option<u64> {
        let changed = self.phase() != decision.as_ref().map(|decision| decision.phase.as_str());
        self.decision = decision;
        if changed { self.begin_lookup() } else { None }
    }

    pub fn retry_lookup(&mut self) -> Option<u64> {
        if self.pending.is_some() {
            return None;
        }
        self.problem = None;
        self.lookup = Lookup::Loading;
        self.recovering = false;
        self.begin_lookup()
    }

    /// Reads the plugin again after the connection was lost. The answer takes
    /// away the message of an action before it.
    pub fn reconnected(&mut self) -> Option<u64> {
        let next = self.begin_lookup()?;
        self.recovering = false;
        if let Some(problem) = &mut self.problem {
            problem.until = Some(next);
        }
        Some(next)
    }

    /// Takes over an answer. False for the answer to an older lookup.
    pub fn finish_lookup(&mut self, generation: u64, answer: Option<Description>, catalog: &mut Catalog) -> bool {
        let Some(name) = self.name.as_ref().filter(|_| generation == self.generation) else {
            return false;
        };
        self.lookup = match answer {
            Some(Description::Known(details)) => {
                catalog.0.insert(name.clone(), details);
                self.problem.take_if(|problem| problem.until.is_some_and(|until| until <= generation));
                Lookup::Known
            }
            Some(Description::Refused(reason)) => Lookup::Refused(reason),
            None => Lookup::Lost,
        };
        true
    }

    /// Starts `verb` as its button does. `Err` holds the message to show if the
    /// button works but the server is out of reach.
    pub fn begin_action(&mut self, verb: Verb, connected: bool, catalog: &Catalog) -> Result<(), Option<&'static str>> {
        let view = self.project(catalog);
        let offered = match verb {
            Verb::Dismiss => view.dismiss,
            Verb::Enable | Verb::Approve => view.primary == Some(verb),
        };
        if !offered || view.loading || self.pending.is_some() {
            return Err(None);
        }
        let failed = match verb {
            Verb::Dismiss => "dismissFailedToast",
            _ if view.installable => "installFailedToast",
            _ => "enableFailedToast",
        };
        if !connected {
            return Err(Some(failed));
        }
        let incompatible = self.decision.as_ref().is_some_and(Decision::incompatible);
        self.pending = Some(Pending { verb, failed, incompatible });
        self.problem = None;
        Ok(())
    }

    /// Ends the running action. The plugin is read again in any case: a second
    /// failure keeps the phase although the plugin may have changed.
    pub fn finish_action(&mut self, outcome: Outcome) -> Finished {
        let Some(pending) = self.pending.take() else {
            return Finished { lookup: None, toast: None };
        };
        let mut toast = None;
        let mut problem = |key| {
            // The card's one line already says that the versions do not fit.
            if pending.incompatible { toast = Some(key) } else { self.problem = Some(Problem { key, until: None }) }
        };
        self.recovering = false;
        match outcome {
            Outcome::Accepted => {}
            Outcome::Settled(decision) => {
                if pending.verb != Verb::Dismiss
                    && decision.phase == "failed"
                    && !decision.incompatible()
                    && decision.pending_builds.is_empty()
                {
                    toast = Some(pending.failed);
                }
            }
            Outcome::Refused(reason) => match Reason::from_wire(&reason) {
                Reason::Closing => {
                    self.recovering = true;
                    self.lookup = Lookup::Loading;
                    toast = Some(Reason::Closing.key());
                }
                reason => problem(reason.key()),
            },
            Outcome::Unconfirmed => problem("unconfirmed"),
            Outcome::Lost => toast = Some("transport"),
        }
        Finished { lookup: self.begin_lookup(), toast }
    }

    fn phase(&self) -> Option<&str> {
        self.decision.as_ref().map(|decision| decision.phase.as_str())
    }

    /// A refusal goes before what the catalog knows.
    fn info<'a>(&self, catalog: &'a Catalog) -> Option<&'a CatalogDetails> {
        match self.lookup {
            Lookup::Refused(_) => None,
            _ => catalog.0.get(self.name.as_ref()?),
        }
    }

    fn project<'a>(&'a self, catalog: &'a Catalog) -> Projection<'a> {
        let info = self.info(catalog);
        let loading = self.lookup == Lookup::Loading && (info.is_none() || self.recovering);
        let lost = self.lookup == Lookup::Lost && info.is_none();
        let (installed, enabled, connected_account) = match info.map(|info| info.availability) {
            Some(Availability::Installed { enabled, connector }) => (true, enabled, enabled && connector),
            _ => (false, false, false),
        };
        let installable = info.is_some() && !installed;
        let phase = self.phase();
        let failed = phase == Some("failed");
        let settled = phase.is_some_and(|phase| !matches!(phase, "failed" | "unconfirmed"));
        let offered = !settled && !enabled;
        let decision = self.decision.as_ref();
        let builds = decision.filter(|_| installable && failed).map_or(&[][..], |decision| &decision.pending_builds);
        let connect = connected_account && !failed && phase != Some("dismissed");
        // The retry button already says that enabling failed.
        let retryable = failed && !installable && !enabled;
        let status = match phase {
            _ if retryable => None,
            Some("failed") if !installable => Some("failed"),
            Some("failed") if builds.is_empty() => Some("install-failed"),
            Some("failed") => Some("builds-blocked"),
            Some("unconfirmed") => Some("unconfirmed"),
            Some("enabled") if decision.is_some_and(|decision| decision.restart_required) => Some("restart-required"),
            _ => None,
        };
        let incompatible = decision.is_some_and(Decision::incompatible);
        let refused = match self.lookup {
            Lookup::Refused(reason) if !settled => Some(reason.key()),
            _ => None,
        };
        let problem = self.problem.as_ref().filter(|_| offered).map(|problem| problem.key);
        let warning = match refused {
            _ if incompatible => Some("version-error"),
            Some(_) if phase == Some("unconfirmed") => Some("unconfirmed"),
            Some(refused) => Some(problem.unwrap_or(refused)),
            None => None,
        };
        let failure = decision
            .filter(|decision| failed && !retryable && decision.error_code.is_some())
            .and_then(|_| if incompatible { Some("version-error") } else { (!installable).then_some("management-error") });
        let actions = offered && !lost && !connect;
        let running = self.pending.as_ref().map(|pending| pending.verb);
        let primary = if builds.is_empty() { Verb::Enable } else { Verb::Approve };
        Projection {
            info,
            loading,
            installable,
            connect,
            builds,
            warning,
            status: status.filter(|_| warning.is_none() && (problem.is_none() || !builds.is_empty())),
            alert: problem.or(failure).filter(|_| warning.is_none()),
            retry: actions && refused.is_some(),
            dismiss: actions && refused.is_none() && running.is_none_or(|verb| verb == Verb::Dismiss),
            primary: (actions && (installed || installable || loading)).then_some(primary),
            label: match (installable, running == Some(primary)) {
                (true, true) => "installing",
                (true, false) if primary == Verb::Approve => "approveBuilds",
                (true, false) => "install",
                (false, true) => "working",
                (false, false) if phase.is_some() => "retry",
                (false, false) => "enable",
            },
            page: self.name.as_ref().and_then(|name| match installable {
                true => Some(Gesture::OpenConnector(name.clone())),
                false => (!lost && (!self.connector || installed)).then(|| Gesture::OpenDetails(name.clone())),
            }),
        }
    }
}

struct Projection<'a> {
    info: Option<&'a CatalogDetails>,
    loading: bool,
    installable: bool,
    connect: bool,
    builds: &'a [String],
    /// Shown in place of the description.
    warning: Option<&'static str>,
    status: Option<&'static str>,
    alert: Option<&'static str>,
    retry: bool,
    dismiss: bool,
    primary: Option<Verb>,
    label: &'static str,
    /// What a click beside the buttons opens.
    page: Option<Gesture>,
}

/// What the drawing needs besides the card.
pub struct Frame<'a> {
    pub locale: Locale,
    /// The plugin's picture, [`ARTWORK`] wide and high.
    pub artwork: AnyElement,
    /// Whether the page of a connector that is not installed can be opened.
    pub connector_pages: bool,
    pub code_family: SharedString,
    pub dispatch: &'a Dispatch,
}

pub const ARTWORK: f32 = 30.0;
const TILE: f32 = 40.0;

fn act(gesture: Gesture, dispatch: &Dispatch, element: Stateful<Div>, cx: &App) -> Stateful<Div> {
    let (click, key) = (dispatch.clone(), dispatch.clone());
    let pressed = gesture.clone();
    element
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            click(gesture.clone(), window, cx);
        })
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                key(pressed.clone(), window, cx);
            }
        })
}

fn button(
    id: &'static str,
    text: &'static str,
    primary: bool,
    disabled: bool,
    gesture: Gesture,
    dispatch: &Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let body = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .min_h(px(touch::pick(28.0, 36.0)))
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(radius::SM))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(if primary { p.alias_label_primary_foreground } else { p.alias_label_tertiary })
        .when(primary, |body| body.bg(p.alias_button_primary_fill))
        .child(text);
    if disabled {
        return body.opacity(0.4).into_any_element();
    }
    let (hover, active) = if primary {
        (p.alias_button_primary_hover, p.alias_button_primary_dimmed)
    } else {
        (p.alias_interactive_bg_hover, p.alias_interactive_bg_active)
    };
    act(gesture, dispatch, body, cx)
        .hover(move |style| style.bg(hover))
        .active(move |style| style.bg(active))
        .into_any_element()
}

/// Draws the card. `None` if its details name no plugin.
pub fn render(card: &Card, catalog: &Catalog, frame: Frame<'_>, cx: &App) -> Option<AnyElement> {
    let name = card.name.as_ref()?;
    let Frame { locale, artwork, connector_pages, code_family, dispatch } = frame;
    let t = |key| locales::lookup(locale, key).unwrap_or(key);
    let p = cx.theme().palette;
    let view = card.project(catalog);
    let title = view.info.map_or(card.title.as_str(), |info| info.title.resolve(locale.code()));
    let second = || div().mt(px(2.0)).min_w_0().text_size(px(10.0)).line_height(px(16.0));
    let second_line = match (view.warning, view.info) {
        (Some(warning), _) => Some(
            second()
                .flex()
                .items_start()
                .gap(px(4.0))
                .text_color(p.alias_label_secondary)
                .child(div().mt(px(2.0)).flex_none().text_color(p.alias_label_tertiary).child(icon("warning-triangle-outline").size(12.0)))
                .child(div().min_w_0().child(t(warning))),
        ),
        (None, Some(info)) => {
            let text = info.description.resolve(locale.code()).to_owned();
            Some(second().text_color(p.alias_label_tertiary).child(text))
        }
        (None, None) if view.loading => Some(second().h(px(16.0)).flex().items_center().child(
            div().w(dsh_ui_prelude::gpui::relative(0.5)).h(px(8.0)).rounded(px(radius::XS)).bg(p.alias_bg_skeleton),
        )),
        (None, None) => None,
    };
    let identity = div()
        .flex()
        .flex_1()
        .flex_basis(px(240.0))
        .min_w_0()
        .gap(px(10.0))
        .when(second_line.is_none(), |row| row.items_center())
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(TILE))
                .overflow_hidden()
                .rounded(px(10.0))
                .border(hairline())
                .border_color(p.alias_border_l1)
                .bg(p.alias_card_tile_fill)
                .child(artwork),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .font_weight(FontWeight::MEDIUM)
                                .child(title.to_owned()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .h(px(18.0))
                                .px(px(7.0))
                                .rounded(px(radius::PILL))
                                .bg(dsh_ui_prelude::gpui::Rgba { a: 0.1, ..p.alias_state_business_primary })
                                .text_color(p.alias_state_business_primary)
                                .text_size(px(10.0))
                                .line_height(px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .whitespace_nowrap()
                                .child(t("official")),
                        ),
                )
                .children(second_line),
        );
    let busy = card.pending.is_some();
    let mut buttons = Vec::new();
    if view.retry {
        buttons.push(button("retry", t("retryLookup"), true, busy, Gesture::RetryLookup, dispatch, cx));
    }
    if view.dismiss {
        let label = if busy { "working" } else { "dismiss" };
        buttons.push(button("dismiss", t(label), false, busy || view.loading, Gesture::Act(Verb::Dismiss), dispatch, cx));
    }
    if let Some(verb) = view.primary {
        buttons.push(button("primary", t(view.label), true, busy || view.loading, Gesture::Act(verb), dispatch, cx));
    }
    if view.connect {
        buttons.push(button("connect", t("connect"), true, false, Gesture::OpenDetails(name.clone()), dispatch, cx));
    }
    // A click that misses a button by a little, or meets a disabled one, opens nothing.
    let actions = (!buttons.is_empty()).then(|| {
        div()
            .id("actions")
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(8.0))
            .on_click(|_, _, cx| cx.stop_propagation())
            .children(buttons)
    });
    let below = !view.builds.is_empty();
    let (beside, under) = if below { (None, actions) } else { (actions, None) };
    let line = |key: &'static str, first: bool| {
        let (size, height) = if first && below { (10.0, 16.0) } else { (12.0, 19.2) };
        div()
            .mt(px(if first { 10.0 } else { 16.0 }))
            .pt(px(12.0))
            .border_t(hairline())
            .border_color(p.alias_border_l1)
            .text_size(px(size))
            .line_height(px(height))
            .text_color(p.alias_label_secondary)
            .child(t(key))
    };
    let builds = below.then(|| {
        div().flex().flex_wrap().gap(px(6.0)).mt(px(8.0)).children(view.builds.iter().map(|name| {
            div()
                .min_w_0()
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(radius::SM))
                .bg(p.alias_bg_module_platform)
                .font_family(code_family.clone())
                .text_size(px(10.0))
                .line_height(px(16.0))
                .text_color(p.alias_label_primary)
                .child(name.clone())
        }))
    });
    let body = div()
        .id("recommendation")
        .flex()
        .flex_col()
        .justify_center()
        .min_h(px(60.0))
        .p(px(10.0))
        .rounded(px(radius::LG))
        .border(hairline())
        .border_color(p.alias_border_l1)
        .bg(p.alias_card_fill)
        .text_color(p.alias_label_primary)
        .font_family(cx.theme().typography.text_family.clone())
        .child(div().flex().flex_wrap().items_center().justify_end().gap(px(12.0)).child(identity).children(beside))
        .children(view.status.map(|key| line(key, true)))
        .children(builds)
        .children(view.alert.map(|key| line(key, view.status.is_none())))
        .children(under.map(|actions| actions.mt(px(16.0))));
    let page = view.page.filter(|page| connector_pages || !matches!(page, Gesture::OpenConnector(_)));
    Some(match page {
        Some(page) => act(page, dispatch, body, cx).hover(move |style| style.bg(p.alias_card_fill_hover)).into_any_element(),
        None => body.into_any_element(),
    })
}
