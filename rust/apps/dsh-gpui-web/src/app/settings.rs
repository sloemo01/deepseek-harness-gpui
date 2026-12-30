//! The oracle Settings window: section navigation and the General section,
//! whose rows, options and writes come from the shared `ui-settings-general`
//! control model. Accepted values also drive the conversation (font size,
//! work details, collapse rules, busy Enter, performance and usage).

use dsh_ui_prelude::menu_style::{self, MenuStyle};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use dsh_client_ui_settings_general::units::u158a::nav_icon_glyph;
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
use dsh_client_ui_settings_models::section::{HostRpcFailure, NativeModelsSection};
use dsh_ui_prelude::{
    ActiveTheme, Elevation, Localize, Theme, ThemePreference, components::icon_button, icon,
    scrollbar::Scrollbar,
};
use gpui::{
    AnyElement, App, Bounds, Context, FocusHandle, FontWeight, IntoElement, MouseButton,
    ParentElement, Pixels, ScrollHandle, SharedString, Size, Styled, Window, div, point, prelude::*,
    px, size,
};
use serde_json::{Value, json};

use super::{Hero, plugin_bridge::PluginSection, press, shared_preferences};
use crate::transport;

const THEME_NAMESPACE: &str = "ui-theme";
const SOURCE_PREVIEW: &str = "ui-sidebar-documentpreview";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PreviewWrite {
    #[default]
    Idle,
    Pending,
    Failed,
}

/// A missing form contributes neither a switch nor a renderer. An explicitly
/// served form without an override uses the original default (Code).
fn preview_setting(namespaces: &[Value]) -> Option<(u64, bool)> {
    let view = namespaces.iter().find(|view| view["ns"] == SOURCE_PREVIEW)?;
    let revision = view["revision"].as_u64()?;
    Some((revision, view["value"]["newFilePreview"].as_bool().unwrap_or(false)))
}

/// A describe in flight before an accepted mutation cannot roll it back.
/// Do not keep a removed form alive across a new configuration snapshot.
fn retain_newer_preview(previous: &[Value], incoming: &mut [Value]) {
    if let (Some((old, _)), Some((new, _))) = (preview_setting(previous), preview_setting(incoming))
        && old > new
        && let Some(source) = previous.iter().find(|view| view["ns"] == SOURCE_PREVIEW)
        && let Some(target) = incoming.iter_mut().find(|view| view["ns"] == SOURCE_PREVIEW)
    {
        target.clone_from(source);
    }
}
/// Oracle option menu width.
const MENU_WIDTH: f32 = 144.0;
/// Right inset of the settings content column.
pub(super) const CONTENT_INSET: f32 = 24.0;

/// The name in a navigation row, cut off where the row ends.
fn nav_name(name: SharedString) -> gpui::Div {
    div().min_w_0().truncate().child(name)
}

/// Width of the navigation rail; the content column takes the rest.
pub(super) const NAV_WIDTH: f32 = 212.0;

/// A dialog narrower than this, as on a phone, puts the navigation above the
/// pages instead of beside them.
const STACKED_BELOW: f32 = 560.0;

fn stacked(frame_width: Pixels) -> bool {
    frame_width < px(STACKED_BELOW)
}

fn settings_frame(viewport: Size<Pixels>, overlay_inset: f32) -> Bounds<Pixels> {
    let margin = if stacked(viewport.width - px(48.0)) { 16.0 } else { 48.0 };
    let width = (viewport.width - px(margin)).max(px(0.0)).min(px(824.0));
    let height = (viewport.height - px(2.0 * overlay_inset.max(24.0)))
        .max(px(0.0))
        .min(px(800.0));
    Bounds::new(
        point((viewport.width - width) / 2.0, (viewport.height - height) / 2.0),
        size(width, height),
    )
}

/// What the pages of Settings are laid out in.
fn content_width(frame: Pixels) -> Pixels {
    let nav = if stacked(frame) { 0.0 } else { NAV_WIDTH };
    (frame - px(nav + 2.0 * CONTENT_INSET)).max(px(0.0))
}

/// The least width of a row's label beside its control.
const LABEL_MIN: f32 = 100.0;

