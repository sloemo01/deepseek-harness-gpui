//! Native reasoning translation (the oracle's experimental CoT client).
//!
//! Oracle: `packages/experimental/client-ui-cot-translation/src/client/`.
//! The Plugins page mounts `settings.rs` for the bundle. In the `conversation.chat.reasoning.body`
//! slot: an expanded Think row gains a view toggle, a translating indicator, a
//! failure notice with retry, and the translated (or original) reasoning body in
//! place of the plain Markdown.
//!
//! [`fragments`] is the oracle's paragraph/fragment splitter, [`state`] its
//! `ReasoningTranslation` lifecycle controller and [`locales`] the body copy.
//! [`Seat`] holds one controller per expanded Think row and the preferences read
//! from `cotTranslation/limits`; [`Hero`] drives the requests.

pub(super) mod fragments;
pub(super) mod locales;
pub(super) mod state;

use std::cell::RefCell;
use std::collections::HashMap;

use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Catalog, Locale};
use gpui::{
    AnyElement, App, IntoElement, ParentElement, SharedString, Stateful, Styled, WeakEntity,
    Window, div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Hero;
use super::md;
use crate::transport;
use super::tool_cards::spinner;
use self::state::{Controller, View};

/// Bundle that installs the translation row.
pub(super) const BUNDLE: &str = "@deepseek-ai/dsh-experimental-cot-translation-bundle";
/// Configuration namespace served by the bundle row.
pub(super) const SETTINGS_NS: &str = "cot-translation";

pub(super) fn metadata_event(name: &str) -> bool {
    matches!(name, "settings/document-updated" | "llm/adapters-updated"
        | "deepseek-account/session-expired" | "deepseek-account/model-sign-in-required"
        | "credentials/record-updated" | "credentials/reference-updated"
        | "connection/reset" | "plugin-manager/changed")
}

/// Remote method answering the accepted preferences and request limit.
pub(super) const LIMITS: &str = "cotTranslation/limits";
/// Remote method translating one fragment.
pub(super) const TRANSLATE: &str = "cotTranslation/translate";

/// Accepted provider and target language, and the request limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Preferences {
    pub provider: String,
    pub target_language: String,
    pub max_text_chars: usize,
}

/// `cotTranslation/limits` answer.
#[derive(Debug, Deserialize)]
struct LimitsWire {
    #[serde(rename = "maxTextChars")]
    max_text_chars: usize,
    preferences: PreferencesWire,
}

#[derive(Debug, Deserialize)]
struct PreferencesWire {
    provider: String,
    #[serde(rename = "targetLanguage")]
    target_language: String,
}

impl LimitsWire {
    fn preferences(self) -> Preferences {
        Preferences {
            provider: self.preferences.provider,
            target_language: self.preferences.target_language,
            max_text_chars: self.max_text_chars,
        }
    }
}

/// Target language one request names: `auto` follows the active UI locale, as
/// the oracle's `TranslationBody` resolves it before calling the Remote.
fn target_language(preferences: &Preferences, locale: Locale) -> &str {
    if preferences.target_language == "auto" {
        locale.code()
    } else {
        &preferences.target_language
    }
}

/// Arguments of one `cotTranslation/translate` call. The oracle method is
/// `translate(request, signal)`, so its descriptor has one JSON parameter named
/// `request` holding `{ text, provider, targetLanguage, sessionId? }`.
fn translate_args(
    source: &str,
    preferences: &Preferences,
    locale: Locale,
    session: Option<&str>,
) -> Value {
    let mut request = json!({
        "text": source,
        "provider": preferences.provider,
        "targetLanguage": target_language(preferences, locale),
    });
    if let Some(session) = session {
        request["sessionId"] = json!(session);
    }
    json!({ "request": request })
}

/// One expanded Think row awaiting translation, queued from the render path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Need {
    pub key: String,
    pub text: String,
    pub running: bool,
}

/// Per-row translation state.
struct Row {
    controller: Controller,
    /// Reader asked for the original body.
    original: bool,
    /// A driver task owns this row's requests.
    driving: bool,
    /// Source and streaming state last adopted from the transcript.
    input: Option<(String, bool)>,
    /// Original reasoning text currently drawn.
    source: String,
}

