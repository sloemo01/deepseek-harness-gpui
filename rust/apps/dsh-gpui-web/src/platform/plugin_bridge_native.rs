//! Native plugin surfaces: the plugin client runtime runs in a WKWebView
//! locked to the owning Host, and GPUI places that view or one surface view
//! over each rectangle it reserves. All bridge calls are asynchronous
//! JavaScript evaluations; render code reads only their cached replies.
//! While the runtime lives, a 250 ms pump drains replies and polls
//! measurements, and repaints only when a cached reply changed, so an idle
//! window with plugin surfaces draws no frames. Owner callbacks a surface
//! issues as `{ "$callback": name }` markers come back through the same pump
//! and reach the handler the surface was drawn with.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use dsh_client_ui_sidebar_browser::units::u169b::webkit;
use gpui::{Bounds, HitboxBehavior, IntoElement, ParentElement, Pixels, Styled, div, px};

use crate::app::plugin_bridge::{CallbackHandler, ComposerStyle, PluginSection, SlotEntry, issued_callbacks};

const RUNTIME_PAGE: &str = "/gpui/plugin-runtime.html";
const SURFACE_PAGE: &str = "/gpui/plugin-runtime.html?standaloneSurface=1";
/// The runtime page booting the genuine Web client visibly over the window.
const FULL_CLIENT_PAGE: &str = "/gpui/plugin-runtime.html?client=full";
/// Distinct rewritten shell regions from which the whole window, rather than
/// single regions, runs the genuine Web client.
const FULL_CLIENT_REGIONS: usize = 3;

/// The runtime was mounted as the full Web client.
static FULL_CLIENT: AtomicBool = AtomicBool::new(false);
/// The full Web client has painted; the native shell stops drawing under it.
static FULL_CLIENT_READY: AtomicBool = AtomicBool::new(false);

/// Whether enabled plugins rewrite enough of the Web shell that only the
/// genuine client can show them. `DSH_NATIVE_PLUGIN_CLIENT=native` keeps the
/// native shell; `=full` forces the Web client.
fn full_client_wanted() -> bool {
    let regions = crate::platform::plugin_index_native::mutated_regions();
    let env = std::env::var("DSH_NATIVE_PLUGIN_CLIENT").ok();
    let mode = select_client_mode(env.as_deref(), &regions);
    log::info!("plugin bridge: client mode {mode:?} (rewritten regions {regions:?})");
    // Per-region hydration (stage c) is not built: a region selection keeps
    // today's native shell with the overlay bridge.
    mode == ClientMode::Full
}

/// Which client paints the window, from `DSH_NATIVE_PLUGIN_CLIENT` and the
/// shell regions enabled plugins rewrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ClientMode {
    /// The native shell (with the slim hidden runtime).
    Native,
    /// The genuine Web client for these regions only (stage c, designed).
    Regions(Vec<String>),
    /// The genuine Web client owns the whole window.
    Full,
}

/// `native` and `full` force a mode; `regions:a,b` forces a region set (for
/// proving region hydration without the classifier). Unset, plugins rewriting
/// `FULL_CLIENT_REGIONS` or more regions take the whole window, fewer take
/// those regions, none keeps the native shell.
pub(crate) fn select_client_mode(env: Option<&str>, regions: &[String]) -> ClientMode {
    match env.map(str::trim) {
        Some("native") => return ClientMode::Native,
        Some("full") => return ClientMode::Full,
        Some(value) if value.starts_with("regions:") => {
            let forced: Vec<String> = value["regions:".len()..]
                .split(',')
                .map(|region| region.trim().to_ascii_lowercase())
                .filter(|region| !region.is_empty())
                .collect();
            return if forced.is_empty() { ClientMode::Native } else { ClientMode::Regions(forced) };
        }
        _ => {}
    }
    match regions.len() {
        0 => ClientMode::Native,
        count if count >= FULL_CLIENT_REGIONS => ClientMode::Full,
        _ => ClientMode::Regions(regions.to_vec()),
    }
}

#[cfg(test)]
mod client_mode_tests {
    use super::{ClientMode, select_client_mode};

