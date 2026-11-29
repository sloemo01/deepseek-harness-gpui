//! Browser-native open-in-app catalog, session submenu, and outcome toast.
//!
//! This is the browser face of `session-open-with.ts`, `open-toast.tsx`, and
//! the submenu part of the oracle context menu. It intentionally does not use
//! the native GPUI controller facades: the browser artifact carries its own
//! `fetch` carrier, localStorage persistence, Leptos signals, and DOM portal.

use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use leptos::portal::Portal;
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen::JsCast;

use super::{
    applications::{app_label_key, routes},
    outcome::{OpenInAppOutcome, OpenInAppPathFailure},
};

/// Browser persistence key of the oracle's `dsh.open-in-app.choice` store.
pub const CHOICE_STORAGE_KEY: &str = "dsh.open-in-app.choice";
/// Pointer grace shared with the oracle Menu primitive.
pub const POINTER_GRACE_MS: u32 = 200;
/// Full-opacity toast hold plus fade (`Toast.tsx`: 3000 + 1000 milliseconds).
pub const TOAST_DONE_MS: u32 = 4000;

/// Shared launch status for controls targeting the captured workspace path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BrowserOpenInAppLaunchState {
    pub phase: BrowserLaunchPhase,
    pub path: Option<String>,
}

/// `OpenInAppLaunchState.phase` (`'idle' | 'busy' | 'error'`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BrowserLaunchPhase {
    Idle,
    Busy,
    Error,
}

/// Browser controller for installed directory applications, the remembered
/// choice, and one serialized launch operation.
///
/// Construct it once at shell composition. The constructor restores
/// `dsh.open-in-app.choice` synchronously and starts the once-per-page catalog
/// read, matching `new OpenInAppController(); void controller.load()`.
#[derive(Clone, Copy)]
pub struct BrowserOpenInAppController {
    /// Installed app ids in host menu order; `None` until the host answered.
    pub apps: RwSignal<Option<Vec<String>>>,
    /// Last chosen app id, or empty before the first choice.
    pub choice: RwSignal<String>,
    /// Current launch, shared by pointer and keyboard gestures.
    pub operation: RwSignal<BrowserOpenInAppLaunchState>,
    load_started: RwSignal<bool>,
}

impl BrowserOpenInAppController {
    pub fn new() -> Self {
        let remembered = local_storage()
            .and_then(|storage| storage.get_item(CHOICE_STORAGE_KEY).ok().flatten())
            .unwrap_or_default();
        let controller = Self {
            apps: RwSignal::new(None),
            choice: RwSignal::new(remembered),
            operation: RwSignal::new(BrowserOpenInAppLaunchState {
                phase: BrowserLaunchPhase::Idle,
                path: None,
            }),
            load_started: RwSignal::new(false),
        };
        controller.ensure_loaded();
        controller
    }

    /// Read availability once per controller life; concurrent callers share
    /// the read. A failed read publishes an empty list, which hides the row.
    pub fn ensure_loaded(self) {
        if load_started_replace(&self.load_started) {
            return;
        }
        wasm_bindgen_futures::spawn_local(async move {
            let apps = read_application_ids().await.unwrap_or_default();
            self.apps.set(Some(apps));
        });
    }

    /// Resolve the remembered nameable installed application, with the
    /// oracle button's first-app fallback. `None` while unavailable.
    pub fn current_app(self) -> Option<String> {
        let apps = self.apps.get().unwrap_or_default();
        let nameable: Vec<String> = apps
            .into_iter()
            .filter(|id| app_label_key(id).is_some())
            .collect();
        let choice = self.choice.get();
        if nameable.iter().any(|id| id == &choice) {
            return Some(choice);
        }
        nameable.into_iter().next()
    }

    /// Remember one picked app id; ignored while a launch holds the operation.
    pub fn choose(self, app_id: &str) {
        if self.operation.get().phase == BrowserLaunchPhase::Busy {
            return;
        }
        self.choice.set(app_id.to_owned());
        if let Some(storage) = local_storage() {
            let _ = storage.set_item(CHOICE_STORAGE_KEY, app_id);
        }
    }

