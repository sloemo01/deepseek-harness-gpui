//! The oracle Settings window: section navigation and the General section,
//! whose rows, options and writes come from the shared `ui-settings-general`
//! control model. Accepted values also drive the conversation (font size,
//! work details, collapse rules, busy Enter, performance and usage).

use std::collections::{HashMap, HashSet};

use dsh_client_ui_settings_general::units::u158b::general_controls::{
    BusyEnterBehavior, CollapseTiming, FULL_ACCESS_PRESET, FoldedReplies, FontRole,
    GeneralControlAvailability, GeneralControlIntent, GeneralControlKind, GeneralControlRow,
    GeneralControlsState, GeneralSettingsValue, LANGUAGE_OPTIONS, LinkOpening,
    PerformanceUsageMode, ThemePreference as GeneralTheme, TranscriptViewMode,
    adopt_transcript_view, apply_general_control_intent, project_general_control_rows,
};
use dsh_client_ui_settings_general::units::u158b::general_items::{
    ControlAction, SwitchChange, selector_button, switch_control,
};
use dsh_ui_prelude::{
    ActiveTheme, Localize, Theme, ThemePreference, components::icon_button, icon,
};
use gpui::{
    AnyElement, App, Context, FocusHandle, FontWeight, IntoElement, MouseButton, ParentElement,
    SharedString, Styled, Window, div, prelude::*, px, rgba,
};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

const THEME_NAMESPACE: &str = "ui-theme";
/// Oracle option menu width.
const MENU_WIDTH: f32 = 144.0;
/// Right inset of the settings content column.
const CONTENT_INSET: f32 = 24.0;

/// Settings navigation sections in oracle order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    General,
    Models,
    Plugins,
    AgentPresets,
    RemoteConnection,
}

impl Section {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Models,
        Self::Plugins,
        Self::AgentPresets,
        Self::RemoteConnection,
    ];

    fn glyph(self) -> &'static str {
        match self {
            Self::General => "settings-outline",
            Self::Models => "database-outline",
            Self::Plugins => "sliders-two-outline",
            Self::AgentPresets => "agent-preset-outline",
            Self::RemoteConnection => "remote-connection-outline",
        }
    }

    fn label(self, cx: &App) -> SharedString {
        match self {
            Self::General => cx.t("settings", "general.nav"),
            Self::Models => cx.t("settings.models", "nav"),
            Self::Plugins => cx.t("pluginManager", "settingsEntry"),
            Self::AgentPresets => cx.t("settings.agentPreset", "nav"),
            Self::RemoteConnection => cx.t("remoteConnection", "title"),
        }
    }
}

pub(super) struct Settings {
    pub(super) open: bool,
    pub(super) focus: FocusHandle,
    pub(super) opener: FocusHandle,
    pending: bool,
    writable: bool,
    failed: bool,
    section: Section,
    /// Accepted General values; read by the conversation.
    pub(super) general: GeneralControlsState,
    revisions: HashMap<String, u64>,
    served: HashSet<String>,
    /// Row id whose option menu is open.
    menu: Option<&'static str>,
    /// Window position of the press that opened the menu.
    menu_at: Option<gpui::Point<gpui::Pixels>>,
    /// Models section providers, loaded when the section opens.
    providers: Vec<ProviderRow>,
    providers_loading: bool,
    /// The `llm-pi-ai` settings value, for declared providers' key references.
    pi_ai: Value,
    /// Latest served namespace views, for the section surfaces.
    pub(super) namespaces: Vec<Value>,
    /// The main area shows the Plugins page instead of the conversation.
    pub(super) plugins_page: bool,
    /// `settings/openSettingsDocument` failed; the header shows the error.
    pub(super) open_failed: bool,
    pub(super) remote: super::settings_remote::Remote,
    /// Font-family text fields per role with their Enter subscriptions.
    pub(super) font_inputs: Vec<(
        FontRole,
        gpui::Entity<dsh_ui_prelude::composer::ComposerInput>,
        gpui::Subscription,
    )>,
    /// The Plugins page surface, created when the page first opens.
    pub(super) plugins: Option<gpui::Entity<super::settings_plugins::PluginManagerSurface>>,
}

/// One provider card of the Models section.
#[derive(Clone)]
pub(super) struct ProviderRow {
    id: String,
    name: SharedString,
    custom: bool,
    settings_ns: String,
    settings_path: Vec<String>,
    credential: Option<String>,
    configured: Option<bool>,
}