/// Display state of one Think body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Body {
    /// Body text, original or translated.
    pub text: String,
    pub pending: bool,
    pub failed: bool,
    /// Whether the original body is shown.
    pub original: bool,
}

/// Translation state of the native client.
pub(super) struct Seat {
    /// Whether the bundle is enabled; `None` until the Host listed it.
    pub(super) enabled: Option<bool>,
    /// A bundle and limits read is in flight.
    loading: bool,
    preferences: Option<Preferences>,
    rows: HashMap<String, Row>,
    needs: RefCell<Vec<Need>>,
    /// Target language the rows were translated into.
    language: Option<String>,
    /// Bumped when the rows are dropped, so a request still in flight for an
    /// older language settles nothing.
    epoch: u64,
}

impl Default for Seat {
    fn default() -> Self {
        Self {
            enabled: None,
            loading: false,
            preferences: None,
            rows: HashMap::new(),
            needs: RefCell::new(Vec::new()),
            language: None,
            epoch: 0,
        }
    }
}

impl Seat {
    /// Whether the body may translate: the bundle is on and the preferences read.
    pub(super) fn gated(&self) -> bool {
        self.enabled == Some(true) && self.preferences.is_some()
    }

    /// Queue a row for translation when its source or streaming state changed.
    ///
    /// While the bundle list is unknown the row is queued anyway: the pump uses
    /// it to start the one-time discovery read.
    pub(super) fn need(&self, key: &str, text: &str, running: bool) {
        let discover = self.enabled.is_none() && !self.loading;
        if !discover && !self.gated() {
            return;
        }
        let input = (text.to_owned(), running);
        if self
            .rows
            .get(key)
            .is_some_and(|row| row.input.as_ref() == Some(&input))
        {
            return;
        }
        let mut needs = self.needs.borrow_mut();
        if needs.iter().any(|need| need.key == key) {
            return;
        }
        needs.push(Need {
            key: key.to_owned(),
            text: input.0,
            running,
        });
    }

    /// Drain the queued rows.
    pub(super) fn take_needs(&self) -> Vec<Need> {
        std::mem::take(&mut *self.needs.borrow_mut())
    }

    /// Adopt the transcript text of one row and return whether it is new work.
    pub(super) fn adopt(&mut self, need: &Need) -> bool {
        let Some(preferences) = self.preferences.clone() else {
            return false;
        };
        let input = Some((need.text.clone(), need.running));
        let row = self
            .rows
            .entry(need.key.clone())
            .or_insert_with(|| Row {
                controller: Controller::new(preferences.max_text_chars),
                original: false,
                driving: false,
                input: None,
                source: String::new(),
            });
        if row.input == input {
            return false;
        }
        row.input = input;
        row.source = need.text.clone();
        row.controller.update(&need.text, need.running);
        true
    }

    /// Mark one row's driver as running; false when a driver already owns it.
    pub(super) fn mark_driving(&mut self, key: &str) -> bool {
        let Some(row) = self.rows.get_mut(key) else {
            return false;
        };
        if row.driving {
            return false;
        }
        row.driving = true;
        true
    }

    /// Release one row's driver.
    pub(super) fn stop_driving(&mut self, key: &str) {
        if let Some(row) = self.rows.get_mut(key) {
            row.driving = false;
        }
    }

    /// Next completed fragment to submit.
    pub(super) fn begin(&mut self, key: &str) -> Option<String> {
        self.rows.get_mut(key)?.controller.begin()
    }

    /// Adopt one completed translation.
    pub(super) fn settle(&mut self, key: &str, translated: String) {
        if let Some(row) = self.rows.get_mut(key) {
            row.controller.settle(translated);
        }
    }

    /// Mark the row's request failed until an explicit retry.
    pub(super) fn fail(&mut self, key: &str) {
        if let Some(row) = self.rows.get_mut(key) {
            row.controller.fail();
        }
    }

    /// Retry a failed row.
    pub(super) fn retry(&mut self, key: &str) {
        if let Some(row) = self.rows.get_mut(key) {
            row.controller.retry();
        }
    }

    /// Flip one row between the translated and the original body.
    pub(super) fn toggle_original(&mut self, key: &str) {
        if let Some(row) = self.rows.get_mut(key) {
            if !row.controller.failed() {
                row.original = !row.original;
            }
        }
    }