    fn regions(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_env_override_forces_either_client() {
        let five = regions(&["composer", "conversation", "header", "rightbar", "sidebar"]);
        assert_eq!(select_client_mode(Some("native"), &five), ClientMode::Native);
        assert_eq!(select_client_mode(Some("full"), &[]), ClientMode::Full);
        assert_eq!(
            select_client_mode(Some("regions:Sidebar, header"), &five),
            ClientMode::Regions(regions(&["sidebar", "header"]))
        );
        assert_eq!(select_client_mode(Some("regions:"), &five), ClientMode::Native);
    }

    #[test]
    fn unset_selects_by_rewritten_region_count() {
        assert_eq!(select_client_mode(None, &[]), ClientMode::Native);
        assert_eq!(
            select_client_mode(None, &regions(&["sidebar"])),
            ClientMode::Regions(regions(&["sidebar"]))
        );
        assert_eq!(
            select_client_mode(None, &regions(&["header", "sidebar", "composer"])),
            ClientMode::Full
        );
        // Unknown values behave as unset.
        assert_eq!(select_client_mode(Some("auto"), &regions(&["a", "b", "c"])), ClientMode::Full);
    }
}

/// The genuine Web client owns the window: it painted, and takes all input.
pub(crate) fn full_client_active() -> bool {
    FULL_CLIENT_READY.load(Ordering::Relaxed)
}
const NATIVE_SECTIONS: [&str; 5] = ["general", "models", "agent-presets", "remote-connection", "plugins"];

type Page = Rc<RefCell<webkit::WebKit>>;

struct Runtime {
    page: Page,
    receiver: async_channel::Receiver<webkit::Event>,
    shown: RefCell<Option<String>>,
    ready: Cell<bool>,
    next_eval: Cell<u64>,
    pending: RefCell<HashMap<u64, EvalKind>>,
    sections: RefCell<Cache<Vec<PluginSection>>>,
    catalog: RefCell<Cache<Vec<SlotEntry>>>,
    /// Third-party entries of slots GPUI does not host, as last read.
    unhosted: RefCell<serde_json::Value>,
    measures: RefCell<HashMap<String, Cache<Measure>>>,
    session: RefCell<Option<String>>,
    hit_regions: RefCell<Vec<HitRect>>,
}

#[derive(Clone)]
struct Cache<T> {
    at: f64,
    value: T,
}

impl<T: Default> Default for Cache<T> {
    fn default() -> Self {
        Self { at: f64::NEG_INFINITY, value: T::default() }
    }
}

#[derive(Clone, Default)]
struct Measure {
    width: f32,
    height: f32,
    rects: Vec<(f64, f64, f64, f64)>,
    composer: Option<ComposerStyle>,
    valid: bool,
}

#[derive(Clone)]
enum EvalKind {
    Sections,
    Catalog,
    Unhosted,
    #[cfg(target_os = "macos")]
    Theme,
    Measure(String),
    Attach { surface: String, content: String },
    Callbacks,
    Ignore,
}

struct Surface {
    id: String,
    page: Page,
    receiver: async_channel::Receiver<webkit::Event>,
    attached: RefCell<Option<String>>,
    attach_inflight: Cell<bool>,
    painted: Cell<bool>,
    measured: Cell<(f32, f32)>,
    /// Composer layout last reported to the owner, to re-lay it out on change.
    composer_seen: RefCell<Option<ComposerStyle>>,
    measure: RefCell<Measure>,
    measure_at: Cell<f64>,
    next_eval: Cell<u64>,
    pending: RefCell<HashMap<u64, SurfaceEvalKind>>,
    last_painted: Cell<f64>,
    bounds: Cell<Option<Bounds<Pixels>>>,
}

#[derive(Clone)]
enum SurfaceEvalKind {
    Attach { content: String },
    Measure,
    Callbacks,
    Ignore,
}

/// One owner callback call waiting for its handler.
struct CallbackCall {
    surface: String,
    name: String,
    args: Vec<serde_json::Value>,
}

struct SharedSurface {
    id: String,
    attached: RefCell<Option<String>>,
    attach_inflight: Cell<bool>,
    seat: RefCell<Option<String>>,
    hidden: Cell<bool>,
    painted: Cell<bool>,
    measured: Cell<(f32, f32)>,
    /// Composer layout last reported to the owner, to re-lay it out on change.
    composer_seen: RefCell<Option<ComposerStyle>>,
    measure_at: Cell<f64>,
    last_painted: Cell<f64>,
    bounds: Cell<Option<Bounds<Pixels>>>,
}

enum SurfaceEntry {
    Mounting,
    Ready(Surface),
    Shared(SharedSurface),
}

static FIRST_FRAME_PRESENTED: AtomicBool = AtomicBool::new(false);
static FIRST_FRAME_OBSERVED: AtomicBool = AtomicBool::new(false);
static MOUNT_WANTED: AtomicBool = AtomicBool::new(false);
static CONTENT_SETTLED: AtomicBool = AtomicBool::new(false);
static BOOTSTRAP_STARTED: AtomicBool = AtomicBool::new(false);
static BOOTSTRAP_READY: AtomicBool = AtomicBool::new(false);

thread_local! {
    static RUNTIME: RefCell<Option<Runtime>> = const { RefCell::new(None) };
    static RUNTIME_MOUNTING: Cell<bool> = const { Cell::new(false) };
    static IDLE_PROBE_SCHEDULED: Cell<bool> = const { Cell::new(false) };
    static PAINTED: Cell<bool> = const { Cell::new(false) };
    static SHARED_PAINTED: Cell<bool> = const { Cell::new(false) };
    static MODAL: Cell<bool> = const { Cell::new(false) };
    static SURFACES: RefCell<HashMap<String, SurfaceEntry>> = RefCell::default();
    static SESSION_VALUE: RefCell<Option<String>> = const { RefCell::new(None) };
    static HANDLERS: RefCell<HashMap<String, CallbackHandler>> = RefCell::default();
    static CALLS: RefCell<Vec<CallbackCall>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn set_modal(modal: bool) {
    MODAL.set(modal);
}

thread_local! {
    static FULLSCREEN_SENT: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Mirror the window's fullscreen state onto `<html data-fullscreen>`, as the
/// oracle desktop preload does, so the client's frame CSS drops the clearance
/// kept for the hidden traffic lights. Sends only on change.
pub(crate) fn sync_fullscreen(fullscreen: bool) {
    if FULLSCREEN_SENT.get() == Some(fullscreen) {
        return;
    }
    let sent = RUNTIME.with_borrow(|slot| {
        let Some(runtime) = slot.as_ref() else { return false };
        let script = if fullscreen {
            "document.documentElement.dataset.fullscreen='true';true"
        } else {
            "delete document.documentElement.dataset.fullscreen;true"
        };
        evaluate(runtime, EvalKind::Ignore, script.to_owned());
        true
    });
    if sent {
        FULLSCREEN_SENT.set(Some(fullscreen));
    }
}

/// A `'static` copy of `id`, leaked once per distinct value.
pub(crate) fn intern(id: &str) -> &'static str {
    thread_local! {
        static INTERNED: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }
    INTERNED.with_borrow_mut(|interned| {
        interned.iter().copied().find(|known| *known == id).unwrap_or_else(|| {
            let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
            interned.push(leaked);
            leaked
        })
    })
}

fn host_parts() -> Option<(String, String)> {
    Some((crate::transport::host_origin()?.to_owned(), crate::transport::host_cookie()?.to_owned()))
}

fn host_url(host: &str, path: &str) -> String {
    format!("{}{}", host.trim_end_matches('/'), path)
}

pub(super) fn make_page(host: String, cookie: String, cx: &mut gpui::App) -> (Page, async_channel::Receiver<webkit::Event>) {
    let (sender, receiver) = async_channel::unbounded();
    let host = url::Url::parse(&host).expect("Host origin");
    let page = webkit::WebKit::host_locked(host, "plugins", sender, cx, &cookie);
    page.transparent();
    (Rc::new(RefCell::new(page)), receiver)
}

/// Load the install-time index and mount only after native content settles.
fn start_bootstrap() {
    if BOOTSTRAP_STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let scheduled = crate::platform::with_app(|cx| {
        cx.spawn(async move |cx| {
            let background = cx.background_executor().clone();
            let load = background.spawn(async move {
                crate::platform::plugin_index_native::load_configured();
            });
            load.await;
            for _ in 0..50 {
                if host_parts().is_some() {
                    break;
                }
                background.timer(std::time::Duration::from_millis(100)).await;
            }
            let needs_runtime = MOUNT_WANTED.load(Ordering::Relaxed)
                || !crate::platform::plugin_index_native::opening_screen_packages().is_empty();
            let _ = cx.update(|cx| {
                BOOTSTRAP_READY.store(true, Ordering::Relaxed);
                if needs_runtime {
                    ensure_mounted();
                }
                for window in cx.windows() {
                    let _ = window.update(cx, |_, window, _| window.refresh());
                }
            });
        })
        .detach();
    });
    if !scheduled {
        BOOTSTRAP_STARTED.store(false, Ordering::Relaxed);
    }
}

/// Native transcript content has settled; plugin chrome may boot behind it.
pub(crate) fn content_settled() {
    CONTENT_SETTLED.store(true, Ordering::Relaxed);
    start_bootstrap();
}

/// Start the deferred plugin bootstrap after input is ready. Direct-to-session
/// startup normally boots it at `content.followed`; this timer covers Home,
/// where there is no transcript settle mark.
pub(crate) fn probe_after_input() {
    if IDLE_PROBE_SCHEDULED.get() || BOOTSTRAP_STARTED.load(Ordering::Relaxed) || RUNTIME.with_borrow(|runtime| runtime.is_some()) {
        return;
    }
    IDLE_PROBE_SCHEDULED.set(true);
    let scheduled = crate::platform::with_app(|cx| {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(4000)).await;
            let _ = cx.update(|_| {
                IDLE_PROBE_SCHEDULED.set(false);
                if !CONTENT_SETTLED.load(Ordering::Relaxed) {
                    start_bootstrap();
                }
            });
        })
        .detach();
    });
    if !scheduled {
        IDLE_PROBE_SCHEDULED.set(false);
    }
}

/// Whether WebKit objects may be created now. Plugin chrome is non-critical,
/// so no runtime or surface view may exist before the first native frame.
fn webkit_allowed() -> bool {
    FIRST_FRAME_PRESENTED.load(Ordering::Relaxed)
}

fn first_frame_presented() {
    if FIRST_FRAME_PRESENTED.swap(true, Ordering::Relaxed) {
        return;
    }
    log::debug!("plugin bridge: first frame presented");
    crate::platform::with_app(|cx| {
        for window in cx.windows() {
            let _ = window.update(cx, |_, window, _| window.refresh());
        }
    });
}