    /// Launch one installed app on a workspace directory. Concurrent gestures
    /// settle as skipped; Host refusal and transport failure share `openError`.
    pub async fn launch(self, app_id: &str, path: &str) -> OpenInAppOutcome {
        if self.operation.get().phase == BrowserLaunchPhase::Busy {
            return OpenInAppOutcome::Skipped;
        }
        self.operation.set(BrowserOpenInAppLaunchState {
            phase: BrowserLaunchPhase::Busy,
            path: Some(path.to_owned()),
        });
        let request = Request::post(routes::OPEN_ROUTE)
            .header("content-type", "application/json")
            .body(json!({ "app": app_id, "path": path }).to_string());
        let ok = match request {
            Ok(request) => request
                .send()
                .await
                .map(|response| response.ok())
                .unwrap_or(false),
            Err(_) => false,
        };
        if ok {
            self.operation.set(BrowserOpenInAppLaunchState {
                phase: BrowserLaunchPhase::Idle,
                path: Some(path.to_owned()),
            });
            OpenInAppOutcome::Opened
        } else {
            self.operation.set(BrowserOpenInAppLaunchState {
                phase: BrowserLaunchPhase::Error,
                path: Some(path.to_owned()),
            });
            OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError)
        }
    }
}

impl Default for BrowserOpenInAppController {
    fn default() -> Self {
        Self::new()
    }
}

