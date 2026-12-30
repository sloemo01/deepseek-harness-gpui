//! Global main-column panels the sidebar selects (oracle `ui-layout` `main`
//! slot with the `sidebar.panellist` launchers): the Plugins page and the
//! Automation tasks page, the panel rows' selected and pinned state, and the
//! routing back to the conversation.

use std::cell::Cell;

use dsh_client_ui_core::spring::Instant;
use dsh_experimental_client_ui_forge::units::u050c::glyphs::change_request_mark;
use dsh_experimental_client_ui_forge::units::u050c::status::ChangeRequestTone;
use dsh_ui_prelude::{
    ActiveTheme, Localize,
    components::truncated,
    hint::{Side, hint},
    icons::icon,
    locale::ns,
    metrics::{radius, sidebar as sb},
};
use gpui::{
    AnyElement, Context, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px,
};
use serde_json::Value;

use super::Hero;
use super::automation_page::{AutomationEvent, AutomationPage, Tone};
use super::plugins_page::PluginManagerSurface;
use super::review_page::{ReviewEvent, ReviewPage};
use super::switching::{IN, RISE, ease};
use crate::transport::Mux;

/// Oracle panel row height (`.panelRow` min-height plus its 2px pitch).
const PANEL_ROW_HEIGHT: f32 = 32.0;
/// Oracle gap between consecutive panel rows.
const PANEL_ROW_GAP: f32 = 2.0;
/// Oracle unpin button edge and its top offset inside the row.
const UNPIN_SIZE: f32 = 28.0;

/// A sidebar panel id, as the oracle's `MainPanelId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Panel {
    Plugins,
    Schedules,
    /// Change requests that concern the signed-in user; only while the forge
    /// bundle is on.
    Review,
    /// Sessions deleted from the sidebar, restorable until purged.
    Trash,
    /// A third-party `sidebar.panellist` launcher; its page is the `main`
    /// slot entry keyed by the same id, shown in a plugin surface frame.
    External(&'static str),
}

/// The mark of a launcher in the sidebar: a plugin's own, once the page has
/// drawn it, as the `sidebar.panellist` entry of the plugin. The page does not
/// show behind a dialog, `covered`; a picture of the icon stands there.
fn launcher_mark(panel: Panel, size: f32, active: bool, covered: bool, color: gpui::Rgba) -> AnyElement {
    let Panel::External(id) = panel else {
        return panel.mark(size, color);
    };
    let place = format!("sidebar-panel-icon:{id}");
    let drawn = super::plugin_bridge::measure(&place).is_some_and(|(width, height)| width >= 1.0 && height >= 1.0);
    let content = serde_json::json!({
        "kind": "slot",
        "slot": "sidebar.panellist",
        "only": id,
        "owner": { "size": size, "active": active },
    });
    div()
        .flex_none()
        .relative()
        .size(px(size))
        .when(covered || !drawn || super::plugin_bridge::section_open(), |seat| {
            seat.child(super::plugin_bridge::picture(&format!("panel:{id}")).unwrap_or_else(|| panel.mark(size, color)))
        })
        .child(div().absolute().inset_0().child(super::plugin_bridge::surface(place, content.to_string())))
        .into_any_element()
}

/// Every panel launcher: the window's and those of plugins, each at its order
/// number. Ids are interned, so `Panel` stays `Copy`.
pub(super) fn launchers() -> Vec<Panel> {
    const SLOT: &str = "sidebar.panellist";
    let plugins = super::plugin_bridge::catalog_of(&[SLOT])
        .into_iter()
        .filter(|entry| entry.slot == SLOT)
        .filter_map(|entry| Some((entry.order, Panel::External(super::plugin_bridge::intern(&entry.id?)))));
    // A plugin at the number of "Automation tasks" stands before it, as in the original.
    let mut launchers: Vec<_> = plugins.chain(Panel::ALL.into_iter().map(|panel| (panel.order(), panel))).collect();
    launchers.sort_by(|a, b| a.0.total_cmp(&b.0));
    launchers.into_iter().map(|(_, panel)| panel).collect()
}