impl Settings {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Hero>) -> Self {
        let placeholder = cx.t("settings.theme", "fontFamily.placeholder");
        let font_inputs = FontRole::ALL
            .into_iter()
            .map(|role| {
                let input = cx.new(|cx| {
                    dsh_ui_prelude::composer::ComposerInput::new(
                        dsh_ui_prelude::composer::Draft::new(""),
                        placeholder.clone(),
                        cx,
                    )
                });
                let subscription =
                    cx.subscribe_in(&input, window, move |hero, input, event, window, cx| {
                        if let dsh_ui_prelude::composer::ComposerInputEvent::Submit { .. } = event {
                            let text = input.read(cx).draft().text().to_owned();
                            hero.general_intent(
                                GeneralControlIntent::CommitFontFamily { role, input: text },
                                window,
                                cx,
                            );
                        }
                    });
                (role, input, subscription)
            })
            .collect();
        Self {
            font_inputs,
            open: false,
            focus: cx.focus_handle(),
            opener: cx.focus_handle(),
            pending: false,
            writable: false,
            failed: false,
            section: Section::General,
            general: {
                // The oracle shows the coding view until the user turns it off.
                let mut general = GeneralControlsState::for_client(false);
                general.developer_tools = true;
                general
            },
            revisions: HashMap::new(),
            served: HashSet::new(),
            menu: None,
            menu_at: None,
            providers: Vec::new(),
            providers_loading: false,
            pi_ai: Value::Null,
            namespaces: Vec::new(),
            plugins_page: false,
            open_failed: false,
            remote: Default::default(),
            plugins: None,
        }
    }
}

fn text<'a>(value: &'a Value, field: &str) -> Option<&'a str> {
    value.get(field).and_then(Value::as_str)
}

fn flag(value: &Value, field: &str) -> Option<bool> {
    value.get(field).and_then(Value::as_bool)
}

/// Fold one namespace value into the General state.
fn fold_namespace(state: &mut GeneralControlsState, ns: &str, value: &Value) {
    match ns {
        "permission" => state.permission = text(value, "defaultPreset").map(str::to_owned),
        "locale" => {
            state.language = text(value, "preference")
                .filter(|language| LANGUAGE_OPTIONS.contains(language))
                .unwrap_or("en")
                .to_owned();
        }
        THEME_NAMESPACE => {
            state.theme = text(value, "preference")
                .and_then(GeneralTheme::parse)
                .unwrap_or(GeneralTheme::System);
            for role in FontRole::ALL {
                let spec = role.size_spec();
                let size = value
                    .get(spec.field)
                    .and_then(Value::as_u64)
                    .map_or(spec.default, |size| (size as u32).clamp(spec.min, spec.max));
                let family = text(value, role.family_field())
                    .unwrap_or_default()
                    .to_owned();
                match role {
                    FontRole::Text => {
                        state.text_font_family = family;
                        state.text_font_size = size;
                    }
                    FontRole::Code => {
                        state.code_font_family = family;
                        state.code_font_size = size;
                    }
                    FontRole::Terminal => {
                        state.terminal_font_family = family;
                        state.terminal_font_size = size;
                    }
                }
            }
        }
        "ui-chat" => {
            state.transcript_view = adopt_transcript_view(text(value, "transcriptView"), false);
            state.collapse_timing = text(value, "collapseTiming")
                .and_then(CollapseTiming::parse)
                .unwrap_or(CollapseTiming::Completion);
            state.folded_replies = text(value, "foldedReplies")
                .and_then(FoldedReplies::parse)
                .unwrap_or(FoldedReplies::All);
            state.performance_usage = text(value, "performanceUsage")
                .and_then(PerformanceUsageMode::parse)
                .unwrap_or(PerformanceUsageMode::Detailed);
            state.link_opening = text(value, "linkOpening")
                .and_then(LinkOpening::parse)
                .unwrap_or(LinkOpening::Sidebar);
        }
        "ui-settings" => state.developer_tools = flag(value, "enabled").unwrap_or(true),
        "ui-conversation" => {
            state.busy_enter = text(value, "busyEnter")
                .and_then(BusyEnterBehavior::parse)
                .unwrap_or(BusyEnterBehavior::Queue);
        }
        "action-cards" => state.action_cards = flag(value, "enabled").unwrap_or(false),
        "session-log-deepseek" => {
            state.session_log_upload = flag(value, "enabled").unwrap_or(false);
        }
        _ => {}
    }
}

fn theme_of(preference: GeneralTheme) -> ThemePreference {
    ThemePreference::parse(preference.as_str()).unwrap_or_default()
}

/// One option of a selector row: its wire value and label.
struct Choice {
    value: &'static str,
    label: SharedString,
}

impl Hero {
    fn adopt_namespace(&mut self, ns: &str, revision: u64, value: &Value, cx: &mut Context<Self>) {
        self.settings.revisions.insert(ns.to_owned(), revision);
        self.settings.served.insert(ns.to_owned());
        fold_namespace(&mut self.settings.general, ns, value);
        if ns == "llm-pi-ai" {
            self.settings.pi_ai = value.clone();
        }
        if ns == "locale" {
            let code = self.settings.general.language.clone();
            if let Some(locale) = dsh_ui_prelude::Locale::ALL
                .into_iter()
                .find(|locale| locale.code() == code)
            {
                cx.update_global::<dsh_ui_prelude::locale::Catalog, _>(|catalog, _| {
                    catalog.set_locale(locale)
                });
                cx.refresh_windows();
            }
        }
        if ns == THEME_NAMESPACE {
            for (role, input, _) in &self.settings.font_inputs {
                let family = self.settings.general.font_family(*role).to_owned();
                input.update(cx, |input, cx| {
                    if input.draft().text() != family {
                        input.set_draft(dsh_ui_prelude::composer::Draft::new(&family), cx);
                    }
                });
            }
            let preference = theme_of(self.settings.general.theme);
            cx.update_global::<Theme, _>(|theme, _| theme.set_preference(preference));
            crate::diagnostics::set_theme_preference(preference);
        }
    }