fn load_started_replace(flag: &RwSignal<bool>) -> bool {
    if flag.get_untracked() {
        return true;
    }
    flag.set(true);
    false
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

async fn read_application_ids() -> Option<Vec<String>> {
    let response = Request::get(routes::APPS_ROUTE)
        .header("accept", "application/json")
        .send()
        .await
        .ok()?;
    if !response.ok() {
        return Some(Vec::new());
    }
    let payload: serde_json::Value = response.json().await.ok()?;
    Some(
        payload
            .get("apps")
            .and_then(serde_json::Value::as_array)
            .map(|apps| {
                apps.iter()
                    .filter_map(|id| id.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
    )
}

/// One installed, nameable application row in oracle Host order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BrowserOpenInApplication {
    pub id: String,
    pub name: String,
    pub icon_url: String,
}

/// Resolve exactly the rows `registerSessionOpenWith` exposes: Host order,
/// unknown catalog entries dropped, icons addressed through the document-relative host route.
pub fn application_rows(
    apps: Option<&[String]>,
    translate: UnsyncCallback<String, String>,
) -> Vec<BrowserOpenInApplication> {
    apps.unwrap_or(&[])
        .iter()
        .filter_map(|id| {
            let key = app_label_key(id)?;
            Some(BrowserOpenInApplication {
                id: id.clone(),
                name: translate.run(key.to_owned()),
                icon_url: format!("{}/{id}", routes::ICON_PREFIX_ROUTE),
            })
        })
        .collect()
}

/// One announced gesture; `seq` keys the banner so a repeat restarts it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BrowserOpenInAppToastState {
    pub outcome: OpenInAppOutcome,
    pub seq: u64,
}

/// Browser outcome store implementing the oracle's mobile-success /
/// everywhere-failure announcement rule.
#[derive(Clone, Copy)]
pub struct BrowserOpenInAppToastSource {
    pub toast: RwSignal<Option<BrowserOpenInAppToastState>>,
    seq: RwSignal<u64>,
    mobile: bool,
}

impl BrowserOpenInAppToastSource {
    pub fn new() -> Self {
        Self {
            toast: RwSignal::new(None),
            seq: RwSignal::new(0),
            mobile: browser_is_mobile_device(),
        }
    }

    /// Announce failures on every device and acknowledged opens or reveals on mobile.
    pub fn report(self, outcome: OpenInAppOutcome) {
        if outcome == OpenInAppOutcome::Skipped {
            return;
        }
        if !matches!(outcome, OpenInAppOutcome::Failed(_)) && !self.mobile {
            return;
        }
        self.seq.update(|seq| *seq += 1);
        let seq = self.seq.get_untracked();
        self.toast
            .set(Some(BrowserOpenInAppToastState { outcome, seq }));
    }

    pub fn dismiss(self) {
        self.toast.set(None);
    }
}

impl Default for BrowserOpenInAppToastSource {
    fn default() -> Self {
        Self::new()
    }
}

/// Oracle `isMobileDevice`: Android/iOS user agents plus desktop-mode iPads.
pub fn browser_is_mobile_device() -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let navigator = window.navigator();
    let user_agent = navigator.user_agent().unwrap_or_default();
    let platform = navigator.platform().unwrap_or_default();
    let mobile_agent = ["android", "iphone", "ipad", "ipod"]
        .iter()
        .any(|needle| user_agent.to_ascii_lowercase().contains(needle));
    mobile_agent || (platform == "MacIntel" && navigator.max_touch_points() > 1)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SubmenuPlacement {
    left: f64,
    top: f64,
    min_width: Option<f64>,
    page: bool,
    hidden: bool,
}

fn right_up_icon(size: u32) -> impl IntoView {
    view! {
        <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true">
            <path d="M11.7256 2.77441C12.5538 2.77469 13.2256 3.44616 13.2256 4.27441V10.1416H12.2256V4.27441C12.2256 3.99844 12.0015 3.77469 11.7256 3.77441H5.7207V2.77441H11.7256Z" fill="currentColor"></path>
            <path vector-effect="non-scaling-stroke" d="M2.77441 13.2255L12.3756 3.62427" stroke="currentColor"></path>
        </svg>
    }
}

fn chevron_right_icon(size: u32) -> impl IntoView {
    view! {
        <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke-width="1" aria-hidden="true">
            <path vector-effect="non-scaling-stroke" d="M6 12L9.29289 8.70711C9.68342 8.31658 9.68342 7.68342 9.29289 7.29289L6 4" stroke="currentColor"></path>
        </svg>
    }
}

fn chevron_left_icon(size: u32) -> impl IntoView {
    view! {
        <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true">
            <path vector-effect="non-scaling-stroke" d="M10 4L6.70711 7.29289C6.31658 7.68342 6.31658 8.31658 6.70711 8.70711L10 12"></path>
        </svg>
    }
}

fn warning_icon(size: u32) -> impl IntoView {
    view! {
        <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true">
            <path vector-effect="non-scaling-stroke" d="M8 14.5C11.5899 14.5 14.5 11.5899 14.5 8C14.5 4.41015 11.5899 1.5 8 1.5C4.41015 1.5 1.5 4.41015 1.5 8C1.5 11.5899 4.41015 14.5 8 14.5Z" stroke="currentColor"></path>
            <path vector-effect="non-scaling-stroke" d="M8 4.29199V9.79199" stroke="currentColor"></path>
            <path vector-effect="non-scaling-stroke" d="M8 10.708V11.708" stroke="currentColor"></path>
        </svg>
    }
}

fn check_circle_icon(size: u32) -> impl IntoView {
    view! {
        <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true">
            <circle vector-effect="non-scaling-stroke" cx="8" cy="8" r="6.5" stroke="currentColor"></circle>
            <path vector-effect="non-scaling-stroke" d="M4.5 8L7 10.5L11.5 6" stroke="currentColor" stroke-linejoin="round"></path>
        </svg>
    }
}

/// Install the component stylesheet without an inline `<style>` element. The
/// production browser CSP forbids inline style elements; constructable sheets
/// are the browser-native path that keeps this component self-contained for the
/// mount lane.
fn install_browser_styles() {
    const INSTALLED: &str = "__dshOpenInAppBrowserSheet";
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let marker = wasm_bindgen::JsValue::from_str(INSTALLED);
    if js_sys::Reflect::get(document.as_ref(), &marker)
        .ok()
        .is_some_and(|value| !value.is_undefined())
    {
        return;
    }
    let Ok(sheet) = web_sys::CssStyleSheet::new() else {
        return;
    };
    if sheet.replace_sync(OPEN_IN_APP_BROWSER_CSS).is_err() {
        return;
    }
    let sheets = document.adopted_style_sheets();
    sheets.push(sheet.as_ref());
    document.set_adopted_style_sheets(&sheets);
    let _ = js_sys::Reflect::set(document.as_ref(), &marker, &sheet);
}

fn menu_hover_allowed(event: &leptos::ev::PointerEvent) -> bool {
    if event.pointer_type() == "touch" {
        return false;
    }
    web_sys::window()
        .and_then(|window| window.match_media("(any-hover: hover)").ok().flatten())
        .is_some_and(|query| query.matches())
}

fn focus_html_element(element: web_sys::Element) {
    if let Ok(element) = element.dyn_into::<web_sys::HtmlElement>() {
        let _ = element.focus();
    }
}

fn focus_first_child(panel: &web_sys::Element) {
    if let Ok(Some(first)) =
        panel.query_selector("button[role='menuitem']:not(:disabled):not([data-menu-back])")
    {
        focus_html_element(first);
    }
}

fn focus_button_by_key(panel: &web_sys::Element, key: &str) {
    let Ok(nodes) = panel.query_selector_all("button:not(:disabled)") else {
        return;
    };
    if nodes.length() == 0 {
        return;
    }
    let active = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element());
    let mut current = None;
    let mut elements = Vec::new();
    for index in 0..nodes.length() {
        if let Some(element) = nodes
            .item(index)
            .and_then(|node| node.dyn_into::<web_sys::Element>().ok())
        {
            if active.as_ref().is_some_and(|active| active == &element) {
                current = Some(elements.len() as u32);
            }
            elements.push(element);
        }
    }
    let last = nodes.length() - 1;
    let next = match key {
        "Home" => 0,
        "End" => last,
        "ArrowDown" => current.map_or(0, |index| (index + 1) % nodes.length()),
        "ArrowUp" => current.map_or(last, |index| (index + nodes.length() - 1) % nodes.length()),
        _ => return,
    };
    if let Some(element) = usize::try_from(next)
        .ok()
        .and_then(|index| elements.get(index).cloned())
    {
        focus_html_element(element);
    }
}

fn schedule_submenu_close(
    expanded: RwSignal<bool>,
    activated: RwSignal<bool>,
    generation: RwSignal<u64>,
    placement: RwSignal<Option<SubmenuPlacement>>,
) {
    generation.update(|value| *value += 1);
    let expected = generation.get_untracked();
    wasm_bindgen_futures::spawn_local(async move {
        TimeoutFuture::new(POINTER_GRACE_MS).await;
        if generation.get_untracked() == expected
            && !placement
                .get_untracked()
                .is_some_and(|placement| placement.page)
        {
            expanded.set(false);
            activated.set(false);
        }
    });
}

fn cancel_submenu_close(generation: RwSignal<u64>) {
    generation.update(|value| *value += 1);
}

fn measure_submenu(
    row: web_sys::Element,
    panel: web_sys::HtmlElement,
    activated: bool,
) -> Option<SubmenuPlacement> {
    let parent_rect = row
        .closest(".dsh-workspace-menu")
        .ok()
        .flatten()
        .map(|parent| parent.get_bounding_client_rect())
        .unwrap_or_else(|| row.get_bounding_client_rect());
    let row_rect = row.get_bounding_client_rect();
    let layout = panel.get_attribute("data-submenu-layout");
    let _ = panel.remove_attribute("data-submenu-layout");
    let width = f64::from(panel.offset_width().max(0));
    let height = f64::from(panel.offset_height().max(0));
    if let Some(layout) = layout {
        panel.set_attribute("data-submenu-layout", &layout).ok();
    }
    let document = web_sys::window()?.document()?;
    let viewport_width = document
        .document_element()
        .map(|element| f64::from(element.client_width()))
        .filter(|width| *width > 0.0)
        .unwrap_or_else(|| {
            web_sys::window()
                .and_then(|window| window.inner_width().ok())
                .and_then(|width| width.as_f64())
                .unwrap_or(1440.0)
        });
    let viewport_height = document
        .document_element()
        .map(|element| f64::from(element.client_height()))
        .filter(|height| *height > 0.0)
        .unwrap_or_else(|| {
            web_sys::window()
                .and_then(|window| window.inner_height().ok())
                .and_then(|height| height.as_f64())
                .unwrap_or(900.0)
        });
    let right_fits = parent_rect.right() + 4.0 + width <= viewport_width - 12.0;
    let left_fits = parent_rect.left() - 4.0 - width >= 12.0;
    let needs_page = !right_fits && !left_fits;
    let page = needs_page && activated;
    let hidden = needs_page && !activated;
    let (left, min_width) = if page {
        (
            parent_rect
                .left()
                .max(12.0)
                .min((viewport_width - 24.0).max(12.0)),
            Some(parent_rect.width()),
        )
    } else if right_fits || !left_fits {
        (parent_rect.right() + 4.0, None)
    } else {
        (parent_rect.left() - 4.0 - width, None)
    };
    let top = if page {
        parent_rect.top().max(12.0)
    } else {
        row_rect
            .top()
            .min(viewport_height - 12.0 - height)
            .max(12.0)
    };
    Some(SubmenuPlacement {
        left,
        top,
        min_width,
        page,
        hidden,
    })
}

/// Application image with the oracle's per-image fallback glyph.
#[component]
fn BrowserApplicationIcon(#[prop(into)] source: String) -> impl IntoView {
    let failed = RwSignal::new(false);
    view! {
        {move || if failed.get() {
            right_up_icon(14).into_any()
        } else {
            let source = source.clone();
            view! {
                <img src=source width="14" height="14" alt="" draggable="false" on:error=move |_| failed.set(true)/>
            }.into_any()
        }}
    }
}

/// Exact session context-menu `Open in` parent row and application submenu.
///
/// Mount this inside the browser session context menu at oracle order 500 —
/// after Copy Session ID and before Archive session. `directory` is the
/// session's current working directory; `translate` resolves keys in the
/// `open-in-app` namespace (`"menu.openIn"`, `"app.finder"`, ...). The row
/// renders nothing until the catalog has answered with at least one nameable
/// application and a directory is known, exactly like the oracle resolver.
#[component]
pub fn SessionOpenInMenuItem(
    controller: BrowserOpenInAppController,
    #[prop(into)] directory: Signal<Option<String>>,
    translate: UnsyncCallback<String, String>,
    on_close_menu: UnsyncCallback<()>,
    #[prop(optional)] outcome: Option<BrowserOpenInAppToastSource>,
    #[prop(optional)] separator_before: bool,
) -> impl IntoView {
    install_browser_styles();
    let expanded = RwSignal::new(false);
    let activated = RwSignal::new(false);
    let close_generation = RwSignal::new(0_u64);
    let placement = RwSignal::new(None::<SubmenuPlacement>);
    let row_ref = NodeRef::<leptos::html::Button>::new();
    let panel_ref = NodeRef::<leptos::html::Div>::new();

    let rows = move || application_rows(controller.apps.get().as_deref(), translate);
    let visible = move || directory.get().is_some() && !rows().is_empty();
    let disabled = move || controller.operation.get().phase == BrowserLaunchPhase::Busy;

    Effect::new(move |_| {
        let unavailable = !visible() || disabled();
        if unavailable {
            expanded.set(false);
            activated.set(false);
        }
    });

    Effect::new(move |_| {
        let page = placement.get().is_some_and(|placement| placement.page);
        let Some(row) = row_ref.get() else {
            return;
        };
        let element: &web_sys::Element = row.unchecked_ref();
        let Some(parent) = element.closest(".dsh-workspace-menu").ok().flatten() else {
            return;
        };
        let _ = parent
            .class_list()
            .toggle_with_force("dsh-open-in-app-parent-page", page);
    });

    Effect::new(move |_| {
        if !expanded.get() {
            placement.set(None);
            return;
        }
        let active = activated.get();
        wasm_bindgen_futures::spawn_local(async move {
            TimeoutFuture::new(0).await;
            if !expanded.get_untracked() {
                return;
            }
            let Some(row) = row_ref.get() else {
                return;
            };
            let Some(panel) = panel_ref.get() else {
                return;
            };
            let row_element: web_sys::Element = row.unchecked_ref::<web_sys::Element>().clone();
            let panel_html: web_sys::HtmlElement =
                panel.unchecked_ref::<web_sys::HtmlElement>().clone();
            if let Some(next) = measure_submenu(row_element, panel_html.clone(), active) {
                placement.set(Some(next));
                if active && !next.hidden {
                    focus_first_child(panel_html.unchecked_ref());
                }
            }
        });
    });

    view! {
        {move || {
            if !visible() {
                return None;
            }
            let label = translate.run("menu.openIn".to_owned());
            let busy = disabled();
            Some(view! {
                <div class="dsh-open-in-app-itemWrap"
                    on:pointerenter=move |event| {
                        if !menu_hover_allowed(&event) || disabled() {
                            return;
                        }
                        cancel_submenu_close(close_generation);
                        activated.set(false);
                        expanded.set(true);
                    }
                    on:pointerleave=move |event| {
                        if menu_hover_allowed(&event) {
                            schedule_submenu_close(expanded, activated, close_generation, placement);
                        }
                    }
                >
                    {separator_before.then(|| view! { <div class="dsh-open-in-app-separator" role="separator"></div> })}
                    <button
                        node_ref=row_ref
                        type="button"
                        role="menuitem"
                        class="dsh-open-in-app-item"
                        aria-haspopup="menu"
                        aria-expanded=move || (expanded.get() && placement.get().is_some_and(|placement| !placement.hidden)).then_some("true")
                        disabled=busy
                        on:focus=move |_| {
                            if !disabled() {
                                cancel_submenu_close(close_generation);
                                activated.set(false);
                                expanded.set(true);
                            }
                        }
                        on:click=move |_| {
                            if !disabled() {
                                cancel_submenu_close(close_generation);
                                activated.set(true);
                                expanded.set(true);
                            }
                        }
                        on:keydown=move |event| {
                            if event.key() == "ArrowRight" && !disabled() {
                                event.prevent_default();
                                cancel_submenu_close(close_generation);
                                activated.set(true);
                                expanded.set(true);
                            }
                        }
                    >
                        <span aria-hidden="true" class="dsh-open-in-app-itemIcon">{right_up_icon(16)}</span>
                        <span class="dsh-open-in-app-itemLabel">{label.clone()}</span>
                        <span aria-hidden="true" class="dsh-open-in-app-check">{chevron_right_icon(14)}</span>
                    </button>
                </div>
                <Show when=move || expanded.get()>
                    <Portal>
                        <div
                            node_ref=panel_ref
                            class="dsh-open-in-app-submenu"
                            role="menu"
                            data-contextual=""
                            data-submenu-layout=move || placement.get().map(|placement| if placement.page { "page" } else { "side" })
                            style:left=move || placement.get().map(|placement| format!("{}px", placement.left)).unwrap_or_else(|| "0px".to_owned())
                            style:top=move || placement.get().map(|placement| format!("{}px", placement.top)).unwrap_or_else(|| "0px".to_owned())
                            style:min-width=move || placement.get().and_then(|placement| placement.min_width).map(|width| format!("{}px", width)).unwrap_or_default()
                            style:visibility=move || if placement.get().is_some_and(|placement| !placement.hidden) { "visible" } else { "hidden" }
                            on:pointerenter=move |_| cancel_submenu_close(close_generation)
                            on:pointerleave=move |event| {
                                if menu_hover_allowed(&event) {
                                    schedule_submenu_close(expanded, activated, close_generation, placement);
                                }
                            }
                            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                                let key = event.key();
                                if key == "Escape" || key == "ArrowLeft" {
                                    event.prevent_default();
                                    event.stop_propagation();
                                    expanded.set(false);
                                    activated.set(false);
                                    if let Some(row) = row_ref.get() {
                                        let element: &web_sys::HtmlElement = row.unchecked_ref();
                                        let _ = element.focus();
                                    }
                                } else if matches!(key.as_str(), "ArrowDown" | "ArrowUp" | "Home" | "End") {
                                    event.prevent_default();
                                    if let Some(panel) = panel_ref.get() {
                                        focus_button_by_key(panel.unchecked_ref(), &key);
                                    }
                                }
                            }
                        >
                            <div aria-hidden="true" class="dsh-open-in-app-material"></div>
                            {move || placement.get().is_some_and(|placement| placement.page).then(|| {
                                let back_label = translate.run("menu.openIn".to_owned());
                                view! {
                                    <>
                                        <button type="button" role="menuitem" class="dsh-open-in-app-item" data-menu-back="" on:click=move |_| {
                                            expanded.set(false);
                                            activated.set(false);
                                            if let Some(row) = row_ref.get() {
                                                let element: &web_sys::HtmlElement = row.unchecked_ref();
                                                let _ = element.focus();
                                            }
                                        }>
                                            <span aria-hidden="true" class="dsh-open-in-app-itemIcon">{chevron_left_icon(14)}</span>
                                            <span class="dsh-open-in-app-itemLabel">{back_label}</span>
                                        </button>
                                        <div class="dsh-open-in-app-separator" role="separator"></div>
                                    </>
                                }
                            })}
                            <div class="dsh-open-in-app-viewport" role="presentation">
                                <For
                                    each=rows
                                    key=|application| application.id.clone()
                                    children=move |application| {
                                        let application_id = application.id.clone();
                                        view! {
                                            <button
                                                type="button"
                                                role="menuitem"
                                                class="dsh-open-in-app-item"
                                                disabled=busy
                                                on:click=move |_| {
                                                    let Some(path) = directory.get_untracked() else {
                                                        return;
                                                    };
                                                    expanded.set(false);
                                                    activated.set(false);
                                                    on_close_menu.run(());
                                                    let app_id = application_id.clone();
                                                    wasm_bindgen_futures::spawn_local(async move {
                                                        let result = controller.launch(&app_id, &path).await;
                                                        if result == OpenInAppOutcome::Opened {
                                                            controller.choose(&app_id);
                                                        }
                                                        if let Some(outcome) = outcome {
                                                            outcome.report(result);
                                                        }
                                                    });
                                                }
                                            >
                                                <span aria-hidden="true" class="dsh-open-in-app-itemIcon"><BrowserApplicationIcon source=application.icon_url.clone()/></span>
                                                <span class="dsh-open-in-app-itemLabel">{application.name}</span>
                                            </button>
                                        }
                                    }
                                />
                            </div>
                        </div>
                    </Portal>
                </Show>
            }.into_any())
        }}
    }
}