impl Panel {
    /// Registration order of the oracle panel list.
    pub(super) const ALL: [Self; 4] = [Self::Plugins, Self::Schedules, Self::Review, Self::Trash];

    /// The order number of a launcher of the window. The original has the first
    /// two, and the others follow them.
    fn order(self) -> f64 {
        if self == Self::Plugins { 0.0 } else { 10.0 }
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Plugins => "plugins",
            Self::Schedules => "schedules",
            Self::Review => "forge-review",
            Self::Trash => "trash",
            Self::External(id) => id,
        }
    }

    /// The page a plugin means: one of the window's, or a plugin's `main`
    /// entry, which needs no launcher in the sidebar.
    pub(super) fn named(id: &str) -> Option<Self> {
        let own = Self::ALL.into_iter().find(|panel| panel.id() == id);
        own.or_else(|| {
            super::plugin_bridge::catalog()
                .iter()
                .any(|entry| entry.slot == "main" && entry.key.as_deref() == Some(id))
                .then(|| Self::External(super::plugin_bridge::intern(id)))
        })
    }

    pub(super) fn glyph(self) -> &'static str {
        match self {
            Self::Plugins => "plugin-pinwheel-outline",
            Self::Schedules => "clock-outline",
            Self::Review => "branch-outline",
            Self::Trash => "trash-outline",
            Self::External(_) => "flat-list-outline",
        }
    }

    pub(super) fn label(self, cx: &gpui::App) -> SharedString {
        match self {
            Self::Plugins => cx.t("pluginManager", "panel"),
            Self::Schedules => cx.t("schedule.manager", "panel"),
            Self::Review => super::forge_panel::copy(cx).t("reviewPage.panel"),
            Self::Trash => super::session_menu::local_copy(super::trash::TRASH, cx),
            Self::External(id) => super::plugin_bridge::catalog()
                .into_iter()
                .find(|entry| entry.slot == "sidebar.panellist" && entry.id.as_deref() == Some(id))
                .and_then(|entry| entry.label)
                .unwrap_or_else(|| id.to_owned())
                .into(),
        }
    }

    /// The glyph as drawn in the sidebar.
    pub(super) fn mark(self, size: f32, color: gpui::Rgba) -> AnyElement {
        if self == Self::Review {
            return change_request_mark(ChangeRequestTone::Open, color.into(), None, size).into_any_element();
        }
        icon(self.glyph()).size(size).color(color).into_any_element()
    }

    /// The Plugins and Trash launchers always show and never enter the More menu.
    pub(super) fn fixed(self) -> bool {
        matches!(self, Self::Plugins | Self::Trash | Self::External(_))
    }
}

thread_local! {
    static ACTIVE_PANEL: Cell<Option<Panel>> = const { Cell::new(None) };
    static PLUGIN_PACKAGES: Cell<usize> = const { Cell::new(0) };
    static SCHEDULE_TASKS: Cell<Option<usize>> = const { Cell::new(None) };
    static NAV_MENU_ROWS: Cell<usize> = const { Cell::new(0) };
    static ACCOUNT_MENU_ROWS: Cell<usize> = const { Cell::new(0) };
}

/// Installed packages the Plugins page last listed.
pub(super) fn set_plugin_packages(count: usize) {
    PLUGIN_PACKAGES.set(count);
}

/// Tasks in the last schedule catalog; `None` before the first read.
pub(super) fn set_schedule_tasks(count: Option<usize>) {
    SCHEDULE_TASKS.set(count);
}

/// Rows in the open sidebar More menu; zero while it is closed.
pub(super) fn set_nav_menu_rows(rows: usize) {
    NAV_MENU_ROWS.set(rows);
}

/// Rows in the open footer account menu; zero while it is closed.
pub(super) fn set_account_menu_rows(rows: usize) {
    ACCOUNT_MENU_ROWS.set(rows);
}