/// Mark the first presented scene and unblock the lazy plugin mounts it deferred.
pub(crate) fn observe_first_frame(window: &mut gpui::Window) {
    if FIRST_FRAME_OBSERVED.swap(true, Ordering::Relaxed) {
        return;
    }
    window.on_next_frame(|_, _| first_frame_presented());
}

/// Mount the hidden runtime web view once.
pub(crate) fn ensure_mounted() {
    if !webkit_allowed() {
        MOUNT_WANTED.store(true, Ordering::Relaxed);
        return;
    }
    if RUNTIME.with_borrow(|runtime| runtime.is_some()) || RUNTIME_MOUNTING.get() {
        return;
    }
    // The page mode comes from the install-time index, so mount only after
    // the bootstrap has loaded it.
    if !BOOTSTRAP_READY.load(Ordering::Relaxed) {
        MOUNT_WANTED.store(true, Ordering::Relaxed);
        start_bootstrap();
        return;
    }
    let Some((host, cookie)) = host_parts() else {
        log::debug!("plugin bridge: runtime mount waits for host connection");
        MOUNT_WANTED.store(true, Ordering::Relaxed);
        return;
    };
    log::debug!("plugin bridge: mounting runtime");
    RUNTIME_MOUNTING.set(true);
    let queued = crate::platform::with_app(move |cx| {
        RUNTIME_MOUNTING.set(false);
        let (sender, receiver) = async_channel::unbounded();
        let (bridge, messages) = async_channel::unbounded();
        let origin = url::Url::parse(&host).expect("Host origin");
        let full = full_client_wanted();
        FULL_CLIENT.store(full, Ordering::Relaxed);
        let path = if full { FULL_CLIENT_PAGE } else { RUNTIME_PAGE };
        log::info!("plugin bridge: mounting {} runtime", if full { "full Web client" } else { "slim" });
        // The full client keeps every half: its live graph stream would
        // re-add held rows anyway.
        let deferral = if full {
            Default::default()
        } else {
            crate::platform::plugin_index_native::client_deferral()
        };
        log::info!(
            "plugin bridge: client halves held inert={} settings={} idle={}",
            deferral.inert.len(),
            deferral.settings.len(),
            deferral.idle.len()
        );
        let page = Rc::new(RefCell::new(webkit::WebKit::host_overlay(
            origin, RUNTIME_PAGE, sender, bridge, cx, &cookie,
        )));
        page.borrow_mut().load(&format!("{}{}", host_url(&host, path), deferral.fragment()));
        MOUNT_WANTED.store(false, Ordering::Relaxed);
        RUNTIME.with_borrow_mut(|slot| {
            *slot = Some(Runtime {
                page,
                receiver,
                shown: RefCell::default(),
                ready: Cell::new(false),
                next_eval: Cell::new(1),
                pending: RefCell::default(),
                sections: RefCell::default(),
                catalog: RefCell::default(),
                unhosted: RefCell::new(serde_json::Value::Array(Vec::new())),
                measures: RefCell::default(),
                session: RefCell::default(),
                hit_regions: RefCell::default(),
            });
        });
        for window in cx.windows() {
            let _ = window.update(cx, |_, window, _| window.refresh());
        }
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(PUMP).await;
                let alive = cx.update(|cx| {
                    let alive = RUNTIME.with_borrow(Option::is_some);
                    let changed = alive && pump();
                    if alive && (dispatch_callbacks(cx) || changed) {
                        for window in cx.windows() {
                            let _ = window.update(cx, |_, window, _| window.refresh());
                        }
                    }
                    alive
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            while let Ok(message) = messages.recv().await {
                let Ok(push) = serde_json::from_str::<BridgePush>(&message) else {
                    continue;
                };
                let alive = cx.update(|cx| match push {
                    BridgePush::Theme { snapshot } => {
                        super::plugin_theme_native::apply(cx, &snapshot.to_string());
                    }
                    BridgePush::ThemeDirty => {
                        RUNTIME.with_borrow(|slot| {
                            if let Some(runtime) = slot.as_ref()
                                && !runtime.pending.borrow().values().any(|kind| matches!(kind, EvalKind::Theme))
                            {
                                evaluate(runtime, EvalKind::Theme, super::plugin_theme_native::expression());
                            }
                        });
                    }
                    BridgePush::Catalog { rows } => {
                        if let Ok(reply) = serde_json::to_string(&rows) {
                            read_catalog_reply(Some(reply));
                        }
                    }
                    BridgePush::ClientReady => {
                        // A freshly loaded page starts without the marker; resend it.
                        FULLSCREEN_SENT.set(None);
                        if FULL_CLIENT.load(Ordering::Relaxed) && !FULL_CLIENT_READY.swap(true, Ordering::Relaxed) {
                            log::info!("plugin bridge: full Web client painted; native shell yields");
                            for window in cx.windows() {
                                let _ = window.update(cx, |_, window, _| window.refresh());
                            }
                        }
                    }
                    BridgePush::Deferral { stage, activated, held, ms, failures } => {
                        log::info!(
                            "plugin bridge: client halves {stage}: activated={} still_held={held} at={ms:.0}ms ids={activated:?}",
                            activated.len()
                        );
                        // Failed entries are retried (re-applied) by every later graph sync.
                        for failure in failures {
                            log::warn!("plugin bridge: client half failed after {stage}: {failure}");
                        }
                        for window in cx.windows() {
                            let _ = window.update(cx, |_, window, _| window.refresh());
                        }
                    }
                    BridgePush::SlotError { key, message, abdicated } => {
                        log::warn!("plugin slot {key} failed{}: {message}", if abdicated { " and abdicated" } else { "" });
                    }
                    BridgePush::HitRegions { rects } => {
                        let changed = RUNTIME.with_borrow(|slot| {
                            slot.as_ref().is_some_and(|runtime| {
                                let mut regions = runtime.hit_regions.borrow_mut();
                                let changed = *regions != rects;
                                if changed {
                                    *regions = rects;
                                }
                                changed
                            })
                        });
                        if changed {
                            for window in cx.windows() {
                                let _ = window.update(cx, |_, window, _| window.refresh());
                            }
                        }
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    });
    if !queued {
        RUNTIME_MOUNTING.set(false);
    }
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
struct HitRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum BridgePush {
    Theme { snapshot: serde_json::Value },
    ThemeDirty,
    Catalog { rows: Vec<serde_json::Value> },
    HitRegions { rects: Vec<HitRect> },
    ClientReady,
    SlotError { key: String, message: String, abdicated: bool },
    Deferral {
        stage: String,
        activated: Vec<String>,
        held: usize,
        ms: f64,
        #[serde(default)]
        failures: Vec<String>,
    },
}

fn evaluate(runtime: &Runtime, kind: EvalKind, script: String) {
    let id = runtime.next_eval.get();
    runtime.next_eval.set(id + 1);
    runtime.pending.borrow_mut().insert(id, kind);
    runtime.page.borrow().evaluate(&script, id);
}

fn bridge_expression(call: &str) -> String {
    format!(
        "(function(){{var b=window.__dshPluginBridge;return b?JSON.stringify({call}):null}})()"
    )
}

fn drain_runtime() {
    let events = RUNTIME.with_borrow(|slot| {
        let mut events = Vec::new();
        if let Some(runtime) = slot.as_ref() {
            while let Ok(event) = runtime.receiver.try_recv() {
                events.push(event);
            }
        }
        events
    });
    for event in events {
        runtime_event(event);
    }
}

/// Interval of the reply pump.
const PUMP: std::time::Duration = std::time::Duration::from_millis(250);

/// Drain every view's replies and issue the periodic reads painting would
/// issue; true when a cached reply that painting reads changed.
fn pump() -> bool {
    let before = fingerprint();
    drain_runtime();
    SURFACES.with_borrow(|surfaces| {
        for surface in surfaces.values() {
            if let SurfaceEntry::Ready(surface) = surface {
                read_measurements(surface);
                let _ = measure_ready(surface);
                take_callbacks(surface);
            }
        }
    });
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            take_shared_callbacks(runtime);
        }
    });
    // The runtime is ready once it has listed its settings sections; ask
    // until it has, since only the settings page asks otherwise.
    if RUNTIME.with_borrow(|slot| slot.as_ref().is_some_and(|runtime| !runtime.ready.get())) {
        let _ = sections();
    }
    before != fingerprint()
}

/// Hash of the cached replies painting reads.
fn fingerprint() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    let measure = |hasher: &mut std::hash::DefaultHasher, measure: &Measure| {
        (measure.valid, measure.width.to_bits(), measure.height.to_bits()).hash(hasher);
        for (x, y, width, height) in &measure.rects {
            (x.to_bits(), y.to_bits(), width.to_bits(), height.to_bits()).hash(hasher);
        }
    };
    RUNTIME.with_borrow(|slot| {
        let Some(runtime) = slot.as_ref() else { return };
        runtime.ready.get().hash(&mut hasher);
        for section in &runtime.sections.borrow().value {
            (&section.id, &section.label).hash(&mut hasher);
        }
        for entry in &runtime.catalog.borrow().value {
            (&entry.slot, &entry.key, &entry.id, &entry.label).hash(&mut hasher);
        }
        let mut measures: Vec<_> = runtime.measures.borrow().iter().map(|(id, cache)| (id.clone(), cache.value.clone())).collect();
        measures.sort_by(|left, right| left.0.cmp(&right.0));
        for (id, value) in &measures {
            id.hash(&mut hasher);
            measure(&mut hasher, value);
        }
    });
    SURFACES.with_borrow(|surfaces| {
        let mut ids: Vec<&String> = surfaces.keys().collect();
        ids.sort();
        for id in ids {
            id.hash(&mut hasher);
            if let Some(SurfaceEntry::Ready(surface)) = surfaces.get(id) {
                surface.attached.borrow().hash(&mut hasher);
                measure(&mut hasher, &surface.measure.borrow());
            }
        }
    });
    hasher.finish()
}

fn runtime_event(event: webkit::Event) {
    match event {
        webkit::Event::PolicyInstalled(installed) => {
            RUNTIME.with_borrow(|slot| {
                if let Some(runtime) = slot.as_ref() {
                    runtime.page.borrow_mut().install_policy(installed);
                }
            });
        }
        webkit::Event::Script { id, reply } => {
            let kind = RUNTIME.with_borrow(|slot| {
                slot.as_ref().and_then(|runtime| runtime.pending.borrow_mut().remove(&id))
            });
            match kind {
                Some(EvalKind::Sections) => read_sections_reply(reply),
                Some(EvalKind::Catalog) => read_catalog_reply(reply),
                Some(EvalKind::Unhosted) => read_unhosted_reply(reply),
                #[cfg(target_os = "macos")]
                Some(EvalKind::Theme) => {
                    if let Some(reply) = reply {
                        crate::platform::with_app(move |cx| super::plugin_theme_native::apply(cx, &reply));
                    }
                }
                Some(EvalKind::Measure(surface)) => read_measure_reply(&surface, reply),
                Some(EvalKind::Attach { surface, content }) => read_attach_reply(&surface, &content, reply),
                Some(EvalKind::Callbacks) => read_runtime_callbacks(reply),
                _ => {}
            }
        }
        _ => {}
    }
}

fn read_sections_reply(reply: Option<String>) {
    let Some(reply) = reply else { return };
    let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&reply) else { return };
    let sections = rows
        .iter()
        .filter_map(|row| {
            let id = row.get("id")?.as_str()?.to_owned();
            let label = row.get("label").and_then(|label| label.as_str()).unwrap_or(&id).to_owned();
            (!NATIVE_SECTIONS.contains(&id.as_str())).then_some(PluginSection { id, label })
        })
        .collect();
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            let was = runtime.ready.replace(true);
            runtime.sections.borrow_mut().value = sections;
            if !was {
                #[cfg(target_os = "macos")]
                if !runtime.pending.borrow().values().any(|kind| matches!(kind, EvalKind::Theme)) {
                    evaluate(runtime, EvalKind::Theme, super::plugin_theme_native::expression());
                }
                if let Some(shown) = runtime.shown.borrow().clone() {
                    show(runtime, &shown);
                }
            }
        }
    });
}

