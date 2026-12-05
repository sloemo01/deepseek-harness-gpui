//! Global main-column panels the sidebar selects (oracle `ui-layout` `main`
//! slot with the `sidebar.panellist` launchers): the Plugins page and the
//! Automation tasks page, the panel rows' selected and pinned state, and the
//! routing back to the conversation.

use std::cell::Cell;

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
use wasm_bindgen::JsCast;

use super::Hero;
use super::automation_page::{AutomationEvent, AutomationPage, Tone};
use super::plugins_page::PluginManagerSurface;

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
    /// Sessions deleted from the sidebar, restorable until purged.
    Trash,
    /// A third-party `sidebar.panellist` launcher; its page is the `main`
    /// slot entry keyed by the same id, shown in a plugin surface frame.
    External(&'static str),
}

/// Third-party panel launchers, in catalog order. Ids are interned, so
/// `Panel` stays `Copy`.
pub(super) fn external_panels() -> Vec<Panel> {
    super::plugin_bridge::catalog()
        .into_iter()
        .filter(|entry| entry.slot == "sidebar.panellist")
        .filter_map(|entry| entry.id)
        .map(|id| Panel::External(super::plugin_bridge::intern(&id)))
        .collect()
}

impl Panel {
    /// Registration order of the oracle panel list.
    pub(super) const ALL: [Self; 3] = [Self::Plugins, Self::Schedules, Self::Trash];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Plugins => "plugins",
            Self::Schedules => "schedules",
            Self::Trash => "trash",
            Self::External(id) => id,
        }
    }

    pub(super) fn glyph(self) -> &'static str {
        match self {
            Self::Plugins => "plugin-pinwheel-outline",
            Self::Schedules => "clock-outline",
            Self::Trash => "trash-outline",
            Self::External(_) => "flat-list-outline",
        }
    }

    pub(super) fn label(self, cx: &gpui::App) -> SharedString {
        match self {
            Self::Plugins => cx.t("pluginManager", "panel"),
            Self::Schedules => cx.t("schedule.manager", "panel"),
            Self::Trash => super::session_menu::local_copy(super::trash::TRASH, cx),
            Self::External(id) => super::plugin_bridge::catalog()
                .into_iter()
                .find(|entry| entry.slot == "sidebar.panellist" && entry.id.as_deref() == Some(id))
                .and_then(|entry| entry.label)
                .unwrap_or_else(|| id.to_owned())
                .into(),
        }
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
    let Some(window) = web_sys::window() else {
        return;
    };
    let Ok(hook) = js_sys::Reflect::get(&window, &"dshGpui".into()) else {
        return;
    };
    if !hook.is_object() {
        return;
    }
    let report = wasm_bindgen::closure::Closure::<dyn Fn() -> String>::new(pages_report);
    let _ = js_sys::Reflect::set(&hook, &"pages".into(), report.as_ref().unchecked_ref());
    // The diagnostics hook lives for the page.
    report.forget();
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
    /// The sidebar More menu is open.
    pub(super) nav_menu: bool,
    /// The footer account menu is open.
    pub(super) account_menu: bool,
}

impl Pages {
    pub(super) fn plugins(&self) -> Option<&Entity<PluginManagerSurface>> {
        self.plugins.as_ref()
    }

    pub(super) fn pinned(&self, panel: Panel) -> bool {
        panel.fixed() || !(panel == Panel::Schedules && self.schedules_unpinned)
    }
}

impl Hero {
    /// Select a global panel in the main column, as the oracle `selectPanel`.
    pub(super) fn open_panel(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        if self.pages.active == Some(Panel::Plugins) && panel != Panel::Plugins {
            if let Some(page) = &self.pages.plugins {
                page.update(cx, |page, _| page.leave_page());
            }
        }
        self.pages.nav_menu = false;
        self.pages.account_menu = false;
        self.header_menu = None;
        self.session_panel_overlay_motion = None;
        self.close_drawer(window, cx);
        self.pages.active = Some(panel);
        ACTIVE_PANEL.set(Some(panel));
        match panel {
            Panel::Plugins => {
                if self.pages.plugins.is_none() {
                    let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
                    let width = f32::from(window.viewport_size().width);
                    let surface = cx.new(|cx| PluginManagerSurface::new(locale, width, window, cx));
                    cx.subscribe_in(&surface, window, |hero, _, event, window, cx| match event {
                        super::plugins_page::SurfaceEvent::VoiceBundleApplied(enabled) => {
                            hero.voice_bundle_changed(*enabled, window, cx)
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

    pub(super) fn open_voice_setup_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_panel(Panel::Plugins, window, cx);
        if let Some(page) = &self.pages.plugins {
            page.update(cx, |page, cx| page.show_voice_bundle(cx));
        }
    }

    /// Return the main column to the conversation.
    pub(super) fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    /// The selected panel's page, replacing the conversation body.
    pub(super) fn panel_body(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = cx.theme().palette;
        let page = match self.pages.active? {
            Panel::Plugins => self.pages.plugins.clone()?.into_any_element(),
            Panel::Schedules => self.pages.automation.clone()?.into_any_element(),
            Panel::Trash => self.trash_page(cx),
            Panel::External(id) => div()
                .size_full()
                .child(super::plugin_bridge::surface(
                    format!("main-{id}"),
                    serde_json::json!({ "kind": "slot", "slot": "main", "key": id }).to_string(),
                ))
                .into_any_element(),
        };
        Some(
            div()
                .size_full()
                .when(self.drawer(), |page| page.pt(px(48.0)))
                .bg(p.alias_bg_base)
                .font_family(cx.theme().typography.text_family.clone())
                .text_color(p.alias_label_primary)
                .child(page)
                .into_any_element(),
        )
    }

    /// Route one `$events` frame to the open pages.
    pub(super) fn forward_page_event(&mut self, frame: &Value, cx: &mut Context<Self>) {
        let Some(name) = frame.get("event").and_then(Value::as_str) else {
            return;
        };
        let args = frame.get("args").cloned().unwrap_or(Value::Null);
        if let Some(page) = &self.pages.plugins {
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
                    page.subagent_catalog_changed(cx)
                }
                _ => {}
            });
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
            .gap(px(if wide { PANEL_ROW_GAP } else { sb::RAIL_GAP }))
            .children(
                Panel::ALL
                    .into_iter()
                    .chain(external_panels())
                    .filter(|panel| self.pages.pinned(*panel))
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
                row.h(px(PANEL_ROW_HEIGHT))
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
            .child(
                icon(panel.glyph())
                    .size(if wide { 16.0 } else { 18.0 })
                    .color(p.alias_label_primary),
            )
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
            .when(wide && !panel.fixed(), |row| {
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
        if panel == Panel::Schedules {
            self.pages.schedules_unpinned = !pinned;
            cx.notify();
        }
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