    /// Display state of one row, or `None` before its preferences were read.
    pub(super) fn view(&self, key: &str) -> Option<Body> {
        let row = self.rows.get(key)?;
        let state = row.controller.view();
        let original = row.original || state.failed;
        Some(Body {
            text: if original {
                row.source.clone()
            } else {
                state.text
            },
            pending: state.pending,
            failed: state.failed,
            original,
        })
    }

    /// Follow the resolved target language. A change drops every row, as the
    /// oracle's `TranslationBody` builds a new controller when its
    /// `targetLanguage` changes, so the bodies translate again. Returns
    /// whether rows were dropped.
    pub(super) fn follow_language(&mut self, language: &str) -> bool {
        if self.language.as_deref() == Some(language) {
            return false;
        }
        let changed = self.language.is_some();
        self.language = Some(language.to_owned());
        if changed {
            self.rows.clear();
            self.needs.borrow_mut().clear();
            self.epoch += 1;
        }
        changed
    }

    /// Generation of the current rows.
    pub(super) fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Invalidate active drivers and any metadata read started before this change.
    /// The next expanded reasoning body will discover the new route lazily.
    fn invalidate(&mut self) {
        let epoch = self.epoch + 1;
        *self = Self { epoch, ..Self::default() };
    }

    /// Preferences the next request must carry.
    pub(super) fn preferences(&self) -> Option<Preferences> {
        self.preferences.clone()
    }

    /// Whether a bundle and limits read is in flight.
    pub(super) fn loading(&self) -> bool {
        self.loading
    }

    /// Begin the bundle and limits read.
    pub(super) fn begin_load(&mut self) {
        self.loading = true;
    }

    /// Adopt the discovery answer.
    pub(super) fn settle_load(&mut self, enabled: Option<bool>, preferences: Option<Preferences>) {
        self.loading = false;
        self.enabled = enabled;
        self.preferences = preferences;
        if !self.gated() {
            self.rows.clear();
            self.needs.borrow_mut().clear();
        }
    }
}

impl Hero {
    pub(super) fn refresh_cot_translation(&mut self, name: &str, ns: Option<&str>, cx: &mut gpui::Context<Self>) {
        if name == "connection/reset" || name == "plugin-manager/changed"
            || (name == "settings/document-updated" && ns.is_none_or(|ns| ns == SETTINGS_NS))
        {
            self.cot.invalidate();
            cx.notify();
        }
    }

    /// Load the bundle state and translation preferences after discovery or invalidation.
    fn load_cot_translation(&mut self, cx: &mut gpui::Context<Self>) {
        self.cot.begin_load();
        let epoch = self.cot.epoch();
        cx.spawn(async move |hero, cx| {
            let enabled = transport::unary::<Value>("pluginManager/listBundles", json!({}))
                .await
                .ok()
                .and_then(|value| {
                    dsh_client_ui_plugin_manager::units::u153b::wire::bundles(value).ok()
                })
                .map(|bundles| {
                    bundles
                        .iter()
                        .any(|bundle| bundle.name == BUNDLE && bundle.enabled)
                });
            let preferences = match enabled {
                Some(true) => transport::unary::<LimitsWire>(LIMITS, json!({}))
                    .await
                    .ok()
                    .map(LimitsWire::preferences),
                _ => None,
            };
            let _ = hero.update(cx, |hero, cx| {
                if hero.cot.epoch() != epoch { return; }
                hero.cot.settle_load(enabled, preferences);
                cx.notify();
            });
        })
        .detach();
    }