fn read_unhosted_reply(reply: Option<String>) {
    let Some(rows) = reply
        .and_then(|reply| serde_json::from_str::<serde_json::Value>(&reply).ok())
        .filter(serde_json::Value::is_array)
    else {
        return;
    };
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            *runtime.unhosted.borrow_mut() = rows;
        }
    });
}

fn read_catalog_reply(reply: Option<String>) {
    let Some(reply) = reply else { return };
    let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&reply) else { return };
    let entries = rows
        .iter()
        .filter_map(|row| {
            Some(SlotEntry {
                slot: row.get("slot")?.as_str()?.to_owned(),
                key: row.get("key").and_then(|value| value.as_str()).map(str::to_owned),
                id: row.get("id").and_then(|value| value.as_str()).map(str::to_owned),
                label: row.get("label").and_then(|value| value.as_str()).map(str::to_owned),
            })
        })
        .collect();
    let changed = RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            let mut cache = runtime.catalog.borrow_mut();
            let changed = cache.value != entries;
            cache.at = crate::platform::date_now();
            cache.value = entries;
            changed
        } else {
            false
        }
    });
    if changed {
        crate::platform::with_app(|cx| {
            for window in cx.windows() {
                let _ = window.update(cx, |_, window, _| window.refresh());
            }
        });
    }
}

fn read_measure_reply(surface: &str, reply: Option<String>) {
    let Some(reply) = reply else { return };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&reply) else { return };
    let number = |name: &str| value.get(name).and_then(|value| value.as_f64());
    let rects = value
        .get("rects")
        .and_then(|rects| rects.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|rect| {
                    let field = |name: &str| rect.get(name).and_then(|value| value.as_f64());
                    Some((field("x")?, field("y")?, field("width")?, field("height")?))
                })
                .collect()
        })
        .unwrap_or_default();
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref()
            && let (Some(width), Some(height)) = (number("width"), number("height"))
        {
            let mut measures = runtime.measures.borrow_mut();
            let cache = measures.entry(surface.to_owned()).or_default();
            cache.value = Measure { width: width as f32, height: height as f32, rects, composer: ComposerStyle::from_json(&value), valid: true };
        }
    });
}