/// The room kept free after the label of a row this wide.
fn label_gutter(row: Pixels) -> Pixels {
    px(if row < px(400.0) { 12.0 } else { 48.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_frame_reserves_equal_clearance_on_each_side() {
        let frame = settings_frame(size(px(1280.0), px(860.0)), 68.0);
        assert_eq!(frame.origin, point(px(228.0), px(68.0)));
        assert_eq!(frame.size, size(px(824.0), px(724.0)));

        let frame = settings_frame(size(px(760.0), px(500.0)), 0.0);
        assert_eq!(frame.origin, point(px(24.0), px(24.0)));
        assert_eq!(frame.size, size(px(712.0), px(452.0)));

        let frame = settings_frame(size(px(1440.0), px(1000.0)), 68.0);
        assert_eq!(frame.size.height, px(800.0));
        let frame = settings_frame(size(px(16.0), px(32.0)), 68.0);
        assert_eq!(frame.size, size(px(0.0), px(0.0)));

        // A phone: the dialog takes nearly the whole width.
        let frame = settings_frame(size(px(402.0), px(700.0)), 0.0);
        assert_eq!(frame.size.width, px(386.0));
        assert_eq!(content_width(frame.size.width), px(338.0));
    }

    #[gpui::test]
    fn a_label_keeps_its_width_beside_a_wide_control(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        for (width, below) in [(320.0, true), (1280.0, false)] {
            let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
            cx.simulate_resize(size(px(width), px(4000.0)));
            cx.update(|window, cx| {
                hero.update(cx, |hero, cx| {
                    hero.open_settings(window, cx);
                })
            });
            cx.run_until_parked();
            for row in ["language", "font-size-text", "collapse-timing"] {
                let label = cx.debug_bounds(Box::leak(format!("setting-label-{row}").into_boxed_str()));
                let label = label.unwrap_or_else(|| panic!("{row} is not drawn at {width}"));
                assert!(label.size.width >= px(LABEL_MIN + 12.0), "{row} at {width}: {label:?}");
                assert!(label.size.height < px(120.0), "{row} at {width}: {label:?}");
                let control = cx.debug_bounds(Box::leak(format!("setting-control-{row}").into_boxed_str())).unwrap();
                if row != "language" {
                    assert_eq!(control.origin.y >= label.bottom(), below, "{row} at {width}");
                }
            }
        }
    }

    #[gpui::test]
    fn a_long_plugin_name_ends_inside_its_navigation_row(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Light));
        let cx = cx.add_empty_window();
        for (name, cut) in [("Models", false), ("Context compression selector for long chats", true)] {
            cx.draw(gpui::point(px(0.0), px(0.0)), size(px(400.0), px(40.0)), move |_, _| {
                div().flex().w(px(140.0)).child(nav_name(name.into()).debug_selector(|| name.to_owned()))
            });
            let drawn = cx.debug_bounds(name).unwrap();
            assert_eq!(drawn.size.width == px(140.0), cut, "{name}: {drawn:?}");
            assert!(drawn.right() <= px(140.0), "{name}: {drawn:?}");
        }
    }

    #[gpui::test]
    fn a_phone_opens_settings_at_the_selected_tab(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        dsh_ui_prelude::touch::set(true);
        cx.simulate_resize(size(px(393.0), px(740.0)));
        let mut offset = |section| {
            cx.update(|window, cx| {
                hero.update(cx, |hero, cx| {
                    hero.settings.open = false;
                    hero.settings.section = section;
                    hero.open_settings(window, cx);
                })
            });
            cx.run_until_parked();
            hero.read_with(cx, |hero, _| hero.settings.nav_scroll.offset().x)
        };
        assert!(offset(Section::RemoteConnection) < px(-50.0));
        // The row was left at its end; the first tab comes back into view.
        assert!(offset(Section::General) > px(-13.0));
        dsh_ui_prelude::touch::set(false);
    }

    #[test]
    fn source_preview_is_opt_in_and_uses_only_the_served_boolean() {
        assert_eq!(preview_setting(&[]), None);
        let mut rows = [json!({"ns": SOURCE_PREVIEW, "revision": 3, "value": {}})];
        assert_eq!(preview_setting(&rows), Some((3, false)));
        rows[0]["value"]["newFilePreview"] = json!("true");
        assert_eq!(preview_setting(&rows), Some((3, false)));
        rows[0]["value"]["newFilePreview"] = json!(true);
        assert_eq!(preview_setting(&rows), Some((3, true)));
    }

    #[test]
    fn preview_resists_stale_reads_but_follows_newer_changes_and_removal() {
        let current = [json!({"ns":SOURCE_PREVIEW, "revision":2, "value":{"newFilePreview":true}})];
        let mut snapshot = [json!({"ns":SOURCE_PREVIEW, "revision":1, "value":{}})];
        retain_newer_preview(&current, &mut snapshot);
        assert_eq!(preview_setting(&snapshot), Some((2, true)));
        snapshot[0] = json!({"ns":SOURCE_PREVIEW, "revision":3, "value":{"newFilePreview":false}});
        retain_newer_preview(&current, &mut snapshot);
        assert_eq!(preview_setting(&snapshot), Some((3, false)));
        snapshot[0] = json!({"ns":"other", "revision":1});
        retain_newer_preview(&current, &mut snapshot);
        assert_eq!(preview_setting(&snapshot), None);
    }

    fn plugin_section(id: &str) -> PluginSection {
        PluginSection {
            id: id.to_owned(),
            label: format!("{id} label"),
        }
    }

    /// The listed pages, without the one that only a Mac has.
    fn nav_ids(rows: &[SettingsNavRow]) -> Vec<&str> {
        rows.iter().map(|row| row.target.id()).filter(|id| *id != "claude-code").collect()
    }

    #[test]
    fn claude_code_follows_codex_where_it_is_offered() {
        let rows = project_settings_nav_rows(false, &[], |_| 0);
        let codex = rows.iter().position(|row| row.target.id() == "codex-subscription").unwrap();
        let next = rows.get(codex + 1).map(|row| row.target.id());
        assert_eq!(next == Some("claude-code"), super::super::claude_code::OFFERED);
    }

    #[test]
    fn fixed_sections_carry_the_oracle_orders() {
        let rows: Vec<_> = Section::ALL
            .iter()
            .map(|section| (section.id(), section.order()))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("account", -10),
                ("general", 0),
                ("models", 10),
                ("codex-subscription", 15),
                ("claude-code", 16),
                ("agent-presets", 20),
                ("remote-connection", 25),
            ]
        );
    }

    #[test]
    fn navigation_places_default_order_plugin_rows_after_general() {
        let plugins = vec![plugin_section("zeta"), plugin_section("alpha")];
        let rows = project_settings_nav_rows(false, &plugins, |_| 0);
        assert_eq!(
            nav_ids(&rows),
            vec![
                "general",
                "zeta",
                "alpha",
                "models",
                "codex-subscription",
                "agent-presets",
                "remote-connection",
            ]
        );
    }

    #[test]
    fn navigation_puts_a_plugin_page_where_the_plugin_wants_it() {
        let plugins = vec![plugin_section("first"), plugin_section("middle"), plugin_section("last")];
        let rows = project_settings_nav_rows(false, &plugins, |id| match id {
            "first" => -1,
            "middle" => 10,
            _ => 100,
        });
        let ids = nav_ids(&rows);
        assert_eq!(ids[..4], ["first", "general", "models", "middle"]);
        assert_eq!(ids.last(), Some(&"last"));
    }

    #[test]
    fn navigation_shows_account_first_only_while_signed_in() {
        assert_eq!(
            nav_ids(&project_settings_nav_rows(true, &[], |_| 0)),
            vec![
                "account",
                "general",
                "models",
                "codex-subscription",
                "agent-presets",
                "remote-connection",
            ]
        );
        assert_eq!(
            nav_ids(&project_settings_nav_rows(false, &[], |_| 0)),
            vec![
                "general",
                "models",
                "codex-subscription",
                "agent-presets",
                "remote-connection",
            ]
        );
    }

    #[test]
    fn navigation_glyphs_follow_the_oracle_fallback_map() {
        assert_eq!(
            SettingsNavTarget::Native(Section::Account).glyph(),
            "user-outline"
        );
        assert_eq!(
            SettingsNavTarget::Native(Section::Models).glyph(),
            "data-outline"
        );
        assert_eq!(
            SettingsNavTarget::Native(Section::Plugins).glyph(),
            "personalization-outline"
        );
        assert_eq!(
            SettingsNavTarget::Native(Section::AgentPresets).glyph(),
            "agent-preset-outline"
        );
        assert_eq!(
            SettingsNavTarget::Native(Section::RemoteConnection).glyph(),
            "remote-connection-outline"
        );
        assert_eq!(
            SettingsNavTarget::Native(Section::ComputerUse).glyph(),
            "shield-outline"
        );
        assert_eq!(
            SettingsNavTarget::Plugin(plugin_section("archived-sessions")).glyph(),
            "archive-outline"
        );
        assert_eq!(
            SettingsNavTarget::Plugin(plugin_section("community-section")).glyph(),
            "settings-outline"
        );
    }
}

/// Settings navigation sections in oracle order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    General,
    Models,
    Subscription,
    Plugins,
    AgentPresets,
    RemoteConnection,
    /// The oracle's Computer Use permission panel, which the native shell
    /// hosts as its own section.
    ComputerUse,
    /// DSH's own page: what it does together with Claude Code on this Mac.
    ClaudeCode,
    /// Listed first, and only while signed in.
    Account,
}

