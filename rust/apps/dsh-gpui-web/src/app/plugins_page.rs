//! The Plugins page (oracle `ui-plugin-manager` `PluginManagerPage`): the
//! shared plugin-manager reducer and page renderer, with its effects performed
//! over the browser unary transport.
//!
//! User gestures enter the reducer `Manager`; the reducer emits
//! transport-neutral effects, which this adapter performs against the Host
//! `pluginManager` remote with object-shaped args. The four official settings
//! cards (Subagent, Web search, Agent loop, Shell) read `settings/describe`
//! and write `settings/mutate` themselves.

#[path = "cot_translation/settings.rs"]
mod translation;
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
mod cast;
mod detail;
mod forge;
mod inspector;
#[cfg(test)]
mod list_baseline;
mod mine;
mod mine_connectors;
mod preview;
mod scroll_places;
mod timeline;

use super::connector_accounts::{Accounts, Target as AccountTarget};
use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::Duration;

use dsh_client_ui_plugin_manager::units::{
    u151a::{
        Dispatch, PageGesture, PageInput, SlotContent, item_enable_button, item_enable_switch,
        page_model::toast_hold_ms, render_plugin_manager_page,
    },
    u151b::logic::{EnableGuidance, enable_guidance},
    u153a::{
        config_ledger::{ConfigLedger, OfficialItem},
        detail::{DetailFailure, DetailKey},
        view::RefreshToast,
    },
    u153b::{
        effects::{Action, Analytics, Effect, Event},
        manager::Manager,
        navigation::{Navigation, Origin, View},
        presentation::{notice_text, translate},
        protocol::{Availability, EntryId, FiberPhase, RequestId, TransportError, UpdateKind},
        state::{
            ConfirmedSpec, Notice, NoticeKind, PackageView, RegistryChoice, row_key,
        },
        wire,
    },
    u153c::{slots::Tab, versions::Disclosure},
};
use dsh_client_ui_plugin_market::units::{
    u157a::{
        locales,
        store::{DiscoverController, RetryFeedback},
        view::PageActions,
    },
    u157c::integration::{events as market_events, slots::DISCOVER_ID},
};
use dsh_client_ui_settings_agent_loop::units::u153c as agent_loop_card;
use dsh_client_ui_settings_shell::units::u159b as shell_card;
use dsh_client_ui_settings_subagent::units::u159b as subagent_card;
use dsh_client_ui_settings_web_search::units::u160c as web_search_card;
use dsh_ui_prelude::{
    ActiveTheme, Elevation, Locale,
    composer::{ComposerInput, ComposerInputEvent, Draft},
    gpui::{
        AnyElement, App, AsyncApp, Context, Entity, Render, Rgba, SharedString, Subscription,
        WeakEntity, Window, prelude::*,
    },
    icon,
    metrics::radius,
    px,
    scrollbar::Scrollbar,
};
use serde_json::{Value, json};

use dsh_client_ui_agent_preset::units::u154a::{
    AgentPresetCopy, AgentPresetOption, AgentPresetSettingsState, RosterStatus,
    create_plugin_menu_item,
};

use super::plugin_bridge::PluginsTarget;
use super::plugin_document::PluginDocument;
use super::shared_preferences;
use super::plugin_market::{MarketProbe, MarketRemote, MarketView, locale_seams, retry_feedback};
use crate::transport;

fn native_compatibility_key(name: &str, installed: bool, enabled: bool) -> Option<&'static str> {
    match (name, installed, enabled) {
        ("dsh-status-rotator", true, true) => Some("nativeWebComposerRequired"),
        _ => None,
    }
}

/// A failed Host call; the browser transport reports only a message.
struct HostRpcError {
    code: String,
    message: String,
}

type Call = Pin<Box<dyn Future<Output = Result<Value, HostRpcError>>>>;

/// One object-args unary Host call.
fn rpc(method: &'static str, args: Value) -> Call {
    Box::pin(async move {
        transport::unary::<Value>(method, args)
            .await
            .map_err(|message| HostRpcError {
                code: "transport".into(),
                message,
            })
    })
}

fn settings_mutate_args(ns: &str, ops: Value, expected_revision: Option<u64>) -> Value {
    let mut args = json!({ "ns": ns, "ops": ops });
    if let Some(revision) = expected_revision {
        args["expectedRevision"] = json!(revision);
    }
    args
}

/// Object args matching the oracle positional projection of
/// `pluginManager.setPluginEnabled(id, enabled)`.
fn set_plugin_enabled_args(id: &str, enabled: bool) -> Value {
    json!({ "id": id, "enabled": enabled })
}

/// Browser clock in milliseconds; `std::time` has no clock on wasm32.
fn clock_ms() -> f64 {
    crate::platform::date_now()
}

fn now_ms() -> u64 {
    clock_ms() as u64
}