fn read_attach_reply(surface: &str, content: &str, reply: Option<String>) {
    let attached = reply.as_deref() == Some("true");
    SURFACES.with_borrow(|surfaces| {
        match surfaces.get(surface) {
            Some(SurfaceEntry::Ready(surface)) => {
                surface.attach_inflight.set(false);
                if attached {
                    *surface.attached.borrow_mut() = Some(content.to_owned());
                }
            }
            Some(SurfaceEntry::Shared(surface)) => {
                surface.attach_inflight.set(false);
                if attached {
                    *surface.attached.borrow_mut() = Some(content.to_owned());
                }
            }
            _ => {}
        }
    });
}

fn read_measurements(surface: &Surface) {
    while let Ok(event) = surface.receiver.try_recv() {
        match event {
            webkit::Event::PolicyInstalled(installed) => {
                surface.page.borrow_mut().install_policy(installed);
            }
            webkit::Event::Script { id, reply } => {
                let Some(kind) = surface.pending.borrow_mut().remove(&id) else { continue };
                match kind {
                    SurfaceEvalKind::Attach { content } => {
                        surface.attach_inflight.set(false);
                        if reply.as_deref() == Some("true") {
                            *surface.attached.borrow_mut() = Some(content);
                        }
                    }
                    SurfaceEvalKind::Measure => read_surface_measure(surface, reply),
                    SurfaceEvalKind::Callbacks => read_callbacks(surface, reply),
                    SurfaceEvalKind::Ignore => {}
                }
            }
            _ => {}
        }
    }
}

/// Ask surface `surface` for the owner callbacks called since the last take,
/// when it has a handler and its attached content issues any.
fn take_callbacks(surface: &Surface) {
    if !HANDLERS.with_borrow(|handlers| handlers.contains_key(&surface.id))
        || !surface.attached.borrow().as_deref().is_some_and(|content| content.contains("\"$callback\""))
        || surface.pending.borrow().values().any(|kind| matches!(kind, SurfaceEvalKind::Callbacks))
    {
        return;
    }
    evaluate_surface(surface, SurfaceEvalKind::Callbacks, bridge_expression("b.takeCallbacks?b.takeCallbacks():[]"));
}

/// Queue the calls in a `takeCallbacks` reply whose names the attached content issued.
fn read_callbacks(surface: &Surface, reply: Option<String>) {
    let Some(reply) = reply else { return };
    let Ok(serde_json::Value::Array(rows)) = serde_json::from_str::<serde_json::Value>(&reply) else { return };
    let issued = surface.attached.borrow().as_deref().map(issued_callbacks).unwrap_or_default();
    CALLS.with_borrow_mut(|calls| {
        for row in rows {
            let Some(name) = row.get("name").and_then(|name| name.as_str()) else { continue };
            if !issued.iter().any(|issued| issued == name) {
                continue;
            }
            let args = row.get("args").and_then(|args| args.as_array()).cloned().unwrap_or_default();
            calls.push(CallbackCall { surface: surface.id.clone(), name: name.to_owned(), args });
        }
    });
}

fn read_runtime_callbacks(reply: Option<String>) {
    let Some(reply) = reply else { return };
    let Ok(serde_json::Value::Array(rows)) = serde_json::from_str::<serde_json::Value>(&reply) else { return };
    CALLS.with_borrow_mut(|calls| {
        SURFACES.with_borrow(|surfaces| {
            for row in rows {
                let Some(surface_id) = row.get("surface").and_then(|surface| surface.as_str()) else { continue };
                let Some(SurfaceEntry::Shared(surface)) = surfaces.get(surface_id) else { continue };
                let Some(name) = row.get("name").and_then(|name| name.as_str()) else { continue };
                let issued = surface.attached.borrow().as_deref().map(issued_callbacks).unwrap_or_default();
                if !issued.iter().any(|issued| issued == name) {
                    continue;
                }
                let args = row.get("args").and_then(|args| args.as_array()).cloned().unwrap_or_default();
                calls.push(CallbackCall { surface: surface.id.clone(), name: name.to_owned(), args });
            }
        });
    });
}

/// Run every queued callback call through its surface's handler.
/// @returns whether any ran.
fn dispatch_callbacks(cx: &mut gpui::App) -> bool {
    let calls = CALLS.with_borrow_mut(std::mem::take);
    let mut ran = false;
    for call in calls {
        let Some(handler) = HANDLERS.with_borrow(|handlers| handlers.get(&call.surface).cloned()) else { continue };
        handler(&call.name, &call.args, cx);
        ran = true;
    }
    ran
}

fn evaluate_surface(surface: &Surface, kind: SurfaceEvalKind, script: String) {
    let id = surface.next_eval.get();
    surface.next_eval.set(id + 1);
    surface.pending.borrow_mut().insert(id, kind);
    surface.page.borrow().evaluate(&script, id);
}

fn read_surface_measure(surface: &Surface, reply: Option<String>) {
    let Some(reply) = reply else { return };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&reply) else { return };
    let number = |name: &str| value.get(name).and_then(|value| value.as_f64());
    let rects = value
        .get("rects")
        .and_then(|rects| rects.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|rect| {
                    let field = |name: &str| rect.get(name).and_then(|value| value.as_f64());
                    Some((field("x")?, field("y")?, field("width")?, field("height")?))
                })
                .collect()
        })
        .unwrap_or_default();
    if let (Some(width), Some(height)) = (number("width"), number("height")) {
        *surface.measure.borrow_mut() = Measure { width: width as f32, height: height as f32, rects, composer: ComposerStyle::from_json(&value), valid: true };
    }
}

/// Plugin settings sections the GPUI client does not draw natively.
pub(crate) fn sections() -> Vec<PluginSection> {
    ensure_mounted();
    drain_runtime();
    RUNTIME.with_borrow(|slot| {
        let Some(runtime) = slot.as_ref() else { return Vec::new() };
        let now = crate::platform::date_now();
        if now - runtime.sections.borrow().at > 250.0 {
            runtime.sections.borrow_mut().at = now;
            evaluate(runtime, EvalKind::Sections, bridge_expression("b.sections()"));
        }
        runtime.sections.borrow().value.clone()
    })
}

/// Whether the runtime exists but has not answered yet.
pub(crate) fn booting() -> bool {
    drain_runtime();
    RUNTIME.with_borrow(|slot| {
        RUNTIME_MOUNTING.get() || slot.as_ref().is_some_and(|runtime| !runtime.ready.get())
    })
}

fn show(runtime: &Runtime, id: &str) {
    let changed = runtime.shown.borrow().as_deref() != Some(id);
    *runtime.shown.borrow_mut() = Some(id.to_owned());
    if changed {
        let content = serde_json::json!({"kind":"settings.section","id":id}).to_string();
        evaluate(runtime, EvalKind::Ignore, bridge_expression(&format!("(b.show({content}),true)")));
    }
}

fn hide(runtime: &Runtime) {
    runtime.page.borrow_mut().hide();
    if runtime.shown.borrow_mut().take().is_some() {
        evaluate(runtime, EvalKind::Ignore, bridge_expression("(b.clear(),true)"));
    }
}

/// The area the plugin surface `id` covers; shows it there while painted.
pub(crate) fn viewport(id: String) -> impl IntoElement {
    gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _cx| {
            drain_runtime();
            if MODAL.get() {
                return;
            }
            RUNTIME.with_borrow(|slot| {
                let Some(runtime) = slot.as_ref() else { return };
                show(runtime, &id);
                let visible = bounds.intersect(&hitbox.content_mask.bounds);
                if visible.is_empty() {
                    return;
                }
                let covers: Vec<(Bounds<Pixels>, f32)> = window
                    .occlusions_above(&hitbox)
                    .into_iter()
                    .chain(dsh_ui_prelude::hint::bubble_bounds())
                    .chain(window.tooltip_bounds())
                    .map(|cover| (cover, 0.0))
                    .collect();
                let mut page = runtime.page.borrow_mut();
                page.present(visible, window);
                page.cut_out(visible, &covers);
                PAINTED.set(true);
            });
        },
    )
    .size_full()
}