/// Browser toast for open-in-app outcomes. Render once in the shell overlay.
/// `translate` resolves `path.opened`, `path.revealed`, `path.openError`, and
/// `path.revealError` in the `open-in-app` namespace.
#[component]
pub fn OpenInAppToast(
    source: BrowserOpenInAppToastSource,
    translate: UnsyncCallback<String, String>,
) -> impl IntoView {
    install_browser_styles();
    Effect::new(move |_| {
        let Some(shown) = source.toast.get() else {
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            TimeoutFuture::new(TOAST_DONE_MS).await;
            if source
                .toast
                .get_untracked()
                .is_some_and(|current| current.seq == shown.seq)
            {
                source.dismiss();
            }
        });
    });
    view! {
        {move || source.toast.get().map(|shown| {
            let failed = matches!(shown.outcome, OpenInAppOutcome::Failed(_));
            let key = match shown.outcome {
                OpenInAppOutcome::Opened => "path.opened",
                OpenInAppOutcome::Revealed => "path.revealed",
                OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError) => "path.openError",
                OpenInAppOutcome::Failed(OpenInAppPathFailure::RevealError) => "path.revealError",
                OpenInAppOutcome::Skipped => "path.opened",
            };
            let text = translate.run(key.to_owned());
            view! {
                <Portal>
                    <div class="dsh-open-in-app-toast" role="alert" style="--dsh-toast-hold: 3000ms">
                        {if failed {
                            view! { <span class="dsh-open-in-app-toastIcon" aria-hidden="true">{warning_icon(16)}</span> }.into_any()
                        } else {
                            view! { <span class="dsh-open-in-app-toastIcon dsh-open-in-app-toastSuccess" aria-hidden="true">{check_circle_icon(16)}</span> }.into_any()
                        }}
                        <span class="dsh-open-in-app-toastText">{text.clone()}</span>
                    </div>
                </Portal>
            }
        })}
    }
}