impl Section {
    /// The sections Settings lists. The oracle's Built-in plugins inventory is
    /// left out by the owner's choice; the left sidebar's Plugins page is the
    /// one place for plugins. Computer Use permissions are set up from its plugin
    /// card and the chat approval, as in the oracle, not from this list.
    const ALL: [Self; 7] = [
        Self::Account,
        Self::General,
        Self::Models,
        Self::Subscription,
        Self::ClaudeCode,
        Self::AgentPresets,
        Self::RemoteConnection,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::General => "general",
            Self::Subscription => "codex-subscription",
            Self::Models => "models",
            Self::Plugins => "plugins",
            Self::AgentPresets => "agent-presets",
            Self::RemoteConnection => "remote-connection",
            Self::ComputerUse => "computer-use",
            Self::ClaudeCode => "claude-code",
        }
    }

    /// The oracle `settings.section` registration order value.
    fn order(self) -> i32 {
        match self {
            Self::Account => -10,
            Self::General => 0,
            // subscription-settings-entry.js registers it at 15.
            Self::Subscription => 15,
            Self::Models => 10,
            Self::Plugins => 15,
            Self::AgentPresets => 20,
            Self::RemoteConnection => 25,
            // Not an oracle settings section; the permission panel it hosts
            // belongs to the Computer Use bundle, so it follows every oracle
            // section and never reorders one.
            Self::ComputerUse => 30,
            Self::ClaudeCode => 16,
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Subscription => "codex-subscription",
            // The oracle's section-icon slot is unhosted; the shell's known-id
            // glyph map has no entry for a permission panel.
            Self::ComputerUse => "shield-outline",
            Self::ClaudeCode => "guide-terminal",
            _ => nav_icon_glyph(self.id()),
        }
    }

    fn label(self, cx: &App) -> SharedString {
        match self {
            Self::Account => cx.t("settings.account", "nav"),
            Self::General => cx.t("settings", "general.nav"),
            Self::Subscription => super::codex::t(cx, "nav").into(),
            Self::Models => cx.t("settings.models", "nav"),
            Self::Plugins => cx.t("pluginManager", "settingsEntry"),
            Self::AgentPresets => cx.t("settings.agentPreset", "nav"),
            Self::RemoteConnection => cx.t("remoteConnection", "title"),
            Self::ComputerUse => super::cua_authorize::nav_label(cx),
            Self::ClaudeCode => super::claude_code::nav_label(cx),
        }
    }
}

/// One row target in Settings navigation: a natively rendered product section
/// or a plugin-registered `settings.section` surface.
#[derive(Clone, Debug, PartialEq, Eq)]
enum SettingsNavTarget {
    Native(Section),
    Plugin(PluginSection),
}

impl SettingsNavTarget {
    fn id(&self) -> &str {
        match self {
            Self::Native(section) => section.id(),
            Self::Plugin(section) => &section.id,
        }
    }

    fn active(&self, settings: &Settings) -> bool {
        match self {
            Self::Native(section) => settings.plugin.is_none() && settings.section == *section,
            Self::Plugin(section) => settings.plugin.as_deref() == Some(section.id.as_str()),
        }
    }

    fn element_id(&self) -> String {
        match self {
            Self::Native(section) => format!("settings-nav-{}", *section as u8),
            Self::Plugin(section) => format!("settings-nav-plugin-{}", section.id),
        }
    }

    /// The shell's fallback for a page without a `settings.section.icon` entry:
    /// the known-id glyph map, then the settings gear.
    fn glyph(&self) -> &'static str {
        match self {
            Self::Native(section) => section.glyph(),
            Self::Plugin(section) => nav_icon_glyph(&section.id),
        }
    }

    fn label(&self, cx: &App) -> SharedString {
        match self {
            Self::Native(section) => section.label(cx),
            Self::Plugin(section) => SharedString::from(section.label.clone()),
        }
    }
}

/// A navigation row before label localization. `sequence` preserves the
/// oracle's stable tie order inside the registration classes the native shell
/// can observe.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SettingsNavRow {
    target: SettingsNavTarget,
    order: i32,
    sequence: usize,
}

/// Merge native and plugin sections into the oracle's ascending-order nav.
///
/// `order_of` answers a plugin section's registered `order`; the slot contract's
/// default is `0`, which also stands until the page has said more.
fn project_settings_nav_rows(
    signed_in: bool,
    plugin_sections: &[PluginSection],
    order_of: impl Fn(&str) -> i32,
) -> Vec<SettingsNavRow> {
    let mut rows: Vec<_> = Section::ALL
        .into_iter()
        .enumerate()
        .filter_map(|(sequence, section)| {
            let listed = match section {
                Section::Account => signed_in,
                Section::ClaudeCode => super::claude_code::OFFERED,
                _ => true,
            };
            listed.then_some(SettingsNavRow {
                target: SettingsNavTarget::Native(section),
                order: section.order(),
                sequence,
            })
        })
        .collect();
    rows.extend(
        plugin_sections
            .iter()
            .enumerate()
            .map(|(index, section)| SettingsNavRow {
                target: SettingsNavTarget::Plugin(section.clone()),
                order: order_of(&section.id),
                sequence: Section::ALL.len() + index,
            }),
    );
    rows.sort_by_key(|row| (row.order, row.sequence));
    rows
}

pub(super) struct Settings {
    pub(super) open: bool,
    pub(super) focus: FocusHandle,
    pub(super) opener: FocusHandle,
    pending: bool,
    /// Settings changed while they were being read.
    reread: bool,
    writable: bool,
    failed: bool,
    preview_write: PreviewWrite,
    pub(super) section: Section,
    /// Selected plugin-registered section; overrides `section` while set.
    plugin: Option<String>,
    content_scroll: ScrollHandle,
    /// Sideways position of the section tabs of a narrow window.
    nav_scroll: ScrollHandle,
    content_scrollbar: Scrollbar,
    /// Accepted General values; read by the conversation.
    pub(super) general: GeneralControlsState,
    pub(super) revisions: HashMap<String, u64>,
    served: HashSet<String>,
    /// Row id whose option menu is open.
    menu: Option<&'static str>,
    /// Painted selector bounds per row id; the open menu hangs off its row's.
    anchors: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    models: gpui::Entity<NativeModelsSection>,
    /// Latest served namespace views, for the section surfaces.
    pub(super) namespaces: Vec<Value>,
    /// `settings/openSettingsDocument` failed; the header shows the error.
    pub(super) open_failed: bool,
    pub(super) remote: super::settings_remote::Remote,
    /// Computer Use permission panel: the Host observations it presents.
    pub(super) cua_authorize: super::cua_authorize::CuaAuthorize,
    pub(super) claude_code: super::claude_code::ClaudeCode,
    /// Font-family text fields per role with their Enter subscriptions.
    pub(super) font_inputs: Vec<(
        FontRole,
        gpui::Entity<dsh_ui_prelude::composer::ComposerInput>,
        gpui::Subscription,
    )>,
}