/// The shared window-sized overlay page. Web content stays visually above the
/// native shell, while WebKit's hit test admits only the rectangles the runtime
/// reported as interactive plugin content.
pub(crate) fn shared_overlay() -> impl IntoElement {
    gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _cx| {
            drain_runtime();
            RUNTIME.with_borrow(|slot| {
                // Mounting stays on the delayed plugin probe or on a concrete
                // plugin seat; this canvas must never put WebKit on frame one's
                // critical path.
                let Some(runtime) = slot.as_ref() else { return };
                // Settings owns the same document while one of its plugin sections
                // is on screen; the full overlay resumes when that surface hides.
                if runtime.shown.borrow().is_some() {
                    return;
                }
                let visible = bounds.intersect(&hitbox.content_mask.bounds);
                if visible.is_empty() {
                    return;
                }
                let covers: Vec<(Bounds<Pixels>, f32)> = window
                    .occlusions_above(&hitbox)
                    .into_iter()
                    .chain(dsh_ui_prelude::hint::bubble_bounds())
                    .chain(window.tooltip_bounds())
                    .map(|cover| (cover, 0.0))
                    .collect();
                let rects: Vec<(f64, f64, f64, f64)> = runtime
                    .hit_regions
                    .borrow()
                    .iter()
                    .map(|rect| (rect.x, rect.y, rect.width, rect.height))
                    .collect();
                let mut page = runtime.page.borrow_mut();
                page.present(visible, window);
                page.cut_out(visible, &covers);
                page.restrict_input(f64::from(f32::from(visible.size.height)), &rects);
                SHARED_PAINTED.set(true);
            });
        },
    )
    .size_full()
}

/// Third-party entries of slots GPUI does not host, as last read, and a
/// fresh read for the next report.
pub(crate) fn unhosted_report() -> serde_json::Value {
    drain_runtime();
    RUNTIME.with_borrow(|slot| {
        let Some(runtime) = slot.as_ref() else { return serde_json::Value::Array(Vec::new()) };
        evaluate(runtime, EvalKind::Unhosted, bridge_expression("b.unhosted()"));
        runtime.unhosted.borrow().clone()
    })
}

/// Every plugin surface view, sorted by id: its state, attached content,
/// whether a viewport placed it within the last 250 ms, its last visible
/// bounds and its measured content size. Diagnostic snapshots read this,
/// since frame captures exclude the views.
pub(crate) fn surfaces_report() -> serde_json::Value {
    let now = crate::platform::date_now();
    let mut entries: Vec<(String, serde_json::Value)> = SURFACES.with_borrow(|surfaces| {
        surfaces
            .iter()
            .map(|(id, entry)| {
                let value = match entry {
                    SurfaceEntry::Mounting => serde_json::json!({ "id": id, "state": "mounting" }),
                    SurfaceEntry::Ready(surface) => {
                        let bounds = surface.bounds.get().map(|bounds| {
                            [
                                f32::from(bounds.origin.x),
                                f32::from(bounds.origin.y),
                                f32::from(bounds.size.width),
                                f32::from(bounds.size.height),
                            ]
                        });
                        let (width, height) = surface.measured.get();
                        serde_json::json!({
                            "id": id,
                            "state": "ready",
                            "content": surface.attached.borrow().clone(),
                            "visible": now - surface.last_painted.get() < 250.0,
                            "bounds": bounds,
                            "measured": [width, height],
                        })
                    }
                    SurfaceEntry::Shared(surface) => {
                        let bounds = surface.bounds.get().map(|bounds| {
                            [
                                f32::from(bounds.origin.x),
                                f32::from(bounds.origin.y),
                                f32::from(bounds.size.width),
                                f32::from(bounds.size.height),
                            ]
                        });
                        let (width, height) = surface.measured.get();
                        serde_json::json!({
                            "id": id,
                            "state": "shared",
                            "content": surface.attached.borrow().clone(),
                            "visible": now - surface.last_painted.get() < 250.0,
                            "bounds": bounds,
                            "measured": [width, height],
                        })
                    }
                };
                (id.clone(), value)
            })
            .collect()
    });
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    serde_json::Value::Array(entries.into_iter().map(|(_, value)| value).collect())
}

/// Hides views no viewport painted this frame and polls the asynchronous bridge.
pub(crate) fn sweep() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        |_, (), _window, _cx| {
            drain_runtime();
            MODAL.set(false);
            let settings_painted = PAINTED.replace(false);
            let shared_painted = SHARED_PAINTED.replace(false);
            if !settings_painted && !shared_painted {
                RUNTIME.with_borrow(|slot| {
                    if let Some(runtime) = slot.as_ref() {
                        hide(runtime);
                    }
                });
            }
            let now = crate::platform::date_now();
            let expired: Vec<String> = SURFACES.with_borrow(|surfaces| {
                let mut expired = Vec::new();
                for (id, surface) in surfaces.iter() {
                    match surface {
                        SurfaceEntry::Ready(surface) => {
                            read_measurements(surface);
                            if !surface.painted.replace(false) {
                                surface.page.borrow_mut().hide();
                                if now - surface.last_painted.get() > 750.0 {
                                    expired.push(id.clone());
                                }
                            }
                        }
                        SurfaceEntry::Shared(surface) => {
                            if !surface.painted.replace(false) {
                                RUNTIME.with_borrow(|slot| {
                                    if let Some(runtime) = slot.as_ref() {
                                        hide_shared(runtime, surface);
                                    }
                                });
                                if now - surface.last_painted.get() > 750.0 {
                                    expired.push(id.clone());
                                }
                            }
                        }
                        SurfaceEntry::Mounting => {}
                    }
                }
                expired
            });
            if !expired.is_empty() {
                SURFACES.with_borrow_mut(|surfaces| {
                    for id in expired {
                        if let Some(SurfaceEntry::Shared(surface)) = surfaces.get(&id)
                            && surface.attached.borrow().is_some()
                        {
                            let escaped = serde_json::to_string(&surface.id).unwrap_or_else(|_| "\"surface\"".to_owned());
                            RUNTIME.with_borrow(|slot| {
                                if let Some(runtime) = slot.as_ref() {
                                    evaluate(runtime, EvalKind::Ignore, bridge_expression(&format!("(b.detach({escaped}),true)")));
                                }
                            });
                        }
                        surfaces.remove(&id);
                    }
                });
            }
        },
    )
    .absolute()
    .size_0()
}

/// Whether the selected surface has not been shown yet.
pub(crate) fn pending(id: Option<&str>) -> bool {
    drain_runtime();
    RUNTIME.with_borrow(|slot| {
        let Some(runtime) = slot.as_ref() else { return true };
        !runtime.ready.get() || id.is_some_and(|id| runtime.shown.borrow().as_deref() != Some(id))
    })
}

/// Third-party registrations of the slots GPUI hosts.
pub(crate) fn catalog() -> Vec<SlotEntry> {
    drain_runtime();
    RUNTIME.with_borrow(|slot| {
        let Some(runtime) = slot.as_ref() else { return Vec::new() };
        let now = crate::platform::date_now();
        if now - runtime.catalog.borrow().at > 250.0 {
            runtime.catalog.borrow_mut().at = now;
            evaluate(runtime, EvalKind::Catalog, bridge_expression("b.catalog()"));
        }
        runtime.catalog.borrow().value.clone()
    })
}