/// Styles required by the browser components. They are injected by the
/// components themselves so the mount lane only has to place the components.
pub const OPEN_IN_APP_BROWSER_CSS: &str = r#"
.dsh-open-in-app-itemWrap { position: relative; }
.dsh-open-in-app-item {
  display: flex; align-items: center; gap: 6px; box-sizing: border-box; width: 100%;
  min-height: 34px; padding: 6px 8px; border: 0; border-radius: var(--dsw-radius-md);
  background: transparent; color: var(--dsw-alias-label-primary); font-size: 13px;
  line-height: 20px; text-align: left; cursor: pointer;
}
@media (hover: hover) {
  .dsh-open-in-app-item:hover:not(:disabled) { background: var(--dsw-alias-interactive-bg-hover); }
}
.dsh-open-in-app-item:focus-visible:not(:disabled) { background: var(--dsw-alias-interactive-bg-hover); outline: none; }
.dsh-workspace-menu button.dsh-open-in-app-item:disabled,
.dsh-open-in-app-item:disabled { opacity: 0.4; cursor: not-allowed; }
.dsh-open-in-app-itemIcon {
  display: inline-flex; flex: none; width: 14px; height: 14px; align-items: center;
  justify-content: center; color: var(--dsw-alias-menu-icon);
}
.dsh-open-in-app-itemIcon svg, .dsh-open-in-app-check svg { width: 14px; height: 14px; }
.dsh-open-in-app-itemIcon img { object-fit: contain; }
.dsh-open-in-app-itemLabel {
  min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
}
.dsh-open-in-app-check {
  display: inline-flex; flex: none; align-items: center; margin-left: auto;
  color: var(--dsw-alias-label-primary);
}
.dsh-open-in-app-separator {
  height: 0.5px; margin: 3px 8px; background: var(--dsw-alias-border-l2);
}
.dsh-open-in-app-submenu {
  box-sizing: border-box; position: fixed; z-index: 1101; display: flex; flex-direction: column;
  width: max-content; min-width: min(163px, calc(100vw - 24px)); max-width: min(360px, calc(100vw - 24px));
  max-height: calc(100dvh - 24px); padding: 4px; border: 0; border-radius: var(--dsw-radius-lg);
  isolation: isolate; --dsh-menu-row-height: 34px; --dsw-elevation-stroke-color: var(--dsw-alias-border-l1);
  box-shadow: var(--dsw-elevation-prominent);
  --dsh-scrollbar-thumb: var(--dsw-alias-scrollbar-bg-l2);
  --dsh-scrollbar-thumb-hover: var(--dsw-alias-scrollbar-hover-l2);
}
.dsh-open-in-app-submenu > * { animation: dsh-open-in-app-menu-in 40ms ease-out; }
@keyframes dsh-open-in-app-menu-in { from { opacity: 0; } to { opacity: 1; } }
.dsh-open-in-app-material {
  position: absolute; inset: 0; z-index: -1; border-radius: inherit;
  background: var(--dsw-menu-surface-fill); backdrop-filter: blur(40px) saturate(150%); pointer-events: none;
}
.dsh-open-in-app-viewport {
  display: flex; flex-direction: column; min-height: 0; overflow-y: auto;
}
.dsh-open-in-app-submenu[data-submenu-layout='page'] {
  max-width: calc(100vw - 24px);
}
.dsh-open-in-app-parent-page {
  visibility: hidden; pointer-events: none;
}
.dsh-open-in-app-toast {
  position: fixed; top: 40px; left: 50%; z-index: 1100; pointer-events: none;
  display: flex; align-items: center; gap: 10px; width: max-content;
  max-width: min(640px, calc(100vw - 48px)); padding: 12px 16px;
  border-radius: var(--dsw-radius-lg); background: var(--dsw-alias-toast-bg);
  color: var(--dsw-alias-toast-label); font-size: 14px; line-height: 22px;
  box-shadow: var(--dsw-shadow-lv3); transform: translateX(-50%);
  animation: dsh-open-in-app-toast-in 160ms ease-out, dsh-open-in-app-toast-fade 1000ms ease var(--dsh-toast-hold, 3000ms) forwards;
}
.dsh-open-in-app-toastIcon {
  display: grid; place-items: center; flex: none; color: var(--dsw-alias-state-warn-label);
}
.dsh-open-in-app-toastSuccess { color: var(--dsw-alias-state-success-primary); }
.dsh-open-in-app-toastText { min-width: 0; }
@keyframes dsh-open-in-app-toast-in {
  from { opacity: 0; transform: translate(-50%, -6px); }
  to { opacity: 1; transform: translate(-50%, 0); }
}
@keyframes dsh-open-in-app-toast-fade {
  to { opacity: 0; visibility: hidden; }
}
@media (prefers-reduced-motion: reduce) {
  .dsh-open-in-app-submenu > * { animation-duration: 0ms; }
  .dsh-open-in-app-toast {
    animation: dsh-open-in-app-toast-fade 1000ms ease var(--dsh-toast-hold, 3000ms) forwards;
  }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_icon_urls_are_document_relative() {
        assert_eq!(
            format!("{}/finder", routes::ICON_PREFIX_ROUTE),
            "open-in-app/icon/finder"
        );
    }
}