    pub(super) fn load_settings(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.settings.pending {
            return;
        }
        self.settings.pending = true;
        crate::diagnostics::set_settings_editable(false);
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>("settings/describe", json!({})).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.settings.pending = false;
                match result {
                    Ok(snapshot) => {
                        hero.settings.writable = snapshot
                            .get("writable")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let namespaces = snapshot
                            .get("namespaces")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        hero.settings.failed = namespaces.is_empty();
                        hero.settings.namespaces.clone_from(&namespaces);
                        if let Some(surface) = hero.settings.plugins.clone() {
                            let writable = hero.settings.writable;
                            surface.update(cx, |surface, cx| {
                                surface.apply_settings_directory(&namespaces, writable, cx)
                            });
                        }
                        for namespace in &namespaces {
                            let (Some(ns), Some(revision)) = (
                                namespace.get("ns").and_then(Value::as_str),
                                namespace.get("revision").and_then(Value::as_u64),
                            ) else {
                                continue;
                            };
                            let value = namespace.get("value").cloned().unwrap_or(Value::Null);
                            hero.adopt_namespace(ns, revision, &value, cx);
                        }
                        crate::diagnostics::set_settings_editable(hero.settings.writable);
                        hero.load_model_names(window, cx);
                        hero.apply_conversation_settings(window, cx);
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        hero.settings.failed = true;
                        hero.settings.writable = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Re-derive conversation chrome after a General value changes.
    fn apply_conversation_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_settings_changed();
        self.sync_composer(window, cx);
    }

    fn general_intent(
        &mut self,
        intent: GeneralControlIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.menu = None;
        let outcome = match apply_general_control_intent(&mut self.settings.general, intent) {
            Ok(outcome) => outcome,
            Err(error) => {
                log::warn!("{}", error.0);
                return;
            }
        };
        if let Some(mutation) = outcome.mutation {
            let value = match mutation.value {
                GeneralSettingsValue::Bool(value) => json!(value),
                GeneralSettingsValue::Number(value) => json!(value),
                GeneralSettingsValue::Text(value) => json!(value),
            };
            self.write_setting(mutation.namespace, mutation.path, value, window, cx);
        }
        self.apply_conversation_settings(window, cx);
        cx.notify();
    }

    fn write_setting(
        &mut self,
        ns: &'static str,
        path: Vec<&'static str>,
        value: Value,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(revision) = self.settings.revisions.get(ns).copied() else {
            return;
        };
        if !self.settings.writable {
            return;
        }
        self.settings.failed = false;
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>(
                "settings/mutate",
                json!({
                    "ns": ns,
                    "ops": [{"op": "set", "path": path, "value": value}],
                    "expectedRevision": revision,
                }),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                match result {
                    Ok(namespace) => hero.adopt_settings_view(&namespace, window, cx),
                    Err(error) => {
                        log::warn!("{error}");
                        hero.settings.failed = true;
                        hero.load_settings(window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Adopt one accepted namespace view (`settings/mutate` answer).
    pub(super) fn adopt_settings_view(
        &mut self,
        view: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(ns), Some(revision)) = (
            view.get("ns").and_then(Value::as_str),
            view.get("revision").and_then(Value::as_u64),
        ) else {
            return;
        };
        let value = view.get("value").cloned().unwrap_or(Value::Null);
        self.adopt_namespace(ns, revision, &value, cx);
        match self
            .settings
            .namespaces
            .iter_mut()
            .find(|known| known.get("ns").and_then(Value::as_str) == Some(ns))
        {
            Some(known) => *known = view.clone(),
            None => self.settings.namespaces.push(view.clone()),
        }
        if let Some(surface) = self.settings.plugins.clone() {
            surface.update(cx, |surface, cx| {
                surface.accept_settings_namespace(view, cx)
            });
        }
        self.apply_conversation_settings(window, cx);
        cx.notify();
    }

    pub(super) fn settings_writable(&self) -> bool {
        self.settings.writable
    }

    pub(super) fn settings_revision(&self, ns: &str) -> Option<u64> {
        self.settings.revisions.get(ns).copied()
    }

    pub(super) fn close_settings_from(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_settings(window, cx);
    }

    fn open_settings_document(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.settings.open_failed = false;
        cx.spawn_in(window, async move |owner, cx| {
            let result =
                transport::unary::<Value>("settings/openSettingsDocument", json!({})).await;
            let _ = owner.update_in(cx, |hero, _, cx| {
                if let Err(error) = result {
                    log::warn!("{error}");
                    hero.settings.open_failed = true;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.open = false;
        self.settings.menu = None;
        crate::diagnostics::set_settings_open(false);
        self.settings.opener.focus(window);
        cx.notify();
    }

    pub(super) fn settings_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = cx.theme().palette;
        let viewport = window.viewport_size();
        let height = (f32::from(viewport.height) - 48.0).clamp(320.0, 800.0);
        let width = (f32::from(viewport.width) - 32.0).min(824.0);
        let body = match self.settings.section {
            Section::General => self.general_section(cx).into_any_element(),
            Section::Models => self.models_section(cx).into_any_element(),
            Section::AgentPresets => self.presets_section_view(window, cx),
            Section::RemoteConnection => self.remote_section(cx).into_any_element(),
            other => self.pending_section(other, cx).into_any_element(),
        };
        div()
            .id("settings-backdrop")
            .absolute()
            .inset_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x0000003d))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|hero, _, window, cx| hero.close_settings(window, cx)),
            )
            .child(
                div()
                    .id("settings-dialog")
                    .track_focus(&self.settings.focus)
                    .tab_group()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, _, _, cx| {
                            cx.stop_propagation();
                            if hero.settings.menu.take().is_some() {
                                cx.notify();
                            }
                        }),
                    )
                    .on_key_down(cx.listener(|hero, event: &gpui::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            if hero.settings.menu.take().is_some() {
                                cx.notify();
                            } else {
                                hero.close_settings(window, cx);
                            }
                        }
                    }))
                    .relative()
                    .w(px(width))
                    .h(px(height))
                    .flex()
                    .flex_col()
                    .rounded(px(24.0))
                    .bg(p.alias_bg_layer_2)
                    .text_color(p.alias_label_primary)
                    .font_family(cx.theme().typography.text_family.clone())
                    .shadow_lg()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .h(px(54.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .pt(px(22.0))
                                    .pr(px(12.0))
                                    .pb(px(8.0))
                                    .pl(px(24.0))
                                    .text_size(px(16.0))
                                    .line_height(px(24.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(cx.t("settings", "title")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_start()
                                    .gap(px(8.0))
                                    .pt(px(20.0))
                                    .pr(px(14.0))
                                    .pb(px(8.0))
                                    .pl(px(10.0))
                                    .when(self.settings.open_failed, |row| {
                                        row.child(
                                            div()
                                                .h(px(28.0))
                                                .flex()
                                                .items_center()
                                                .text_size(px(12.0))
                                                .text_color(p.alias_state_error_primary)
                                                .child("Could not open configuration file"),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id("open-settings-document")
                                            .flex()
                                            .items_center()
                                            .h(px(28.0))
                                            .px(px(10.0))
                                            .rounded(px(8.0))
                                            .border(dsh_ui_prelude::components::hairline())
                                            .border_color(p.alias_border_l3)
                                            .cursor_pointer()
                                            .text_size(px(12.0))
                                            .line_height(px(18.0))
                                            .on_click(cx.listener(|hero, _, window, cx| {
                                                hero.open_settings_document(window, cx)
                                            }))
                                            .child(cx.t("settings", "openDocument")),
                                    )
                                    .child(
                                        icon_button("close-settings", "close-outline", 14.0, cx)
                                            .size(px(28.0))
                                            .on_click(cx.listener(|hero, _, window, cx| {
                                                hero.close_settings(window, cx)
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .child(self.settings_nav(cx))
                            .child(
                                div()
                                    .id("settings-content")
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_y_scroll()
                                    .pl(px(CONTENT_INSET))
                                    .pr(px(CONTENT_INSET))
                                    .pb(px(24.0))
                                    .child(body),
                            ),
                    )
                    .children(self.open_menu(window, width, height, cx)),
            )
    }

    /// The open selector's option list, drawn in the dialog's top layer below
    /// the press that opened it so the scrolling content cannot clip it.
    fn open_menu(
        &self,
        window: &Window,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let row_id = self.settings.menu?;
        let at = self.settings.menu_at?;
        let availability = GeneralControlAvailability::default();
        let row = project_general_control_rows(&self.settings.general, availability)
            .into_iter()
            .find(|row| row.row_id == row_id)?;
        let choices = self.choices(row.kind, cx);
        let current = self.current_value(row.kind);
        let viewport = window.viewport_size();
        let origin_y = (f32::from(viewport.height) - height) / 2.0;
        let menu_height = (choices.len() as f32 * 34.0 + 8.0).min(320.0);
        // Oracle menus align their right edge with the selector's.
        let x = (width - CONTENT_INSET - MENU_WIDTH).max(16.0);
        let below = f32::from(at.y) - origin_y + 22.0;
        let y = if below + menu_height > height - 12.0 {
            (below - menu_height - 44.0).max(12.0)
        } else {
            below
        };
        Some(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .child(self.option_menu(row.kind, choices, &current, cx))
                .into_any_element(),
        )
    }

    fn settings_nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.0))
            .w(px(212.0))
            .pt(px(10.0))
            .px(px(12.0))
            .children(Section::ALL.into_iter().map(|section| {
                let active = self.settings.section == section;
                div()
                    .id(SharedString::from(format!(
                        "settings-nav-{}",
                        section as u8
                    )))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(40.0))
                    .pl(px(12.0))
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .when(active, |row| row.bg(p.alias_interactive_bg_hover_solid))
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(move |hero, _, window, cx| {
                        // The oracle's Plugins entry is a link to the Plugins page.
                        if section == Section::Plugins {
                            hero.close_settings(window, cx);
                            hero.open_panel(super::pages::Panel::Plugins, window, cx);
                            return;
                        }
                        hero.settings.section = section;
                        hero.settings.menu = None;
                        if section == Section::Models {
                            hero.load_providers(window, cx);
                        }
                        if section == Section::RemoteConnection {
                            hero.load_remote(window, cx);
                        }
                        cx.notify();
                    }))
                    .child(
                        icon(section.glyph())
                            .size(16.0)
                            .color(p.alias_label_primary),
                    )
                    .child(section.label(cx))
            }))
    }

    /// Oracle Models rows: DeepSeek API plus user-declared providers, each
    /// with its credential state from `credentials/describe`.
    fn load_providers(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.settings.providers_loading {
            return;
        }
        self.settings.providers_loading = true;
        let pi_ai = self.settings.pi_ai.clone();
        cx.spawn_in(window, async move |owner, cx| {
            let listed = transport::unary::<Vec<Value>>("llm/listConfigurableProviders", json!({}))
                .await
                .unwrap_or_default();
            let mut rows: Vec<ProviderRow> = listed
                .iter()
                .filter_map(|provider| {
                    let id = provider.get("provider")?.as_str()?.to_owned();
                    let declared = provider.get("declared").and_then(Value::as_bool) == Some(true);
                    if id != "deepseek-official" && !declared {
                        return None;
                    }
                    let credential = if id == "deepseek-official" {
                        Some("DEEPSEEK_API_KEY".to_owned())
                    } else {
                        pi_ai
                            .pointer(&format!("/providers/{id}/apiKeyEnv"))
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    };
                    Some(ProviderRow {
                        name: provider
                            .get("displayName")
                            .and_then(Value::as_str)
                            .unwrap_or(&id)
                            .to_owned()
                            .into(),
                        custom: declared,
                        settings_ns: provider
                            .get("settingsNs")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        settings_path: provider
                            .get("settingsPath")
                            .and_then(Value::as_array)
                            .map(|path| {
                                path.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect()
                            })
                            .unwrap_or_default(),
                        id,
                        credential,
                        configured: None,
                    })
                })
                .collect();
            rows.sort_by_key(|row| row.custom);
            let refs: Vec<&str> = rows
                .iter()
                .filter_map(|row| row.credential.as_deref())
                .collect();
            let described =
                transport::unary::<Value>("credentials/describe", json!({ "refs": refs }))
                    .await
                    .unwrap_or(Value::Null);
            for row in &mut rows {
                row.configured = row
                    .credential
                    .as_deref()
                    .and_then(|reference| described.get(reference))
                    .and_then(|state| state.get("configured"))
                    .and_then(Value::as_bool);
            }
            let _ = owner.update(cx, |hero, cx| {
                hero.settings.providers_loading = false;
                hero.settings.providers = rows;
                cx.notify();
            });
        })
        .detach();
    }

    /// Remove one user-added provider from its settings namespace.
    fn remove_provider(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(row) = self.settings.providers.get(index).cloned() else {
            return;
        };
        if !row.custom || row.settings_path.is_empty() {
            return;
        }
        let Some(revision) = self.settings.revisions.get(&row.settings_ns).copied() else {
            return;
        };
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>(
                "settings/mutate",
                json!({
                    "ns": row.settings_ns,
                    "ops": [{"op": "delete", "path": row.settings_path}],
                    "expectedRevision": revision,
                }),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if let Err(error) = result {
                    log::warn!("{error}");
                    hero.settings.failed = true;
                }
                hero.load_settings(window, cx);
                hero.load_providers(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn models_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let small_button = |id: SharedString, label: SharedString| {
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(28.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l3)
                .text_size(px(12.0))
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(label)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .pt(px(6.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .mb(px(10.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .line_height(px(24.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(cx.t("settings.models", "title")),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_tertiary)
                            .child(cx.t("settings.models", "intro")),
                    ),
            )
            .children(
                self.settings
                    .providers
                    .iter()
                    .enumerate()
                    .map(|(index, row)| {
                        let dot = match row.configured {
                            Some(true) => Some(p.alias_state_success_primary),
                            Some(false) => Some(p.alias_state_error_primary),
                            None => None,
                        };
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .h(px(54.0))
                            .pl(px(14.0))
                            .pr(px(14.0))
                            .rounded(px(16.0))
                            .border_1()
                            .border_color(p.alias_border_l3)
                            .child(div().text_size(px(14.0)).child(row.name.clone()))
                            .when(row.custom, |card| {
                                card.child(
                                    div()
                                        .px(px(5.0))
                                        .rounded(px(4.0))
                                        .border(dsh_ui_prelude::components::hairline())
                                        .border_color(p.alias_border_l4)
                                        .text_size(px(11.0))
                                        .line_height(px(16.0))
                                        .text_color(p.alias_label_secondary)
                                        .child(cx.t("settings.models", "customTag")),
                                )
                            })
                            .when_some(dot, |card, color| {
                                card.child(div().ml(px(2.0)).size(px(7.0)).rounded_full().bg(color))
                            })
                            .child(div().flex_1())
                            .child(small_button(
                                format!("provider-edit-{}", row.id).into(),
                                cx.t("settings.models", "edit"),
                            ))
                            .when(row.custom, |card| {
                                card.child(
                                    div()
                                        .id(SharedString::from(format!(
                                            "provider-remove-{}",
                                            row.id
                                        )))
                                        .px(px(14.0))
                                        .text_size(px(12.0))
                                        .text_color(p.alias_state_error_primary)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |hero, _, window, cx| {
                                            hero.remove_provider(index, window, cx)
                                        }))
                                        .child(cx.t("settings.models", "remove")),
                                )
                            })
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .h(px(44.0))
                    .mt(px(12.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_dashed()
                    .border_color(p.alias_border_l3)
                    .text_size(px(14.0))
                    .child(icon("plus-outline").size(14.0).color(p.alias_label_primary))
                    .child(cx.t("settings.models", "add")),
            )
    }

    fn pending_section(&self, section: Section, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .pt(px(8.0))
            .text_size(px(18.0))
            .line_height(px(28.0))
            .font_weight(FontWeight::MEDIUM)
            .child(section.label(cx))
            .child(
                div()
                    .pt(px(16.0))
                    .text_size(px(13.0))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(p.alias_label_tertiary)
                    .child(cx.t("common", "load.failed")),
            )
    }

    fn choices(&self, kind: GeneralControlKind, cx: &App) -> Vec<Choice> {
        let choice = |value: &'static str, ns: &str, key: &str| Choice {
            value,
            label: cx.t(ns, key),
        };
        match kind {
            GeneralControlKind::PermissionSelector => vec![
                choice("read-only", "settings.permission", "preset.readOnly"),
                choice(
                    "workspace-write",
                    "settings.permission",
                    "preset.workspaceWrite",
                ),
                choice(
                    FULL_ACCESS_PRESET,
                    "settings.permission",
                    "preset.fullAccess",
                ),
            ],
            GeneralControlKind::LanguageSelector => LANGUAGE_OPTIONS
                .iter()
                .map(|code| Choice {
                    value: code,
                    label: language_label(code).into(),
                })
                .collect(),
            GeneralControlKind::TranscriptViewSelector => TranscriptViewMode::ALL
                .iter()
                .map(|mode| choice(mode.as_str(), "chat", transcript_key(*mode)))
                .collect(),
            GeneralControlKind::CollapseTimingSelector => vec![
                choice("completion", "chat", "settings.collapse.completion"),
                choice("next-input", "chat", "settings.collapse.nextInput"),
            ],
            GeneralControlKind::FoldedRepliesSelector => vec![
                choice("all", "chat", "settings.foldedReplies.all"),
                choice("final", "chat", "settings.foldedReplies.final"),
            ],
            GeneralControlKind::LinkOpeningSelector => vec![
                choice("sidebar", "chat", "settings.links.sidebar"),
                choice("new-tab", "chat", "settings.links.newTab"),
            ],
            GeneralControlKind::BusyEnterSelector => vec![
                choice("queue", "conversation", "settings.enter.queue"),
                choice("steer", "conversation", "settings.enter.steer"),
            ],
            GeneralControlKind::PerformanceUsageSelector => vec![
                choice("compact", "chat", "settings.performance.compact"),
                choice("detailed", "chat", "settings.performance.detailed"),
            ],
            GeneralControlKind::FontSize { role, .. } => {
                let spec = role.size_spec();
                (spec.min..=spec.max)
                    .map(|size| Choice {
                        value: FONT_SIZES[(size - 10) as usize],
                        label: size.to_string().into(),
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn current_value(&self, kind: GeneralControlKind) -> String {
        let state = &self.settings.general;
        match kind {
            GeneralControlKind::PermissionSelector => state
                .permission
                .clone()
                .unwrap_or_else(|| "workspace-write".into()),
            GeneralControlKind::LanguageSelector => state.language.clone(),
            GeneralControlKind::TranscriptViewSelector => state.transcript_view.as_str().into(),
            GeneralControlKind::CollapseTimingSelector => state.collapse_timing.as_str().into(),
            GeneralControlKind::FoldedRepliesSelector => state.folded_replies.as_str().into(),
            GeneralControlKind::LinkOpeningSelector => state.link_opening.as_str().into(),
            GeneralControlKind::BusyEnterSelector => state.busy_enter.as_str().into(),
            GeneralControlKind::PerformanceUsageSelector => state.performance_usage.as_str().into(),
            GeneralControlKind::FontSize { role, .. } => state.font_size(role).to_string(),
            _ => String::new(),
        }
    }

    fn intent_for(&self, kind: GeneralControlKind, value: &str) -> Option<GeneralControlIntent> {
        Some(match kind {
            GeneralControlKind::PermissionSelector => {
                GeneralControlIntent::SelectPermission(value.to_owned())
            }
            GeneralControlKind::LanguageSelector => {
                GeneralControlIntent::SelectLanguage(value.to_owned())
            }
            GeneralControlKind::TranscriptViewSelector => {
                GeneralControlIntent::SelectTranscriptView(TranscriptViewMode::parse(value)?)
            }
            GeneralControlKind::CollapseTimingSelector => {
                GeneralControlIntent::SelectCollapseTiming(CollapseTiming::parse(value)?)
            }
            GeneralControlKind::FoldedRepliesSelector => {
                GeneralControlIntent::SelectFoldedReplies(FoldedReplies::parse(value)?)
            }
            GeneralControlKind::LinkOpeningSelector => {
                GeneralControlIntent::SelectLinkOpening(LinkOpening::parse(value)?)
            }
            GeneralControlKind::BusyEnterSelector => {
                GeneralControlIntent::SelectBusyEnter(BusyEnterBehavior::parse(value)?)
            }
            GeneralControlKind::PerformanceUsageSelector => {
                GeneralControlIntent::SelectPerformanceUsage(PerformanceUsageMode::parse(value)?)
            }
            GeneralControlKind::FontSize { role, .. } => {
                let target: i32 = value.parse().ok()?;
                let current = self.settings.general.font_size(role) as i32;
                GeneralControlIntent::StepFontSize {
                    role,
                    delta: target - current,
                }
            }
            _ => return None,
        })
    }

    fn general_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let availability = GeneralControlAvailability {
            action_cards_served: self.settings.served.contains("action-cards"),
            session_log_served: self.settings.served.contains("session-log-deepseek"),
            current_version_available: false,
            ..GeneralControlAvailability::default()
        };
        let rows = project_general_control_rows(&self.settings.general, availability);
        div()
            .flex()
            .flex_col()
            .when(self.settings.failed, |column| {
                column.child(
                    div()
                        .py(px(8.0))
                        .text_color(cx.theme().palette.alias_state_error_primary)
                        .child(cx.t("common", "load.failed")),
                )
            })
            .children(rows.iter().filter_map(|row| self.general_row(row, cx)))
    }

    fn general_row(&self, row: &GeneralControlRow, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = cx.theme().palette;
        let enabled = self.settings.writable;
        let title = cx.t(row.locale_namespace, row.title_key);
        let description = row
            .description_key
            .map(|key| cx.t(row.locale_namespace, key));
        let control: AnyElement = match row.kind {
            GeneralControlKind::AppearanceCubes => {
                let selected = self.settings.general.theme;
                return Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .py(px(16.0))
                        .border_b(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l2)
                        .child(div().text_size(px(14.0)).line_height(px(22.0)).child(title))
                        .child(
                            div().flex().gap(px(8.0)).children(
                                [
                                    (GeneralTheme::Light, "light-outline", "appearance.light"),
                                    (GeneralTheme::Dark, "dark-outline", "appearance.dark"),
                                    (
                                        GeneralTheme::System,
                                        "followsystem-outline",
                                        "appearance.system",
                                    ),
                                ]
                                .map(|(theme, glyph, key)| {
                                    let active = theme == selected;
                                    div()
                                        .id(key)
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .items_center()
                                        .justify_center()
                                        .gap(px(6.0))
                                        .h(px(84.0))
                                        .rounded(px(16.0))
                                        .border(px(if active { 1.0 } else { 0.5 }))
                                        .border_color(if active {
                                            p.alias_border_l4
                                        } else {
                                            p.alias_border_l3
                                        })
                                        .when(active, |cube| {
                                            cube.bg(p.alias_interactive_bg_hover_solid)
                                        })
                                        .when(enabled, |cube| {
                                            cube.cursor_pointer().on_click(cx.listener(
                                                move |hero, _, window, cx| {
                                                    hero.general_intent(
                                                        GeneralControlIntent::SelectTheme(theme),
                                                        window,
                                                        cx,
                                                    )
                                                },
                                            ))
                                        })
                                        .child(icon(glyph).size(16.0).color(p.alias_label_primary))
                                        .child(
                                            div()
                                                .text_size(px(14.0))
                                                .child(cx.t("settings.theme", key)),
                                        )
                                }),
                            ),
                        )
                        .into_any_element(),
                );
            }
            GeneralControlKind::DeveloperToolsSwitch
            | GeneralControlKind::ActionCardsSwitch
            | GeneralControlKind::SessionLogSwitch => {
                let state = &self.settings.general;
                let (checked, make): (bool, fn(bool) -> GeneralControlIntent) = match row.kind {
                    GeneralControlKind::DeveloperToolsSwitch => (
                        state.developer_tools,
                        GeneralControlIntent::SetDeveloperTools,
                    ),
                    GeneralControlKind::ActionCardsSwitch => {
                        (state.action_cards, GeneralControlIntent::SetActionCards)
                    }
                    _ => (
                        state.session_log_upload,
                        GeneralControlIntent::SetSessionLogUpload,
                    ),
                };
                let hero = cx.weak_entity();
                let change: SwitchChange = std::rc::Rc::new(move |next, window, cx| {
                    let _ = hero.update(cx, |hero, cx| hero.general_intent(make(next), window, cx));
                });
                switch_control(row.row_id, checked, !enabled, change, cx).into_any_element()
            }
            GeneralControlKind::ShortcutEditorButton => div()
                .id("shortcut-settings-view")
                .cursor_pointer()
                .on_click(cx.listener(|hero, _, window, cx| hero.open_shortcuts(window, cx)))
                .flex()
                .items_center()
                .h(px(36.0))
                .px(px(14.0))
                .rounded(px(10.0))
                .bg(p.alias_bg_module_platform)
                .text_size(px(14.0))
                .child(cx.t("shortcuts", "view"))
                .into_any_element(),
            GeneralControlKind::FontFamily { role } => {
                let input = self
                    .settings
                    .font_inputs
                    .iter()
                    .find(|(candidate, ..)| *candidate == role)
                    .map(|(_, input, _)| input.clone());
                return Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .py(px(16.0))
                        .border_b(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l2)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .pr(px(48.0))
                                .child(div().text_size(px(14.0)).line_height(px(22.0)).child(title))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .line_height(px(18.0))
                                        .text_color(p.alias_label_tertiary)
                                        .children(description),
                                ),
                        )
                        .child(
                            div()
                                .h(px(36.0))
                                .px(px(12.0))
                                .flex()
                                .items_center()
                                .rounded(px(10.0))
                                .bg(p.alias_bg_module_platform)
                                .text_size(px(14.0))
                                .children(input),
                        )
                        .into_any_element(),
                );
            }
            GeneralControlKind::DesktopChannelSelector | GeneralControlKind::CurrentVersionText => {
                return None;
            }
            kind => {
                let choices = self.choices(kind, cx);
                let current = self.current_value(kind);
                let label = choices
                    .iter()
                    .find(|choice| choice.value == current)
                    .map_or_else(|| current.clone().into(), |choice| choice.label.clone());
                let row_id = row.row_id;
                let hero = cx.weak_entity();
                let toggle: ControlAction = std::rc::Rc::new(move |_, cx| {
                    let _ = hero.update(cx, |hero, cx| {
                        hero.settings.menu = (hero.settings.menu != Some(row_id)).then_some(row_id);
                        cx.notify();
                    });
                });
                let mut anchor = div().relative().flex_none().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|hero, event: &gpui::MouseDownEvent, _, _| {
                        hero.settings.menu_at = Some(event.position);
                    }),
                );
                anchor = if matches!(kind, GeneralControlKind::FontSize { .. }) {
                    anchor.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .id(row.row_id)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(72.0))
                                    .h(px(36.0))
                                    .rounded(px(10.0))
                                    .bg(p.alias_bg_module_platform)
                                    .text_size(px(14.0))
                                    .cursor_pointer()
                                    .on_click(move |_, window, cx| toggle(window, cx))
                                    .child(label),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .text_size(px(14.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(cx.t("settings.theme", "fontSize.unit"))
                                    .child(
                                        icon("chevron-down-outline")
                                            .size(12.0)
                                            .color(p.alias_label_caption),
                                    ),
                            ),
                    )
                } else {
                    anchor.child(selector_button(row.row_id, label, !enabled, toggle, cx))
                };
                anchor.into_any_element()
            }
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(24.0))
                .min_h(px(64.0))
                .py(px(11.0))
                .border_b(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l2)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.0))
                        .child(div().text_size(px(14.0)).line_height(px(20.0)).child(title))
                        .when_some(description, |column, description| {
                            column.child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(18.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(description),
                            )
                        }),
                )
                .child(control)
                .into_any_element(),
        )
    }

    fn option_menu(
        &self,
        kind: GeneralControlKind,
        choices: Vec<Choice>,
        current: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .id("settings-option-menu")
            .occlude()
            .w(px(MENU_WIDTH))
            .max_h(px(320.0))
            .overflow_y_scroll()
            .p(px(4.0))
            .rounded(px(16.0))
            .bg(super::more_menu::flattened_menu_fill(&p))
            .shadow_lg()
            .children(choices.into_iter().map(|choice| {
                let selected = choice.value == current;
                let value = choice.value;
                div()
                    .id(SharedString::from(format!("option-{value}")))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .h(px(34.0))
                    .px(px(8.0))
                    .rounded(px(12.0))
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |hero, _, window, cx| {
                        if let Some(intent) = hero.intent_for(kind, value) {
                            hero.general_intent(intent, window, cx);
                        }
                    }))
                    .child(choice.label)
                    .when(selected, |row| {
                        row.child(
                            icon("check-outline")
                                .size(14.0)
                                .color(p.alias_label_primary),
                        )
                    })
            }))
    }
}

/// Static strings for font-size option values 10..=22.
const FONT_SIZES: [&str; 13] = [
    "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "22",
];

fn transcript_key(mode: TranscriptViewMode) -> &'static str {
    match mode {
        TranscriptViewMode::Compact => "settings.transcript.compact",
        TranscriptViewMode::Standard => "settings.transcript.standard",
        TranscriptViewMode::Detailed => "settings.transcript.detailed",
        TranscriptViewMode::Verbose => "settings.transcript.verbose",
    }
}

/// Endonyms shown by the oracle language selector.
fn language_label(code: &str) -> &'static str {
    match code {
        "zh" => "中文",
        "ja" => "日本語",
        "es" => "Español",
        "fr" => "Français",
        "de" => "Deutsch",
        "ru" => "Русский",
        "pt" => "Português",
        _ => "English",
    }
}