/// Whether some third-party plugin registered into `slot`.
pub(crate) fn has_slot(slot: &str) -> bool {
    if catalog().iter().any(|entry| entry.slot == slot) {
        return true;
    }
    crate::platform::plugin_index_native::slot_has_packages(slot)
}

/// Content size of surface `id` in CSS pixels, once attached.
fn measure_ready(surface: &Surface) -> Option<(f32, f32)> {
    let now = crate::platform::date_now();
    if now - surface.measure_at.get() > 250.0 && !surface.pending.borrow().values().any(|kind| matches!(kind, SurfaceEvalKind::Measure)) {
        surface.measure_at.set(now);
        evaluate_surface(surface, SurfaceEvalKind::Measure, bridge_expression("b.measureSelf()"));
    }
    let measure = surface.measure.borrow();
    measure.valid.then_some((measure.width, measure.height))
}

/// Composer layout surface `id` last measured, when it hosts a composer seat.
pub(crate) fn composer_style(id: &str) -> Option<ComposerStyle> {
    SURFACES.with_borrow(|surfaces| match surfaces.get(id) {
        Some(SurfaceEntry::Ready(surface)) => surface.measure.borrow().composer.clone(),
        Some(SurfaceEntry::Shared(surface)) => RUNTIME.with_borrow(|slot| {
            slot.as_ref().and_then(|runtime| shared_measure(runtime, &surface.id)).and_then(|measure| measure.composer)
        }),
        _ => None,
    })
}

pub(crate) fn measure(id: &str) -> Option<(f32, f32)> {
    drain_runtime();
    SURFACES.with_borrow(|surfaces| {
        match surfaces.get(id)? {
            SurfaceEntry::Ready(surface) => measure_ready(surface),
            SurfaceEntry::Shared(surface) => RUNTIME.with_borrow(|slot| {
                let runtime = slot.as_ref()?;
                measure_shared(runtime, surface)
            }),
            SurfaceEntry::Mounting => None,
        }
    })
}

fn measured_rects(id: &str) -> Vec<(f64, f64, f64, f64)> {
    drain_runtime();
    SURFACES.with_borrow(|surfaces| {
        match surfaces.get(id) {
            Some(SurfaceEntry::Ready(surface)) => surface.measure.borrow().rects.clone(),
            Some(SurfaceEntry::Shared(surface)) => RUNTIME.with_borrow(|slot| {
                slot.as_ref().and_then(|runtime| shared_measure(runtime, &surface.id)).map(|measure| measure.rects).unwrap_or_default()
            }),
            _ => Vec::new(),
        }
    })
}

/// Scope session-scoped plugin entries render in.
pub(crate) fn set_session(session: Option<&str>) {
    drain_runtime();
    if SESSION_VALUE.with_borrow(|value| value.as_deref() == session) {
        return;
    }
    SESSION_VALUE.with_borrow_mut(|slot| *slot = session.map(str::to_owned));
    let value = session.map_or("undefined".to_owned(), |session| serde_json::to_string(session).unwrap_or_else(|_| "undefined".to_owned()));
    let script = bridge_expression(&format!("(b.setSession({value}),true)"));
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            *runtime.session.borrow_mut() = session.map(str::to_owned);
            evaluate(runtime, EvalKind::Ignore, script.clone());
        }
    });
    SURFACES.with_borrow(|surfaces| {
        for surface in surfaces.values() {
            if let SurfaceEntry::Ready(surface) = surface {
                evaluate_surface(surface, SurfaceEvalKind::Ignore, script.clone());
            }
        }
    });
}

impl SharedSurface {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            attached: RefCell::default(),
            attach_inflight: Cell::new(false),
            seat: RefCell::default(),
            hidden: Cell::new(false),
            painted: Cell::new(false),
            measured: Cell::new((0.0, 0.0)),
            composer_seen: RefCell::default(),
            measure_at: Cell::new(f64::NEG_INFINITY),
            last_painted: Cell::new(f64::NEG_INFINITY),
            bounds: Cell::new(None),
        }
    }
}

fn session_expression() -> String {
    SESSION_VALUE.with_borrow(|session| {
        session.as_deref().map_or("undefined".to_owned(), |session| {
            serde_json::to_string(session).unwrap_or_else(|_| "undefined".to_owned())
        })
    })
}

fn shared_seat(bounds: Bounds<Pixels>, visible: bool) -> String {
    serde_json::json!({
        "x": f32::from(bounds.origin.x),
        "y": f32::from(bounds.origin.y),
        "width": f32::from(bounds.size.width),
        "height": f32::from(bounds.size.height),
        "visible": visible,
    })
    .to_string()
}

fn attach_shared(runtime: &Runtime, content: &str, seat: &str, surface: &SharedSurface) {
    let content_changed = surface.attached.borrow().as_deref() != Some(content);
    if content_changed && surface.attach_inflight.get() {
        return;
    }
    if !content_changed && surface.seat.borrow().as_deref() == Some(seat) {
        return;
    }
    let id = serde_json::to_string(&surface.id).unwrap_or_else(|_| "\"surface\"".to_owned());
    let session = session_expression();
    let script = bridge_expression(&format!("(b.setSession({session}),b.attachShared({id},{content},{seat}))"));
    evaluate(runtime, EvalKind::Attach { surface: surface.id.clone(), content: content.to_owned() }, script);
    if content_changed {
        surface.attach_inflight.set(true);
    }
    *surface.seat.borrow_mut() = Some(seat.to_owned());
    surface.hidden.set(!seat.contains("\"visible\":true"));
}

fn hide_shared(runtime: &Runtime, surface: &SharedSurface) {
    if surface.hidden.replace(true) {
        return;
    }
    let Some(seat) = surface.seat.borrow().clone() else { return };
    let Ok(mut seat) = serde_json::from_str::<serde_json::Value>(&seat) else { return };
    seat["visible"] = serde_json::Value::Bool(false);
    let Some(content) = surface.attached.borrow().clone() else { return };
    let id = serde_json::to_string(&surface.id).unwrap_or_else(|_| "\"surface\"".to_owned());
    let script = bridge_expression(&format!("(b.attachShared({id},{content},{seat}),true)"));
    evaluate(runtime, EvalKind::Ignore, script);
}

fn measure_shared(runtime: &Runtime, surface: &SharedSurface) -> Option<(f32, f32)> {
    let now = crate::platform::date_now();
    let measure_pending = runtime
        .pending
        .borrow()
        .values()
        .any(|kind| matches!(kind, EvalKind::Measure(id) if id == &surface.id));
    if now - surface.measure_at.get() > 250.0 && !measure_pending {
        surface.measure_at.set(now);
        let id = serde_json::to_string(&surface.id).unwrap_or_else(|_| "\"surface\"".to_owned());
        evaluate(runtime, EvalKind::Measure(surface.id.clone()), bridge_expression(&format!("b.measure({id})")));
    }
    let measures = runtime.measures.borrow();
    let measure = measures.get(&surface.id)?;
    measure.value.valid.then_some((measure.value.width, measure.value.height))
}

fn shared_measure(runtime: &Runtime, id: &str) -> Option<Measure> {
    runtime.measures.borrow().get(id).map(|cache| cache.value.clone())
}