/// JSON for `window.dshGpui.pages()`.
fn pages_report() -> String {
    let panel = ACTIVE_PANEL
        .get()
        .map_or("null".to_owned(), |panel| format!("\"{}\"", panel.id()));
    let tasks = SCHEDULE_TASKS
        .get()
        .map_or("null".to_owned(), |count| count.to_string());
    format!(
        "{{\"activePanel\":{panel},\"pluginPackages\":{},\"scheduleTasks\":{tasks},\"navMenuRows\":{},\"accountMenuRows\":{}}}",
        PLUGIN_PACKAGES.get(),
        NAV_MENU_ROWS.get(),
        ACCOUNT_MENU_ROWS.get(),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn install_pages_hook() {}

/// Adds `pages()` to the `window.dshGpui` diagnostics object.
#[cfg(target_arch = "wasm32")]
pub(crate) fn install_pages_hook() {
    crate::platform::install_pages_hook(pages_report);
}

/// Main-panel routing and the panel launchers' pin state.
#[derive(Default)]
pub(super) struct Pages {
    /// The selected global panel; `None` shows the conversation.
    pub(super) active: Option<Panel>,
    plugins: Option<Entity<PluginManagerSurface>>,
    pub(super) automation: Option<Entity<AutomationPage>>,
    /// The Automation tasks launcher is unpinned into the More menu.
    pub(super) schedules_unpinned: bool,
    /// The Code review launcher is unpinned into the More menu.
    review_unpinned: bool,
    pub(super) review: Option<Entity<ReviewPage>>,
    /// Requests that wait for the user's review, followed while the forge
    /// bundle is on.
    review_count: Option<u64>,
    review_count_stream: u64,
    review_count_mux: Option<Mux>,
    /// The sidebar More menu is open.
    pub(super) nav_menu: bool,
    /// The footer account menu is open.
    pub(super) account_menu: bool,
    /// When the selected page took the place of another or of the conversation.
    came: Option<Instant>,
    /// A plugin's page asked for while its settings page is open. The plugins
    /// draw only that one, so the other opens when Settings closes.
    pub(super) next: Option<Panel>,
}

impl Pages {
    pub(super) fn plugins(&self) -> Option<&Entity<PluginManagerSurface>> {
        self.plugins.as_ref()
    }

    pub(super) fn pinned(&self, panel: Panel) -> bool {
        match panel {
            Panel::Schedules => !self.schedules_unpinned,
            Panel::Review => !self.review_unpinned,
            _ => true,
        }
    }
}

impl Hero {
    /// Select a global panel in the main column, as the oracle `selectPanel`.
    pub(super) fn open_panel(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        self.pages.next = None;
        if self.settings.open && matches!(panel, Panel::External(_)) && super::plugin_bridge::section_open() {
            self.pages.next = Some(panel);
            return;
        }
        if self.pages.active == Some(Panel::Plugins) && panel != Panel::Plugins {
            if let Some(page) = &self.pages.plugins {
                page.update(cx, |page, _| page.leave_page());
            }
        }
        self.leave_review(panel == Panel::Review, cx);
        self.forget_voice_problem(window, cx);
        self.forget_microphone_notice(cx);
        self.pages.nav_menu = false;
        self.pages.account_menu = false;
        self.header_menu = None;
        self.session_panel_overlay_motion = None;
        self.close_drawer(window, cx);
        if self.pages.active != Some(panel) {
            self.pages.came = Some(Instant::now());
        }
        self.pages.active = Some(panel);
        ACTIVE_PANEL.set(Some(panel));
        match panel {
            Panel::Plugins => {
                if self.pages.plugins.is_none() {
                    let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
                    let width = f32::from(window.viewport_size().width);
                    let surface = cx.new(|cx| PluginManagerSurface::new(locale, width, window, cx));
                    let hero = cx.entity();
                    let cua_card = cx.new(|cx| super::cua_authorize::CuaAuthorizeCard::new(&hero, cx));
                    let setup_hero = hero.clone();
                    let cua_setup: super::plugins_page::CuaSetupFactory =
                        std::rc::Rc::new(move |dismiss, open_details, cx| {
                            super::cua_authorize::setup::CuaSetupCard::view(&setup_hero, dismiss, open_details, cx)
                        });
                    surface.update(cx, |surface, _| {
                        surface.cua_card = Some(cua_card.into());
                        surface.cua_setup_factory = Some(cua_setup);
                    });
                    cx.subscribe_in(&surface, window, |hero, _, event, window, cx| match event {
                        super::plugins_page::SurfaceEvent::VoiceBundleApplied(enabled) => {
                            hero.voice_bundle_changed(*enabled, window, cx)
                        }
                        super::plugins_page::SurfaceEvent::ForgeCommandCopied => {
                            hero.show_success_toast(super::forge_panel::copy(cx).t("toast.commandCopied"), window, cx);
                        }
                        super::plugins_page::SurfaceEvent::AccountNotice(notice) => {
                            let text = notice.text.clone().into();
                            if notice.success {
                                hero.show_success_toast(text, window, cx);
                            } else {
                                hero.show_warning_toast(text, window, cx);
                            }
                        }
                        super::plugins_page::SurfaceEvent::CreatePlugin => hero
                            .start_session_with_prompt(
                                "",
                                Some(super::more_menu::CREATOR_PRESET),
                                window,
                                cx,
                            ),
                    })
                    .detach();
                    self.pages.plugins = Some(surface);
                    self.publish_presets(window, cx);
                } else if let Some(page) = &self.pages.plugins {
                    page.update(cx, |page, cx| page.show_list(cx));
                }
            }
            Panel::Schedules => {
                if self.pages.automation.is_none() {
                    let workspaces = self.automation_workspaces();
                    let page = cx.new(|cx| AutomationPage::new(workspaces, window, cx));
                    cx.subscribe_in(&page, window, |hero, _, event, window, cx| match event {
                        AutomationEvent::StartSession(prompt) => {
                            hero.start_session_with_prompt(prompt, None, window, cx)
                        }
                        AutomationEvent::OpenSession(id) => {
                            hero.open_session(Some(id.as_str()), window, cx)
                        }
                        AutomationEvent::Notice(tone, text) => {
                            let text = text.clone().into();
                            match tone {
                                Tone::Plain => hero.show_toast(text, window, cx),
                                Tone::Success => hero.show_success_toast(text, window, cx),
                                Tone::Warning => hero.show_warning_toast(text, window, cx),
                            }
                        }
                    })
                    .detach();
                    self.pages.automation = Some(page);
                    self.publish_automation_sessions(cx);
                } else if let Some(page) = &self.pages.automation {
                    page.update(cx, |page, cx| page.refresh(cx));
                }
            }
            Panel::Review => {
                if let Some(page) = &self.pages.review {
                    page.update(cx, |page, cx| page.shown(cx));
                } else {
                    let hero = cx.weak_entity();
                    let page = cx.new(|cx| ReviewPage::new(hero, window, cx));
                    cx.subscribe_in(&page, window, |hero, _, event, window, cx| match event {
                        ReviewEvent::Notice { text, success: true } => {
                            hero.show_success_toast(text.clone(), window, cx)
                        }
                        ReviewEvent::Notice { text, success: false } => {
                            hero.show_warning_toast(text.clone(), window, cx)
                        }
                        ReviewEvent::Removed { text, undo } => {
                            hero.show_removed_toast(text.clone(), undo.clone(), window, cx)
                        }
                        // The code hosts are set up with their plugins.
                        ReviewEvent::HostSettings => {
                            hero.open_forge_settings(window, cx);
                        }
                        ReviewEvent::TurnOn => hero.turn_on_forge_parts(window, cx),
                    })
                    .detach();
                    self.pages.review = Some(page);
                    self.publish_forge_parts(cx);
                }
            }
            Panel::Trash => {
                self.trash.selection_clear();
                self.refresh_trash(window, cx);
                self.focus_trash(window, cx);
            }
            // The plugin runtime renders the page; nothing to prepare.
            Panel::External(_) => {}
        }
        // No session is selected while a panel fills the main column.
        self.publish_sessions(window, cx);
    }

    pub(super) fn open_plugin_bundle(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !dsh_client_ui_core::composer::plugin::is_plugin_package_name(name) {
            return;
        }
        self.open_panel(Panel::Plugins, window, cx);
        if let Some(page) = &self.pages.plugins {
            page.update(cx, |page, cx| page.show_named_bundle(name, cx));
        }
    }

    pub(super) fn open_voice_setup_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_panel(Panel::Plugins, window, cx);
        if let Some(page) = &self.pages.plugins {
            page.update(cx, |page, cx| page.show_voice_bundle(cx));
        }
    }

    /// Return the main column to the conversation.
    pub(super) fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_review(false, cx);
        self.pages.next = None;
        if let Some(panel) = self.pages.active.take() {
            if panel == Panel::Plugins {
                if let Some(page) = &self.pages.plugins {
                    page.update(cx, |page, _| page.leave_page());
                }
            }
            ACTIVE_PANEL.set(None);
            self.focus_composer(window, cx);
            self.publish_sessions(window, cx);
        }
    }

    /// The Code review page reads nothing while another page shows.
    fn leave_review(&mut self, stays: bool, cx: &mut Context<Self>) {
        if self.pages.active == Some(Panel::Review)
            && !stays
            && let Some(page) = &self.pages.review
        {
            page.update(cx, |page, _| page.hidden());
        }
    }

    /// The forge bundle was turned on or off: show or take away Code review.
    pub(super) fn review_offered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_forge.reset(self.forge_enabled == Some(true));
        self.publish_sessions(window, cx);
        self.pages.review_count = None;
        self.pages.review_count_mux = None;
        if self.forge_enabled != Some(true) {
            if self.pages.active == Some(Panel::Review) {
                self.close_panel(window, cx);
            }
            self.pages.review = None;
            cx.notify();
            return;
        }
        if self.forge_off.is_empty() {
            self.follow_review_count(cx);
        }
        cx.notify();
    }

    /// Follow how many reviews are asked of the user, on a new connection.
    fn follow_review_count(&mut self, cx: &mut Context<Self>) {
        self.pages.review_count_stream += 1;
        let stream = self.pages.review_count_stream;
        let hero = cx.weak_entity();
        let items = cx.to_async();
        self.pages.review_count_mux = Mux::open(
            &[("forgePanel/reviewCount", serde_json::json!({}))],
            move |_, value| {
                let count = value.get("reviewRequested").and_then(Value::as_u64);
                let _ = hero.update(&mut items.clone(), |hero, cx| {
                    if hero.pages.review_count_stream == stream && hero.pages.review_count != count {
                        hero.pages.review_count = count;
                        cx.notify();
                    }
                });
            },
            |error| log::warn!("forgePanel/reviewCount failed: {error}"),
        )
        .ok();
    }

    /// Whether the sidebar offers `panel` at all.
    pub(super) fn panel_offered(&self, panel: Panel) -> bool {
        panel != Panel::Review || self.review_row()
    }

    /// Workspaces offered as automation task projects.
    pub(super) fn automation_workspaces(&self) -> Vec<(String, String, String)> {
        self.workspaces
            .iter()
            .map(|row| {
                (
                    row.workspace_id.clone(),
                    row.path.clone(),
                    row.title.clone(),
                )
            })
            .collect()
    }

    /// Whether a page is drawn where the chat would be.
    pub(super) fn chat_covered(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if super::plugin_bridge::full_client_active() {
            return true;
        }
        match self.pages.active {
            Some(Panel::Plugins) => self.pages.plugins.is_some(),
            Some(Panel::Schedules) => self.pages.automation.is_some(),
            Some(Panel::Review) => self.pages.review.is_some(),
            Some(Panel::Trash | Panel::External(_)) => true,
            None => false,
        }
    }

    /// The selected panel's page, replacing the conversation body.
    pub(super) fn panel_body(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = cx.theme().palette;
        let page = match self.pages.active? {
            Panel::Plugins => self.pages.plugins.clone()?.into_any_element(),
            Panel::Schedules => self.pages.automation.clone()?.into_any_element(),
            Panel::Review => {
                let page = self.pages.review.clone()?;
                page.into_any_element()
            }
            Panel::Trash => self.trash_page(window, cx),
            Panel::External(id) => div()
                .size_full()
                .child(super::plugin_bridge::surface(
                    format!("main-{id}"),
                    serde_json::json!({ "kind": "slot", "slot": "main", "key": id }).to_string(),
                ))
                .into_any_element(),
        };
        // The page comes as the next conversation does.
        let shown = match self.pages.came {
            Some(came) if !super::motion::reduced() => ease(gpui::frame_now().saturating_duration_since(came).as_secs_f32() / IN),
            _ => 1.0,
        };
        if shown < 1.0 {
            window.request_motion_frame();
        }
        Some(
            div()
                .size_full()
                .pt(px(self.page_top()))
                .bg(p.alias_bg_base)
                .font_family(cx.theme().typography.text_family.clone())
                .text_color(p.alias_label_primary)
                .child(
                    div()
                        .relative()
                        .size_full()
                        .top(px(RISE * (1.0 - shown)))
                        .opacity(shown)
                        .child(page),
                )
                .into_any_element(),
        )
    }

    /// Route one `$events` frame to the open pages.
    pub(super) fn forward_page_event(&mut self, frame: &Value, cx: &mut Context<Self>) {
        let Some(name) = frame.get("event").and_then(Value::as_str) else {
            return;
        };
        let args = frame.get("args").cloned().unwrap_or(Value::Null);
        if matches!(name, "plugin-manager/changed" | "connection/reset") {
            self.trigger.invalidate_plugins();
            self.chat_import.reset();
            cx.notify();
        }
        if super::cot_translation::metadata_event(name) {
            self.refresh_cot_translation(name, args[0].as_str(), cx);
            if let Some(page) = &self.pages.plugins {
                page.update(cx, |page, cx| page.translation_event(name, args[0].as_str(), cx));
            }
        }
        self.settings.auxiliary_model_event(name, args[0].as_str(), cx);
        if let Some(page) = &self.pages.plugins {
            page.update(cx, |page, cx| page.auxiliary_event(name, args[0].as_str(), cx));
            page.update(cx, |page, cx| match name {
                name if name.starts_with("plugin-manager/")
                    || matches!(name, "plugin-market/changed" | "connection/reset") =>
                {
                    page.host_event(name, &args, cx)
                }
                "web/providers-changed" => page.web_providers_changed(cx),
                "credentials/reference-updated" => {
                    let reference = args
                        .as_array()
                        .and_then(|args| args.first())
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    page.web_credential_changed(&reference, cx);
                }
                "llm/adapters-updated" | "settings/document-updated" => {
                    if name == "settings/document-updated" {
                        page.refresh_forge_directory(args[0].as_str(), cx);
                        page.timeline_settings_updated(args[0].as_str(), cx);
                    }
                    page.subagent_catalog_changed(cx)
                }
                _ => {}
            });
        }
        if name == "connection/reset" && self.forge_enabled == Some(true) {
            self.sidebar_forge.reset(true);
            cx.notify();
            if let Some(panel) = &self.session_forge {
                panel.update(cx, |panel, cx| {
                    panel.follow(cx);
                    cx.notify();
                });
            }
            self.follow_review_count(cx);
        }
        if name == "connection/reset"
            && self.pages.active == Some(Panel::Review)
            && let Some(page) = &self.pages.review
        {
            page.update(cx, |page, cx| page.reconnected(cx));
        }
        if name == "schedule/changed"
            && let Some(page) = &self.pages.automation
        {
            page.update(cx, |page, cx| page.refresh(cx));
        }
    }

    /// The wide sidebar's panel launchers and the More launcher.
    pub(super) fn panel_list(
        &self,
        wide: bool,
        enter_opacity: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(if wide { dsh_ui_prelude::touch::gap(PANEL_ROW_GAP) } else { sb::RAIL_GAP }))
            .children(
                launchers()
                    .into_iter()
                    .filter(|panel| self.pages.pinned(*panel) && self.panel_offered(*panel))
                    .map(|panel| {
                        self.panel_row(panel, wide, enter_opacity, cx)
                            .into_any_element()
                    }),
            )
            .child(self.more_launcher(wide, enter_opacity, cx))
    }

    fn panel_row(
        &self,
        panel: Panel,
        wide: bool,
        enter_opacity: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = cx.theme().palette;
        let active = self.pages.active == Some(panel);
        let group: SharedString = format!("panel-{}", panel.id()).into();
        div()
            .id(SharedString::from(format!("nav-{}", panel.id())))
            .group(group.clone())
            .relative()
            .flex()
            .items_center()
            .gap(px(sb::LABEL_GAP))
            .when(wide, |row| {
                row.h(px(dsh_ui_prelude::touch::row(PANEL_ROW_HEIGHT)))
                    .pl(px(9.0))
                    .pr(px(if panel.fixed() { 9.0 } else { 38.0 }))
            })
            .when(!wide, |row| {
                row.size(px(sb::RAIL_BUTTON)).justify_center().child(
                    hint(
                        format!("nav-{}-hint", panel.id()),
                        panel.label(cx),
                        Side::Right,
                    )
                    .delay(500),
                )
            })
            .rounded(px(radius::MD))
            .cursor_pointer()
            .line_height(px(22.0))
            .when(active, |row| row.bg(p.alias_interactive_bg_hover))
            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(move |hero, _, window, cx| hero.open_panel(panel, window, cx)))
            .when(panel == Panel::Plugins, |row| {
                row.child(
                    gpui::canvas(
                        |_, _, _| (),
                        |bounds, (), _, _| {
                            crate::diagnostics::plugins_launcher_bounds(bounds);
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .child(launcher_mark(panel, if wide { 16.0 } else { 18.0 }, active, self.settings.open, p.alias_label_primary))
            .when(wide, |row| {
                row.child(truncated(panel.label(cx)).opacity(enter_opacity))
            })
            .when(wide && panel == Panel::Trash && self.trash.len() > 0, |row| {
                row.child(
                    div()
                        .absolute()
                        .right(px(sb::ROW_PADDING))
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .text_size(px(sb::FONT_SIZE))
                        .text_color(p.alias_label_tertiary)
                        .opacity(enter_opacity)
                        .child(self.trash.len().to_string()),
                )
            })
            .when_some(
                self.pages.review_count.filter(|count| *count > 0 && panel == Panel::Review),
                |row, count| {
                    let count = if count > 99 { "99+".to_owned() } else { count.to_string() };
                    row.child(if wide {
                        div()
                            .absolute()
                            .right(px(sb::ROW_PADDING))
                            .top_0()
                            .bottom_0()
                            .flex()
                            .items_center()
                            .text_size(px(12.0))
                            .text_color(p.alias_label_tertiary)
                            .opacity(enter_opacity)
                            // The unpin button takes this place.
                            .when(!dsh_ui_prelude::touch::is(), |count| {
                                count.group_hover(group.clone(), |count| count.invisible())
                            })
                            .child(count)
                    } else {
                        div()
                            .absolute()
                            .right(px(1.0))
                            .top(px(1.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .h(px(14.0))
                            .min_w(px(14.0))
                            .px(px(3.0))
                            .rounded(px(7.0))
                            .bg(p.alias_state_business_primary)
                            .text_size(px(10.0))
                            .line_height(px(14.0))
                            .text_color(p.alias_label_primary_foreground)
                            .child(count)
                    })
                },
            )
            // A finger unpins in the More menu: here it would hit the button unseen.
            .when(wide && !panel.fixed() && !dsh_ui_prelude::touch::is(), |row| {
                let unpin = format!("unpin-{}", panel.id());
                row.child(
                    div()
                        .id(SharedString::from(format!("unpin-{}", panel.id())))
                        .absolute()
                        .right(px(0.0))
                        .top(px(2.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(UNPIN_SIZE))
                        .rounded(px(radius::MD))
                        .cursor_pointer()
                        .invisible()
                        .group_hover(group, |s| s.visible())
                        .on_hover(super::steps::track_hover(&unpin))
                        .on_click(cx.listener(move |hero, _, _, cx| {
                            cx.stop_propagation();
                            hero.set_panel_pinned(panel, false, cx);
                        }))
                        .child(
                            icon("pin-fill")
                                .size(14.0)
                                .color(if super::steps::hot(&unpin) {
                                    p.alias_label_primary
                                } else {
                                    p.alias_label_caption
                                }),
                        )
                        .child(
                            hint(
                                format!("unpin-{}-hint", panel.id()),
                                cx.t(ns::SIDEBAR, "panels.unpinTooltip"),
                                Side::Bottom,
                            )
                            .align_end()
                            .delay(500),
                        ),
                )
            })
    }

    /// Pin or unpin one panel launcher; the fixed panel is ignored.
    pub(super) fn set_panel_pinned(&mut self, panel: Panel, pinned: bool, cx: &mut Context<Self>) {
        match panel {
            Panel::Schedules => self.pages.schedules_unpinned = !pinned,
            Panel::Review => self.pages.review_unpinned = !pinned,
            _ => return,
        }
        cx.notify();
    }

    /// Start a new Session whose draft carries `prompt`, appended to a draft
    /// that already exists (oracle `startSession` with `whenDraftExists:
    /// 'append'`), optionally selecting an agent preset.
    pub(super) fn start_session_with_prompt(
        &mut self,
        prompt: &str,
        preset: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pages.nav_menu = false;
        self.header_menu = None;
        self.close_panel(window, cx);
        if self.turn.session.is_some() || self.turn.has_rows() {
            self.open_session(None, window, cx);
        }
        if !prompt.is_empty() {
            if !self.turn.draft.is_empty() {
                self.turn.draft.push('\n');
            }
            self.turn.draft.push_str(prompt);
            self.turn.draft_revision += 1;
        }
        if let Some(preset) = preset
            && self
                .presets
                .options
                .iter()
                .any(|option| option.id == preset)
        {
            self.presets.current = preset.to_owned();
            self.publish_presets(window, cx);
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Label for the More launcher; shared by both sidebar widths.
    pub(super) fn more_label(cx: &gpui::App) -> SharedString {
        cx.t(ns::SIDEBAR, "panels.more")
    }
}

#[cfg(test)]
mod launcher_tests {
    use super::super::plugin_bridge::{SlotEntry, intern, list_for_test};
    use super::{Panel, launchers};

    #[test]
    fn a_plugins_launcher_stands_at_its_order_number() {
        let entry = |slot: &str, id: &str, order| SlotEntry {
            slot: slot.into(),
            id: Some(id.into()),
            order,
            ..Default::default()
        };
        const LIST: &str = "sidebar.panellist";
        list_for_test(vec![
            entry(LIST, "search", -1.0),
            entry("settings.section", "elsewhere", 0.0),
            entry(LIST, "memory", 7.0),
            entry(LIST, "bots", 10.0),
            entry(LIST, "board", 50.0),
        ]);
        let plugin = |id| Panel::External(intern(id));
        assert_eq!(
            launchers(),
            [
                plugin("search"),
                Panel::Plugins,
                plugin("memory"),
                plugin("bots"),
                Panel::Schedules,
                Panel::Review,
                Panel::Trash,
                plugin("board"),
            ]
        );
        list_for_test(Vec::new());
    }
}

#[cfg(test)]
mod prompt_tests {
    use gpui::{TestAppContext, px, size};

    use super::super::Hero;

    #[gpui::test]
    fn a_requested_prompt_follows_what_was_typed(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(size(px(900.0), px(700.0)));
        chat.update_in(cx, |hero, window, cx| {
            hero.turn.draft = "my words".to_owned();
            hero.start_session_with_prompt("Make a task.", None, window, cx);
            assert_eq!(hero.turn.draft, "my words\nMake a task.");
            // As in the original, a second press adds it again.
            hero.start_session_with_prompt("Make a task.", None, window, cx);
            assert_eq!(hero.turn.draft, "my words\nMake a task.\nMake a task.");
        });
    }
}