    /// Start one row's request chain when its driver is idle.
    fn drive_cot(&mut self, key: &str, cx: &mut gpui::Context<Self>) {
        let Some(preferences) = self.cot.preferences() else {
            return;
        };
        if !self.cot.mark_driving(key) {
            return;
        }
        let session = self.turn.session.clone();
        let locale = cx.global::<Catalog>().locale();
        let epoch = self.cot.epoch();
        let owned = key.to_owned();
        cx.spawn(async move |hero, cx| {
            loop {
                let Some(source) = hero
                    .update(cx, |hero, _| {
                        (hero.cot.epoch() == epoch).then(|| hero.cot.begin(&owned)).flatten()
                    })
                    .ok()
                    .flatten()
                else {
                    break;
                };
                let args = translate_args(&source, &preferences, locale, session.as_deref());
                match transport::unary::<String>(TRANSLATE, args).await {
                    Ok(translated) => {
                        let _ = hero.update(cx, |hero, cx| {
                            if hero.cot.epoch() == epoch {
                                hero.cot.settle(&owned, translated);
                                cx.notify();
                            }
                        });
                    }
                    Err(error) => {
                        // The oracle publishes no provider message, only failure.
                        log::warn!("cot translation request failed: {error}");
                        let _ = hero.update(cx, |hero, cx| {
                            if hero.cot.epoch() == epoch {
                                hero.cot.fail(&owned);
                                cx.notify();
                            }
                        });
                        break;
                    }
                }
            }
            let _ = hero.update(cx, |hero, cx| {
                if hero.cot.epoch() == epoch {
                    hero.cot.stop_driving(&owned);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Adopt render-path requests, then translate them.
    pub(super) fn pump_cot_translation(&mut self, cx: &mut gpui::Context<Self>) {
        if let Some(preferences) = self.cot.preferences() {
            let locale = cx.global::<Catalog>().locale();
            if self.cot.follow_language(target_language(&preferences, locale)) {
                cx.notify();
                return;
            }
        }
        let needs = self.cot.take_needs();
        if needs.is_empty() {
            return;
        }
        if self.cot.enabled.is_none() && !self.cot.loading() {
            self.load_cot_translation(cx);
            // The discovery read re-queues the rows when it answers.
            return;
        }
        if !self.cot.gated() {
            return;
        }
        for need in needs {
            if self.cot.adopt(&need) {
                self.drive_cot(&need.key, cx);
            }
        }
        cx.notify();
    }

    /// Flip one expanded Think row between translation and original.
    pub(super) fn toggle_cot_original(&mut self, key: &str, cx: &mut gpui::Context<Self>) {
        self.cot.toggle_original(key);
        cx.notify();
    }

    /// Retry one failed row.
    pub(super) fn retry_cot(&mut self, key: &str, cx: &mut gpui::Context<Self>) {
        self.cot.retry(key);
        self.drive_cot(key, cx);
        cx.notify();
    }
}

/// One compact ghost control, the oracle `Button size="sm" variant="ghost"`.
fn ghost_button(id: String, label: SharedString, cx: &App) -> Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(SharedString::from(id))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(radius::SM))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .whitespace_nowrap()
        .text_color(p.alias_label_tertiary)
        .cursor_pointer()
        .hover(move |style| {
            style
                .bg(p.alias_interactive_bg_hover)
                .text_color(p.alias_label_secondary)
        })
        .active(move |style| {
            style
                .bg(p.alias_interactive_bg_active)
                .text_color(p.alias_label_secondary)
        })
        .child(label)
}

/// The translated reasoning body of one expanded Think row.
///
/// The oracle registers `conversation.chat.reasoning.body` only while the
/// bundle is enabled, so a gated row replaces the plain body with the toolbar
/// and either the translated or the original Markdown; an ungated one keeps the
/// plain body and is never queued for translation.
pub(super) fn body(
    key: &str,
    text: &str,
    running: bool,
    pace: Option<&super::stream::Pace>,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let Some(entity) = hero.upgrade() else {
        return md::render_compact(text, key, !running, pace, cx);
    };
    let state = entity.read(cx);
    let plain = || md::render_compact(text, key, !running, pace, cx);
    if state.cot.enabled == Some(false) {
        return plain();
    }
    // Queue before the gate check: an unknown bundle is discovered from here.
    state.cot.need(key, text, running);
    let Some(view) = state.cot.view(key).filter(|_| state.cot.gated()) else {
        return plain();
    };
    let p = cx.theme().palette;
    let locale = cx.global::<Catalog>().locale();
    let failed = if state.cot.preferences().is_some_and(|saved| saved.provider == "llm") {
        "modelFailed"
    } else {
        locales::keys::FAILED
    };
    let copy = |key: &'static str| SharedString::from(locales::get(locale, key));
    let toggle_label = if view.original {
        copy(locales::keys::VIEW_TRANSLATION)
    } else {
        copy(locales::keys::VIEW_ORIGINAL)
    };
    let toggle = {
        let hero = hero.clone();
        let key = key.to_owned();
        let button = ghost_button(format!("{key}:cot-toggle"), toggle_label, cx)
            .ml(px(-10.0))
            .when(view.failed, |button| button.opacity(0.4));
        if view.failed {
            button
        } else {
            button.on_click(move |_, _, cx| {
                let _ = hero.update(cx, |hero, cx| hero.toggle_cot_original(&key, cx));
            })
        }
    };
    let toolbar = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(4.0))
        .min_h(px(28.0))
        .mb(px(4.0))
        .child(toggle)
        .when(view.pending, |toolbar| {
            toolbar.child(spinner(
                format!("{key}:cot-spinner"),
                14.0,
                p.alias_label_tertiary.into(),
            ))
        })
        .when(view.failed, |toolbar| {
            let hero = hero.clone();
            let key = key.to_owned();
            toolbar
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .text_color(p.alias_label_primary)
                        .child(copy(failed)),
                )
                .child(
                    ghost_button(
                        format!("{key}:cot-retry"),
                        copy(locales::keys::RETRY),
                        cx,
                    )
                    .on_click(move |_, _, cx| {
                        let _ = hero.update(cx, |hero, cx| hero.retry_cot(&key, cx));
                    }),
                )
        });
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(toolbar)
        .child(md::render_compact(&view.text, key, !running, None, cx))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The request matches the oracle descriptor: one `request` object, the
    /// session id inside it, and an explicit target language kept as is.
    #[test]
    fn translate_args_wrap_the_request_like_the_oracle_descriptor() {
        let args = translate_args("思考", &preferences(), Locale::En, Some("s1"));
        assert_eq!(
            args,
            json!({"request": {
                "text": "思考",
                "provider": "bing",
                "targetLanguage": "zh",
                "sessionId": "s1",
            }})
        );
        let args = translate_args("x", &preferences(), Locale::En, None);
        assert!(args["request"].get("sessionId").is_none());
        assert_eq!(args.as_object().map(|args| args.len()), Some(1));
    }

    /// `auto` is never sent: it resolves to the active UI locale.
    #[test]
    fn auto_target_language_follows_the_ui_locale() {
        let auto = Preferences {
            target_language: "auto".to_owned(),
            ..preferences()
        };
        let args = translate_args("x", &auto, Locale::Ja, None);
        assert_eq!(args["request"]["targetLanguage"], json!("ja"));
    }

    fn preferences() -> Preferences {
        Preferences {
            provider: "bing".to_owned(),
            target_language: "zh".to_owned(),
            max_text_chars: 4000,
        }
    }

    fn seat() -> Seat {
        let mut seat = Seat::default();
        seat.settle_load(Some(true), Some(preferences()));
        seat
    }

    fn need(key: &str, text: &str, running: bool) -> Need {
        Need {
            key: key.to_owned(),
            text: text.to_owned(),
            running,
        }
    }

    /// Nothing is queued until the bundle list is known, and a disabled bundle
    /// never queues.
    #[test]
    fn queueing_follows_the_bundle_gate() {
        let mut seat = Seat::default();
        seat.need("row", "First", false);
        assert_eq!(seat.take_needs().len(), 1, "unknown bundle is discovered");
        seat.settle_load(Some(false), None);
        seat.need("row", "First", false);
        assert!(seat.take_needs().is_empty(), "a disabled bundle stays off");
        let mut seat = Seat::default();
        seat.begin_load();
        seat.need("row", "First", false);
        assert!(seat.take_needs().is_empty(), "an in-flight read is not re-queued");
        seat.settle_load(Some(true), Some(preferences()));
        seat.need("row", "First", false);
        assert_eq!(seat.take_needs().len(), 1);
    }

    /// The same source and streaming state is queued once.
    #[test]
    fn an_unchanged_row_is_queued_once_and_then_translated() {
        let mut seat = seat();
        let first = need("row", "First", false);
        seat.need("row", "First", false);
        seat.need("row", "First", false);
        assert_eq!(seat.take_needs(), vec![first.clone()]);
        assert!(seat.adopt(&first));
        seat.need("row", "First", false);
        assert!(
            seat.take_needs().is_empty(),
            "an adopted row with the same input is not queued again"
        );
        assert_eq!(seat.begin("row").as_deref(), Some("First"));
        seat.settle("row", "eins".to_owned());
        let view = seat.view("row").expect("gated row");
        assert_eq!(view.text, "eins");
        assert!(view.pending, "the driver is still in its request loop");
        assert_eq!(seat.begin("row"), None, "every completed fragment is cached");
        let view = seat.view("row").expect("gated row");
        assert!(!view.pending && !view.failed && !view.original);
    }

    /// The toggle only flips without a failure, and failure shows the original.
    #[test]
    fn a_new_target_language_translates_the_rows_again() {
        let mut seat = seat();
        assert!(!seat.follow_language("zh"), "the first language drops nothing");
        let first = need("row", "First", false);
        assert!(seat.adopt(&first));
        assert_eq!(seat.begin("row").as_deref(), Some("First"));
        seat.settle("row", "第一".to_owned());
        assert_eq!(seat.view("row").expect("view").text, "第一");
        let epoch = seat.epoch();
        assert!(!seat.follow_language("zh"), "the same language keeps the rows");

        assert!(seat.follow_language("en"));
        assert_ne!(seat.epoch(), epoch, "requests for the old language settle nothing");
        assert_eq!(seat.view("row"), None, "the old translation is gone");
        seat.need("row", "First", false);
        assert_eq!(seat.take_needs(), vec![first.clone()], "the row is queued again");
        assert!(seat.adopt(&first));
        assert_eq!(seat.begin("row").as_deref(), Some("First"));
    }

    #[test]
    fn the_toggle_and_failure_choose_the_original_body() {
        let mut seat = seat();
        let first = need("row", "First", false);
        assert!(seat.adopt(&first));
        seat.toggle_original("row");
        assert!(seat.view("row").expect("row").original);
        assert_eq!(seat.view("row").expect("row").text, "First");
        seat.toggle_original("row");
        assert!(!seat.view("row").expect("row").original);
        assert_eq!(seat.begin("row").as_deref(), Some("First"));
        seat.fail("row");
        let view = seat.view("row").expect("row");
        assert!(view.failed && view.original);
        assert_eq!(view.text, "First");
        seat.toggle_original("row");
        assert!(seat.view("row").expect("row").original, "failed rows stay original");
        seat.retry("row");
        assert!(!seat.view("row").expect("row").failed);
        assert_eq!(seat.begin("row").as_deref(), Some("First"));
    }

    /// A row whose source changed while streaming adopts the new tail.
    #[test]
    fn streaming_updates_are_adopted_and_finished_tails_translate() {
        let mut seat = seat();
        let first = need("row", "First\n\nTail", true);
        assert!(seat.adopt(&first));
        assert_eq!(seat.begin("row").as_deref(), Some("First"));
        seat.settle("row", "Eins".to_owned());
        let grown = need("row", "First\n\nTail grows", true);
        seat.need("row", "First\n\nTail grows", true);
        assert_eq!(seat.take_needs(), vec![grown.clone()]);
        assert!(seat.adopt(&grown));
        let view = seat.view("row").expect("row");
        assert_eq!(view.text, "Eins\n\nTail grows");
        let finished = need("row", "First\n\nTail grows", false);
        assert!(seat.adopt(&finished));
        assert_eq!(seat.begin("row").as_deref(), Some("Tail grows"));
    }

    #[test]
    fn accepted_preference_changes_retire_old_drivers_and_rediscover_lazily() {
        let mut seat = seat();
        seat.adopt(&need("row", "First", false));
        let before = seat.epoch();
        seat.invalidate();
        assert_ne!(seat.epoch(), before);
        assert!(!seat.gated() && seat.view("row").is_none());
        assert!(seat.take_needs().is_empty());
        seat.need("row", "First", false);
        assert_eq!(seat.take_needs().len(), 1);
    }

    /// A limits answer without preferences keeps the gate closed.
    #[test]
    fn a_failed_limits_read_keeps_the_gate_closed() {
        let mut seat = Seat::default();
        seat.settle_load(Some(true), None);
        assert!(!seat.gated());
        seat.need("row", "First", false);
        assert!(seat.take_needs().is_empty());
    }
}