fn take_shared_callbacks(runtime: &Runtime) {
    if runtime.pending.borrow().values().any(|kind| matches!(kind, EvalKind::Callbacks)) {
        return;
    }
    let needed = SURFACES.with_borrow(|surfaces| {
        surfaces.values().any(|entry| {
            matches!(entry, SurfaceEntry::Shared(surface)
                if HANDLERS.with_borrow(|handlers| handlers.contains_key(&surface.id))
                    && surface.attached.borrow().as_deref().is_some_and(|content| content.contains("\"$callback\"")))
        })
    });
    if needed {
        evaluate(runtime, EvalKind::Callbacks, bridge_expression("b.takeCallbacks?b.takeCallbacks():[]"));
    }
}

fn queue_surface(id: &str) -> bool {
    if !webkit_allowed() {
        return false;
    }
    let Some((host, cookie)) = host_parts() else { return false };
    let id_owned = id.to_owned();
    let id_for_page = id.to_owned();
    crate::platform::with_app(move |cx| {
        let (page, receiver) = make_page(host.clone(), cookie, cx);
        page.borrow_mut().load(&host_url(&host, SURFACE_PAGE));
        SURFACES.with_borrow_mut(|surfaces| {
            if matches!(surfaces.get(&id_for_page), Some(SurfaceEntry::Mounting)) {
                surfaces.insert(
                    id_for_page,
                    SurfaceEntry::Ready(Surface {
                        id: id_owned.clone(),
                        page,
                        receiver,
                        attached: RefCell::default(),
                        attach_inflight: Cell::new(false),
                        painted: Cell::new(false),
                        measured: Cell::new((0.0, 0.0)),
                        composer_seen: RefCell::default(),
                        measure: RefCell::default(),
                        measure_at: Cell::new(f64::NEG_INFINITY),
                        next_eval: Cell::new(1),
                        pending: RefCell::default(),
                        last_painted: Cell::new(f64::NEG_INFINITY),
                        bounds: Cell::new(None),
                    }),
                );
            }
        });
        let _ = id_owned;
    })
}

fn attach(id: &str, content: &str, surface: &Surface) {
    if surface.attach_inflight.replace(true) {
        return;
    }
    let session = SESSION_VALUE.with_borrow(|session| {
        session.as_deref().map_or("undefined".to_owned(), |session| {
            serde_json::to_string(session).unwrap_or_else(|_| "undefined".to_owned())
        })
    });
    let script = bridge_expression(&format!("(b.setSession({session}),b.attachSelf({content}))"));
    evaluate_surface(surface, SurfaceEvalKind::Attach { content: content.to_owned() }, script);
    let _ = id;
}

/// [`surface`] whose owner callbacks reach `handler`; `content` issues them as
/// `{ "$callback": name }` markers in its `owner`.
pub(crate) fn surface_with_callbacks(id: String, content: String, handler: CallbackHandler) -> impl IntoElement {
    HANDLERS.with_borrow_mut(|handlers| handlers.insert(id.clone(), handler));
    surface(id, content)
}

/// The area surface `id` covers, showing `content` (the JSON of a runtime
/// `SurfaceContent`) there while painted.
pub(crate) fn surface(id: String, content: String) -> impl IntoElement {
    MOUNT_WANTED.store(true, Ordering::Relaxed);
    if BOOTSTRAP_READY.load(Ordering::Relaxed) {
        ensure_mounted();
    }
    gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _cx| {
            drain_runtime();
            if MODAL.get() {
                return;
            }
            RUNTIME.with_borrow(|slot| {
                let Some(runtime) = slot.as_ref() else { return };
                // Settings owns the shared runtime document while a plugin section
                // fills its surface; slot surfaces resume when it hides.
                if runtime.shown.borrow().is_some() {
                    return;
                }
                SURFACES.with_borrow_mut(|surfaces| {
                    if !surfaces.contains_key(&id) {
                        surfaces.insert(id.clone(), SurfaceEntry::Shared(SharedSurface::new(&id)));
                    }
                    let Some(SurfaceEntry::Shared(surface)) = surfaces.get(&id) else { return };
                    let visible_bounds = bounds.intersect(&hitbox.content_mask.bounds);
                    let visible = !visible_bounds.is_empty();
                    let seat_bounds = if visible { visible_bounds } else { bounds };
                    let seat = shared_seat(seat_bounds, visible);
                    let attached = surface.attached.borrow().as_deref() == Some(content.as_str());
                    if !attached || surface.seat.borrow().as_deref() != Some(seat.as_str()) {
                        attach_shared(runtime, &content, &seat, surface);
                        window.request_animation_frame();
                    }
                    if let Some(size) = measure_shared(runtime, surface)
                        && surface.measured.replace(size) != size
                    {
                        window.request_animation_frame();
                    }
                    let composer = shared_measure(runtime, &surface.id).and_then(|measure| measure.composer);
                    if composer.is_some() && surface.composer_seen.replace(composer.clone()) != composer {
                        window.request_animation_frame();
                    }
                    surface.painted.set(true);
                    surface.last_painted.set(crate::platform::date_now());
                    surface.bounds.set(visible.then_some(visible_bounds));
                });
            });
        },
    )
    .size_full()
}

/// Rectangles outside `rects`, in window coordinates, for a frame at
/// `bounds`. The web view cuts these away, leaving only painted content.
fn inverse_covers(bounds: Bounds<Pixels>, rects: &[(f64, f64, f64, f64)]) -> Vec<(Bounds<Pixels>, f32)> {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    if width <= 0.0 || height <= 0.0 {
        return Vec::new();
    }
    let mut xs = vec![0.0_f32, width];
    for (_, _, w, _) in rects {
        // x edges are inserted below per rect.
        let _ = w;
    }
    for (x, _, w, _) in rects {
        xs.push((*x as f32).clamp(0.0, width));
        xs.push((*x as f32 + *w as f32).clamp(0.0, width));
    }
    xs.sort_by(f32::total_cmp);
    xs.dedup();
    let mut holes = Vec::new();
    for pair in xs.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        if right - left < 0.5 {
            continue;
        }
        let middle = (left + right) / 2.0;
        let mut spans: Vec<(f32, f32)> = rects
            .iter()
            .filter(|(x, _, w, _)| middle >= *x as f32 && middle <= *x as f32 + *w as f32)
            .map(|(_, y, _, h)| ((*y as f32).clamp(0.0, height), (*y as f32 + *h as f32).clamp(0.0, height)))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut cursor = 0.0;
        for (top, bottom) in spans {
            if top > cursor {
                holes.push((local_rect(bounds, left, cursor, right - left, top - cursor), 0.0));
            }
            cursor = cursor.max(bottom);
        }
        if cursor < height {
            holes.push((local_rect(bounds, left, cursor, right - left, height - cursor), 0.0));
        }
    }
    holes
}

fn local_rect(bounds: Bounds<Pixels>, x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(
        bounds.origin + gpui::point(px(x), px(y)),
        gpui::size(px(width), px(height)),
    )
}

/// A window-sized surface for overlay slots: only the rectangles its content
/// paints are visible and take input.
pub(crate) fn overlay(id: &'static str, slot: &'static str) -> impl IntoElement {
    let content = serde_json::json!({ "kind": "slot", "slot": slot }).to_string();
    div().absolute().inset_0().child(surface(id.to_owned(), content))
}