impl Settings {
    pub(super) fn general_active(&self) -> bool {
        self.open && self.plugin.is_none() && self.section == Section::General
    }

    /// The Settings dialog finished its describe read for the served namespaces.
    pub(super) fn describe_loaded(&self) -> bool {
        !self.pending && (!self.namespaces.is_empty() || self.failed)
    }

    pub(super) fn new(window: &mut Window, cx: &mut Context<Hero>) -> Self {
        let placeholder = cx.t("settings.theme", "fontFamily.placeholder");
        let font_inputs = FontRole::ALL
            .into_iter()
            .map(|role| {
                let input = cx.new(|cx| {
                    let mut input = dsh_ui_prelude::composer::ComposerInput::new(
                        dsh_ui_prelude::composer::Draft::new(""),
                        placeholder.clone(),
                        cx,
                    );
                    input.placeholder_color(|palette| palette.alias_label_tertiary);
                    input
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
                let focus = gpui::Focusable::focus_handle(input.read(cx), cx);
                let field = input.clone();
                cx.on_blur(&focus, window, move |hero, window, cx| {
                    let input = field.read(cx).draft().text().to_owned();
                    if input != hero.settings.general.font_family(role) {
                        hero.general_intent(
                            GeneralControlIntent::CommitFontFamily { role, input },
                            window,
                            cx,
                        );
                    }
                })
                .detach();
                (role, input, subscription)
            })
            .collect();
        let models = cx.new(|cx| {
            NativeModelsSection::new(
                Rc::new(|method, args| {
                    Box::pin(async move {
                        super::settings_host::rpc(method, args)
                            .await
                            .map_err(|error| HostRpcFailure {
                                code: error.code,
                                message: error.message,
                            })
                    })
                }),
                window,
                cx,
            )
        });
        Self {
            font_inputs,
            open: false,
            focus: cx.focus_handle(),
            opener: cx.focus_handle(),
            pending: false,
            reread: false,
            writable: false,
            failed: false,
            preview_write: PreviewWrite::Idle,
            section: Section::General,
            plugin: None,
            content_scroll: ScrollHandle::new(),
            nav_scroll: ScrollHandle::new(),
            content_scrollbar: Scrollbar::default(),
            general: {
                // The oracle shows the coding view until the user turns it off.
                let mut general = GeneralControlsState::for_client(false);
                general.developer_tools = true;
                general
            },
            revisions: HashMap::new(),
            served: HashSet::new(),
            menu: None,
            anchors: Rc::default(),
            models,
            namespaces: Vec::new(),
            open_failed: false,
            remote: Default::default(),
            cua_authorize: Default::default(),
            claude_code: Default::default(),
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

/// Switch the interface language; false for a code without a translation.
fn set_language(code: &str, cx: &mut App) -> bool {
    // Computer use says in the same language which window it works in.
    #[cfg(target_os = "macos")]
    crate::platform::live::set_language(code);
    let locale = dsh_ui_prelude::Locale::ALL
        .into_iter()
        .find(|locale| locale.code() == code);
    if let Some(locale) = locale {
        cx.update_global::<dsh_ui_prelude::locale::Catalog, _>(|catalog, _| {
            catalog.set_locale(locale)
        });
    }
    locale.is_some()
}

/// Paint the first frame in the theme and language of the last launch. The
/// Host's settings replace both.
pub(super) fn adopt_cached(theme: Option<&str>, language: Option<&str>, cx: &mut App) {
    if let Some(preference) = theme.and_then(ThemePreference::parse) {
        cx.update_global::<Theme, _>(|theme, _| theme.set_preference(preference));
    }
    if let Some(code) = language {
        set_language(code, cx);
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
    /// The theme and language to keep for the next launch, once the settings
    /// have arrived.
    pub(super) fn served_looks(&self) -> (Option<String>, Option<String>) {
        let (served, general) = (&self.settings.served, &self.settings.general);
        (
            served.contains(THEME_NAMESPACE).then(|| general.theme.as_str().to_owned()),
            served.contains("locale").then(|| general.language.clone()),
        )
    }

    fn adopt_namespace(&mut self, ns: &str, revision: u64, value: &Value, cx: &mut Context<Self>) {
        self.settings.revisions.insert(ns.to_owned(), revision);
        self.settings.served.insert(ns.to_owned());
        fold_namespace(&mut self.settings.general, ns, value);
        if ns == "locale" {
            if set_language(&self.settings.general.language, cx) {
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
            let code_size = self.settings.general.code_font_size as f32;
            super::terminal::set_font(
                self.settings.general.terminal_font_family.clone(),
                self.settings.general.terminal_font_size as f32,
            );
            cx.update_global::<Theme, _>(|theme, _| {
                theme.set_preference(preference);
                theme.typography.code_font_size = code_size;
            });
            crate::diagnostics::set_theme_preference(preference);
        }
    }

    pub(super) fn load_settings(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.settings.pending {
            self.settings.reread = true;
            return;
        }
        self.settings.pending = true;
        self.settings.reread = false;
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
                        let mut namespaces = snapshot
                            .get("namespaces")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        hero.settings.failed = namespaces.is_empty();
                        retain_newer_preview(&hero.settings.namespaces, &mut namespaces);
                        if preview_setting(&namespaces).is_none() {
                            hero.settings.preview_write = PreviewWrite::Idle;
                        }
                        hero.settings.namespaces.clone_from(&namespaces);
                        for namespace in &namespaces {
                            let (Some(ns), Some(revision)) = (
                                namespace.get("ns").and_then(Value::as_str),
                                namespace.get("revision").and_then(Value::as_u64),
                            ) else {
                                continue;
                            };
                            let value = namespace.get("value").cloned().unwrap_or(Value::Null);
                            // An answer from before this window's last write is old.
                            let current = hero.settings.revisions.get(ns).is_none_or(|known| *known <= revision);
                            hero.adopt_namespace(ns, revision, &value, cx);
                            if ns == shared_preferences::NAMESPACE && current {
                                hero.adopt_shared_preferences(&value, window, cx);
                            }
                        }
                        crate::diagnostics::set_settings_editable(hero.settings.writable);
                        hero.cached_permission = None;
                        hero.load_model_names(window, cx);
                        hero.apply_conversation_settings(window, cx);
                        hero.save_sidebar_snapshot(cx);
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        hero.settings.failed = true;
                        hero.settings.writable = false;
                    }
                }
                if hero.settings.reread {
                    hero.load_settings(window, cx);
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

    pub(super) fn general_intent(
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
        if ns == SOURCE_PREVIEW {
            if self.settings.preview_write == PreviewWrite::Pending || self.settings.pending
                || preview_setting(&self.settings.namespaces).is_none()
            {
                return;
            }
            self.settings.preview_write = PreviewWrite::Pending;
            cx.notify();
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
                if ns == SOURCE_PREVIEW {
                    if hero.settings.preview_write != PreviewWrite::Pending {
                        return;
                    }
                    hero.settings.preview_write = PreviewWrite::Idle;
                    match (preview_setting(&hero.settings.namespaces), &result) {
                        (Some((known, _)), Ok(view)) if view["ns"] == SOURCE_PREVIEW
                            && view["revision"].as_u64().is_some_and(|revision| revision >= known)
                            && view["value"]["newFilePreview"].is_boolean() => {
                            hero.adopt_settings_view(view, window, cx);
                        }
                        (_, Err(_)) => {
                            hero.settings.preview_write = PreviewWrite::Failed;
                            hero.load_settings(window, cx);
                        }
                        _ => hero.load_settings(window, cx),
                    }
                    cx.notify();
                    return;
                }
                match result {
                    Ok(namespace) => {
                        hero.adopt_settings_view(&namespace, window, cx);
                        if ns == "permission" {
                            hero.apply_default_permission_to_blank(window, cx);
                        }
                    }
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

    /// The Host pins a session's permission when it creates it, so a blank
    /// session made before the default changed would keep the old preset;
    /// switch the open one, while still unused, to the new default.
    fn apply_default_permission_to_blank(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(default) = self.settings.general.permission.clone() else {
            return;
        };
        let blank = self.turn.session.as_deref().is_some_and(|open| {
            self.sessions
                .items
                .iter()
                .any(|row| row.blank && row.session_id.as_ref() == open)
        });
        if blank && !self.permission.has_pending() {
            self.queue_permission(default, window, cx);
        }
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
        self.apply_conversation_settings(window, cx);
        cx.notify();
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

    pub(super) fn reset_settings_scroll(&self) {
        self.settings.content_scroll.set_offset(point(px(0.0), px(0.0)));
    }

    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.open = false;
        self.chat_import.reset();
        self.hush_voice(window, cx);
        self.reset_settings_scroll();
        self.account
            .ui
            .update(cx, |ui, cx| ui.set_settings_open(false, cx));
        self.settings.remote.stop_pairing_poll();
        self.settings.menu = None;
        crate::diagnostics::set_settings_open(false);
        self.settings.opener.focus(window);
        if let Some(panel) = self.pages.next.take() {
            self.open_panel(panel, window, cx);
        }
        cx.notify();
    }

    pub(super) fn settings_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let scrollbar = self
            .settings
            .content_scrollbar
            .always(
                &self.settings.content_scroll,
                theme.scrollbar_thumb(Elevation::L2, false),
                theme.scrollbar_thumb(Elevation::L2, true),
            )
            .bottom(px(16.0))
            .right(px(2.0));
        let frame = settings_frame(window.viewport_size(), super::shell::overlay_top_inset(window));
        crate::diagnostics::clear_pairing_deny_bounds();
        if super::plugin_bridge::pending(self.settings.plugin.as_deref()) {
            window.request_animation_frame();
        }
        // Account and subscription links can change sections without a nav click.
        if !self.settings.general_active() {
            self.chat_import.leave_general();
        }
        let native = self.settings.plugin.is_none();
        let body = if let Some(id) = self.settings.plugin.clone() {
            // The page has the insets inside it: what a plugin draws over them shows.
            div().size_full().child(super::plugin_bridge::viewport(id, stacked(frame.size.width))).into_any_element()
        } else {
            match self.settings.section {
            Section::General => self.general_section(window, cx).into_any_element(),
            Section::Subscription => self.subscription_page(window, cx),
            Section::Models => models_with_plugin_footer(self.settings.models.clone()),
            Section::AgentPresets => self.presets_section_view(window, cx),
            Section::RemoteConnection => self.remote_section(cx).into_any_element(),
            Section::ComputerUse => self.cua_authorize_view(window, cx),
            Section::ClaudeCode => self.claude_code_section(cx).into_any_element(),
            Section::Account => self
                .account
                .ui
                .update(cx, |ui, cx| ui.render_section(window, cx)),
            other => self.pending_section(other, cx).into_any_element(),
            }
        };
        let body = if native {
            super::apart::apart(content_width(frame.size.width), body).into_any_element()
        } else {
            body
        };
        div()
            .id("settings-backdrop")
            .absolute()
            .inset_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().palette.alias_bg_mask_1)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|hero, _, window, cx| hero.close_settings(window, cx)),
            )
            .child(
                super::motion::dialog("settings", div()
                    .id("settings-dialog")
                    .track_focus(&self.settings.focus)
                    .tab_group()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, event: &gpui::MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if let Some(row) = hero.settings.menu.take() {
                                press::dismissed(row, event.position);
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
                    .w(frame.size.width)
                    .h(frame.size.height)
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
                                                .child(cx.t("settings", "openDocument.error")),
                                        )
                                    })
                                    // It opens on the Mac, out of sight of a phone.
                                    .when(!dsh_ui_prelude::touch::is(), |row| row.child(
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
                                    ))
                                    .child(
                                        div()
                                            .id("close-settings")
                                            .flex()
                                            .flex_none()
                                            .items_center()
                                            .justify_center()
                                            .size(px(28.0))
                                            .hit_slop(dsh_ui_prelude::touch::slop(28.0), dsh_ui_prelude::touch::slop(28.0))
                                            .rounded(px(8.0))
                                            .cursor_pointer()
                                            .hover(move |style| {
                                                style.bg(p.alias_interactive_bg_hover)
                                            })
                                            .child(
                                                icon("close-outline")
                                                    .medium()
                                                    .size(14.0)
                                                    .color(p.alias_label_primary),
                                            )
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
                            .when(stacked(frame.size.width), |body| body.flex_col())
                            .child(self.settings_nav(stacked(frame.size.width), cx))
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .min_w_0()
                                    .child(
                                        dsh_ui_prelude::edge_fade::page(div().id("settings-content"))
                                            .size_full()
                                            .overflow_y_scroll()
                                            .track_scroll(&self.settings.content_scroll)
                                            .when(native, |content| content.px(px(CONTENT_INSET)).pb(px(24.0)))
                                            .child(body),
                                    )
                                    .children(self.subscription_pinned_tabs(
                                        -f32::from(self.settings.content_scroll.offset().y),
                                        cx,
                                    ))
                                    .child(scrollbar),
                            ),
                    )
                    .children(self.open_menu(frame, cx))),
            )
    }

    /// The open selector's option list, drawn in the dialog's top layer below
    /// the press that opened it so the scrolling content cannot clip it.
    fn open_menu(
        &self,
        frame: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let row_id = self.settings.menu?;
        let anchor = *self.settings.anchors.borrow().get(row_id)?;
        let availability = GeneralControlAvailability::default();
        let row = project_general_control_rows(&self.settings.general, availability)
            .into_iter()
            .find(|row| row.row_id == row_id)?;
        let choices = self.choices(row.kind, cx);
        let current = self.current_value(row.kind);
        let menu_height = menu_style::height(choices.len()).min(320.0);
        // Menus share their selector's right edge and sit a little below it, or
        // above it when the dialog has no room.
        let right = frame.right() - anchor.right();
        let below = anchor.bottom() - frame.top() + px(menu_style::ANCHOR);
        let y = if below + px(menu_height) > frame.size.height - px(12.0) {
            (anchor.top() - frame.top() - px(menu_style::ANCHOR + menu_height)).max(px(12.0))
        } else {
            below
        };
        Some(
            div()
                .absolute()
                .right(right)
                .top(y)
                .child(super::motion::menu(
                    row_id,
                    self.option_menu(row.kind, choices, &current, cx),
                ))
                .into_any_element(),
        )
    }

    /// Scroll the row of tabs a phone shows to the selected one.
    pub(super) fn show_settings_tab(&self, cx: &Context<Self>) {
        let rows = project_settings_nav_rows(
            self.account.ui.read(cx).signed_in(),
            &super::plugin_bridge::sections(),
            super::plugin_bridge::section_order,
        );
        if let Some(ix) = rows.iter().position(|row| row.target.active(&self.settings)) {
            self.settings.nav_scroll.scroll_to_item(ix);
        }
    }

    /// Shows the page `target` of the open Settings dialog.
    fn select_settings(&mut self, target: &SettingsNavTarget, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            SettingsNavTarget::Native(section) => {
                let section = *section;
                // The oracle's Plugins entry is a link to the Plugins page.
                if section == Section::Plugins {
                    self.close_settings(window, cx);
                    self.open_panel(super::pages::Panel::Plugins, window, cx);
                    return;
                }
                let changed = self.settings.plugin.take().is_some()
                    || self.settings.section != section;
                if changed {
                    self.chat_import.reset();
                    self.settings.remote.stop_pairing_poll();
                }
                if section != Section::Subscription {
                    self.hush_voice(window, cx);
                }
                self.settings.section = section;
                self.settings.menu = None;
                self.show_settings_tab(cx);
                if section == Section::Subscription { self.visit_subscription(false, window, cx); }
                if section == Section::Models {
                    self.settings
                        .models
                        .update(cx, |models, cx| models.refresh_if_loaded(cx));
                }
                if section == Section::ComputerUse {
                    // A visit starts from the Host's current state.
                    self.settings.cua_authorize.unload();
                    self.settings.cua_authorize.close_guide(cx);
                }
                if changed && section == Section::RemoteConnection {
                    self.load_remote(window, cx);
                }
                if section == Section::ClaudeCode {
                    self.load_claude_code(window, cx);
                }
                cx.notify();
            }
            SettingsNavTarget::Plugin(section) => {
                self.chat_import.reset();
                self.settings.remote.stop_pairing_poll();
                self.settings.plugin = Some(section.id.clone());
                self.settings.menu = None;
                self.show_settings_tab(cx);
                cx.notify();
            }
        }
    }

    /// Opens the Settings dialog on the page `id`, or on its first page if there is none of that name.
    pub(super) fn open_settings_at(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let signed_in = self.account.ui.read(cx).signed_in();
        let sections = super::plugin_bridge::sections();
        let rows = project_settings_nav_rows(signed_in, &sections, super::plugin_bridge::section_order);
        let target = rows.into_iter().map(|row| row.target).find(|target| target.id() == id);
        let target = target.unwrap_or(SettingsNavTarget::Native(Section::General));
        // This entry opens the Plugins page instead of the dialog.
        if target != SettingsNavTarget::Native(Section::Plugins) {
            self.open_settings(window, cx);
        }
        self.select_settings(&target, window, cx);
    }

    fn settings_nav(&self, stacked: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let plugin_sections = super::plugin_bridge::sections();
        let rows =
            project_settings_nav_rows(self.account.ui.read(cx).signed_in(), &plugin_sections, super::plugin_bridge::section_order);
        let nav = div()
            .id("settings-nav")
            .flex()
            .flex_none()
            .gap(px(4.0))
            .px(px(12.0))
            .map(|nav| {
                if stacked {
                    nav.w_full().overflow_x_scroll().pb(px(8.0))
                } else {
                    nav.flex_col().w(px(NAV_WIDTH)).pt(px(10.0))
                }
            })
            .children(rows.into_iter().map(|row| {
                let target = row.target;
                let active = target.active(&self.settings);
                let element_id = target.element_id();
                let mark = icon(target.glyph()).medium().size(16.0).color(p.alias_label_primary).into_any_element();
                let mark = match &target {
                    SettingsNavTarget::Plugin(section) if super::plugin_bridge::has_section_icon(&section.id) => {
                        super::plugin_bridge::section_icon(&section.id, 16.0, active, mark)
                    }
                    _ => mark,
                };
                let label = target.label(cx);
                div()
                    .id(SharedString::from(element_id))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(if stacked { 44.0 } else { 40.0 }))
                    .px(px(12.0))
                    .when(stacked, |row| row.flex_none())
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .when(active, |row| row.bg(p.specific_sidebar_nav_item_active))
                    .when(!active, |row| {
                        row.hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    })
                    .on_click(cx.listener(move |hero, _, window, cx| hero.select_settings(&target, window, cx)))
                    .child(mark)
                    .child(nav_name(label))
            }));
        if !stacked {
            return nav.into_any_element();
        }
        let ground = p.alias_bg_layer_2;
        dsh_ui_prelude::edge_fade::strip(div().flex_none().w_full(), nav, &self.settings.nav_scroll, ground)
    }

    pub(super) fn refresh_selected_remote_settings(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.section == Section::RemoteConnection {
            self.load_remote(window, cx);
        }
        if self.settings.section == Section::ComputerUse {
            self.refresh_cua_authorize(window, cx);
        }
        if self.settings.section == Section::ClaudeCode {
            self.load_claude_code(window, cx);
        }
    }

    pub(super) fn shows_claude_code(&self) -> bool {
        self.settings.open && self.settings.section == Section::ClaudeCode
    }

    /// Oracle Models rows: DeepSeek API plus user-declared providers, each
    /// with its credential state from `credentials/describe`.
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
            _ => return None,
        })
    }

    /// The live, accepted setting shadows Code; a pending write does not.
    pub(super) fn new_file_preview(&self, _cx: &App) -> bool {
        matches!(preview_setting(&self.settings.namespaces), Some((_, true)))
    }

    fn preview_switch(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, checked) = preview_setting(&self.settings.namespaces)?;
        let disabled = self.settings.preview_write == PreviewWrite::Pending
            || self.settings.pending || !self.settings.writable;
        let owner = cx.weak_entity();
        let change: SwitchChange = Rc::new(move |next, window, cx| {
            let _ = owner.update(cx, |hero, cx| {
                hero.write_setting(SOURCE_PREVIEW, vec!["newFilePreview"], json!(next), window, cx);
            });
        });
        let label = div().flex().flex_col().flex_1().min_w_0().gap(px(4.))
            .text_size(px(14.)).line_height(px(20.))
            .child(cx.t("sidebarSourcePreview", "settings.title"))
            .when(self.settings.preview_write == PreviewWrite::Failed, |label| {
                label.child(div().text_size(px(12.)).line_height(px(18.))
                    .text_color(cx.theme().palette.alias_state_error_primary)
                    .child(cx.t("sidebarSourcePreview", "settings.error")))
            });
        Some(div().flex().items_center().gap(px(24.)).py(px(16.))
            .child(label)
            .child(switch_control("new-file-preview", checked, disabled, change, cx))
            .into_any_element())
    }

    fn general_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let availability = GeneralControlAvailability {
            action_cards_served: self.settings.served.contains("action-cards"),
            session_log_served: self.settings.served.contains("session-log-deepseek"),
            ..GeneralControlAvailability::default()
        };
        use dsh_client_ui_settings_general::units::{u158a::copy, u158b::GeneralGroup};
        let mut rows = project_general_control_rows(&self.settings.general, availability);
        rows.sort_by_key(|row| row.kind.group_order());
        let mut import = self.chat_import_action(window, cx);
        let p = cx.theme().palette;
        let locale = cx.global::<dsh_ui_prelude::Catalog>().locale();
        let mut body = div().flex().flex_col().min_w_0().gap(px(28.)).py(px(8.))
            .child(div().text_size(px(18.)).line_height(px(28.)).mb(px(-4.))
                .font_weight(FontWeight::MEDIUM).child(copy(locale, "general.nav")))
            .when(self.settings.failed, |column| {
                column.child(div().text_color(p.alias_state_error_primary)
                    .child(cx.t("common", "load.failed")))
            });
        let width = settings_frame(window.viewport_size(), super::shell::overlay_top_inset(window)).size.width;
        // The card's own padding is on both sides of a row.
        let width = (content_width(width) - px(32.)).max(px(0.)) - dsh_ui_prelude::components::hairline() * 2.;
        for group in GeneralGroup::ALL {
            let mut controls: Vec<_> = rows.iter()
                .filter(|row| row.kind.group_order().0 == group)
                .filter_map(|row| self.general_row(row, label_gutter(width), window, cx))
                .collect();
            // Display order 35, after performance (30).
            if group == GeneralGroup::Display {
                controls.extend(self.preview_switch(cx));
                controls.extend(self.safari_settings_row(cx));
            }
            if group == GeneralGroup::Preferences {
                controls.extend(super::plugin_bridge::column_place("settings.general.item"));
            }
            if group == GeneralGroup::Data {
                controls.extend(import.take());
            }
            if group == GeneralGroup::Notifications {
                controls.extend(super::plugin_bridge::column_place("settings.general.group.notifications.item"));
            }
            if controls.is_empty() { continue; }
            let last = controls.len() - 1;
            let card = div().flex().flex_col().min_w_0().px(px(16.))
                .rounded(px(dsh_ui_prelude::metrics::radius::XL))
                .bg(p.alias_bg_layer_2).border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l4)
                .children(controls.into_iter().enumerate().map(|(index, row)| {
                    div().when(index != last, |el| el.border_b(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l2)).child(super::apart::apart(width, row))
                }));
            body = body.child(div().flex().flex_col().min_w_0().gap(px(10.))
                .child(div().font_weight(FontWeight::MEDIUM).text_size(px(13.))
                    .line_height(px(22.)).child(copy(locale, group.title())))
                .child(card));
        }
        body
    }

    fn general_row(
        &self,
        row: &GeneralControlRow,
        gutter: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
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
                        .gap(px(8.0))
                        .py(px(16.0))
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
                                        .gap(px(4.0))
                                        .h(px(84.0))
                                        .rounded(px(16.0))
                                        .border(dsh_ui_prelude::components::hairline())
                                        .border_color(if active {
                                            // `--dsw-alias-border-selected`.
                                            gpui::rgb(0xadb2b8)
                                        } else {
                                            p.alias_border_l4
                                        })
                                        .when(active, |cube| cube.bg(p.alias_bg_module_platform))
                                        .when(!active && enabled, |cube| {
                                            cube.hover(move |style| {
                                                style.bg(p.alias_interactive_bg_hover)
                                            })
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
                                        .child(
                                            icon(glyph)
                                                .medium()
                                                .size(16.0)
                                                .color(p.alias_label_primary),
                                        )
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
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .w(px(257.0))
                    .max_w_full()
                    .h(px(33.0))
                    .px(px(10.0))
                    .rounded(px(12.0))
                    .border(dsh_ui_prelude::components::hairline())
                    .border_color(
                        if input.as_ref().is_some_and(|input| {
                            gpui::Focusable::focus_handle(input.read(cx), cx).is_focused(window)
                        }) {
                            p.alias_state_business_primary
                        } else {
                            p.alias_border_l4
                        },
                    )
                    .bg(p.alias_bg_layer_1)
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .children(input.map(|input| div().flex_1().min_w_0().child(input)))
                    .into_any_element()
            }
            GeneralControlKind::FontSize { role, expander } => {
                self.font_size_control(role, expander, cx)
            }
            GeneralControlKind::DesktopChannelSelector => return None,
            GeneralControlKind::CurrentVersionText => {
                let version = env!("DSH_PACKAGE_VERSION");
                return Some(
                    div()
                        .py(px(16.0))
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .child(
                            cx.t("settings", "general.currentVersion")
                                .replace("{version}", version),
                        )
                        .into_any_element(),
                );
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
                let toggle: ControlAction = Rc::new(move |window, cx| {
                    let closed = press::closed_at(row_id, window.mouse_position());
                    let _ = hero.update(cx, |hero, cx| {
                        hero.settings.menu =
                            (!closed && hero.settings.menu != Some(row_id)).then_some(row_id);
                        cx.notify();
                    });
                });
                let anchors = self.settings.anchors.clone();
                div()
                    .relative()
                    .flex_none()
                    .child(selector_button(row.row_id, label, !enabled, toggle, cx))
                    .child(
                        gpui::canvas(
                            move |bounds, _, _| {
                                anchors.borrow_mut().insert(row_id, bounds);
                            },
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .into_any_element()
            }
        };
        // The switch rows are set tighter and darker than the others.
        let switch = matches!(
            row.kind,
            GeneralControlKind::DeveloperToolsSwitch
                | GeneralControlKind::ActionCardsSwitch
                | GeneralControlKind::SessionLogSwitch
        );
        let action_cards = row.kind == GeneralControlKind::ActionCardsSwitch;
        let gutter = if action_cards { px(0.0) } else { gutter };
        let details = action_cards.then(|| {
            div()
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(20.0))
                .rounded(px(8.0))
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(icon("info-outline").size(11.0).color(p.alias_label_caption))
                .child(
                    dsh_ui_prelude::hint::hint(
                        "action-cards-details",
                        cx.t("actionCards", "settings.details"),
                        dsh_ui_prelude::hint::Side::Bottom,
                    )
                    .delay(300)
                    .max_width(300.0)
                    .live(),
                )
        });
        Some(
            div()
                .flex()
                // A control with too little room beside its label goes below it.
                .flex_wrap()
                .items_center()
                .gap(px(if action_cards { 24.0 } else { 8.0 }))
                .py(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(gutter + px(LABEL_MIN))
                        .debug_selector(|| format!("setting-label-{}", row.row_id))
                        .gap(px(4.0))
                        .pr(gutter)
                        .child(
                            div()
                                .text_size(px(14.0))
                                .line_height(px(if switch { 20.0 } else { 22.0 }))
                                .child(title),
                        )
                        .when_some(description, |column, description| {
                            column.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(12.0))
                                    .line_height(px(18.0))
                                    .text_color(if switch {
                                        p.alias_label_secondary
                                    } else {
                                        p.alias_label_tertiary
                                    })
                                    .child(div().min_w_0().child(description))
                                    .children(details),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_none()
                        .max_w_full()
                        .debug_selector(|| format!("setting-control-{}", row.row_id))
                        .child(control),
                )
                .into_any_element(),
        )
    }

    /// Oracle `FontSizeRow` stepper: arrows show while the pill is hovered.
    fn font_size_control(
        &self,
        role: FontRole,
        expander: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let enabled = self.settings.writable;
        let size = self.settings.general.font_size(role);
        let spec = role.size_spec();
        let key = spec.field;
        let finger = dsh_ui_prelude::touch::is();
        let (across, high, mark) = if finger { (40.0, 36.0, 14.0) } else { (17.0, 12.0, 9.0) };
        let arrow = |delta: i32, glyph: &'static str, allowed: bool| {
            div()
                .id(SharedString::from(format!("{key}-{glyph}")))
                .flex()
                .items_center()
                .justify_center()
                .w(px(across))
                .h(px(high))
                .rounded(px(if finger {
                    dsh_ui_prelude::metrics::radius::MD
                } else {
                    dsh_ui_prelude::metrics::radius::XS
                }))
                .when(!finger, |arrow| arrow.bg(gpui::Hsla::from(p.alias_bg_layer_1).opacity(0.75)))
                .when(allowed && enabled, |arrow| {
                    arrow
                        .cursor_pointer()
                        .hover(move |style| style.bg(p.alias_bg_layer_1))
                        .on_click(cx.listener(move |hero, _, window, cx| {
                            hero.general_intent(
                                GeneralControlIntent::StepFontSize { role, delta },
                                window,
                                cx,
                            )
                        }))
                })
                .child(icon(glyph).size(mark).color(if allowed {
                    p.alias_label_primary
                } else {
                    p.alias_label_caption
                }))
        };
        let open = self.settings.general.fonts_open;
        let more = arrow(1, "chevron-up-outline", size < spec.max);
        let less = arrow(-1, "chevron-down-outline", size > spec.min);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .text_size(px(14.0))
            .line_height(px(22.0))
            .child(
                div()
                    .group(key)
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(36.0))
                    .rounded(px(dsh_ui_prelude::metrics::radius::MD))
                    .bg(p.alias_bg_module_platform)
                    .map(|field| {
                        if finger {
                            let number = div().w(px(28.0)).flex().justify_center().child(size.to_string());
                            return field.child(less).child(number).child(more);
                        }
                        field.w(px(72.0)).child(size.to_string()).child(
                            dsh_ui_prelude::touch::reveal(div(), key)
                                .absolute()
                                .right(px(8.0))
                                .top(px(5.0))
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(more)
                                .child(less),
                        )
                    }),
            )
            .child(
                div()
                    .text_color(p.alias_label_secondary)
                    .child(cx.t("settings.theme", "fontSize.unit")),
            )
            .when(expander, |row| {
                row.child(
                    div()
                        .id("font-settings-expander")
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(24.0))
                        .hit_slop(dsh_ui_prelude::touch::slop(24.0), dsh_ui_prelude::touch::slop(24.0))
                        .rounded(px(dsh_ui_prelude::metrics::radius::XS))
                        .cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(|hero, _, window, cx| {
                            hero.general_intent(
                                GeneralControlIntent::ToggleFontSettings,
                                window,
                                cx,
                            )
                        }))
                        .child(
                            super::motion::turning_chevron("font-settings", open, 180, 12.0, p.alias_label_tertiary),
                        )
                        .child(
                            dsh_ui_prelude::hint::hint(
                                "font-settings-expander-hint",
                                cx.t("settings.theme", "fontSize.more"),
                                dsh_ui_prelude::hint::Side::Bottom,
                            )
                            .delay(500),
                        ),
                )
            })
            .into_any_element()
    }

    fn option_menu(
        &self,
        kind: GeneralControlKind,
        choices: Vec<Choice>,
        current: &str,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let p = cx.theme().palette;
        super::menu::card(cx)
            .id("settings-option-menu")
            .min_w(px(MENU_WIDTH))
            .max_h(px(320.0))
            .overflow_y_scroll()
            .children(choices.into_iter().map(|choice| {
                let selected = choice.value == current;
                let value = choice.value;
                div()
                    .id(SharedString::from(format!("option-{value}")))
                    .menu_row()
                    .justify_between()
                    .whitespace_nowrap()
                    .cursor_pointer()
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

/// The Models section followed by third-party `settings.models.footer`
/// entries (provider sign-in cards), in one flow the content column scrolls.
///
/// The column owns the padding and the scrollbar and lays its body out as a
/// block child, exactly like the oracle's `.options` area, so the body stays
/// auto-sized: a full-height body would size the scroll area to the viewport
/// instead of the models list, and an explicit width would start at the
/// column's padding edge rather than its content edge.
fn models_with_plugin_footer(models: gpui::Entity<NativeModelsSection>) -> AnyElement {
    const SLOT: &str = "settings.models.footer";
    const SURFACE: &str = "settings-models-footer";
    if !super::plugin_bridge::has_slot(SLOT) {
        return models.into_any_element();
    }
    let height = super::plugin_bridge::measure(SURFACE).map_or(40.0, |(_, height)| height.max(1.0));
    div()
        .flex()
        .flex_col()
        .child(models)
        .child(
            div()
                .flex_none()
                .h(px(height))
                .child(super::plugin_bridge::surface(
                    SURFACE.to_owned(),
                    serde_json::json!({ "kind": "slot", "slot": SLOT }).to_string(),
                )),
        )
        .into_any_element()
}