fn css_ease(progress: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let bezier = |t: f32, a, b| {
        let inverse = 1.0 - t;
        3.0 * inverse * inverse * t * a + 3.0 * inverse * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..12 {
        let t = (low + high) / 2.0;
        if bezier(t, a.0, b.0) < progress {
            low = t;
        } else {
            high = t;
        }
    }
    bezier((low + high) / 2.0, a.1, b.1)
}

fn transport(error: HostRpcError) -> TransportError {
    TransportError {
        code: error.code,
        message: error.message,
    }
}

/// Fold an accepted write into the cards; recover the complete directory
/// after a refusal, matching ConfigFormController's recovery read.
async fn settle_settings_write(
    entity: &WeakEntity<PluginManagerSurface>,
    cx: &mut AsyncApp,
    result: Result<Value, HostRpcError>,
) -> bool {
    match result {
        Ok(value) => {
            let _ = entity.update(cx, |surface, cx| {
                surface.accept_settings_namespace(&value, cx)
            });
            true
        }
        Err(error) => {
            log::warn!("settings/mutate: {}", error.message);
            if let Ok(describe) = rpc("settings/describe", json!({})).await {
                let _ = entity.update(cx, |surface, cx| {
                    surface.apply_settings_describe(&describe, cx)
                });
            }
            false
        }
    }
}

fn read_registry_choice() -> Option<RegistryChoice> {
    let value = shared_preferences::get(shared_preferences::PLUGIN_REGISTRY)?;
    let value = serde_json::from_str::<Value>(&value).ok()?;
    match value.get("kind").and_then(Value::as_str) {
        Some("offered") => Some(RegistryChoice::Offered(
            value
                .get("registry")
                .and_then(|registry| {
                    if registry.is_null() {
                        Some(None)
                    } else {
                        registry.as_str().map(|text| Some(text.to_owned()))
                    }
                })
                .unwrap_or(None),
        )),
        Some("custom") => value
            .get("url")
            .and_then(Value::as_str)
            .map(|url| RegistryChoice::Custom(url.to_owned())),
        _ => None,
    }
}

fn write_registry_choice(choice: &RegistryChoice) {
    let value = match choice {
        RegistryChoice::Offered(registry) => json!({ "kind": "offered", "registry": registry }),
        RegistryChoice::Custom(url) => json!({ "kind": "custom", "url": url }),
    };
    shared_preferences::set(shared_preferences::PLUGIN_REGISTRY, value.to_string());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsInputTarget {
    AgentLoop,
    Shell(shell_card::ShellField),
    SubagentLimit(subagent_card::LimitField),
    Web(web_search_card::WebSearchField),
}

fn settings_input_target(id: &str) -> Option<SettingsInputTarget> {
    match id {
        agent_loop_card::INPUT_ID => Some(SettingsInputTarget::AgentLoop),
        shell_card::TIMEOUT_INPUT_ID => Some(SettingsInputTarget::Shell(
            shell_card::ShellField::TimeoutMs,
        )),
        shell_card::OUTPUT_INPUT_ID => Some(SettingsInputTarget::Shell(
            shell_card::ShellField::MaxOutputBytes,
        )),
        "plugin-config-subagent-depth" => Some(SettingsInputTarget::SubagentLimit(
            subagent_card::LimitField::MaxDepth,
        )),
        "plugin-config-subagent-capacity" => Some(SettingsInputTarget::SubagentLimit(
            subagent_card::LimitField::MaxActiveSubagents,
        )),
        "plugin-config-web-search-count" => Some(SettingsInputTarget::Web(
            web_search_card::WebSearchField::Count,
        )),
        "plugin-config-web-search-key" => Some(SettingsInputTarget::Web(
            web_search_card::WebSearchField::LegacyApiKey,
        )),
        "plugin-config-web-search-endpoint" => Some(SettingsInputTarget::Web(
            web_search_card::WebSearchField::MessagesBaseUrl,
        )),
        "plugin-config-web-search-max-uses" => Some(SettingsInputTarget::Web(
            web_search_card::WebSearchField::MaxUses,
        )),
        _ => None,
    }
}

const SETTINGS_INPUT_IDS: [&str; 9] = [
    agent_loop_card::INPUT_ID,
    shell_card::TIMEOUT_INPUT_ID,
    shell_card::OUTPUT_INPUT_ID,
    "plugin-config-subagent-depth",
    "plugin-config-subagent-capacity",
    "plugin-config-web-search-count",
    "plugin-config-web-search-key",
    "plugin-config-web-search-endpoint",
    "plugin-config-web-search-max-uses",
];

/// Composer-backed native input seat shared by the four settings cards. The
/// cards own copy, state, and layout; this object supplies the platform text
/// control the oracle delegates to the settings field primitive.
#[derive(Clone, Default)]
struct SettingsInputSeat {
    inputs: HashMap<&'static str, Entity<ComposerInput>>,
}

impl SettingsInputSeat {
    #[allow(clippy::too_many_arguments)]
    fn render_native(
        &self,
        id: &'static str,
        text: &str,
        writable: bool,
        invalid: bool,
        height: f32,
        padding_x: f32,
        radius: f32,
        font_size: f32,
        line_height: f32,
        border_width: f32,
        border: Rgba,
        fill: Rgba,
        ink: Rgba,
        window: &Window,
        cx: &mut App,
    ) -> AnyElement {
        // The focused field takes the accent border; an invalid one keeps
        // its error border while focused.
        let focused = writable
            && self.inputs.get(id).is_some_and(|editor| {
                gpui::Focusable::focus_handle(editor.read(cx), cx).is_focused(window)
            });
        let border = if focused && !invalid {
            cx.theme().palette.alias_state_business_primary
        } else {
            border
        };
        let content: AnyElement = if writable {
            let Some(editor) = self.inputs.get(id) else {
                return dsh_ui_prelude::div().into_any_element();
            };
            if editor.read(cx).draft().text() != text {
                editor.update(cx, |input, cx| {
                    input.set_draft(Draft::new(text), cx);
                });
            }
            editor.clone().into_any_element()
        } else {
            dsh_ui_prelude::div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(text.to_owned())
                .into_any_element()
        };
        dsh_ui_prelude::div()
            .id(id)
            .w_full()
            .h(px(height))
            .px(px(padding_x))
            .flex()
            .items_center()
            .rounded(px(radius))
            .border(px(border_width))
            .border_color(border)
            .bg(fill)
            .text_size(px(font_size))
            .line_height(px(line_height))
            .text_color(ink)
            .when(!writable, |element| element.cursor_default().opacity(0.72))
            .when(invalid, |element| element)
            .child(content)
            .into_any_element()
    }
}

impl agent_loop_card::Input for SettingsInputSeat {
    fn render(
        &self,
        spec: agent_loop_card::InputSpec<'_>,
        _dispatch: &agent_loop_card::Dispatch,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.render_native(
            spec.id,
            spec.text,
            spec.writable,
            spec.invalid,
            // SettingsValueField's shared geometry, as for the subagent seat.
            36.0,
            spec.padding_x,
            spec.radius,
            spec.font_size,
            spec.line_height,
            1.0,
            spec.border,
            spec.fill,
            spec.ink,
            window,
            cx,
        )
    }
}

impl shell_card::Input for SettingsInputSeat {
    fn render(
        &self,
        spec: shell_card::InputSpec<'_>,
        _dispatch: &shell_card::Dispatch,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.render_native(
            spec.id,
            spec.text,
            spec.writable,
            spec.invalid,
            // SettingsValueField's shared geometry, as for the subagent seat.
            36.0,
            spec.padding_x,
            spec.radius,
            spec.font_size,
            spec.line_height,
            1.0,
            spec.border,
            spec.fill,
            spec.ink,
            window,
            cx,
        )
    }
}

impl subagent_card::Input for SettingsInputSeat {
    fn render(
        &self,
        spec: subagent_card::InputSpec<'_>,
        _dispatch: &subagent_card::Dispatch,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        // SettingsValueField's shared geometry: the oracle's subagent CSS sizes
        // layout, while the primitive owns the control itself.
        self.render_native(
            spec.id,
            spec.text,
            spec.writable,
            spec.invalid,
            36.0,
            12.0,
            12.0,
            13.0,
            19.5,
            1.0,
            spec.border,
            spec.fill,
            spec.ink,
            window,
            cx,
        )
    }
}

impl web_search_card::Input for SettingsInputSeat {
    fn render(
        &self,
        spec: web_search_card::InputSpec<'_>,
        _dispatch: &web_search_card::Dispatch,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.render_native(
            spec.id,
            spec.text,
            spec.writable,
            spec.invalid,
            36.0,
            12.0,
            12.0,
            13.0,
            19.5,
            1.0,
            spec.border,
            spec.fill,
            spec.ink,
            window,
            cx,
        )
    }
}

fn number_field(view: Option<&Value>, key: &str) -> Option<f64> {
    view?.get(key).and_then(Value::as_f64)
}

fn integer_field(view: Option<&Value>, key: &str) -> Option<i64> {
    view?.get(key).and_then(Value::as_i64)
}

fn string_field(view: Option<&Value>, key: &str) -> Option<String> {
    view?.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn user_has(view: Option<&Value>, key: &str) -> bool {
    view.and_then(Value::as_object)
        .is_some_and(|user| user.contains_key(key))
}

fn namespace_parts(view: &Value) -> (Option<&Value>, Option<&Value>, Option<&Value>, Option<u64>) {
    (
        view.get("value"),
        view.get("base"),
        view.get("user"),
        view.get("revision").and_then(Value::as_u64),
    )
}

fn object_availability(value: Option<&Value>) -> bool {
    value.is_some_and(|value| value.as_object().is_some())
}

/// Live Host changes the shell reacts to.
pub enum SurfaceEvent {
    /// The voice-input bundle was enabled or disabled without a restart.
    VoiceBundleApplied(bool),
    ForgeCommandCopied,
    /// An account operation started on the page ended, also after the page closed.
    AccountNotice(super::connector_accounts::Notice),
    /// Start a Creator draft.
    CreatePlugin,
}

/// Detail documents kept decoded at once; each bundle preview is one image.
const CACHED_DOCUMENTS: usize = 8;

/// One settled detail read.
enum DocumentRead {
    /// The bundle's document.
    Found(PluginDocument),
    /// The bundle has no document; the page shows no section for it.
    Absent,
    /// The Host's read failed; the page shows the reason beside a retry.
    Failed(DetailFailure),
}

/// Settled detail reads keyed as the Host reads them, so a revisited page reuses
/// its document and its decoded previews.
#[derive(Default)]
struct DocumentCache {
    entries: HashMap<DetailKey, DocumentRead>,
    /// Least recently used first.
    order: Vec<DetailKey>,
}

impl DocumentCache {
    fn contains(&self, key: &DetailKey) -> bool {
        self.entries.contains_key(key)
    }

    fn get(&mut self, key: &DetailKey) -> Option<&DocumentRead> {
        if !self.entries.contains_key(key) {
            return None;
        }
        self.order.retain(|seen| seen != key);
        self.order.push(key.clone());
        self.entries.get(key)
    }

    fn insert(&mut self, key: DetailKey, read: DocumentRead) {
        self.order.retain(|seen| seen != &key);
        self.order.push(key.clone());
        self.entries.insert(key, read);
        while self.order.len() > CACHED_DOCUMENTS {
            let evicted = self.order.remove(0);
            self.entries.remove(&evicted);
        }
    }

    fn remove(&mut self, key: &DetailKey) {
        self.entries.remove(key);
        self.order.retain(|seen| seen != key);
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

/// Oracle `DetailDocument` failure state: the localized reason beside a retry.
fn document_failure(
    failure: DetailFailure,
    locale: Locale,
    retry: Rc<dyn Fn(&mut Window, &mut App)>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let again = retry.clone();
    dsh_ui_prelude::div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(
            dsh_ui_prelude::div()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(p.alias_state_error_primary)
                .child(translate(locale.code(), failure.locale_key(), &[])),
        )
        .child(
            dsh_ui_prelude::div()
                .id(SharedString::from("plugin-detail-document-retry"))
                .flex_none()
                .cursor_pointer()
                .rounded(px(radius::SM))
                .border(px(0.5))
                .border_color(p.alias_border_l3)
                .px(px(10.0))
                .py(px(4.0))
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(p.alias_label_primary)
                .child(translate(locale.code(), "retry", &[]))
                .on_click(move |_, window, cx| again(window, cx)),
        )
        .into_any_element()
}

impl gpui::EventEmitter<SurfaceEvent> for PluginManagerSurface {}

/// Builds the Computer Use activation entry from its dismiss and
/// open-details actions.
pub(super) type CuaSetupFactory = Rc<
    dyn Fn(
        Rc<dyn Fn(&mut Window, &mut gpui::App)>,
        Rc<dyn Fn(&mut Window, &mut gpui::App)>,
        &mut gpui::App,
    ) -> gpui::AnyView,
>;

pub struct PluginManagerSurface {
    translation: translation::Settings,
    timeline: timeline::Settings,
    voice_card: Option<Entity<super::voice_settings::VoiceSettingsCard>>,
    read_aloud_card: Option<Entity<super::read_aloud::ReadAloudSettings>>,
    /// The Computer Use permission panel, set by the Hero that owns its state.
    pub(super) cua_card: Option<gpui::AnyView>,
    /// Builds the Computer Use activation entry from the page's dismiss and
    /// open-details actions; set by the Hero that owns the permission state.
    pub(super) cua_setup_factory: Option<CuaSetupFactory>,
    /// The Computer Use activation entry while the page shows it.
    cua_setup: Option<gpui::AnyView>,
    document_key: Option<DetailKey>,
    document_read: Option<gpui::Task<()>>,
    /// Settled detail reads keyed as the Host reads them; a revisited page reuses
    /// its read, as the source's detail store does.
    documents: DocumentCache,
    manager: Manager,
    navigation: Navigation,
    ledger: ConfigLedger,
    tabs: Vec<Tab>,
    discover: Option<Entity<MarketView>>,
    market_retry_feedback: RetryFeedback,
    connectors: Option<Entity<super::connectors::Controller>>,
    pub(super) accounts: Accounts,
    locale: Locale,
    dispatch: Dispatch,
    forge: forge::Settings,
    inspector: inspector::Settings,
    settings_writable: bool,
    settings_served: BTreeSet<String>,
    agent_loop: agent_loop_card::Controller,
    shell: shell_card::ShellCardController,
    subagent_limits: subagent_card::SubagentLimitsController,
    subagent_models: subagent_card::SubagentModelSelectionController,
    web_search: web_search_card::WebSearchCardController,
    settings_inputs: HashMap<&'static str, Entity<ComposerInput>>,
    settings_input_subscriptions: HashMap<&'static str, Subscription>,
    web_provider_read: u64,
    web_providers_loading: bool,
    web_credential_read: u64,
    web_credential_loading: bool,
    web_credential_ref: String,
    subagent_catalog_read: u64,
    subagent_catalog_loading: bool,
    install_spec_editor: Option<Entity<ComposerInput>>,
    install_spec_subscription: Option<Subscription>,
    install_registry_editor: Option<Entity<ComposerInput>>,
    install_registry_subscription: Option<Subscription>,
    row_filter_editors: HashMap<String, Entity<ComposerInput>>,
    row_filter_subscriptions: HashMap<String, Subscription>,
    row_filters: HashMap<String, String>,
    version_disclosures: HashMap<String, Disclosure>,
    install_guide_open: bool,
    /// The package field was created and takes focus on the next frame.
    install_spec_focus_pending: bool,
    notice_started: Option<(u64, f64)>,
    refresh_toast: RefreshToast,
    activated: Option<String>,
    viewport_width: f32,
    scroll: gpui::ScrollHandle,
    scroll_places: scroll_places::ScrollPlaces,
    scrollbar: Scrollbar,
    mine: mine::MineState,
    detail: dsh_client_ui_plugin_manager::units::u151a::detail_plan::DetailState,
    previews: preview::Previews,
    presets: AgentPresetSettingsState,
}

/// Render one third-party slot surface at its measured content size. A
/// zero-height entry still reserves one pixel while its runtime decides
/// whether the owner subject applies to it. Inline seats also use their
/// measured width; block seats span the detail column.
fn plugin_slot_surface(
    id: String,
    content: Value,
    fallback_height: f32,
    inline: bool,
) -> AnyElement {
    let measured = super::plugin_bridge::measure(&id);
    let height = measured.map_or(fallback_height, |(_, height)| height.max(1.0));
    let width = measured.map_or(120.0, |(width, _)| width.max(1.0));
    gpui::div()
        .when(inline, |element| element.w(gpui::px(width)))
        .when(!inline, |element| element.w_full())
        .h(gpui::px(height))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .child(super::plugin_bridge::surface(id, content.to_string()))
        .into_any_element()
}

fn plugin_list_surfaces(
    entries: &[super::plugin_bridge::SlotEntry],
    slot: &str,
    subject: &Value,
    id_prefix: &str,
    fallback_height: f32,
) -> Vec<AnyElement> {
    entries
        .iter()
        .filter(|entry| entry.slot == slot)
        .filter_map(|entry| {
            let entry_id = entry.id.as_ref()?;
            let content = json!({
                "kind": "slot",
                "slot": slot,
                "only": entry_id,
                "owner": { "subject": subject },
            });
            Some(plugin_slot_surface(
                format!("{id_prefix}-{entry_id}"),
                content,
                fallback_height,
                matches!(slot, "plugins.detail.actions" | "plugins.detail.badge"),
            ))
        })
        .collect()
}

impl PluginManagerSurface {
    pub fn new(
        locale: Locale,
        viewport_width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        static REQUESTS: AtomicU64 = AtomicU64::new(1);
        let manager = Manager::new(
            read_registry_choice(),
            move || {
                let sequence = REQUESTS.fetch_add(1, AtomicOrdering::Relaxed);
                RequestId(format!("gpui-{sequence}-{}", uuid::Uuid::new_v4()))
            },
            |left, right| left.cmp(right),
        );

        let entity = cx.entity();
        let dispatch: Dispatch = Rc::new(move |gesture, _window, cx| {
            let _ = entity.update(cx, |surface, cx| surface.gesture(gesture, cx));
        });
        let mut this = Self {
            translation: translation::Settings::default(),
            timeline: timeline::Settings::default(),
            voice_card: None,
            read_aloud_card: None,
            cua_card: None,
            cua_setup_factory: None,
            cua_setup: None,
            document_key: None,
            document_read: None,
            documents: DocumentCache::default(),
            manager,
            navigation: Navigation::default(),
            ledger: ConfigLedger::default(),
            tabs: Vec::new(),
            discover: None,
            market_retry_feedback: retry_feedback(locale, window, cx),
            connectors: None,
            accounts: Accounts::default(),
            locale,
            dispatch,
            forge: forge::Settings::default(),
            inspector: inspector::Settings::default(),
            settings_writable: false,
            settings_served: BTreeSet::new(),
            agent_loop: agent_loop_card::Controller::default(),
            shell: shell_card::ShellCardController::default(),
            subagent_limits: subagent_card::SubagentLimitsController::default(),
            subagent_models: subagent_card::SubagentModelSelectionController::default(),
            web_search: web_search_card::WebSearchCardController::default(),
            settings_inputs: HashMap::new(),
            settings_input_subscriptions: HashMap::new(),
            web_provider_read: 0,
            web_providers_loading: false,
            web_credential_read: 0,
            web_credential_loading: false,
            web_credential_ref: web_search_card::DEFAULT_API_KEY_REF.into(),
            subagent_catalog_read: 0,
            subagent_catalog_loading: false,
            install_spec_editor: None,
            install_spec_subscription: None,
            install_registry_editor: None,
            install_registry_subscription: None,
            row_filter_editors: HashMap::new(),
            row_filter_subscriptions: HashMap::new(),
            row_filters: HashMap::new(),
            version_disclosures: HashMap::new(),
            install_guide_open: false,
            install_spec_focus_pending: false,
            notice_started: None,
            refresh_toast: RefreshToast::default(),
            activated: None,
            viewport_width,
            scroll: Default::default(),
            scroll_places: Default::default(),
            scrollbar: Scrollbar::default(),
            mine: Default::default(),
            detail: Default::default(),
            previews: Default::default(),
            presets: Default::default(),
        };
        let effects = this.manager.act(Action::Load, now_ms());
        this.run_effects(effects, cx);
        this.load_settings_directory(cx);
        this
    }

    /// Adopt the loaded preset roster, which decides whether Creator is offered.
    pub(super) fn set_presets(&mut self, options: Vec<AgentPresetOption>, cx: &mut Context<Self>) {
        self.presets = AgentPresetSettingsState {
            status: RosterStatus::Ready,
            options,
            error: None,
        };
        cx.notify();
    }

    /// Open the Plugins main list, as the oracle `pluginNavigation.openList`.
    pub(super) fn show_list(&mut self, cx: &mut Context<Self>) {
        self.navigation.set_view(Default::default());
        cx.notify();
    }

    /// Open the Computer use item on the installed tab, not its package or
    /// its activation flow. Navigation is independent of the pending notice.
    pub(super) fn show_computer_use(&mut self, cx: &mut Context<Self>) {
        self.show_item(super::cua_authorize::ITEM, cx);
    }

    /// Open one of the app's own items there; without such an item the list shows.
    fn show_item(&mut self, id: &str, cx: &mut Context<Self>) {
        self.activated = None;
        self.navigation = Navigation {
            view: View::Item { id: id.into() },
            ..Navigation::default()
        };
        cx.notify();
    }

    pub(super) fn show_voice_bundle(&mut self, cx: &mut Context<Self>) {
        self.show_named_bundle(super::voice_settings::BUNDLE, cx);
    }

    pub(super) fn show_named_bundle(&mut self, name: &str, cx: &mut Context<Self>) {
        self.navigation = Navigation {
            view: View::Package {
                name: name.into(),
                origin: Default::default(),
            },
            ..Navigation::default()
        };
        cx.notify();
    }

    /// Read `settings/describe` for the official settings cards.
    fn load_settings_directory(&mut self, cx: &mut Context<Self>) {
        cx.spawn(
            async move |entity, cx| match rpc("settings/describe", json!({})).await {
                Ok(describe) => {
                    let _ = entity.update(cx, |surface, cx| {
                        surface.apply_settings_describe(&describe, cx)
                    });
                }
                Err(error) => log::warn!("settings/describe: {}", error.message),
            },
        )
        .detach();
    }

    /// Adopt one complete `settings/describe` answer.
    fn apply_settings_describe(&mut self, describe: &Value, cx: &mut Context<Self>) {
        let writable = describe
            .get("writable")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let namespaces = describe
            .get("namespaces")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.apply_settings_directory(&namespaces, writable, cx);
    }

    /// Replace the complete served-settings directory, the same ownership
    /// boundary as the oracle's config-forms `whileServed` mirror.
    pub fn apply_settings_directory(
        &mut self,
        namespaces: &[Value],
        writable: bool,
        cx: &mut Context<Self>,
    ) {
        self.settings_writable = writable;
        self.settings_served = namespaces
            .iter()
            .filter_map(|view| view.get("ns").and_then(Value::as_str).map(str::to_owned))
            .collect();
        for ns in [
            forge::GITHUB, forge::GITLAB, forge::WORKTREE,
            inspector::NS,
            agent_loop_card::NAMESPACE,
            shell_card::BASH_NS,
            shell_card::PWSH_NS,
            subagent_card::SUBAGENT_NS,
            subagent_card::SUBAGENT_MODEL_SELECTION_NS,
            web_search_card::WEB_NS,
            web_search_card::WEB_API_NS,
            web_search_card::WEB_SEARCH_NS,
            translation::NS,
            timeline::NS,
        ] {
            let view = namespaces
                .iter()
                .find(|candidate| candidate.get("ns").and_then(Value::as_str) == Some(ns));
            self.publish_settings_namespace(ns, view);
        }
        self.rebuild_official_items();
        self.refresh_settings_remotes(cx);
        cx.notify();
    }

    /// Fold one accepted namespace view into the staged controllers. Mutation
    /// responses carry no root writability, so the latest describe-owned bit
    /// remains the authority exactly as the shared mirror does.
    pub fn accept_settings_namespace(&mut self, view: &Value, cx: &mut Context<Self>) {
        let Some(ns) = view.get("ns").and_then(Value::as_str) else {
            return;
        };
        self.settings_served.insert(ns.to_owned());
        self.publish_settings_namespace(ns, Some(view));
        self.rebuild_official_items();
        self.refresh_settings_remotes(cx);
        cx.notify();
    }

    fn publish_settings_namespace(&mut self, ns: &str, view: Option<&Value>) {
        let writable = self.settings_writable;
        match ns {
            forge::GITHUB | forge::GITLAB | forge::WORKTREE => self.forge.publish(ns, view),
            inspector::NS => self.inspector.publish(view),
            agent_loop_card::NAMESPACE => {
                let snapshot = view.map_or_else(agent_loop_card::Snapshot::default, |view| {
                    let (value, base, user, revision) = namespace_parts(view);
                    agent_loop_card::Snapshot {
                        availability: if object_availability(value) {
                            agent_loop_card::Availability::Ready
                        } else {
                            agent_loop_card::Availability::Unavailable
                        },
                        writable,
                        revision,
                        value: number_field(value, agent_loop_card::FIELD),
                        base: number_field(base, agent_loop_card::FIELD),
                        user_has_field: user_has(user, agent_loop_card::FIELD),
                    }
                });
                self.agent_loop.publish_accepted(snapshot);
            }
            shell_card::BASH_NS | shell_card::PWSH_NS => {
                let active = if self.settings_served.contains(shell_card::PWSH_NS) {
                    shell_card::PWSH_NS
                } else {
                    shell_card::BASH_NS
                };
                if ns != active {
                    return;
                }
                let snapshot = view.map_or_else(shell_card::ShellSnapshot::default, |view| {
                    let (value, base, user, revision) = namespace_parts(view);
                    let field = |key| shell_card::FieldSnapshot {
                        value: number_field(value, key),
                        base: number_field(base, key),
                        user_has_field: user_has(user, key),
                    };
                    shell_card::ShellSnapshot {
                        availability: if object_availability(value) {
                            shell_card::Availability::Ready
                        } else {
                            shell_card::Availability::Unavailable
                        },
                        writable,
                        revision,
                        timeout_ms: field("timeoutMs"),
                        max_output_bytes: field("maxOutputBytes"),
                    }
                });
                self.shell.publish_accepted(snapshot);
            }
            subagent_card::SUBAGENT_NS => {
                let snapshot = view.map_or_else(subagent_card::LimitsSnapshot::default, |view| {
                    let (value, base, user, revision) = namespace_parts(view);
                    let field = |key| subagent_card::LimitFieldSnapshot {
                        value: integer_field(value, key),
                        base: integer_field(base, key),
                        user_has_field: user_has(user, key),
                    };
                    subagent_card::LimitsSnapshot {
                        availability: if object_availability(value) {
                            subagent_card::Availability::Ready
                        } else {
                            subagent_card::Availability::Unavailable
                        },
                        writable,
                        revision,
                        max_depth: field("maxDepth"),
                        max_active_subagents: field("maxActiveSubagents"),
                    }
                });
                self.subagent_limits.publish_accepted(snapshot);
            }
            subagent_card::SUBAGENT_MODEL_SELECTION_NS => {
                let snapshot =
                    view.map_or_else(subagent_card::ModelSelectionSnapshot::default, |view| {
                        let (value, _base, _user, revision) = namespace_parts(view);
                        let route = |item: &Value| {
                            let provider = item.get("provider")?.as_str()?;
                            let model = item.get("model")?.as_str()?;
                            (!provider.is_empty() && !model.is_empty()).then(|| {
                                subagent_card::AllowedSubagentModel {
                                    provider: provider.to_owned(),
                                    model: model.to_owned(),
                                }
                            })
                        };
                        let default_model = value.and_then(|v| v.get("defaultModel")).and_then(route);
                        let allowed_models = value
                            .and_then(|value| value.get("allowedModels"))
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(route)
                            .collect();
                        subagent_card::ModelSelectionSnapshot {
                            availability: if object_availability(value) {
                                subagent_card::Availability::Ready
                            } else {
                                subagent_card::Availability::Unavailable
                            },
                            writable,
                            revision,
                            enabled: value
                                .and_then(|value| value.get("enabled"))
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                            allowed_models,
                            default_model,
                        }
                    });
                self.subagent_models.publish_accepted(snapshot);
            }
            translation::NS => self.translation.publish(view),
            timeline::NS => self.timeline.publish(view),
            web_search_card::WEB_NS => {
                let snapshot =
                    view.map_or_else(web_search_card::WebNamespaceSnapshot::default, |view| {
                        let (value, base, _user, revision) = namespace_parts(view);
                        web_search_card::WebNamespaceSnapshot {
                            availability: if object_availability(value) {
                                web_search_card::Availability::Ready
                            } else {
                                web_search_card::Availability::Unavailable
                            },
                            writable,
                            revision,
                            search_provider: string_field(value, "searchProvider"),
                            base_search_provider: string_field(base, "searchProvider"),
                            fetch_provider: string_field(value, "fetchProvider"),
                            base_fetch_provider: string_field(base, "fetchProvider"),
                        }
                    });
                self.web_search.publish_web(snapshot);
            }
            web_search_card::WEB_API_NS => {
                let snapshot = view.map_or_else(web_search_card::WebApiSnapshot::default, |view| {
                    let (value, base, user, revision) = namespace_parts(view);
                    let billing = |key| {
                        string_field(value, key)
                            .and_then(|text| web_search_card::WebBilling::parse(&text))
                    };
                    let base_billing = |key| {
                        string_field(base, key)
                            .and_then(|text| web_search_card::WebBilling::parse(&text))
                    };
                    web_search_card::WebApiSnapshot {
                        availability: if object_availability(value) {
                            web_search_card::Availability::Ready
                        } else {
                            web_search_card::Availability::Unavailable
                        },
                        writable,
                        revision,
                        count: integer_field(value, "count"),
                        base_count: integer_field(base, "count"),
                        count_overridden: user_has(user, "count"),
                        search_billing: billing("searchBilling"),
                        base_search_billing: base_billing("searchBilling"),
                        search_billing_overridden: user_has(user, "searchBilling"),
                        fetch_billing: billing("fetchBilling"),
                        base_fetch_billing: base_billing("fetchBilling"),
                        fetch_billing_overridden: user_has(user, "fetchBilling"),
                        search_base_url: string_field(value, "searchBaseURL"),
                        search_api_key_env: string_field(value, "searchApiKeyEnv"),
                        fetch_base_url: string_field(value, "fetchBaseURL"),
                        fetch_api_key_env: string_field(value, "fetchApiKeyEnv"),
                    }
                });
                self.web_search.publish_api(snapshot);
            }
            web_search_card::WEB_SEARCH_NS => {
                let snapshot =
                    view.map_or_else(web_search_card::WebLegacySnapshot::default, |view| {
                        let (value, base, user, revision) = namespace_parts(view);
                        web_search_card::WebLegacySnapshot {
                            availability: if object_availability(value) {
                                web_search_card::Availability::Ready
                            } else {
                                web_search_card::Availability::Unavailable
                            },
                            writable,
                            revision,
                            api_key_env: string_field(value, "apiKeyEnv"),
                            base_url: string_field(value, "baseURL"),
                            base_base_url: string_field(base, "baseURL"),
                            base_url_overridden: user_has(user, "baseURL"),
                            max_uses: integer_field(value, "maxUses"),
                            base_max_uses: integer_field(base, "maxUses"),
                            max_uses_overridden: user_has(user, "maxUses"),
                        }
                    });
                let ref_name = snapshot
                    .api_key_env
                    .as_deref()
                    .filter(|text| !text.trim().is_empty())
                    .unwrap_or(web_search_card::DEFAULT_API_KEY_REF)
                    .to_owned();
                self.web_search.publish_legacy(snapshot);
                if ref_name != self.web_credential_ref {
                    self.web_credential_ref = ref_name;
                    // Unread: the next pass reads this key. An answer for the
                    // key before it is told apart by its name.
                    self.web_credential_read = 0;
                    self.web_credential_loading = false;
                    self.web_search
                        .publish_credential(web_search_card::CredentialStatus::default());
                }
            }
            _ => {}
        }
    }

    /// The Computer Use row (`ui-cua`): its entry, whether it is on, whether a
    /// change to it is running, and whether the page may change it.
    fn cua_row(&self) -> Option<(EntryId, bool, bool, bool)> {
        let snapshot = self.manager.snapshot();
        snapshot
            .packages
            .iter()
            .flat_map(|pkg| pkg.rows.iter())
            .find(|row| {
                row.declared.row_id == super::cua_authorize::ITEM
                    && row.declared.module_name == super::cua_authorize::ROW_MODULE
            })
            .and_then(|row| {
                let entry = row.declared.entry_id.clone()?;
                let busy = snapshot.busy.contains(&row_key(&entry));
                Some((entry, row.enabled, busy, row.read_only_reason.is_none()))
            })
    }

    fn rebuild_official_items(&mut self) {
        let locale = self.locale;
        let label = |lookup: fn(Locale, &str) -> Option<&'static str>, key| {
            lookup(locale, key).unwrap_or(key).to_owned()
        };
        let mut items = Vec::new();
        if self.settings_served.contains(subagent_card::SUBAGENT_NS)
            || self
                .settings_served
                .contains(subagent_card::SUBAGENT_MODEL_SELECTION_NS)
        {
            items.push((
                10,
                OfficialItem {
                    id: subagent_card::ENTRY_ID.into(),
                    label: label(subagent_card::locales::lookup, "subagentTitle"),
                    icon: None,
                },
            ));
        }
        if self.settings_served.contains(web_search_card::WEB_NS) {
            items.push((
                20,
                OfficialItem {
                    id: web_search_card::ENTRY_ID.into(),
                    label: label(web_search_card::locales::lookup, "title"),
                    icon: None,
                },
            ));
        }
        if self.settings_served.contains(agent_loop_card::NAMESPACE) {
            items.push((
                30,
                OfficialItem {
                    id: agent_loop_card::NAMESPACE.into(),
                    label: label(agent_loop_card::locales::lookup, "title"),
                    icon: None,
                },
            ));
        }
        if self.settings_served.contains(shell_card::BASH_NS)
            || self.settings_served.contains(shell_card::PWSH_NS)
        {
            items.push((
                40,
                OfficialItem {
                    id: shell_card::ENTRY_ID.into(),
                    label: label(shell_card::locales::lookup, "title"),
                    icon: None,
                },
            ));
        }
        items.sort_by_key(|(order, _)| *order);
        self.ledger.items = items.into_iter().map(|(_, item)| item).collect();
    }

    fn parse_provider_entries(
        value: &Value,
        key: &str,
    ) -> Option<Vec<web_search_card::WebProviderInfo>> {
        let entries = value.get(key)?.as_array()?;
        if entries.len() > 128 {
            return None;
        }
        entries
            .iter()
            .map(|entry| {
                let id = entry.get("id").and_then(Value::as_str)?;
                if id.len() > 512 {
                    return None;
                }
                let title = entry
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let description = entry.get("description").and_then(|description| {
                    if let Some(text) = description.as_str() {
                        Some(text.to_owned())
                    } else {
                        description
                            .get("en")
                            .and_then(Value::as_str)
                            .or_else(|| description.get("english").and_then(Value::as_str))
                            .map(str::to_owned)
                    }
                });
                if title.as_ref().is_some_and(|text| text.len() > 4096)
                    || description.as_ref().is_some_and(|text| text.len() > 8192)
                {
                    return None;
                }
                Some(web_search_card::WebProviderInfo {
                    id: id.to_owned(),
                    title,
                    description,
                })
            })
            .collect()
    }

    fn parse_provider_list(value: &Value) -> Option<web_search_card::ProviderList> {
        Some(web_search_card::ProviderList {
            search: Self::parse_provider_entries(value, "search")?,
            fetch: Self::parse_provider_entries(value, "fetch")?,
        })
    }

    fn parse_model_catalog(
        value: &Value,
    ) -> Option<(Vec<subagent_card::ModelProviderGroup>, bool)> {
        let groups = value.get("groups")?.as_array()?;
        if groups.len() > 64 {
            return None;
        }
        let groups = groups
            .iter()
            .map(|group| {
                let id = group.get("id").and_then(Value::as_str)?;
                let name = group.get("name").and_then(Value::as_str).unwrap_or(id);
                let models = group.get("models")?.as_array()?;
                if id.len() > 512 || name.len() > 4096 || models.len() > 256 {
                    return None;
                }
                let models = models
                    .iter()
                    .map(|model| {
                        let id = model.get("id").and_then(Value::as_str)?;
                        let name = model.get("name").and_then(Value::as_str).unwrap_or(id);
                        if id.len() > 512 || name.len() > 4096 {
                            return None;
                        }
                        Some(subagent_card::CatalogModel {
                            id: id.to_owned(),
                            name: name.to_owned(),
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(subagent_card::ModelProviderGroup {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    models,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let partial = value
            .get("failures")
            .and_then(Value::as_array)
            .is_some_and(|failures| !failures.is_empty());
        Some((groups, partial))
    }

    fn refresh_settings_remotes(&mut self, cx: &mut Context<Self>) {
        if self.settings_served.contains(web_search_card::WEB_NS) {
            if self.web_provider_read == 0 && !self.web_providers_loading {
                self.load_web_providers(cx);
            }
            if self.web_credential_read == 0 && !self.web_credential_loading {
                self.load_web_credential(cx);
            }
        }
        let models = self.subagent_models.state();
        if models.available
            && models.catalog_status == subagent_card::CatalogStatus::Idle
            && !self.subagent_catalog_loading
        {
            self.load_subagent_catalog(cx);
        }
    }

    fn load_web_providers(&mut self, cx: &mut Context<Self>) {
        if self.web_providers_loading {
            return;
        }
        self.web_providers_loading = true;
        self.web_search.set_providers_loading();
        self.web_provider_read = self.web_provider_read.saturating_add(1);
        let generation = self.web_provider_read;
        cx.spawn(async move |entity, cx| {
            let result = rpc("web/listProviders", json!({})).await;
            let _ = entity.update(cx, |surface, cx| {
                if generation != surface.web_provider_read {
                    return;
                }
                surface.web_providers_loading = false;
                match result
                    .ok()
                    .and_then(|value| Self::parse_provider_list(&value))
                {
                    Some(providers) => surface.web_search.publish_providers(providers),
                    None => surface.web_search.set_providers_failed(true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_web_credential(&mut self, cx: &mut Context<Self>) {
        if self.web_credential_loading {
            return;
        }
        self.web_credential_loading = true;
        self.web_credential_read = self.web_credential_read.saturating_add(1);
        let generation = self.web_credential_read;
        let reference = self.web_credential_ref.clone();
        cx.spawn(async move |entity, cx| {
            let result = rpc(
                "credentials/describe",
                json!({ "refs": [reference.clone()] }),
            )
            .await;
            let _ = entity.update(cx, |surface, cx| {
                if generation != surface.web_credential_read
                    || reference != surface.web_credential_ref
                {
                    return;
                }
                surface.web_credential_loading = false;
                if let Ok(value) = result {
                    let view = value.get(&reference);
                    surface
                        .web_search
                        .publish_credential(web_search_card::CredentialStatus {
                            configured: view
                                .and_then(|view| view.get("configured"))
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                            writable: view
                                .and_then(|view| view.get("writable"))
                                .and_then(Value::as_bool)
                                .unwrap_or(true),
                        });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn load_subagent_catalog(&mut self, cx: &mut Context<Self>) {
        if self.subagent_catalog_loading {
            return;
        }
        self.subagent_catalog_loading = true;
        self.subagent_catalog_read = self.subagent_catalog_read.saturating_add(1);
        let generation = self.subagent_catalog_read;
        self.subagent_models.set_catalog_loading();
        cx.spawn(async move |entity, cx| {
            let result = rpc("session/modelCatalog", json!({})).await;
            let _ = entity.update(cx, |surface, cx| {
                if generation != surface.subagent_catalog_read {
                    return;
                }
                surface.subagent_catalog_loading = false;
                match result
                    .ok()
                    .and_then(|value| Self::parse_model_catalog(&value))
                {
                    Some((groups, partial)) => {
                        surface.subagent_models.publish_catalog(groups, partial)
                    }
                    None => surface.subagent_models.set_catalog_error(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Host invalidation for the provider registry; mirrors the oracle's
    /// `web/providers-changed` subscription.
    pub fn web_providers_changed(&mut self, cx: &mut Context<Self>) {
        self.load_web_providers(cx);
    }

    pub fn web_credential_changed(&mut self, reference: &str, cx: &mut Context<Self>) {
        if reference == self.web_credential_ref {
            self.web_credential_loading = false;
            self.load_web_credential(cx);
        }
    }

    /// Host invalidation for adapter or settings-document changes feeding the
    /// model authorization catalog.
    pub fn subagent_catalog_changed(&mut self, cx: &mut Context<Self>) {
        self.subagent_catalog_read = self.subagent_catalog_read.saturating_add(1);
        self.subagent_catalog_loading = false;
        self.subagent_models.reset_connection();
        let state = self.subagent_models.state();
        if state.available {
            self.load_subagent_catalog(cx);
        }
        cx.notify();
    }

    pub fn host_event(&mut self, name: &str, args: &Value, cx: &mut Context<Self>) {
        if name == "connection/reset" {
            self.restart_forge_hosts(cx);
        }
        if matches!(name, "connection/reset" | "plugin-manager/changed") {
            self.refresh_forge_directory(None, cx);
        }
        if let Some(view) = &self.discover {
            match name {
                market_events::PLUGIN_MARKET_CHANGED => view.read(cx).controller.sources_changed(),
                market_events::PLUGIN_MANAGER_CHANGED => view.read(cx).controller.bundles_changed(),
                market_events::CONNECTION_RESET => {
                    let controller = &view.read(cx).controller;
                    controller.sources_changed();
                    controller.details_reset();
                }
                _ => {}
            }
        }
        let first = args.as_array().and_then(|values| values.first()).cloned();
        let event = match (name, first) {
            ("plugin-manager/install-state", Some(value)) => {
                wire::install_progress(value).ok().map(Event::Progress)
            }
            ("plugin-manager/install-log", Some(value)) => {
                wire::install_log(value).ok().map(Event::Log)
            }
            ("plugin-manager/update-state", Some(value)) => wire::update_progress(value)
                .ok()
                .map(|(request, step)| Event::UpdateProgress(request, step)),
            ("plugin-manager/changed", _) => {
                let effects = self.manager.host_changed();
                self.run_effects(effects, cx);
                return;
            }
            _ => None,
        };
        if let Some(event) = event {
            self.receive(event, cx);
        }
    }

    fn save_agent_loop(&mut self, cx: &mut Context<Self>) {
        let Some(mutation) = self.agent_loop.begin_save() else {
            return;
        };
        let op = match mutation.op {
            agent_loop_card::Operation::Set(value) => {
                json!({ "op": "set", "path": mutation.path, "value": value })
            }
            agent_loop_card::Operation::Unset => {
                json!({ "op": "unset", "path": mutation.path })
            }
        };
        let args = settings_mutate_args(
            agent_loop_card::NAMESPACE,
            json!([op]),
            mutation.expected_revision,
        );
        cx.spawn(async move |entity, cx| {
            let result = rpc("settings/mutate", args).await;
            let accepted = settle_settings_write(&entity, cx, result).await;
            let _ = entity.update(cx, |surface, cx| {
                surface.agent_loop.finish_save(accepted);
                cx.notify();
            });
        })
        .detach();
    }

    fn shell_namespace(&self) -> &'static str {
        if self.settings_served.contains(shell_card::PWSH_NS) {
            shell_card::PWSH_NS
        } else {
            shell_card::BASH_NS
        }
    }

    fn save_shell(&mut self, cx: &mut Context<Self>) {
        let Some(mutations) = self.shell.begin_save() else {
            return;
        };
        let ops: Vec<Value> = mutations
            .iter()
            .map(|mutation| match mutation.op {
                shell_card::Operation::Set(value) => {
                    json!({ "op": "set", "path": mutation.path, "value": value })
                }
                shell_card::Operation::Unset => {
                    json!({ "op": "unset", "path": mutation.path })
                }
            })
            .collect();
        let revision = mutations
            .first()
            .and_then(|mutation| mutation.expected_revision);
        let args = settings_mutate_args(self.shell_namespace(), json!(ops), revision);
        cx.spawn(async move |entity, cx| {
            let result = rpc("settings/mutate", args).await;
            let accepted = settle_settings_write(&entity, cx, result).await;
            let _ = entity.update(cx, |surface, cx| {
                surface.shell.finish_save(accepted);
                cx.notify();
            });
        })
        .detach();
    }

    fn save_subagent_limits(&mut self, cx: &mut Context<Self>) {
        let Some(mutations) = self.subagent_limits.begin_save() else {
            return;
        };
        let ops: Vec<Value> = mutations
            .iter()
            .map(|mutation| match mutation.op {
                subagent_card::LimitOperation::Set(value) => {
                    json!({ "op": "set", "path": mutation.path, "value": value })
                }
                subagent_card::LimitOperation::Unset => {
                    json!({ "op": "unset", "path": mutation.path })
                }
            })
            .collect();
        let revision = mutations
            .first()
            .and_then(|mutation| mutation.expected_revision);
        let args = settings_mutate_args(subagent_card::SUBAGENT_NS, json!(ops), revision);
        cx.spawn(async move |entity, cx| {
            let result = rpc("settings/mutate", args).await;
            let accepted = settle_settings_write(&entity, cx, result).await;
            let _ = entity.update(cx, |surface, cx| {
                surface.subagent_limits.finish_save(accepted);
                cx.notify();
            });
        })
        .detach();
    }

    fn save_subagent_models(&mut self, cx: &mut Context<Self>) {
        let Some(mutation) = self.subagent_models.begin_save() else {
            return;
        };
        let routes: Vec<Value> = mutation
            .allowed_models
            .iter()
            .map(|route| json!({ "provider": route.provider, "model": route.model }))
            .collect();
        let mut ops = vec![
            json!({ "op": "set", "path": ["enabled"], "value": mutation.enabled }),
            json!({ "op": "set", "path": ["allowedModels"], "value": routes }),
        ];
        if let Some(change) = mutation.default_change {
            ops.push(match change {
                subagent_card::DefaultModelChange::Unset => json!({
                    "op": "unset", "path": ["defaultModel"]
                }),
                subagent_card::DefaultModelChange::Set(route) => json!({
                    "op": "set", "path": ["defaultModel"],
                    "value": { "provider": route.provider, "model": route.model }
                }),
            });
        }
        let args = settings_mutate_args(
            subagent_card::SUBAGENT_MODEL_SELECTION_NS,
            Value::Array(ops),
            mutation.expected_revision,
        );
        cx.spawn(async move |entity, cx| {
            let result = rpc("settings/mutate", args).await;
            let accepted = settle_settings_write(&entity, cx, result).await;
            let _ = entity.update(cx, |surface, cx| {
                surface.subagent_models.finish_save(accepted);
                cx.notify();
            });
        })
        .detach();
    }

    fn save_subagent(&mut self, cx: &mut Context<Self>) {
        let limits = self.subagent_limits.state();
        let models = self.subagent_models.state();
        let shell = subagent_card::subagent_card_shell(&limits, &models);
        if !shell.available || !shell.writable || !shell.dirty || shell.invalid || shell.saving {
            return;
        }
        // The oracle invokes both owning form saves from the shared footer;
        // model authorization is invoked first, then limits.
        if models.available && models.dirty {
            self.save_subagent_models(cx);
        }
        if limits.available && limits.dirty {
            self.save_subagent_limits(cx);
        }
    }

    fn save_web_search(&mut self, cx: &mut Context<Self>) {
        let Some(mutations) = self.web_search.begin_save() else {
            return;
        };
        let mut api_ops = Vec::new();
        let mut api_revision = None;
        let mut legacy_ops = Vec::new();
        let mut legacy_revision = None;
        let mut provider_ops = Vec::new();
        let mut provider_revision = None;
        let mut credentials = Vec::new();
        for mutation in mutations {
            match mutation {
                web_search_card::SaveMutation::SetProvider {
                    capability,
                    provider,
                    expected_revision,
                } => {
                    provider_revision = expected_revision;
                    let field = match capability {
                        web_search_card::Capability::Search => "searchProvider",
                        web_search_card::Capability::Fetch => "fetchProvider",
                    };
                    provider_ops.push(match provider {
                        Some(provider) => {
                            json!({ "op": "set", "path": [field], "value": provider })
                        }
                        None => json!({ "op": "unset", "path": [field] }),
                    });
                }
                web_search_card::SaveMutation::SetCount {
                    value,
                    expected_revision,
                } => {
                    api_revision = expected_revision;
                    api_ops.push(match value {
                        Some(value) => json!({ "op": "set", "path": ["count"], "value": value }),
                        None => json!({ "op": "unset", "path": ["count"] }),
                    });
                }
                web_search_card::SaveMutation::SetBilling {
                    capability,
                    billing,
                    expected_revision,
                } => {
                    api_revision = expected_revision;
                    let field = match capability {
                        web_search_card::Capability::Search => "searchBilling",
                        web_search_card::Capability::Fetch => "fetchBilling",
                    };
                    api_ops.push(match billing {
                        Some(billing) => {
                            json!({ "op": "set", "path": [field], "value": billing.as_str() })
                        }
                        None => json!({ "op": "unset", "path": [field] }),
                    });
                }
                web_search_card::SaveMutation::SetLegacyBaseUrl {
                    value,
                    expected_revision,
                } => {
                    legacy_revision = expected_revision;
                    legacy_ops.push(match value {
                        Some(value) => json!({ "op": "set", "path": ["baseURL"], "value": value }),
                        None => json!({ "op": "unset", "path": ["baseURL"] }),
                    });
                }
                web_search_card::SaveMutation::SetLegacyMaxUses {
                    value,
                    expected_revision,
                } => {
                    legacy_revision = expected_revision;
                    legacy_ops.push(match value {
                        Some(value) => json!({ "op": "set", "path": ["maxUses"], "value": value }),
                        None => json!({ "op": "unset", "path": ["maxUses"] }),
                    });
                }
                web_search_card::SaveMutation::WriteCredential { ref_name, secret } => {
                    credentials.push((ref_name, secret));
                }
            }
        }

        let mut writes = Vec::new();
        if !api_ops.is_empty() {
            writes.push((web_search_card::WEB_API_NS, api_ops, api_revision));
        }
        if !legacy_ops.is_empty() {
            writes.push((web_search_card::WEB_SEARCH_NS, legacy_ops, legacy_revision));
        }
        if !provider_ops.is_empty() {
            writes.push((web_search_card::WEB_NS, provider_ops, provider_revision));
        }
        cx.spawn(async move |entity, cx| {
            let mut accepted = true;
            for (ns, ops, revision) in writes {
                let args = settings_mutate_args(ns, json!(ops), revision);
                let result = rpc("settings/mutate", args).await;
                accepted = settle_settings_write(&entity, cx, result).await;
                if !accepted {
                    break;
                }
            }
            if accepted {
                for (reference, secret) in credentials {
                    let write = transport::call(
                        "credentials/set",
                        json!({ "ref": reference, "value": secret }),
                    )
                    .await;
                    if write.is_err() {
                        accepted = false;
                        break;
                    }
                    let read = rpc(
                        "credentials/describe",
                        json!({ "refs": [reference.clone()] }),
                    )
                    .await;
                    let status = read.ok().and_then(|value| {
                        let view = value.get(&reference)?.clone();
                        Some(web_search_card::CredentialStatus {
                            configured: view.get("configured").and_then(Value::as_bool)?,
                            writable: view
                                .get("writable")
                                .and_then(Value::as_bool)
                                .unwrap_or(true),
                        })
                    });
                    let Some(status) = status else {
                        accepted = false;
                        break;
                    };
                    accepted = status.configured;
                    let _ = entity.update(cx, |surface, cx| {
                        surface.web_search.publish_credential(status);
                        cx.notify();
                    });
                    if !accepted {
                        break;
                    }
                }
            }
            let _ = entity.update(cx, |surface, cx| {
                surface.web_search.finish_save(accepted);
                cx.notify();
            });
        })
        .detach();
    }

    /// Render the four official plugin configuration cards through the same
    /// slot content boundary the native page consumes. The page remains
    /// feature-isolated: it receives elements, never the cards' controllers.
    fn render_config_slots(&mut self, window: &mut Window, cx: &mut Context<Self>) -> SlotContent {
        let mut slots = SlotContent::default();
        self.forge_slots(&mut slots, window, cx);
        self.inspector_slots(&mut slots, window, cx);
        let dismiss = self.dispatch.clone();
        let surface = cx.weak_entity();
        slots.add_actions.push(create_plugin_menu_item(
            &self.presets,
            &AgentPresetCopy::new(self.locale),
            Rc::new(move |window, cx| {
                dismiss(PageGesture::Manager(Action::CloseAddMenu), window, cx);
            }),
            Rc::new(move |_, cx| {
                let _ = surface.update(cx, |_, cx| cx.emit(SurfaceEvent::CreatePlugin));
            }),
            cx,
        ));
        let input = self.settings_input_seat();
        let locale = self.locale;
        let summary =
            |text: &'static str| vec![dsh_ui_prelude::div().child(text).into_any_element()];
        let entity = cx.entity();

        for item in &self.ledger.items {
            match item.id.as_str() {
                subagent_card::ENTRY_ID => {
                    slots.item_summaries.insert(
                        item.id.clone(),
                        summary(subagent_card::render_summary(locale)),
                    );
                    let limits = self.subagent_limits.state();
                    let models = self.subagent_models.state();
                    let surface = entity.clone();
                    let dispatch: subagent_card::Dispatch = Rc::new(move |gesture, _window, cx| {
                        let _ = surface.update(cx, |surface, cx| {
                            surface.subagent_gesture(gesture, cx);
                        });
                    });
                    slots.item_pages.insert(
                        item.id.clone(),
                        vec![
                            subagent_card::render_page(
                                &limits, &models, locale, &input, &dispatch, window, cx,
                            )
                            .into_any_element(),
                        ],
                    );
                }
                web_search_card::ENTRY_ID => {
                    slots.item_summaries.insert(
                        item.id.clone(),
                        summary(web_search_card::render_summary(locale)),
                    );
                    let state = self.web_search.state();
                    let surface = entity.clone();
                    let dispatch: web_search_card::Dispatch =
                        Rc::new(move |gesture, _window, cx| {
                            let _ = surface.update(cx, |surface, cx| {
                                surface.web_search_gesture(gesture, cx);
                            });
                        });
                    slots.item_pages.insert(
                        item.id.clone(),
                        vec![
                            web_search_card::render_page(
                                &state, locale, &input, &dispatch, window, cx,
                            )
                            .into_any_element(),
                        ],
                    );
                }
                agent_loop_card::NAMESPACE => {
                    slots.item_summaries.insert(
                        item.id.clone(),
                        summary(agent_loop_card::render_summary(locale)),
                    );
                    let state = self.agent_loop.state();
                    let surface = entity.clone();
                    let dispatch: agent_loop_card::Dispatch =
                        Rc::new(move |gesture, _window, cx| {
                            let _ = surface.update(cx, |surface, cx| {
                                surface.agent_loop_gesture(gesture, cx);
                            });
                        });
                    slots.item_pages.insert(
                        item.id.clone(),
                        vec![
                            agent_loop_card::render_page(
                                &state, locale, &input, &dispatch, window, cx,
                            )
                            .into_any_element(),
                        ],
                    );
                }
                shell_card::ENTRY_ID => {
                    slots
                        .item_summaries
                        .insert(item.id.clone(), summary(shell_card::render_summary(locale)));
                    let state = self.shell.state();
                    let surface = entity.clone();
                    let dispatch: shell_card::Dispatch = Rc::new(move |gesture, _window, cx| {
                        let _ = surface.update(cx, |surface, cx| {
                            surface.shell_gesture(gesture, cx);
                        });
                    });
                    slots.item_pages.insert(
                        item.id.clone(),
                        vec![
                            shell_card::render_page(&state, locale, &input, &dispatch, window, cx)
                                .into_any_element(),
                        ],
                    );
                }
                super::cua_authorize::ITEM => {
                    use super::cua_authorize::locales::{get, keys};
                    let Some((entry, enabled, busy, writable)) = self.cua_row() else {
                        continue;
                    };
                    slots.item_summaries.insert(
                        item.id.clone(),
                        summary(get(locale, keys::COMPUTER_USE_DESCRIPTION)),
                    );
                    let surface = entity.clone();
                    let dispatch: Dispatch = Rc::new(move |gesture, _window, cx| {
                        let _ = surface.update(cx, |surface, cx| surface.gesture(gesture, cx));
                    });
                    // Its row has a switch; its open page has a button and the picture.
                    let open = matches!(&self.navigation.view, View::Item { id } if *id == item.id);
                    let control = if open {
                        let chinese = matches!(locale, Locale::Zh);
                        slots.preview = Some((super::cua_authorize::preview(chinese), 16.0 / 9.0));
                        item_enable_button(&item.id, entry, enabled, busy, writable, locale, dispatch, cx)
                    } else {
                        item_enable_switch(&item.id, entry, enabled, busy, writable, dispatch, cx)
                    };
                    slots.item_controls.insert(item.id.clone(), vec![control]);
                    // What holds whether Computer Use is on or off goes first, then
                    // the permission panel while it is on.
                    let mut page = Vec::new();
                    if enabled && let Some(card) = &self.cua_card {
                        page.push(card.clone().into_any_element());
                    }
                    slots.item_pages.insert(item.id.clone(), page);
                }
                _ => {}
            }
        }
        let voice_enabled = self
            .manager
            .snapshot()
            .packages
            .iter()
            .any(|pkg| pkg.name == super::voice_settings::BUNDLE && pkg.enabled);
        if voice_enabled {
            self.ledger
                .bundles
                .insert(super::voice_settings::BUNDLE.to_owned());
        } else {
            self.ledger.bundles.remove(super::voice_settings::BUNDLE);
        }
        // Computer use is an official item (oracle `plugins.item` id `ui-cua`,
        // order 50, after every built-in item) while its row is composed.
        self.ledger
            .items
            .retain(|item| item.id != super::cua_authorize::ITEM);
        if self.cua_card.is_some() && self.cua_row().is_some() {
            self.ledger.items.push(OfficialItem {
                id: super::cua_authorize::ITEM.into(),
                label: super::cua_authorize::locales::get(
                    self.locale,
                    super::cua_authorize::locales::keys::COMPUTER_USE,
                )
                .into(),
                icon: Some(cua_icon_source().to_owned()),
            });
        }
        let read_aloud_enabled = self
            .manager
            .snapshot()
            .packages
            .iter()
            .any(|pkg| pkg.name == super::read_aloud::BUNDLE && pkg.enabled);
        if read_aloud_enabled {
            self.ledger
                .bundles
                .insert(super::read_aloud::BUNDLE.to_owned());
        } else {
            self.ledger.bundles.remove(super::read_aloud::BUNDLE);
        }
        let read_aloud_detail = matches!(&self.navigation.view, View::Package { name, .. }
            if name == super::read_aloud::BUNDLE);
        if !read_aloud_enabled || !read_aloud_detail {
            self.read_aloud_card = None;
        } else if self.read_aloud_card.is_none() {
            self.read_aloud_card = super::read_aloud::ReadAloudSettings::open(cx);
        }
        let voice_detail = matches!(&self.navigation.view, View::Package { name, .. }
            if name == super::voice_settings::BUNDLE);
        slots.package_switch_overlays.insert(
            super::voice_settings::BUNDLE.to_owned(),
            gpui::canvas(
                |_, _, _| (),
                |bounds, (), _, _| {
                    crate::diagnostics::voice_switch_bounds(bounds);
                },
            )
            .absolute()
            .inset_0()
            .into_any_element(),
        );
        if !voice_enabled || !voice_detail {
            self.voice_card = None;
        } else if self.voice_card.is_none() {
            self.voice_card =
                Some(cx.new(|cx| super::voice_settings::VoiceSettingsCard::new(window, cx)));
        }
        let slot_entries = super::plugin_bridge::catalog_of(&[
            "plugins.bundle.activation",
            "plugins.bundle.config",
            "plugins.detail.actions",
            "plugins.detail.badge",
            "plugins.detail.section",
            "plugins.item",
            "plugins.row.config",
        ]);
        // Row configuration registration alone adds the row's configure affordance;
        // the surface itself is mounted only when that row's detail paints.
        for entry in slot_entries
            .iter()
            .filter(|entry| entry.slot == "plugins.row.config")
        {
            if let Some(key) = &entry.key {
                self.ledger.rows.insert(key.clone());
            }
        }

        let package_ref = |pkg: &dsh_client_ui_plugin_manager::units::u153b::state::PackageView| {
            json!({
                "name": pkg.name,
                "version": pkg.version,
                "installed": pkg.installed,
                "availability": match pkg.availability {
                    Availability::Installation => "installation",
                    Availability::Profile => "profile",
                    Availability::Missing => "missing",
                },
                "official": pkg.official,
                "enabled": pkg.enabled,
                "rows": pkg.rows.iter().map(|row| json!({
                    "rowId": row.declared.row_id,
                    "moduleName": row.declared.module_name,
                    "enabled": row.enabled,
                })).collect::<Vec<_>>(),
            })
        };

        // Third-party detail contributions and configuration surfaces. List
        // contributions are mounted one at a time through `only` so one
        // plugin cannot hide or reorder another plugin's entry.
        match &self.navigation.view {
            View::Package { name, .. } => {
                if let Some(pkg) = self
                    .manager
                    .snapshot()
                    .packages
                    .iter()
                    .find(|pkg| &pkg.name == name)
                {
                    let pkg_ref = package_ref(pkg);
                    let subject = json!({ "kind": "bundle", "pkg": pkg_ref });
                    slots.detail_actions.insert(
                        name.clone(),
                        plugin_list_surfaces(
                            &slot_entries,
                            "plugins.detail.actions",
                            &subject,
                            &format!("detail-actions-{name}"),
                            32.0,
                        ),
                    );
                    slots.detail_badges.insert(
                        name.clone(),
                        plugin_list_surfaces(
                            &slot_entries,
                            "plugins.detail.badge",
                            &subject,
                            &format!("detail-badge-{name}"),
                            20.0,
                        ),
                    );
                    let sections = slots.detail_sections.entry(name.clone()).or_default();
                    if let Some(key) = native_compatibility_key(name, pkg.installed, pkg.enabled) {
                        sections.push(
                            gpui::div()
                                .text_color(cx.theme().palette.alias_label_secondary)
                                .child(translate(locale.code(), key, &[]))
                                .into_any_element(),
                        );
                    }
                    if pkg.enabled && !pkg.official {
                        sections.extend(super::full_page::plugin_setting(name, cx));
                        sections.extend(super::full_page::approval_setting(name, cx));
                    }
                    sections.extend(plugin_list_surfaces(
                        &slot_entries,
                        "plugins.detail.section",
                        &subject,
                        &format!("detail-section-{name}"),
                        80.0,
                    ));
                    if !pkg.official && pkg.availability != Availability::Missing {
                        let unsupported =
                            super::plugin_mechanisms::installed(&pkg.name, pkg.version.as_deref());
                        let unsupported = if super::full_page::gets_original(name) { Vec::new() } else { unsupported };
                        if !unsupported.is_empty() {
                            let p = cx.theme().palette;
                            let tone = p.alias_state_error_primary;
                            slots.detail_badges.entry(name.clone()).or_default().insert(
                                0,
                                dsh_ui_prelude::div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .h(px(18.0))
                                    .px(px(7.0))
                                    .rounded_full()
                                    .bg(dsh_ui_prelude::gpui::Hsla::from(tone).opacity(0.1))
                                    .text_size(px(10.0))
                                    .line_height(px(10.0))
                                    .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM)
                                    .text_color(tone)
                                    .child(super::plugin_mechanisms::badge(self.locale))
                                    .into_any_element(),
                            );
                            let reasons = unsupported.into_iter().map(|mechanism| {
                                dsh_ui_prelude::div()
                                    .text_size(px(12.0))
                                    .line_height(px(18.0))
                                    .text_color(tone)
                                    .whitespace_normal()
                                    .child(super::plugin_mechanisms::reason(self.locale, mechanism))
                                    .into_any_element()
                            });
                            // Last, so that nothing moves as the setting above turns them on.
                            slots.detail_sections.entry(name.clone()).or_default().extend(reasons);
                        }
                    }
                }
                let registered = slot_entries.iter().any(|entry| {
                    entry.slot == "plugins.bundle.config"
                        && entry.key.as_deref() == Some(name.as_str())
                });
                if registered {
                    // The detail page shows bundle configs only for ledger bundles.
                    self.ledger.bundles.insert(name.clone());
                    let content = json!({
                        "kind": "slot",
                        "slot": "plugins.bundle.config",
                        "key": name,
                        "owner": { "view": "page" },
                    });
                    slots.bundle_configs.insert(
                        name.clone(),
                        vec![plugin_slot_surface(
                            format!("bundle-config-{name}"),
                            content,
                            40.0,
                            false,
                        )],
                    );
                }
            }
            View::Row { name, row_id, .. } => {
                if let Some(pkg) = self
                    .manager
                    .snapshot()
                    .packages
                    .iter()
                    .find(|pkg| &pkg.name == name)
                    && let Some(row) = pkg.rows.iter().find(|row| row.declared.row_id == *row_id)
                {
                    let pkg_ref = package_ref(pkg);
                    let row_ref = json!({
                        "rowId": row.declared.row_id,
                        "moduleName": row.declared.module_name,
                        "enabled": row.enabled,
                    });
                    let subject = json!({ "kind": "row", "pkg": pkg_ref, "row": row_ref });
                    let key = format!("{name}#{row_id}");
                    let detail_key = format!("row:{key}");
                    slots.detail_actions.insert(
                        detail_key.clone(),
                        plugin_list_surfaces(
                            &slot_entries,
                            "plugins.detail.actions",
                            &subject,
                            &format!("detail-actions-{key}"),
                            32.0,
                        ),
                    );
                    slots.detail_badges.insert(
                        detail_key.clone(),
                        plugin_list_surfaces(
                            &slot_entries,
                            "plugins.detail.badge",
                            &subject,
                            &format!("detail-badge-{key}"),
                            20.0,
                        ),
                    );
                    slots.detail_sections.insert(
                        detail_key,
                        plugin_list_surfaces(
                            &slot_entries,
                            "plugins.detail.section",
                            &subject,
                            &format!("detail-section-{key}"),
                            80.0,
                        ),
                    );
                    if slot_entries.iter().any(|entry| {
                        entry.slot == "plugins.row.config"
                            && entry.key.as_deref() == Some(key.as_str())
                    }) {
                        for (view, target) in [("page", true), ("summary", false)] {
                            let content = json!({
                                "kind": "slot",
                                "slot": "plugins.row.config",
                                "key": key,
                                "owner": { "view": view },
                            });
                            let element = plugin_slot_surface(
                                format!("row-config-{view}-{key}"),
                                content,
                                if view == "page" { 80.0 } else { 20.0 },
                                false,
                            );
                            if target {
                                slots.row_pages.insert(key.clone(), vec![element]);
                            } else {
                                slots.row_summaries.insert(key.clone(), vec![element]);
                            }
                        }
                    }
                }
            }
            View::Item { id } => {
                let subject = json!({ "kind": "item", "id": id });
                let detail_key = format!("item:{id}");
                slots.detail_actions.insert(
                    detail_key.clone(),
                    plugin_list_surfaces(
                        &slot_entries,
                        "plugins.detail.actions",
                        &subject,
                        &format!("detail-actions-item-{id}"),
                        32.0,
                    ),
                );
                slots.detail_badges.insert(
                    detail_key.clone(),
                    plugin_list_surfaces(
                        &slot_entries,
                        "plugins.detail.badge",
                        &subject,
                        &format!("detail-badge-item-{id}"),
                        20.0,
                    ),
                );
                slots.detail_sections.insert(
                    detail_key,
                    plugin_list_surfaces(
                        &slot_entries,
                        "plugins.detail.section",
                        &subject,
                        &format!("detail-section-item-{id}"),
                        80.0,
                    ),
                );
                for entry in slot_entries
                    .iter()
                    .filter(|entry| entry.slot == "plugins.item")
                {
                    let Some(entry_id) = &entry.id else { continue };
                    for (view, summary) in [("page", false), ("summary", true)] {
                        let content = json!({
                            "kind": "slot",
                            "slot": "plugins.item",
                            "only": entry_id,
                            "owner": { "view": view },
                        });
                        let element = plugin_slot_surface(
                            format!("plugin-item-{view}-{id}-{entry_id}"),
                            content,
                            if summary { 20.0 } else { 80.0 },
                            false,
                        );
                        if summary {
                            slots
                                .item_summaries
                                .entry(id.clone())
                                .or_default()
                                .push(element);
                        } else {
                            slots
                                .item_pages
                                .entry(id.clone())
                                .or_default()
                                .push(element);
                        }
                    }
                }
            }
            View::List | View::More | View::TabPage { .. } => {}
        }
        // A plugin's activation entry for the bundle just enabled, while that
        // bundle stays enabled and settled; the renderer seats it below the
        // Installed list.
        let snapshot = self.manager.snapshot();
        let mut registered: Vec<&str> = slot_entries
            .iter()
            .filter(|entry| entry.slot == "plugins.bundle.activation")
            .filter_map(|entry| entry.key.as_deref())
            .collect();
        // The native Computer Use client registers its activation entry here,
        // as the oracle's mount registers `PermissionSetup`.
        let cua_native = self.cua_setup_factory.is_some();
        if cua_native {
            registered.push(super::cua_authorize::ITEM);
        }
        if self.activated.as_deref() != Some(super::cua_authorize::ITEM) {
            self.cua_setup = None;
        }
        let cua_row = self.cua_row();
        if let Some(name) = self.activated.clone()
            && cua_native
            && name == super::cua_authorize::ITEM
            && let Some((_, cua_enabled, cua_busy, _)) = cua_row
            && enable_guidance(
                &name,
                cua_enabled,
                cua_busy,
                snapshot.install.open,
                &registered,
            ) == EnableGuidance::ActivationEntry
        {
            if self.cua_setup.is_none()
                && let Some(factory) = self.cua_setup_factory.clone()
            {
                let page = cx.weak_entity();
                let close = |open_details: bool| -> Rc<dyn Fn(&mut Window, &mut gpui::App)> {
                    let page = page.clone();
                    let name = name.clone();
                    Rc::new(move |_, cx| {
                        let _ = page.update(cx, |page, cx| {
                            page.activated = None;
                            page.cua_setup = None;
                            if open_details {
                                page.navigation.set_view(View::Item { id: name.clone() });
                                page.ensure_inputs(cx);
                            }
                            cx.notify();
                        });
                    })
                };
                self.cua_setup = Some(factory(close(false), close(true), cx));
            }
            if let Some(card) = &self.cua_setup {
                slots
                    .bundle_activations
                    .insert(name, vec![card.clone().into_any_element()]);
            }
        } else if let Some(name) = self.activated.clone()
            && enable_guidance(
                &name,
                snapshot
                    .packages
                    .iter()
                    .any(|pkg| pkg.name == name && pkg.enabled),
                snapshot.busy.contains(&name),
                snapshot.install.open,
                &registered,
            ) == EnableGuidance::ActivationEntry
        {
            let content = json!({
                "kind": "slot",
                "slot": "plugins.bundle.activation",
                "key": name,
                "owner": {
                    "packageName": name,
                    "onDismiss": { "$callback": "dismiss" },
                    "onOpenDetails": { "$callback": "openDetails" },
                },
            });
            let page = cx.weak_entity();
            let from_more = matches!(self.navigation.view, View::More);
            let handler: super::plugin_bridge::CallbackHandler = {
                let name = name.clone();
                Rc::new(move |callback, _, cx| {
                    let _ = page.update(cx, |page, cx| {
                        page.activated = None;
                        if callback == "openDetails" {
                            page.navigation.set_view(View::Package {
                                name: name.clone(),
                                origin: Origin { from_more, return_tab: None },
                            });
                            page.ensure_inputs(cx);
                        }
                        cx.notify();
                    });
                })
            };
            let id = format!("bundle-activation-{name}");
            let measured = super::plugin_bridge::measure(&id);
            // Content-height plugin seats use a control-height seed until
            // measurement; 1px would circularly measure its own clip.
            let height = measured.map_or(40.0, |(_, height)| height.max(1.0));
            slots.bundle_activations.insert(
                name,
                vec![gpui::div()
                    .w_full()
                    .h(gpui::px(height))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .child(super::plugin_bridge::surface_with_callbacks(id, content.to_string(), handler))
                    .into_any_element()],
            );
        }
        self.translation_slot(&mut slots, window, cx);
        self.timeline_slot(&mut slots, cx);
        if let Some(card) = &self.voice_card {
            slots.bundle_configs.insert(
                super::voice_settings::BUNDLE.to_owned(),
                vec![card.clone().into_any_element()],
            );
        }
        if let Some(card) = &self.read_aloud_card {
            slots.bundle_configs.insert(
                super::read_aloud::BUNDLE.to_owned(),
                vec![card.clone().into_any_element()],
            );
        }
        slots
    }

    fn clear_document(&mut self) {
        self.document_key = None;
        self.document_read = None;
        self.documents.clear();
        self.previews.clear();
    }

    pub(super) fn leave_page(&mut self) {
        self.accounts.leave();
        self.connectors = None;
        self.forge.unmount();
        self.inspector.unmount();
        self.translation.unmount();
        self.timeline.unmount();
        self.voice_card = None;
        self.read_aloud_card = None;
        self.clear_document();
    }

    /// An open registry package checks its versions once, as the original's
    /// Versions section does when it mounts. Without a check the section shows
    /// "Checking for updates".
    fn ensure_versions(&mut self, cx: &mut Context<Self>) {
        let View::Package { name, .. } = &self.navigation.view else {
            return;
        };
        let snapshot = self.manager.snapshot();
        let lists = |pkg: &PackageView| pkg.name == *name && pkg.update == Some(UpdateKind::Registry);
        if !snapshot.versions.contains_key(name) && snapshot.packages.iter().any(lists) {
            self.act(Action::EnsureVersions(name.clone()), cx);
        }
    }

    fn render_bundle_document(
        &mut self,
        slots: &mut SlotContent,
        cx: &mut Context<Self>,
    ) {
        let key = match &self.navigation.view {
            View::Package { name, .. } => self
                .manager
                .snapshot()
                .packages
                .iter()
                .find(|pkg| pkg.name == *name && pkg.availability != Availability::Missing)
                .map(|pkg| DetailKey::new(name, pkg.version.as_deref(), self.locale.code())),
            _ => None,
        };
        let Some(key) = key else {
            // Leaving a package page keeps its settled reads for the next visit;
            // only the page's own read identity goes.
            self.document_key = None;
            self.document_read = None;
            return;
        };
        if self.document_key.as_ref() != Some(&key) {
            self.document_key = Some(key.clone());
            self.document_read = None;
        }
        if !self.documents.contains(&key) && self.document_read.is_none() {
            let loading = key.clone();
            self.document_read = Some(cx.spawn(async move |this, cx| {
                let read = match PluginDocument::load(loading.clone()).await {
                    Ok(Some(document)) => DocumentRead::Found(document),
                    Ok(None) => DocumentRead::Absent,
                    Err(failure) => DocumentRead::Failed(failure),
                };
                let _ = this.update(cx, |surface, cx| {
                    surface.documents.insert(loading.clone(), read);
                    if surface.document_key.as_ref() == Some(&loading) {
                        surface.document_read = None;
                        cx.notify();
                    }
                });
            }));
        }
        let element = match self.documents.get(&key) {
            // A document that is only the picture in the head adds nothing.
            Some(DocumentRead::Found(document)) => (slots.preview.is_none() || !document.only_picture())
                .then(|| document.render_page(self.locale, cx)),
            Some(DocumentRead::Absent) => None,
            Some(DocumentRead::Failed(failure)) => {
                let failure = *failure;
                let entity = cx.entity().downgrade();
                let retry_key = key.clone();
                Some(document_failure(
                    failure,
                    self.locale,
                    Rc::new(move |window: &mut Window, cx: &mut App| {
                        let _ = entity.update(cx, |surface: &mut PluginManagerSurface, cx| {
                            surface.documents.remove(&retry_key);
                            if surface.document_key.as_ref() == Some(&retry_key) {
                                surface.document_read = None;
                            }
                            cx.notify();
                        });
                        window.refresh();
                    }),
                    cx,
                ))
            }
            None => Some(PluginDocument::loading(&key, cx)),
        };
        if let Some(element) = element {
            slots.bundle_documents.insert(key.name.clone(), vec![element]);
        }
    }

    fn ensure_settings_inputs(&mut self, cx: &mut Context<Self>) {
        for id in SETTINGS_INPUT_IDS {
            if self.settings_inputs.contains_key(id) {
                continue;
            }
            let editor = cx.new(|cx| {
                let mut input = ComposerInput::new(Draft::new(""), "", cx);
                input.inherit_text_size();
                input.set_secret(id == "plugin-config-web-search-key");
                input
            });
            let Some(target) = settings_input_target(id) else {
                continue;
            };
            let subscription = cx.subscribe(&editor, move |this, editor, event, cx| {
                if !matches!(event, ComposerInputEvent::DraftChanged) {
                    return;
                }
                let text = editor.read(cx).draft().text().to_owned();
                this.edit_settings_input(target, text, cx);
            });
            self.settings_inputs.insert(id, editor);
            self.settings_input_subscriptions.insert(id, subscription);
        }
    }

    fn settings_input_text(&self, target: SettingsInputTarget) -> String {
        match target {
            SettingsInputTarget::AgentLoop => self.agent_loop.state().text,
            SettingsInputTarget::Shell(shell_card::ShellField::TimeoutMs) => {
                self.shell.state().timeout_ms.text
            }
            SettingsInputTarget::Shell(shell_card::ShellField::MaxOutputBytes) => {
                self.shell.state().max_output_bytes.text
            }
            SettingsInputTarget::SubagentLimit(subagent_card::LimitField::MaxDepth) => {
                self.subagent_limits.state().max_depth.text
            }
            SettingsInputTarget::SubagentLimit(subagent_card::LimitField::MaxActiveSubagents) => {
                self.subagent_limits.state().max_active_subagents.text
            }
            SettingsInputTarget::Web(web_search_card::WebSearchField::Count) => {
                self.web_search.state().count.text
            }
            SettingsInputTarget::Web(web_search_card::WebSearchField::MessagesBaseUrl) => {
                self.web_search.state().messages_base_url.text
            }
            SettingsInputTarget::Web(web_search_card::WebSearchField::MaxUses) => {
                self.web_search.state().max_uses.text
            }
            SettingsInputTarget::Web(web_search_card::WebSearchField::LegacyApiKey) => self
                .web_search
                .state()
                .legacy_key
                .map(|key| key.text)
                .unwrap_or_default(),
        }
    }

    fn edit_settings_input(
        &mut self,
        target: SettingsInputTarget,
        text: String,
        cx: &mut Context<Self>,
    ) {
        if self.settings_input_text(target) == text {
            return;
        }
        match target {
            SettingsInputTarget::AgentLoop => self.agent_loop.edit(text),
            SettingsInputTarget::Shell(field) => self.shell.edit(field, text),
            SettingsInputTarget::SubagentLimit(field) => self.subagent_limits.edit(field, text),
            SettingsInputTarget::Web(field) => self.web_search.edit(field, text),
        }
        cx.notify();
    }

    fn settings_input_seat(&self) -> SettingsInputSeat {
        SettingsInputSeat {
            inputs: self.settings_inputs.clone(),
        }
    }

    fn agent_loop_gesture(&mut self, gesture: agent_loop_card::Gesture, cx: &mut Context<Self>) {
        match gesture {
            agent_loop_card::Gesture::Edit(text) => self.agent_loop.edit(text),
            agent_loop_card::Gesture::Reset => self.agent_loop.reset(),
            agent_loop_card::Gesture::Save => self.save_agent_loop(cx),
        }
        cx.notify();
    }

    fn shell_gesture(&mut self, gesture: shell_card::Gesture, cx: &mut Context<Self>) {
        match gesture {
            shell_card::Gesture::Edit { field, text } => self.shell.edit(field, text),
            shell_card::Gesture::Reset(field) => self.shell.reset_field(field),
            shell_card::Gesture::Save => self.save_shell(cx),
            shell_card::Gesture::Discard => self.shell.discard(),
        }
        cx.notify();
    }

    fn subagent_gesture(&mut self, gesture: subagent_card::Gesture, cx: &mut Context<Self>) {
        match gesture {
            subagent_card::Gesture::EditLimit { field, text } => {
                self.subagent_limits.edit(field, text)
            }
            subagent_card::Gesture::ResetLimit(field) => self.subagent_limits.reset_field(field),
            subagent_card::Gesture::ToggleEnabled => self.subagent_models.toggle_enabled(),
            subagent_card::Gesture::ToggleModel(key) => self.subagent_models.toggle_model(&key),
            subagent_card::Gesture::SelectDefault(route) => {
                self.subagent_models.select_default(route.as_deref())
            }
            subagent_card::Gesture::RetryCatalog => self.load_subagent_catalog(cx),
            subagent_card::Gesture::Save => self.save_subagent(cx),
            subagent_card::Gesture::Discard => {
                let saving =
                    self.subagent_limits.state().saving || self.subagent_models.state().saving;
                if !saving {
                    self.subagent_limits.discard();
                    self.subagent_models.discard();
                }
            }
        }
        let models = self.subagent_models.state();
        if models.available && models.catalog_status == subagent_card::CatalogStatus::Idle
        {
            self.load_subagent_catalog(cx);
        }
        cx.notify();
    }

    fn web_search_gesture(&mut self, gesture: web_search_card::Gesture, cx: &mut Context<Self>) {
        match gesture {
            web_search_card::Gesture::SelectProvider {
                capability,
                provider_id,
            } => self.web_search.select_provider(capability, provider_id),
            web_search_card::Gesture::SelectBilling {
                capability,
                billing,
            } => self.web_search.select_billing(capability, billing),
            web_search_card::Gesture::Edit { field, text } => self.web_search.edit(field, text),
            web_search_card::Gesture::ResetField(field) => self.web_search.reset_field(field),
            web_search_card::Gesture::RetryProviders => self.load_web_providers(cx),
            web_search_card::Gesture::Save => self.save_web_search(cx),
            web_search_card::Gesture::Discard => self.web_search.discard(),
        }
        cx.notify();
    }

    fn gesture(&mut self, gesture: PageGesture, cx: &mut Context<Self>) {
        match gesture {
            PageGesture::Manager(action) => {
                // The oracle offers a bundle's activation entry right after
                // enabling it, from its switch or from the install dialog.
                match &action {
                    Action::SetEnabled { package, enabled } => {
                        self.activated = enabled.then(|| package.clone());
                    }
                    Action::EnableInstalled => {
                        self.activated = self.manager.snapshot().install.installed.clone();
                    }
                    // rc.3's Computer use switch shows its setup after turning
                    // the feature on.
                    Action::SetRowEnabled { entry, enabled } => {
                        let cua = self
                            .cua_row()
                            .is_some_and(|(cua_entry, ..)| &cua_entry == entry);
                        if cua {
                            self.activated =
                                enabled.then(|| super::cua_authorize::ITEM.to_owned());
                        }
                    }
                    _ => {}
                }
                self.detail_follow(&action);
                // Closing the dialog after an install opens what it added.
                let added = (action == Action::CloseInstall)
                    .then(|| self.manager.snapshot().install.installed.clone())
                    .flatten();
                self.act(action, cx);
                if let Some(name) = added {
                    self.mine_open_installed(name);
                }
            }
            PageGesture::Navigate(view) => {
                // Opening a package card dismisses a pending activation entry.
                if matches!(view, View::Package { .. }) {
                    self.activated = None;
                }
                self.detail.close();
                self.navigation.set_view(view);
                cx.notify();
                self.ensure_inputs(cx);
            }
            PageGesture::Tab(tab) => {
                if tab == DISCOVER_ID {
                    self.navigation.set_view(View::List);
                    self.ensure_discover(cx);
                }
                self.navigation.set_tab(tab);
                cx.notify();
            }
            PageGesture::Activate(name) => {
                self.activated = name;
                cx.notify();
            }
            PageGesture::VersionDisclosure {
                package,
                prereleases,
            } => {
                let disclosure = self
                    .version_disclosures
                    .entry(package)
                    .or_insert(Disclosure {
                        open: false,
                        prereleases: false,
                    });
                if prereleases {
                    disclosure.prereleases = !disclosure.prereleases;
                } else {
                    disclosure.toggle();
                }
                cx.notify();
            }
            PageGesture::InstallGuideToggle => {
                self.install_guide_open = !self.install_guide_open;
                cx.notify();
            }
        }
    }

    fn act(&mut self, action: Action, cx: &mut Context<Self>) {
        let effects = self.manager.act(action, now_ms());
        self.run_effects(effects, cx);
        self.ensure_inputs(cx);
        cx.notify();
    }

    fn receive(&mut self, event: Event, cx: &mut Context<Self>) {
        let packages_changed = matches!(event, Event::Packages(..));
        let open_before = self.mine_open_package();
        let effects = self.manager.receive(event, now_ms());
        if packages_changed {
            self.update_discover_tab(cx);
        }
        self.run_effects(effects, cx);
        if packages_changed {
            self.mine_follow_packages(open_before, cx);
        }
        self.mine_follow_highlight();
        self.ensure_inputs(cx);
        cx.notify();
    }

    fn update_discover_tab(&mut self, cx: &mut Context<Self>) {
        let active = self.manager.snapshot().packages.iter().any(|bundle| {
            bundle.rows.iter().any(|row| {
                row.declared.module_name == "@deepseek-ai/dsh-client-ui-plugin-market"
                    && row.phase == Some(FiberPhase::Active)
            })
        });
        self.update_connectors_tab();
        let index = self.tabs.iter().position(|tab| tab.id == DISCOVER_ID);
        if active && index.is_none() {
            // Discover stands before Connectors, as rc.3 registers them.
            self.tabs.insert(
                0,
                Tab {
                    id: DISCOVER_ID.into(),
                    label: locales::message(self.locale.code(), "title", &[]),
                },
            );
        } else if !active && let Some(index) = index {
            self.tabs.remove(index);
            if let Some(view) = self.discover.take() {
                view.read(cx).controller.dispose();
            }
            if self.navigation.tab == DISCOVER_ID {
                self.navigation = Navigation::default();
            }
        }
    }

    fn account_service(&self) -> bool {
        let snapshot = self.manager.snapshot();
        snapshot.status == dsh_client_ui_plugin_manager::units::u153b::state::Status::Ready
            && snapshot.packages.iter().any(|bundle| bundle.enabled && bundle.rows.iter().any(|row| {
                row.declared.module_name == super::connector_accounts::BUNDLE
                    && row.phase == Some(FiberPhase::Active)
            }))
    }

    fn account_target(&self, cx: &App) -> Option<AccountTarget> {
        if !self.account_service() { return None; }
        let snapshot = self.manager.snapshot();
        let enabled = |name: &str| snapshot.packages.iter().any(|p| p.name == name && p.enabled)
            && !snapshot.busy.iter().any(|p| p == name);
        match &self.navigation.view {
            View::TabPage { tab, page } if tab == super::connectors::TAB => {
                self.connectors.as_ref()?.read(cx).account_target(page)
            }
            View::Package { name, .. } if enabled(name) => Some(AccountTarget::Bundle(name.clone())),
            View::List | View::More if !snapshot.install.open => self.activated.as_ref()
                .filter(|name| enabled(name)).cloned().map(AccountTarget::Activate),
            _ => None,
        }
    }

    pub(super) fn account_locale(&self) -> Locale { self.locale }

    pub(super) fn notify_account(&self, notice: super::connector_accounts::Notice, cx: &mut Context<Self>) {
        cx.emit(SurfaceEvent::AccountNotice(notice));
    }

    pub(super) fn finish_account_activation(&mut self, open: bool, cx: &mut Context<Self>) {
        if let Some(name) = self.activated.take() && open {
            let from_more = matches!(self.navigation.view, View::More);
            self.navigation.set_view(View::Package { name, origin: Origin { from_more, return_tab: None } });
            self.ensure_inputs(cx);
        }
    }

    /// rc.3's Connectors tab follows its bundle's client row.
    fn update_connectors_tab(&mut self) {
        let active = self.manager.snapshot().packages.iter().any(|bundle| {
            bundle.enabled
                && bundle.rows.iter().any(|row| {
                    row.declared.module_name == super::connectors::BUNDLE
                        && row.phase == Some(FiberPhase::Active)
                })
        });
        let index = self.tabs.iter().position(|tab| tab.id == super::connectors::TAB);
        if active && index.is_none() {
            self.tabs.push(Tab {
                id: super::connectors::TAB.into(),
                label: super::connectors::title(self.locale.code()),
            });
        } else if !active && let Some(index) = index {
            self.tabs.remove(index);
            if self.navigation.tab == super::connectors::TAB {
                self.navigation = Navigation::default();
            }
        }
    }

    /// The Connectors tab's requests: its own page, a bundle page, or a plugin manager action.
    fn ensure_connectors(&mut self, cx: &mut Context<Self>) {
        if self.connectors.is_some() { return; }
        let language = self.locale.code();
        let controller = cx.new(|cx| super::connectors::Controller::new(language, cx));
        cx.observe(&controller, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&controller, |this, sender, event: &super::connectors::Arrived, cx| {
            if this.connectors.as_ref() == Some(&sender) {
                this.open_server_page(event.0.clone(), cx);
            }
        }).detach();
        cx.subscribe(&controller, |this, sender, event: &super::connectors::Navigate, cx| {
            let shown = this.navigation.tab == super::connectors::TAB || this.connectors_listed();
            if this.connectors.as_ref() != Some(&sender) || !shown {
                return;
            }
            this.navigation.set_view(match &event.0 {
                Some(page) => View::TabPage { tab: super::connectors::TAB.into(), page: page.clone() },
                None => View::List,
            });
            cx.notify();
        }).detach();
        self.connectors = Some(controller);
    }

    fn connectors_dispatch(&self, cx: &mut Context<Self>) -> super::connectors::Dispatch {
        let surface = cx.weak_entity();
        Rc::new(move |intent, _, cx| {
            let _ = surface.update(cx, |surface, cx| {
                match intent {
                    super::connectors::Intent::OpenPage(page) => {
                        surface.navigation = Navigation {
                            tab: super::connectors::TAB.into(),
                            view: View::TabPage { tab: super::connectors::TAB.into(), page },
                        };
                    }
                    super::connectors::Intent::OpenPackage(name) if surface.connectors_listed() => {
                        surface.navigation.set_view(View::Package { name, origin: Origin::default() });
                        surface.ensure_inputs(cx);
                    }
                    super::connectors::Intent::OpenPackage(name) => {
                        surface.navigation = Navigation {
                            tab: "installed".into(),
                            view: View::Package {
                                name,
                                origin: Origin {
                                    from_more: false,
                                    return_tab: Some(super::connectors::TAB.into()),
                                },
                            },
                        };
                    }
                    super::connectors::Intent::Act(action) => surface.act(action, cx),
                }
                cx.notify();
            });
        })
    }

    fn ensure_discover(&mut self, cx: &mut Context<Self>) {
        if self.discover.is_some() || !self.tabs.iter().any(|tab| tab.id == DISCOVER_ID) {
            return;
        }
        let install = cx.weak_entity();
        let update = install.clone();
        let open = install.clone();
        let actions = PageActions {
            install: Rc::new(move |args, _, cx| {
                let _ = install.update(cx, |surface, cx| {
                    surface.act(
                        Action::InstallFrom {
                            spec: args.spec,
                            registry: args.registry,
                            confirmed: ConfirmedSpec {
                                title: args.title,
                                version: args.version,
                            },
                        },
                        cx,
                    )
                });
            }),
            update: Rc::new(move |args, _, cx| {
                let _ = update.update(cx, |surface, cx| {
                    surface.act(
                        Action::OpenGitUpdate {
                            package: args.package_name,
                            version: args.version,
                            spec: args.spec,
                        },
                        cx,
                    )
                });
            }),
            open_package: Rc::new(move |name, _, cx| {
                let _ = open.update(cx, |surface, cx| {
                    surface.navigation = Navigation {
                        tab: "installed".into(),
                        view: View::Package {
                            name,
                            origin: Origin {
                                from_more: false,
                                return_tab: Some(DISCOVER_ID.into()),
                            },
                        },
                    };
                    cx.notify();
                });
            }),
        };
        let seams = locale_seams(self.locale);
        let retry_feedback = self.market_retry_feedback.clone();
        self.discover = Some(cx.new(|cx| {
            let app = cx.to_async();
            let id = cx.entity_id();
            let controller = DiscoverController::new(
                MarketRemote,
                MarketProbe,
                crate::platform::page_origin,
                Rc::new(|future| {
                    crate::platform::spawn_local(future);
                }),
                retry_feedback,
                // Deferred: a click handler that changes the store still
                // holds the App borrow, so a synchronous update would panic.
                move || {
                    let app = app.clone();
                    crate::platform::spawn_local(async move {
                        let _ = app.update(|cx| cx.notify(id));
                    });
                },
            );
            MarketView::new(controller, actions, seams, cx)
        }));
    }

    fn run_effects(&mut self, effects: Vec<Effect>, cx: &mut Context<Self>) {
        for effect in effects {
            self.run_effect(effect, cx);
        }
    }

    fn answer<T>(
        result: Result<Value, HostRpcError>,
        decode: impl FnOnce(Value) -> Result<T, TransportError>,
    ) -> Result<T, TransportError> {
        match result {
            Ok(value) => decode(value),
            Err(error) => Err(transport(error)),
        }
    }

    fn settle<T>(
        cx: &mut Context<Self>,
        call: Call,
        decode: impl FnOnce(Value) -> Result<T, TransportError> + 'static,
        event: impl FnOnce(Result<T, TransportError>) -> Event + 'static,
    ) where
        T: 'static,
    {
        cx.spawn(async move |this, cx| {
            let answer = Self::answer(call.await, decode);
            let event = event(answer);
            let _ = this.update(cx, |surface, cx| surface.receive(event, cx));
        })
        .detach();
    }

    fn run_effect(&mut self, effect: Effect, cx: &mut Context<Self>) {
        match effect {
            Effect::ReadInventory(ticket) => {
                let call = rpc("pluginInventory/list", json!({}));
                Self::settle(cx, call, wire::management_available, move |answer| {
                    Event::Inventory(ticket, answer)
                });
            }
            Effect::ReadPackages(ticket) => {
                let bundles = rpc("pluginManager/listBundles", json!({}));
                let plugins = rpc("pluginManager/listPlugins", json!({}));
                cx.spawn(async move |this, cx| {
                    let (bundles, plugins) = futures::join!(bundles, plugins);
                    let answer = match (bundles, plugins) {
                        (Ok(bundles), Ok(plugins)) => {
                            match (wire::bundles(bundles), wire::plugins(plugins)) {
                                (Ok(bundles), Ok(plugins)) => Ok((bundles, plugins)),
                                (Err(error), _) | (_, Err(error)) => Err(error),
                            }
                        }
                        (Err(error), _) | (_, Err(error)) => Err(transport(error)),
                    };
                    let _ = this.update(cx, |surface, cx| {
                        surface.receive(Event::Packages(ticket, answer), cx)
                    });
                })
                .detach();
            }
            Effect::WaitRefresh { ticket, delay_ms } => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(delay_ms))
                        .await;
                    let _ = this.update(cx, |surface, cx| {
                        surface.receive(Event::RefreshTimer(ticket), cx)
                    });
                })
                .detach();
            }
            Effect::ReadRegistries(ticket) => {
                let call = rpc("pluginManager/registries", json!({}));
                Self::settle(cx, call, wire::registries, move |answer| {
                    Event::Registries(ticket, answer)
                });
            }
            Effect::ProbeFastest(ticket) => {
                let call = rpc("pluginRegistryProbe/fastest", json!({}));
                Self::settle(cx, call, wire::fastest, move |answer| {
                    Event::Fastest(ticket, answer)
                });
            }
            Effect::Inspect {
                ticket,
                spec,
                registry,
            } => {
                let call = rpc(
                    "pluginManager/inspect",
                    json!({ "spec": spec, "options": { "registry": registry } }),
                );
                Self::settle(cx, call, wire::inspection, move |answer| {
                    Event::Inspected(ticket, answer)
                });
            }
            Effect::AbortInspect(_) => {
                // Unary HTTP inspection cannot be aborted by this transport; the
                // reducer's ticket check discards the late reply, exactly as an
                // aborted oracle promise never settles into the store.
            }
            Effect::Install {
                request,
                spec,
                enabled,
                registry,
                save_exact,
                approved_builds,
            } => {
                let mut options = json!({
                    "enabled": enabled,
                    "requestId": request.0.clone(),
                    "registry": registry,
                });
                if let Some(save_exact) = save_exact {
                    options["saveExact"] = json!(save_exact);
                }
                if let Some(approved_builds) = approved_builds {
                    options["approvedBuilds"] = json!(approved_builds);
                }
                let call = rpc(
                    "pluginManager/installBundle",
                    json!({ "spec": spec, "options": options }),
                );
                Self::settle(cx, call, wire::change, move |answer| {
                    Event::Installed(request, answer)
                });
            }
            Effect::WaitForInstall(request) => {
                let args = json!({ "requestId": request.0.clone() });
                let call: Call = Box::pin(async move {
                    // No active result is a valid reply after reconnecting.
                    transport::unary_optional::<Value>("pluginManager/waitForInstall", args)
                        .await
                        .map(|reply| reply.unwrap_or(Value::Null))
                        .map_err(|message| HostRpcError { code: "transport".into(), message })
                });
                Self::settle(cx, call, wire::optional_change, move |answer| {
                    Event::Reconciled(request, answer)
                });
            }
            Effect::CancelInstall(request, ticket) => {
                let call = rpc(
                    "pluginManager/cancelInstall",
                    json!({ "requestId": request.0.clone() }),
                );
                Self::settle(cx, call, wire::cancellation, move |answer| {
                    Event::Cancelled(request, ticket, answer)
                });
            }
            Effect::SetEnabled {
                ticket,
                package,
                enabled,
            } => {
                let call = rpc(
                    "pluginManager/setBundleEnabled",
                    json!({ "name": package, "enabled": enabled }),
                );
                cx.spawn(async move |this, cx| {
                    let answer = Self::answer(call.await, wire::change);
                    let applied = answer.as_ref().is_ok_and(|result| {
                        result.application
                            == dsh_client_ui_plugin_manager::units::u153b::protocol::Application::Applied
                    });
                    let _ = this.update(cx, |surface, cx| {
                        if applied && package == super::voice_settings::BUNDLE {
                            cx.emit(SurfaceEvent::VoiceBundleApplied(enabled));
                        }
                        if applied && package == super::read_aloud::BUNDLE {
                            super::read_aloud::bundle_changed(cx);
                        }
                        surface.receive(Event::Changed(ticket, answer), cx)
                    });
                })
                .detach();
            }
            Effect::SetRowEnabled {
                ticket,
                entry,
                enabled,
            } => {
                let call = rpc(
                    "pluginManager/setPluginEnabled",
                    set_plugin_enabled_args(&entry.0, enabled),
                );
                Self::settle(cx, call, wire::change, move |answer| {
                    Event::Changed(ticket, answer)
                });
            }
            Effect::Remove { ticket, package } => {
                let call = rpc("pluginManager/removeBundle", json!({ "name": package }));
                Self::settle(cx, call, wire::change, move |answer| {
                    Event::Changed(ticket, answer)
                });
            }
            Effect::ListVersions { ticket, package } => {
                let call = rpc(
                    "pluginManager/listVersions",
                    json!({ "name": package, "options": {} }),
                );
                Self::settle(cx, call, wire::versions, move |answer| {
                    Event::Versions(ticket, answer)
                });
            }
            Effect::Update {
                request,
                package,
                version,
                source,
            } => {
                let options = match source {
                    dsh_client_ui_plugin_manager::units::u153b::state::UpdateSource::Registry(
                        registry,
                    ) => {
                        json!({ "registry": registry, "requestId": request.0.clone() })
                    }
                    dsh_client_ui_plugin_manager::units::u153b::state::UpdateSource::Git {
                        spec,
                    } => {
                        json!({ "spec": spec, "requestId": request.0.clone() })
                    }
                };
                let call = rpc(
                    "pluginManager/updateBundle",
                    json!({ "name": package, "version": version, "options": options }),
                );
                Self::settle(cx, call, wire::update_result, move |answer| {
                    Event::Updated(request, answer)
                });
            }
            Effect::RememberRegistry(choice) => write_registry_choice(&choice),
            Effect::Analytics(event) => self.analytics(event),
            Effect::InvalidateDetails | Effect::DisposeDetails => self.clear_document(),
        }
    }

    fn analytics(&self, event: Analytics) {
        let _ = event;
    }

    fn input(&mut self, initial: &str, cx: &mut Context<Self>) -> Entity<ComposerInput> {
        cx.new(|cx| ComposerInput::new(dsh_ui_prelude::composer::Draft::new(initial), "", cx))
    }

    fn notice_copy(&self, notice: &Notice) -> String {
        let language = self.locale.code();
        notice_text(notice, &|key, values| translate(language, key, values))
    }

    fn arm_notice_timer(&mut self, sequence: u64, hold: Duration, cx: &mut Context<Self>) {
        if self
            .notice_started
            .is_some_and(|(active, _)| active == sequence)
        {
            return;
        }
        self.notice_started = Some((sequence, clock_ms()));
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(hold + Duration::from_secs(1))
                .await;
            let _ = this.update(cx, |surface, cx| {
                let current = surface
                    .manager
                    .snapshot()
                    .notice
                    .as_ref()
                    .is_some_and(|notice| notice.seq == sequence);
                if current {
                    surface.act(Action::DismissNotice, cx);
                }
            });
        })
        .detach();
    }

    fn action_toast(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        const FADE: Duration = Duration::from_secs(1);
        const ENTER: Duration = Duration::from_millis(160);
        let notice = self.manager.snapshot().notice.clone()?;
        if matches!(notice.kind, NoticeKind::RefreshFailed) {
            self.notice_started = None;
            return None;
        }
        let (text, failure) = detail::toast_text(&notice.kind, self.notice_copy(&notice), self.locale);
        // A toast with something to press stays long enough to reach it.
        let shortest = if failure.is_some() { 6000 } else { 0 };
        let hold = Duration::from_millis(toast_hold_ms(&text).max(shortest));
        self.arm_notice_timer(notice.seq, hold, cx);
        let (_, started) = self.notice_started.expect("notice timer armed");
        let elapsed = Duration::from_millis((clock_ms() - started).max(0.0) as u64);
        if elapsed >= hold + FADE {
            return None;
        }
        let entrance = if elapsed < ENTER {
            window.request_animation_frame();
            css_ease(
                elapsed.as_secs_f32() / ENTER.as_secs_f32(),
                (0.0, 0.0),
                (0.58, 1.0),
            )
        } else {
            1.0
        };
        let exit = if elapsed >= hold {
            window.request_animation_frame();
            1.0 - css_ease(
                (elapsed - hold).as_secs_f32() / FADE.as_secs_f32(),
                (0.25, 0.1),
                (0.25, 1.0),
            )
        } else {
            1.0
        };
        let p = cx.theme().palette;
        Some(
            dsh_ui_prelude::div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(40.0 - 6.0 * (1.0 - entrance)))
                .flex()
                .justify_center()
                .px(px(24.0))
                .child(
                    dsh_ui_prelude::div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .max_w(px(640.0))
                        .min_w_0()
                        .px(px(16.0))
                        .py(px(12.0))
                        .rounded(px(radius::LG))
                        .bg(p.alias_toast_bg)
                        .text_color(p.alias_toast_label)
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .opacity(entrance * exit)
                        .child(icon("warning-outline").color(p.alias_state_warn_label))
                        .child(dsh_ui_prelude::div().min_w_0().child(text))
                        .children(failure.map(|failure| self.details_button(failure, cx))),
                )
                .into_any_element(),
        )
    }

    fn ensure_inputs(&mut self, cx: &mut Context<Self>) {
        let install = self.manager.snapshot().install.clone();
        if install.open {
            if self.install_spec_editor.is_none() {
                let editor = self.input(&install.spec, cx);
                let placeholder = translate(self.locale.code(), "installSpecPlaceholder", &[]);
                editor.update(cx, |editor, cx| {
                    editor.inherit_text_size();
                    // The browser's own placeholder gray, as the oracle input leaves it.
                    editor.placeholder_color(|palette| palette.alias_label_tertiary);
                    editor.set_placeholder(placeholder, cx);
                });
                // Oracle `data-modal-autofocus`: the field takes focus as the dialog opens.
                self.install_spec_focus_pending = true;
                let subscription = cx.subscribe(&editor, |this, editor, event, cx| {
                    match event {
                        dsh_ui_prelude::composer::ComposerInputEvent::DraftChanged => {
                            let text = editor.read(cx).draft().text().to_owned();
                            this.act(Action::EditInstall(text), cx);
                        }
                        // Oracle: Enter runs the install of a non-empty spec.
                        dsh_ui_prelude::composer::ComposerInputEvent::Submit { .. } => {
                            this.act(Action::RunInstall, cx);
                        }
                    }
                });
                self.install_spec_subscription = Some(subscription);
                self.install_spec_editor = Some(editor);
            }
            if install.registry_open && self.install_registry_editor.is_none() {
                let initial = match &install.registry {
                    RegistryChoice::Custom(url) => url.clone(),
                    RegistryChoice::Offered(_) => String::new(),
                };
                let editor = self.input(&initial, cx);
                let placeholder = translate(self.locale.code(), "registryCustomPlaceholder", &[]);
                editor.update(cx, |editor, cx| {
                    editor.inherit_text_size();
                    editor.placeholder_color(|palette| palette.alias_label_tertiary);
                    editor.set_placeholder(placeholder, cx);
                });
                let subscription = cx.subscribe(&editor, |this, editor, event, cx| {
                    if matches!(
                        event,
                        dsh_ui_prelude::composer::ComposerInputEvent::DraftChanged
                    ) {
                        let text = editor.read(cx).draft().text().to_owned();
                        this.act(Action::ChooseRegistry(RegistryChoice::Custom(text)), cx);
                    }
                });
                self.install_registry_subscription = Some(subscription);
                self.install_registry_editor = Some(editor);
            }
            if !install.registry_open {
                self.install_registry_editor = None;
                self.install_registry_subscription = None;
            }
            if let Some(editor) = self.install_spec_editor.clone() {
                let current = editor.read(cx).draft().text().to_owned();
                if current != install.spec {
                    editor.update(cx, |editor, cx| {
                        editor.set_draft(dsh_ui_prelude::composer::Draft::new(&install.spec), cx)
                    });
                }
            }
            if let Some(editor) = self.install_registry_editor.clone() {
                let wanted = match &install.registry {
                    RegistryChoice::Custom(url) => url.clone(),
                    RegistryChoice::Offered(_) => String::new(),
                };
                if editor.read(cx).draft().text() != wanted {
                    editor.update(cx, |editor, cx| {
                        editor.set_draft(dsh_ui_prelude::composer::Draft::new(&wanted), cx)
                    });
                }
            }
        } else {
            self.install_spec_editor = None;
            self.install_spec_subscription = None;
            self.install_registry_editor = None;
            self.install_registry_subscription = None;
        }

        let mut needed = Vec::new();
        for package in &self.manager.snapshot().packages {
            if package.rows.len() > 10 && !self.row_filter_editors.contains_key(&package.name) {
                needed.push(package.name.clone());
            }
        }
        for package in needed {
            let editor = self.input("", cx);
            let key = package.clone();
            let subscription = cx.subscribe(&editor, move |this, editor, event, cx| {
                if matches!(
                    event,
                    dsh_ui_prelude::composer::ComposerInputEvent::DraftChanged
                ) {
                    let text = editor.read(cx).draft().text().to_owned();
                    if text.len() <= 4096 {
                        this.row_filters.insert(key.clone(), text);
                        cx.notify();
                    }
                }
            });
            self.row_filter_subscriptions
                .insert(package.clone(), subscription);
            self.row_filter_editors.insert(package, editor);
        }
        let names: std::collections::HashSet<&str> = self
            .manager
            .snapshot()
            .packages
            .iter()
            .map(|package| package.name.as_str())
            .collect();
        self.detail.tabs.retain(|package, _| names.contains(package.as_str()));
        self.row_filter_editors
            .retain(|package, _| names.contains(package.as_str()));
        self.row_filter_subscriptions
            .retain(|package, _| names.contains(package.as_str()));
        let editor_keys: std::collections::HashSet<String> =
            self.row_filter_editors.keys().cloned().collect();
        self.row_filters
            .retain(|package, _| editor_keys.contains(package));
    }
}


/// The Computer use item's icon as a data URL, which item artwork reads.
fn cua_icon_source() -> &'static str {
    static SOURCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SOURCE.get_or_init(|| {
        use base64::Engine as _;
        format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(super::cua_authorize::ICON_SVG)
        )
    })
}

impl super::Hero {
    /// Opens the page of an official connector, installed or not.
    pub(super) fn open_connector(&mut self, package: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connector) = super::connectors::page_of(package) else { return };
        self.open_panel(super::pages::Panel::Plugins, window, cx);
        let Some(page) = self.pages.plugins() else { return };
        page.update(cx, |page, cx| {
            let tab: String = super::connectors::TAB.into();
            page.navigation = Navigation { tab: tab.clone(), view: View::TabPage { tab, page: connector } };
            cx.notify();
        });
    }

    /// A plugin's `pluginNavigation` call. The Settings dialog, if open, stays, as in the original.
    pub(super) fn open_plugins_at(&mut self, target: PluginsTarget, window: &mut Window, cx: &mut Context<Self>) {
        self.open_panel(super::pages::Panel::Plugins, window, cx);
        let Some(page) = self.pages.plugins() else { return };
        page.update(cx, |page, cx| match target {
            PluginsTarget::List => page.navigation = Navigation::default(),
            PluginsTarget::Bundle(name) => page.show_named_bundle(&name, cx),
            PluginsTarget::Item(id) => page.show_item(&id, cx),
        });
    }
}

#[cfg(test)]
mod host_payload_tests {
    use super::*;

    #[gpui::test]
    fn a_plugin_opens_the_part_of_the_page_it_names(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| crate::app::Hero::new(window, cx));
        let mut open = |target| {
            cx.update(|window, cx| hero.update(cx, |hero, cx| hero.open_plugins_at(target, window, cx)));
            hero.read_with(cx, |hero, cx| {
                assert_eq!(hero.pages.active, Some(crate::app::pages::Panel::Plugins));
                hero.pages.plugins().expect("the page").read(cx).navigation.view.clone()
            })
        };
        assert!(matches!(open(PluginsTarget::Bundle("dsh-a".into())), View::Package { name, .. } if name == "dsh-a"));
        assert!(matches!(open(PluginsTarget::Item("ui-cua".into())), View::Item { id } if id == "ui-cua"));
        assert!(matches!(open(PluginsTarget::List), View::List));
    }

    #[gpui::test]
    fn the_subagent_page_keeps_to_its_column(cx: &mut gpui::TestAppContext) {
        keeps_to_its_column(dsh_ui_prelude::Locale::En, cx);
    }

    #[gpui::test]
    fn the_subagent_page_keeps_to_its_column_in_german(cx: &mut gpui::TestAppContext) {
        keeps_to_its_column(dsh_ui_prelude::Locale::De, cx);
    }

    /// Some texts of the page are wider than the column, which has a widest size.
    fn keeps_to_its_column(locale: dsh_ui_prelude::Locale, cx: &mut gpui::TestAppContext) {
        const DEPTH: &str = "plugin-config-subagent-depth";
        const CAPACITY: &str = "plugin-config-subagent-capacity";
        let settings = [
            json!({ "ns": subagent_card::SUBAGENT_NS, "revision": 1,
                "value": { "maxDepth": 1, "maxActiveSubagents": 5000 },
                "base": { "maxDepth": 1, "maxActiveSubagents": 8 },
                "user": { "maxActiveSubagents": 5000 } }),
            json!({ "ns": subagent_card::SUBAGENT_MODEL_SELECTION_NS, "revision": 1,
                "value": { "enabled": true, "allowedModels": [{ "provider": "a", "model": "b" }] },
                "base": {}, "user": {} }),
        ];
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, locale);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| crate::app::Hero::new(window, cx));
        let target = PluginsTarget::Item(subagent_card::ENTRY_ID.into());
        cx.update(|window, cx| hero.update(cx, |hero, cx| hero.open_plugins_at(target, window, cx)));
        let page = hero.read_with(cx, |hero, _| hero.pages.plugins().expect("the page").clone());
        page.update(cx, |page, cx| {
            page.manager = Manager::new(None, || RequestId("1".into()), str::cmp);
            let started = page.manager.act(Action::Load, 0);
            let [Effect::ReadInventory(ticket)] = started.as_slice() else { panic!("{started:?}") };
            page.manager.receive(Event::Inventory(*ticket, Ok(true)), 1);
            page.manager.receive(Event::Packages(*ticket, Ok(Default::default())), 2);
            page.apply_settings_directory(&settings, true, cx);
        });
        for width in [390., 900., 1280., 1500., 1806.] {
            cx.simulate_resize(gpui::size(px(width), px(1400.)));
            cx.run_until_parked();
            let mut at = |name: &'static str| cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}"));
            let column = at("plugin-page-column");
            assert!(column.size.width <= px(960.));
            let (depth, capacity) = (at(DEPTH), at(CAPACITY));
            assert_eq!((depth.left(), capacity.right()), (column.left(), column.right()), "{locale:?} {width}");
            if width < 600. {
                assert!(depth.bottom() <= capacity.top(), "{locale:?} {width}");
            } else {
                assert_eq!(depth.top(), capacity.top(), "{locale:?} {width}");
            }
            let switch = at("subagent-model-permission");
            for part in [switch, at("subagent-model-selection-models")] {
                assert_eq!((part.left(), part.right()), (column.left(), column.right()), "{locale:?} {width}");
            }
            let hint = at("subagent-default-text");
            assert!(hint.bottom() <= switch.top(), "{locale:?} {width}: {hint:?} runs into {switch:?}");
            for (button, help) in [
                ("plugin-config-subagent-depth-help-button", "plugin-config-subagent-depth-help"),
                ("plugin-config-subagent-capacity-help-button", "plugin-config-subagent-capacity-help"),
            ] {
                let button = cx.debug_bounds(button).expect("the button").center();
                cx.simulate_click(button, gpui::Modifiers::default());
                let (help, hint) = (cx.debug_bounds(help).expect("the help"), cx.debug_bounds("subagent-default-text"));
                assert!(help.bottom() <= hint.expect("the text below").top(), "{locale:?} {width}: {help:?}");
                cx.simulate_click(button, gpui::Modifiers::default());
            }
            let limit = page.read_with(cx, |page, _| page.subagent_limits.state().max_active_subagents);
            assert_eq!((limit.text.as_str(), limit.overridden), ("5000", true));
        }
    }

    #[test]
    fn set_plugin_enabled_args_uses_oracle_id_key() {
        assert_eq!(
            set_plugin_enabled_args("include:1", false),
            json!({ "id": "include:1", "enabled": false }),
        );
    }
}

#[cfg(test)]
mod native_compatibility_tests {
    use super::*;

    #[test]
    fn reports_verified_web_composer_dependency_only_when_enabled() {
        let key = native_compatibility_key("dsh-status-rotator", true, true).unwrap();
        assert_eq!(
            translate("en", key, &[]),
            "This plugin modifies the Web composer DOM. The native conversation does not have that DOM.",
        );
        assert_eq!(native_compatibility_key("dsh-status-rotator", true, false), None);
        assert_eq!(native_compatibility_key("dsh-status-rotator", false, true), None);
        assert_eq!(native_compatibility_key("dsh-theme-holo", true, true), None);
    }
}

impl Render for PluginManagerSurface {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.viewport_width = f32::from(window.viewport_size().width);
        let viewport_height = f32::from(window.viewport_size().height);
        super::pages::set_plugin_packages(self.manager.snapshot().packages.len());
        self.scroll_places.follow(&self.navigation, &self.scroll);
        self.ensure_inputs(cx);
        if std::mem::take(&mut self.install_spec_focus_pending)
            && let Some(editor) = &self.install_spec_editor
        {
            window.focus(&gpui::Focusable::focus_handle(editor.read(cx), cx));
        }
        self.ensure_settings_inputs(cx);
        let account_service = self.account_service();
        self.accounts.sync(account_service, cx);
        if let View::TabPage { tab, page } = &self.navigation.view
            && tab == super::connectors::TAB
            && let Some(controller) = &self.connectors
        {
            controller.update(cx, |controller, _| controller.select_page(Some(page)));
        }
        if self.activated.as_deref().is_some_and(|name| self.accounts.activation_done(name)) {
            self.activated = None;
        }
        let mut slots = self.render_config_slots(window, cx);
        let target = self.account_target(cx);
        let (mut account_section, account_modal) = self.accounts.surfaces(target, self.locale, window, cx);
        if let View::Package { name, .. } = &self.navigation.view
            && let Some(section) = account_section.take()
        {
            self.ledger.bundles.insert(name.clone());
            slots.bundle_configs.entry(name.clone()).or_default().push(section);
        }
        let subject = match &self.navigation.view {
            View::Package { name, .. } => Some((name, name.clone())),
            View::Row { name, row_id, .. } => Some((name, format!("row:{name}#{row_id}"))),
            _ => None,
        };
        if let Some((name, seat)) = subject
            && self.manager.snapshot().packages.iter().any(|pkg| pkg.enabled && &pkg.name == name)
            && let Some(badge) = self.accounts.badge(name, self.locale, cx)
        {
            slots.detail_badges.entry(seat).or_default().push(badge);
        }
        if self.navigation.tab == DISCOVER_ID
            && let Some(view) = &self.discover
        {
            slots
                .tabs
                .insert(DISCOVER_ID.into(), vec![view.clone().into_any_element()]);
        }
        let mut connector_modal = None;
        let mut column = None;
        if self.navigation.tab == super::connectors::TAB {
            let page = match &self.navigation.view {
                View::TabPage { tab, page } if tab == super::connectors::TAB => Some(page.clone()),
                _ => None,
            };
            let mut custom = if super::connectors::official_page(page.as_deref()) {
                self.connectors = None;
                Default::default()
            } else {
                self.ensure_connectors(cx);
                self.connectors.as_ref().unwrap().update(cx, |controller, cx| {
                    controller.account_slots(&self.accounts, account_section, self.locale, cx);
                    controller.panels(page.as_deref(), self.locale.code(), window, cx)
                })
            };
            connector_modal = custom.modal.take();
            let dispatch = self.connectors_dispatch(cx);
            let element = super::connectors::render(
                page.as_deref(),
                self.manager.snapshot(),
                self.locale.code(),
                dispatch,
                custom,
                cx,
            );
            slots.tabs.insert(super::connectors::TAB.into(), vec![element]);
        } else if self.connectors_listed() {
            column = Some(self.mine_connectors(account_section, window, cx));
        } else {
            self.connectors = None;
        }
        self.ensure_versions(cx);
        self.package_preview(&mut slots, cx);
        self.render_bundle_document(&mut slots, cx);
        let theme = cx.theme();
        let body_scrollbar = self
            .scrollbar
            .always(
                &self.scroll,
                theme.scrollbar_thumb(Elevation::L1, false),
                theme.scrollbar_thumb(Elevation::L1, true),
            )
            .right(px(2.0))
            .into_any_element();
        let detail = self.detail_input(cx);
        let mut mine = self.mine_input(cx);
        let mut column_notice = None;
        if let Some(column) = column {
            mine.section = Some(column.section);
            mine.detail = column.page;
            connector_modal = column.modal;
            column_notice = column.notice;
        }
        let input = PageInput {
            snapshot: self.manager.snapshot(),
            navigation: &self.navigation,
            ledger: &self.ledger,
            tabs: &self.tabs,
            locale: self.locale,
            animate_loading: !super::motion::reduced(),
            viewport_width: self.viewport_width,
            viewport_height,
            install_spec_focused: self.install_spec_editor.as_ref().is_some_and(|editor| {
                gpui::Focusable::focus_handle(editor.read(cx), cx).is_focused(window)
            }),
            scroll: self.scroll.clone(),
            body_scrollbar: Some(body_scrollbar),
            slots,
            row_filters: &self.row_filters,
            version_disclosures: &self.version_disclosures,
            install_guide_open: self.install_guide_open,
            install_spec_editor: self.install_spec_editor.clone(),
            install_registry_editor: self.install_registry_editor.clone(),
            row_filter_editors: &self.row_filter_editors,
            activated: self.activated.as_deref(),
            mine,
            detail,
        };
        let refresh_sequence = self
            .manager
            .snapshot()
            .notice
            .as_ref()
            .filter(|notice| matches!(notice.kind, NoticeKind::RefreshFailed))
            .map(|notice| notice.seq);
        let page = render_plugin_manager_page(input, self.dispatch.clone(), cx);
        let toast = self.action_toast(window, cx);
        let dismiss = self.dispatch.clone();
        let refresh_toast = self.refresh_toast.render(
            refresh_sequence,
            self.locale,
            false,
            Rc::new(move |_, window, cx| {
                dismiss(PageGesture::Manager(Action::DismissNotice), window, cx);
            }),
            window,
            cx,
        );
        let mut root = dsh_ui_prelude::div().size_full().relative().child(page);
        if let Some(toast) = toast {
            root = root.child(toast);
        }
        if let Some(toast) = refresh_toast {
            root = root.child(toast);
        }
        if let Some(notice) = column_notice {
            root = root.child(notice);
        }
        // The sheet must not be clipped by the tab scroll container.
        if account_modal.is_some() {
            super::plugin_bridge::set_modal(true);
        }
        root.children(connector_modal.map(|modal| over_window(modal, window)))
            .children(account_modal.map(|modal| over_window(modal, window)))
    }
}

/// A dialog of this page with its mask over the whole window, the sidebar included.
fn over_window(modal: AnyElement, window: &Window) -> impl IntoElement {
    let size = window.viewport_size();
    gpui::deferred(
        gpui::anchored()
            .position(gpui::point(px(0.0), px(0.0)))
            .child(gpui::div().relative().w(size.width).h(size.height).child(modal)),
    )
    .with_priority(3)
}
