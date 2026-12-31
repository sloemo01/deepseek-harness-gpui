//! Plugin surfaces: the plugin client runtime runs in one page over the window,
//! a WKWebView locked to the owning Host or, in the browser version, an iframe
//! of the same Host (`plugin_frame_web.rs`). It draws each plugin's content in
//! the rectangle GPUI reserves for it. All bridge calls are asynchronous
//! JavaScript evaluations; render code reads only their cached replies.
//! While the runtime lives, a 250 ms pump drains replies and polls
//! measurements, and repaints only when a cached reply changed, so an idle
//! window with plugin surfaces draws no frames. Owner callbacks a surface
//! issues as `{ "$callback": name }` markers come back through the same pump
//! and reach the handler the surface was drawn with.
//!
//! Nothing holds the runtime: a surface or a Settings page asks for it, and
//! once no plugin surface has been on screen for a grace period the runtime is
//! released, so WebKit can stop its content process. The next demand mounts a
//! fresh runtime.
//!
//! An empty seat and an empty overlay are not on screen. A released runtime's
//! seats stay known, and those that were empty do not mount it again by being
//! drawn; activity in the open conversation does, since a plugin may answer it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(not(target_arch = "wasm32"))]
use dsh_client_ui_sidebar_browser::units::u169b::webkit::{Event, WebKit as PageView, holes};
#[cfg(target_arch = "wasm32")]
use super::plugin_frame_web::{Event, PageFrame as PageView, holes};
use gpui::{Bounds, IntoElement, ParentElement, Pixels, Styled, div, px};

use crate::app::plugin_bridge::{
    CallbackHandler, ComposerStyle, PluginSection, PluginsOpener, PluginsTarget, SettingsOpener, SidebarCall, SidebarCaller, SlotEntry,
    issued_callbacks,
};

mod code_blocks;
#[cfg(target_os = "macos")]
mod fonts;
mod full_page;
#[cfg(target_os = "macos")]
mod guests;
mod known_sections;
#[cfg(not(target_arch = "wasm32"))]
mod page_host;
pub(crate) use full_page::{
    Failure, Notice, OpenChat, PLUGIN_CHOICES, answers_approvals, choices_with, corner, plugin_page, set_in_use, take_notice, take_open_chat, warn_about_files, warned_about_files,
};
pub(crate) use code_blocks::{
    ToolCallRow, code_block, code_block_heights, may_draw_tool, may_draw_tool_calls, reply_code_blocks, takes_code_blocks, takes_tool_call,
    tool_call, tool_calls,
};

const RUNTIME_PAGE: &str = "/gpui/plugin-runtime.html";
/// The runtime page booting the genuine Web client visibly over the window.
const FULL_CLIENT_PAGE: &str = "/gpui/plugin-runtime.html?client=full";
/// Adapts the page before its own scripts run; see [`page_start`].
const PAGE_START: &str = include_str!("plugin_page.js");
/// Gives styles written for Chromium the names WebKit knows.
const PAGE_STYLES: &str = include_str!("plugin_styles.js");
/// Gives a clicked control the keyboard, and the window an unused Escape.
const PAGE_KEYS: &str = include_str!("plugin_keys.js");
/// The keys of `using`. Without them an object that can be ended in two ways
/// keeps one: both have the key `undefined`.
const PAGE_SYMBOLS: &str = "for (const name of ['dispose', 'asyncDispose']) {
  if (!(name in Symbol)) Object.defineProperty(Symbol, name, { value: Symbol(`Symbol.${name}`) })
}";
const PAGE_OVERLAY_SEATS: &str = include_str!("plugin_overlay_seats.js");
/// Sends what plugins ask of `ctx.sidebarRight` to the window. Takes the state [`set_side_panel`] tells.
const PAGE_SIDE_PANEL: &str = include_str!("plugin_side_panel.js");
/// Completes the page's own ui-primitives for the newer packages that load there.
const PAGE_PARTS: &str = include_str!("plugin_page_parts.js");
/// Glyphs those packages draw and the page's ui-primitives lacks.
const PAGE_GLYPHS: [&str; 17] = [
    "terminal-outline",
    "agents-outline",
    "wifi-outline",
    "wifi-off-outline",
    "hub-outline",
    "cursor-outline",
    "drag-dots-fill",
    "keyboard-outline",
    "screenshot-outline",
    "speaker-outline",
    "window-outline",
    "arrow-big-up-outline",
    "cube-outline",
    "disable-outline",
    "enable-fill",
    "git-branch-outline",
    "package-add-outline",
];
const PAGE_WHEEL: &str = include_str!("plugin_wheel.js");
const PAGE_ATTENTION: &str = include_str!("plugin_attention.js");
/// The Browser tab's pages in the original's page. In a browser they are frames.
#[cfg(target_os = "macos")]
const PAGE_GUESTS: &str = include_str!("plugin_guests.js");
/// `Notification` for plugins. A browser has its own.
#[cfg(target_os = "macos")]
const PAGE_NOTICES: &str = include_str!("plugin_notices.js");
/// `queryLocalFonts` for plugins. A browser asks the person itself.
#[cfg(target_os = "macos")]
const PAGE_FONTS: &str = include_str!("plugin_fonts.js");
const PAGE_CODE_BLOCKS: &str = include_str!("plugin_code_blocks.js");
const PAGE_TOOL_VIEWS: &str = include_str!("plugin_tool_views.js");
/// Fits the full Web client into the window.
const PAGE_FULL: &str = include_str!("plugin_full_page.js");
const PAGE_USABLE: &str = include_str!("plugin_page_usable.js");

/// The runtime was mounted as the full Web client.
static FULL_CLIENT: AtomicBool = AtomicBool::new(false);
/// The full Web client can be used; the native shell stops drawing under it.
static FULL_CLIENT_READY: AtomicBool = AtomicBool::new(false);

/// [`PAGE_START`] for the slim page, or the `full` one, with the Session the
/// window shows. Only the Mac window stands in for the original's desktop shell.
fn page_start(session: &str, full: bool) -> String {
    format!("({PAGE_START})({session},{full},{})", cfg!(not(target_arch = "wasm32")))
}

/// The script that runs before the page's own ones and hands it [`PAGE_GLYPHS`].
fn page_parts() -> String {
    let icons: Vec<serde_json::Value> = PAGE_GLYPHS
        .iter()
        .filter_map(|glyph| dsh_ui_prelude::icons::artwork(glyph))
        .map(|art| {
            let (width, height) = art.aspect.unwrap_or((1, 1));
            serde_json::json!({
                "glyph": art.glyph, "size": art.size, "width": width, "height": height,
                "regular": art.regular, "medium": art.medium,
            })
        })
        .collect();
    format!("({PAGE_PARTS})({});", serde_json::Value::Array(icons))
}

#[cfg(test)]
mod seat_tests {
    use super::{hidden_seat, shared_seat};
    use gpui::{Bounds, point, px, size};

    #[test]
    fn a_hidden_seat_differs_from_the_one_drawn_there_again() {
        let place = Bounds::new(point(px(1.0), px(2.5)), size(px(30.0), px(40.0)));
        let hidden = hidden_seat(&shared_seat(place, true)).unwrap();
        assert_eq!(hidden, shared_seat(place, false));
        assert_ne!(hidden, shared_seat(place, true));
    }
}

#[cfg(test)]
mod page_parts_tests {
    use super::{PAGE_GLYPHS, page_parts};

    #[test]
    fn the_page_gets_every_glyph_it_lacks() {
        let script = page_parts();
        for glyph in PAGE_GLYPHS {
            assert!(script.contains(&format!("\"glyph\":\"{glyph}\"")), "{glyph} has no artwork");
        }
    }
}

/// The genuine Web client owns the window: it can be used, and takes all input.
pub(crate) fn full_client_active() -> bool {
    FULL_CLIENT_READY.load(Ordering::Relaxed)
}

/// The genuine Web client owns the window, or takes it once it can be used. Not
/// while it waits behind the native window.
pub(crate) fn full_client_coming() -> bool {
    #[cfg(test)]
    if PRETEND_FULL_CLIENT.get() {
        return true;
    }
    FULL_CLIENT.load(Ordering::Relaxed) && !original_waits()
}

#[cfg(test)]
thread_local! {
    pub(crate) static PRETEND_FULL_CLIENT: Cell<bool> = const { Cell::new(false) };
}

/// Grace after the last plugin surface on screen before the runtime is
/// released, in milliseconds.
const IDLE_CLOSE_MS: f64 = 30_000.0;
/// Interval of the idle gate's tick.
const IDLE_TICK: std::time::Duration = std::time::Duration::from_millis(1_000);

/// A tick of the runtime's idle gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IdleStep {
    /// The runtime stays; a surface may still be on screen.
    Keep,
    /// Nothing showed for the grace: release the runtime.
    Release,
}

/// Visibility/grace gate for the mounted runtime: it may be released only
/// after `grace` with no plugin surface on screen, and never while one is.
#[derive(Clone, Copy, Debug)]
struct IdleGate {
    /// Last tick that observed a plugin surface, or the mount time.
    last_seen: f64,
    /// Grace in milliseconds; `None` keeps the runtime mounted.
    grace: Option<f64>,
}

impl IdleGate {
    fn mounted(now: f64, grace: Option<f64>) -> Self {
        Self { last_seen: now, grace }
    }

    /// Fold one observation: whether a plugin surface was on screen `now`.
    fn observe(&mut self, now: f64, on_screen: bool) -> IdleStep {
        if on_screen {
            self.last_seen = now;
            return IdleStep::Keep;
        }
        match self.grace {
            Some(grace) if now - self.last_seen >= grace => IdleStep::Release,
            _ => IdleStep::Keep,
        }
    }
}

/// `DSH_PLUGIN_IDLE_CLOSE_MS`: milliseconds without a plugin surface on screen
/// before the runtime is released, or `off`, `never` or `0` to keep it mounted.
/// Unset, unreadable or negative values take [`IDLE_CLOSE_MS`].
fn idle_close_ms(raw: Option<&str>) -> Option<f64> {
    let Some(raw) = raw.map(str::trim) else { return Some(IDLE_CLOSE_MS) };
    if raw == "0" || raw.eq_ignore_ascii_case("off") || raw.eq_ignore_ascii_case("never") {
        return None;
    }
    match raw.parse::<f64>() {
        Ok(value) if value.is_finite() && value > 0.0 => Some(value),
        _ => Some(IDLE_CLOSE_MS),
    }
}

#[cfg(test)]
mod page_loader_tests {
    use super::{PAGE_CODE_BLOCKS, PAGE_PARTS, PAGE_SIDE_PANEL, PAGE_START, PAGE_TOOL_VIEWS, PAGE_WHEEL};

    /// Run `test`, which finds the page script `source` as `name`.
    fn run(name: &str, source: &str, test: &str) {
        let source = serde_json::to_string(source).unwrap();
        let script = format!("const {name} = {source}\n{test}");
        let output = std::process::Command::new("node").args(["-e", &script]).output().expect("node runs the page script");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }

    #[test]
    fn the_page_adapts_the_packages_it_loads() {
        run("PAGE_START", PAGE_START, include_str!("plugin_page_test.js"));
    }

    #[test]
    fn the_page_gets_the_parts_it_lacks() {
        run("PAGE_PARTS", PAGE_PARTS, include_str!("plugin_page_parts_test.js"));
    }

    #[test]
    fn the_mac_window_gives_the_page_the_values_of_the_desktop_shell() {
        for full in [false, true] {
            run("START", &super::page_start("undefined", full), r#"
                const page = require('node:vm').createContext({ AbortSignal, File, HTMLElement: class {}, addEventListener () {} })
                require('node:vm').runInContext(`globalThis.window = globalThis; ${START}`, page)
                require('node:assert/strict').equal(typeof page.__DSH_DIRECTORY_PICKER__?.pick, 'function')
                require('node:assert/strict').equal(typeof page.__DSH_HOST_PATHS__?.pathFor, 'function')
                require('node:assert/strict').equal(page.__dshPluginDesktop?.protocolVersion, 1)
                require('node:assert/strict').equal('dshDesktop' in page, false)
            "#);
        }
    }

    #[test]
    fn a_page_on_a_phone_keeps_a_place_free_for_the_windows_button() {
        run("PAGE_FULL", super::PAGE_FULL, include_str!("plugin_full_page_corner_test.js"));
    }

    #[test]
    fn a_plugins_button_opens_and_closes_the_windows_right_sidebar() {
        run("PAGE_SIDE_PANEL", PAGE_SIDE_PANEL, include_str!("plugin_side_panel_test.js"));
    }

    #[test]
    fn a_plugin_names_the_tab_it_means() {
        use super::{BridgePush, SidebarCall};
        let call = |text: &str| match serde_json::from_str(text) {
            Ok(BridgePush::Sidebar { call }) => call,
            _ => panic!("{text} asks for nothing"),
        };
        assert_eq!(
            call(r#"{"kind":"sidebar","call":{"do":"open","kind":"board","providerId":"dsh-a/board","options":{}}}"#),
            SidebarCall::Open { kind: "board".into(), provider_id: Some("dsh-a/board".into()), options: serde_json::json!({}) }
        );
        assert!(matches!(
            call(r#"{"kind":"sidebar","call":{"do":"open","kind":"files","options":{}}}"#),
            SidebarCall::Open { provider_id: None, .. }
        ));
        assert!(matches!(
            call(r#"{"kind":"sidebar","call":{"do":"openResource","address":"dsh-resource://file/session/a/b","kind":"text","options":{}}}"#),
            SidebarCall::OpenResource { provider_id: None, .. }
        ));
        assert_eq!(call(r#"{"kind":"sidebar","call":{"do":"close","id":"gpui:a"}}"#), SidebarCall::Close { id: "gpui:a".into() });
        assert_eq!(call(r#"{"kind":"sidebar","call":{"do":"focus","id":"gpui:a"}}"#), SidebarCall::Focus { id: "gpui:a".into(), reveal: false });
        assert_eq!(call(r#"{"kind":"sidebar","call":{"do":"expand","expanded":false}}"#), SidebarCall::Expand { expanded: false });
        assert_eq!(call(r#"{"kind":"sidebar","call":{"do":"page","id":"im"}}"#), SidebarCall::Page { id: Some("im".into()) });
        assert_eq!(call(r#"{"kind":"sidebar","call":{"do":"page","id":null}}"#), SidebarCall::Page { id: None });
        assert_eq!(call(r#"{"kind":"sidebar","call":{"do":"toggleSidebar"}}"#), SidebarCall::ToggleSidebar);
    }

    #[test]
    fn the_page_draws_the_places_nobody_else_declares() {
        run("PAGE_TOOL_VIEWS", PAGE_TOOL_VIEWS, include_str!("plugin_tool_views_test.js"));
    }

    #[test]
    fn a_folder_of_a_header_button_reaches_the_window() {
        let folder = r#"{"kind":"addWorkspace","path":"/tmp/x"}"#;
        assert!(matches!(serde_json::from_str(folder), Ok(super::BridgePush::AddWorkspace { path }) if path == "/tmp/x"));
    }

    #[test]
    fn the_browser_tab_of_the_original_gets_a_view_of_the_window() {
        run("PAGE_GUESTS", include_str!("plugin_guests.js"), include_str!("plugin_guests_test.js"));
        let place = r#"{"kind":"guestPlace","lease":"a","at":[1,2,30,40.5],"covers":[[1,2,3,4,5]],"passive":false}"#;
        assert!(matches!(serde_json::from_str(place), Ok(super::BridgePush::GuestPlace { at: Some((1.0, 2.0, 30.0, 40.5)), .. })));
        let hidden = r#"{"kind":"guestPlace","lease":"a","at":null,"covers":[],"passive":false}"#;
        assert!(matches!(serde_json::from_str(hidden), Ok(super::BridgePush::GuestPlace { at: None, .. })));
    }

    #[test]
    fn a_narrow_browser_gets_the_layout_for_phones() {
        run("PAGE_FULL", super::PAGE_FULL, include_str!("plugin_full_page_test.js"));
    }

    #[test]
    fn a_plugin_knows_whether_the_person_looks_at_the_window() {
        run("PAGE_ATTENTION", super::PAGE_ATTENTION, include_str!("plugin_attention_test.js"));
    }

    #[test]
    fn a_plugin_shows_a_notice_and_hears_of_the_click() {
        run("PAGE_NOTICES", include_str!("plugin_notices.js"), include_str!("plugin_notices_test.js"));
        let notice = r#"{"kind":"notice","id":1,"title":"Done","body":"","tag":"chat","silent":false}"#;
        assert!(matches!(serde_json::from_str(notice), Ok(super::BridgePush::Notice { id: 1, silent: false, .. })));
        assert!(matches!(serde_json::from_str(r#"{"kind":"noticeClosed","id":1}"#), Ok(super::BridgePush::NoticeClosed { id: 1 })));
        assert!(matches!(serde_json::from_str(r#"{"kind":"noticesUsed"}"#), Ok(super::BridgePush::NoticesUsed)));
    }

    #[test]
    fn an_object_that_ends_in_two_ways_keeps_both() {
        run("PAGE_SYMBOLS", super::PAGE_SYMBOLS, r#"
            const assert = require('node:assert/strict')
            const start = Symbol => new Function('Symbol', PAGE_SYMBOLS)(Symbol)
            const older = (text) => Symbol(text)
            const ends = () => Reflect.ownKeys({ [older.dispose] () {}, [older.asyncDispose] () {} }).length
            assert.equal(ends(), 1)
            start(older)
            assert.equal(ends(), 2)
            const known = { dispose: 'own', asyncDispose: 'own' }
            start(known)
            assert.deepEqual(known, { dispose: 'own', asyncDispose: 'own' })
        "#);
    }

    #[test]
    fn a_plugin_gets_the_mac_s_fonts() {
        run("PAGE_FONTS", include_str!("plugin_fonts.js"), include_str!("plugin_fonts_test.js"));
        assert!(matches!(serde_json::from_str(r#"{"kind":"localFonts"}"#), Ok(super::BridgePush::LocalFonts)));
    }

    #[test]
    fn a_style_written_for_chromium_reaches_webkit() {
        run("PAGE_STYLES", super::PAGE_STYLES, include_str!("plugin_styles_test.js"));
    }

    #[test]
    fn a_clicked_control_and_an_unused_escape_do_what_they_do_in_chromium() {
        run("PAGE_KEYS", super::PAGE_KEYS, include_str!("plugin_keys_test.js"));
        let held = |text: &str| match serde_json::from_str(text) {
            Ok(super::BridgePush::Escape { held }) => held,
            _ => panic!("{text} is no key"),
        };
        assert!(held(r#"{"kind":"escape","held":true}"#));
        assert!(!held(r#"{"kind":"escape","held":false}"#));
    }

    #[test]
    fn a_box_keeps_the_wheel_only_where_the_plugin_uses_it() {
        run("PAGE_WHEEL", PAGE_WHEEL, include_str!("plugin_wheel_test.js"));
    }

    #[test]
    fn a_block_takes_the_pointer_only_where_the_window_shows_it() {
        run("PAGE_CODE_BLOCKS", PAGE_CODE_BLOCKS, include_str!("plugin_code_blocks_test.js"));
    }

    #[test]
    fn a_browser_shares_the_pointer_the_wheel_and_the_keyboard_with_the_page() {
        run("FRAME_START", include_str!("plugin_frame.js"), include_str!("plugin_frame_test.js"));
    }

    #[test]
    fn a_plugin_names_the_part_of_the_plugins_page_it_opens() {
        use super::{BridgePush, PluginsTarget};
        let target = |text: &str| match serde_json::from_str(text) {
            Ok(BridgePush::OpenPlugins { target }) => target,
            _ => panic!("{text} opens nothing"),
        };
        assert_eq!(target(r#"{"kind":"openPlugins","target":{"view":"list"}}"#), PluginsTarget::List);
        assert_eq!(
            target(r#"{"kind":"openPlugins","target":{"view":"bundle","id":"dsh-a"}}"#),
            PluginsTarget::Bundle("dsh-a".into())
        );
        assert_eq!(
            target(r#"{"kind":"openPlugins","target":{"view":"item","id":"ui-cua"}}"#),
            PluginsTarget::Item("ui-cua".into())
        );
        assert!(matches!(
            serde_json::from_str(r#"{"kind":"openSettings","section":"models"}"#),
            Ok(BridgePush::OpenSettings { section }) if section == "models"
        ));
    }
}

#[cfg(test)]
mod idle_tests {
    use super::{
        EMPTY_SEATS, IDLE_CLOSE_MS, IdleGate, IdleStep, MOUNT_WANTED, OverlayPaint, PAINTED, RELEASED,
        SHARED_PAINTED, SURFACE_ON_SCREEN, SURFACES, SharedSurface, catalog_of, finish_frame, idle_close_ms,
        measure, release_runtime, surface, surface_on_screen,
    };
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;

    /// What asks for the page is one flag for the whole program.
    static ASKING: Mutex<()> = Mutex::new(());

    #[test]
    fn a_view_loads_the_page_for_a_plugin_that_draws_only_there() {
        use crate::platform::plugin_index::pretend;
        const VIEW: &str = "plugins.bundle.config";
        let _alone = ASKING.lock().unwrap_or_else(|held| held.into_inner());
        let asks = |slots: &[&str]| {
            MOUNT_WANTED.store(false, Ordering::Relaxed);
            assert!(catalog_of(slots).is_empty());
            MOUNT_WANTED.swap(false, Ordering::Relaxed)
        };
        assert!(!asks(&[VIEW]), "nobody draws there");
        pretend(&[VIEW]);
        assert!(asks(&["plugins.item", VIEW]), "the page is loaded for one of the places");
        assert!(!asks(&["plugins.item"]), "not for others");
        RELEASED.set(true);
        assert!(!asks(&[VIEW]), "a page that had nothing to show stays away");
        RELEASED.set(false);
        pretend(&[]);
    }

    #[test]
    fn a_quiet_runtime_is_released_only_after_the_grace() {
        let mut gate = IdleGate::mounted(0.0, Some(30_000.0));
        assert_eq!(gate.observe(29_999.0, false), IdleStep::Keep);
        assert_eq!(gate.observe(30_000.0, false), IdleStep::Release);
    }

    #[test]
    fn a_visible_surface_holds_the_runtime_and_restarts_the_grace() {
        let mut gate = IdleGate::mounted(0.0, Some(30_000.0));
        assert_eq!(gate.observe(10_000.0, true), IdleStep::Keep);
        assert_eq!(gate.observe(35_000.0, false), IdleStep::Keep);
        assert_eq!(gate.observe(40_000.0, false), IdleStep::Release);
    }

    #[test]
    fn a_surface_never_leaves_the_runtime_idle() {
        let mut gate = IdleGate::mounted(0.0, Some(30_000.0));
        for tick in 0..3_600 {
            assert_eq!(gate.observe(f64::from(tick) * 1_000.0, true), IdleStep::Keep);
        }
        // Leaving the screen starts a fresh grace from the last sighting.
        assert_eq!(gate.observe(3_628_999.0, false), IdleStep::Keep);
        assert_eq!(gate.observe(3_629_000.0, false), IdleStep::Release);
    }

    #[test]
    fn the_knob_sets_the_grace_and_can_hold_the_runtime() {
        assert_eq!(idle_close_ms(None), Some(IDLE_CLOSE_MS));
        assert_eq!(idle_close_ms(Some("1500")), Some(1500.0));
        assert_eq!(idle_close_ms(Some(" 250 ")), Some(250.0));
        assert_eq!(idle_close_ms(Some("0")), None);
        assert_eq!(idle_close_ms(Some("off")), None);
        assert_eq!(idle_close_ms(Some("never")), None);
        assert_eq!(idle_close_ms(Some("-5")), Some(IDLE_CLOSE_MS));
        assert_eq!(idle_close_ms(Some("soon")), Some(IDLE_CLOSE_MS));
        let mut held = IdleGate::mounted(0.0, idle_close_ms(Some("off")));
        assert_eq!(held.observe(86_400_000.0, false), IdleStep::Keep);
        let mut short = IdleGate::mounted(0.0, idle_close_ms(Some("1500")));
        assert_eq!(short.observe(1_500.0, false), IdleStep::Release);
    }

    #[test]
    fn a_frame_counts_only_the_surfaces_it_painted() {
        SURFACE_ON_SCREEN.set(false);
        PAINTED.set(false);
        SHARED_PAINTED.set(false);
        finish_frame(false);
        assert!(!surface_on_screen());
        // A deferred surface, the Settings page, paints after `sweep`.
        PAINTED.set(true);
        finish_frame(false);
        assert!(surface_on_screen());
        PAINTED.set(false);
        finish_frame(false);
        assert!(!surface_on_screen());
        finish_frame(true);
        assert!(surface_on_screen());
        // The shared overlay is drawn in every frame, whatever it shows.
        finish_frame(false);
        SHARED_PAINTED.set(true);
        assert!(!surface_on_screen());
        SHARED_PAINTED.set(false);
    }

    #[test]
    fn an_overlay_counts_until_a_recent_answer_says_it_is_empty() {
        assert!(OverlayPaint::Unknown.on_screen(0.0) && OverlayPaint::Unknown.due(0.0));
        assert!(OverlayPaint::Shows(0.0).on_screen(60_000.0), "a page that stopped answering stays");
        assert!(!OverlayPaint::Shows(0.0).due(4_999.0) && OverlayPaint::Shows(0.0).due(5_000.0));
        assert!(!OverlayPaint::Empty(0.0).on_screen(1_000.0) && OverlayPaint::Empty(0.0).due(1_000.0));
        assert!(OverlayPaint::Empty(0.0).on_screen(5_000.0), "an old answer does not release the page");
    }

    #[test]
    fn a_released_runtime_keeps_its_empty_seats_without_drawing_them_back() {
        let _alone = ASKING.lock().unwrap_or_else(|held| held.into_inner());
        let seat = SharedSurface::new("dock");
        *seat.attached.borrow_mut() = Some("{}".to_owned());
        seat.painted.set(true);
        SURFACES.with_borrow_mut(|surfaces| surfaces.insert("dock".to_owned(), seat));
        assert!(!surface_on_screen(), "an empty seat is not on screen");
        assert_eq!(measure("dock"), None);
        release_runtime("idle");
        RELEASED.set(true);
        assert_eq!(measure("dock"), Some((0.0, 0.0)), "its place does not jump");
        MOUNT_WANTED.store(false, Ordering::Relaxed);
        let _ = surface("dock".to_owned(), "{}".to_owned());
        assert!(!MOUNT_WANTED.load(Ordering::Relaxed), "drawing it changes nothing");
        let _ = surface("dock".to_owned(), "{\"draft\":1}".to_owned());
        assert!(MOUNT_WANTED.swap(false, Ordering::Relaxed), "new content asks for the page");
        let _ = surface("panel".to_owned(), "{}".to_owned());
        assert!(MOUNT_WANTED.swap(false, Ordering::Relaxed), "so does a seat it did not have");
        RELEASED.set(false);
        EMPTY_SEATS.with_borrow_mut(HashMap::clear);
    }
}

const NATIVE_SECTIONS: [&str; 5] = ["general", "models", "agent-presets", "remote-connection", "plugins"];

type Page = Rc<RefCell<PageView>>;

struct Runtime {
    page: Page,
    started: f64,
    receiver: async_channel::Receiver<Event>,
    shown: RefCell<Option<String>>,
    /// When the page changed from its seats to a settings section.
    shown_since: Cell<f64>,
    /// Where the page has put that section.
    section_seat: Cell<Option<Bounds<Pixels>>>,
    /// The page's own dimming beside an open drawer.
    dimmed: RefCell<String>,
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
    /// The page has said for the first time what takes input. Only from then on
    /// does it keep its own background from being painted over the window.
    clear: Cell<bool>,
    overlay: Cell<OverlayPaint>,
    idle: IdleGate,
    /// The full Web client's way to being usable; none once decided.
    trial: Cell<Option<full_page::Trial>>,
    /// Its latest answer to [`PAGE_USABLE`].
    usable: RefCell<Option<String>>,
    /// It is usable and waits for the person to ask for it.
    offered: Cell<bool>,
    /// Its shell has mounted, whether or not anything shows.
    client_mounted: Cell<bool>,
}

/// What the page last said about content outside the seats.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum OverlayPaint {
    /// No answer yet.
    #[default]
    Unknown,
    Shows(f64),
    Empty(f64),
}

impl OverlayPaint {
    /// How long an answer stands before the page is asked again.
    const FRESH: f64 = 5_000.0;

    /// Whether the overlay has to count as on screen at `now`: it does until a
    /// recent answer says it is empty.
    fn on_screen(self, now: f64) -> bool {
        !matches!(self, Self::Empty(at) if now - at < Self::FRESH)
    }

    /// An empty page is asked every tick, so it is never released on an answer
    /// older than one; a page that shows something is asked less often.
    fn due(self, now: f64) -> bool {
        !matches!(self, Self::Shows(at) if now - at < Self::FRESH)
    }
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
    Theme,
    Measure(String),
    Attach { surface: String, content: String },
    Callbacks,
    /// Whether the page shows anything outside the seats.
    Paints,
    /// What a person could use on the full Web client.
    Usable,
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
    /// Whether the last paint gave content room; an empty seat is drawn 1px high.
    roomy: Cell<bool>,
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
    /// Counts mounts. A mount's timers stop once the count has moved on, so a
    /// runtime replaced within one tick does not keep its predecessor's.
    static MOUNTS: Cell<u64> = const { Cell::new(0) };
    static IDLE_PROBE_SCHEDULED: Cell<bool> = const { Cell::new(false) };
    static PAINTED: Cell<bool> = const { Cell::new(false) };
    static SHARED_PAINTED: Cell<bool> = const { Cell::new(false) };
    /// A plugin of the page shows notices: it has to go on while nothing of it
    /// is on screen.
    static NOTICES_USED: Cell<bool> = const { Cell::new(false) };
    static MODAL: Cell<bool> = const { Cell::new(false) };
    /// Whether what is under the pointer in a plugin's box uses the wheel,
    /// across and down. The box keeps it until the page has said so.
    static WHEEL_USED: Cell<(bool, bool)> = const { Cell::new((true, true)) };
    static SURFACES: RefCell<HashMap<String, SharedSurface>> = RefCell::default();
    static SESSION_VALUE: RefCell<Option<String>> = const { RefCell::new(None) };
    static HANDLERS: RefCell<HashMap<String, CallbackHandler>> = RefCell::default();
    static CALLS: RefCell<Vec<CallbackCall>> = const { RefCell::new(Vec::new()) };
    /// Opens a file a plugin's view names.
    static OPEN_FILE: RefCell<Option<FileOpener>> = const { RefCell::new(None) };
    static OPEN_PLUGINS: RefCell<Option<PluginsOpener>> = const { RefCell::new(None) };
    static OPEN_SETTINGS: RefCell<Option<SettingsOpener>> = const { RefCell::new(None) };
    static ADD_WORKSPACE: RefCell<Option<WorkspaceAdder>> = const { RefCell::new(None) };
    static SIDEBAR_CALLER: RefCell<Option<SidebarCaller>> = const { RefCell::new(None) };
    /// The right sidebar as the page was last told; empty before that.
    static SIDE_PANEL: RefCell<String> = const { RefCell::new(String::new()) };
    /// Whether the last finished frame showed a plugin surface.
    static SURFACE_ON_SCREEN: Cell<bool> = const { Cell::new(false) };
    /// Slot entries the runtime last listed, kept while it is released so the
    /// seats and pages they name stay known.
    static CATALOG: RefCell<Vec<SlotEntry>> = RefCell::default();
    /// Seats that were empty when the runtime was released, with the content
    /// they were drawn with.
    static EMPTY_SEATS: RefCell<HashMap<String, String>> = RefCell::default();
    /// Seats of window-sized overlay slots, whose size says nothing.
    static OVERLAY_SEATS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    /// The runtime was released for being idle and has not been mounted since.
    static RELEASED: Cell<bool> = const { Cell::new(false) };
    /// The open conversation and its length, as last drawn.
    static CONVERSATION: RefCell<(Option<String>, usize)> = const { RefCell::new((None, 0)) };
    /// The open conversation has a running turn.
    static TURN_RUNNING: Cell<bool> = const { Cell::new(false) };
}

/// The open conversation as drawn. A change may make a plugin show something,
/// so it restarts the grace of a mounted runtime and mounts a released one; a
/// running turn holds it.
pub(crate) fn conversation_activity(session: Option<&str>, lines: usize, running: bool) {
    let started = running && !TURN_RUNNING.replace(running);
    TURN_RUNNING.set(running);
    let changed = CONVERSATION.with_borrow_mut(|known| {
        let changed = known.0.as_deref() != session || known.1 != lines;
        if changed {
            *known = (session.map(str::to_owned), lines);
        }
        changed
    });
    if !(started || changed) {
        return;
    }
    let mounted = RUNTIME.with_borrow_mut(|slot| {
        slot.as_mut().map(|runtime| runtime.idle.last_seen = crate::platform::date_now()).is_some()
    });
    if !mounted && RELEASED.get() && session.is_some() && plugins_may_answer() {
        ensure_mounted();
    }
}

/// Whether some enabled plugin draws in the window by itself.
fn plugins_may_answer() -> bool {
    CATALOG.with_borrow(|entries| !entries.is_empty())
        || !crate::platform::plugin_index::opening_screen_packages().is_empty()
}

/// Opens a workspace path, at a line if one is given.
pub(crate) type FileOpener = Rc<dyn Fn(String, Option<u64>, &mut gpui::App)>;

/// How a plugin's view of a tool call opens a file.
pub(crate) fn on_open_file(open: FileOpener) {
    OPEN_FILE.with_borrow_mut(|known| *known = Some(open));
}

/// How a plugin's page half opens the window's Plugins page.
pub(crate) fn on_open_plugins(open: PluginsOpener) {
    OPEN_PLUGINS.with_borrow_mut(|known| *known = Some(open));
}

/// How a plugin's page half opens the window's Settings dialog.
pub(crate) fn on_open_settings(open: SettingsOpener) {
    OPEN_SETTINGS.with_borrow_mut(|known| *known = Some(open));
}

/// Adds the folder a plugin names as a workspace.
pub(crate) type WorkspaceAdder = Rc<dyn Fn(String, &mut gpui::App)>;

/// How a plugin's button beside "Add workspace" adds one.
pub(crate) fn on_add_workspace(add: WorkspaceAdder) {
    ADD_WORKSPACE.with_borrow_mut(|known| *known = Some(add));
}

/// Tells that button whether the folder became a workspace.
pub(crate) fn workspace_added(added: bool) {
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            evaluate(runtime, EvalKind::Ignore, format!("window.__dshToolViews?.added({added})"));
        }
    });
}

/// How the window carries out what a plugin asks of the right sidebar.
pub(crate) fn on_sidebar_call(call: SidebarCaller) {
    SIDEBAR_CALLER.with_borrow_mut(|known| *known = Some(call));
}

/// Tells the page beside the window which tabs the right sidebar has. After a
/// plugin's call it hears that even if nothing changed: the page counted on a
/// result the window may not have had.
pub(crate) fn set_side_panel(called: bool, state: impl FnOnce() -> serde_json::Value) {
    if full_client_active() || RUNTIME.with_borrow(Option::is_none) {
        return;
    }
    let state = state().to_string();
    if SIDE_PANEL.with_borrow(|told| *told == state) && !called {
        return;
    }
    SIDE_PANEL.with_borrow_mut(|told| *told = state);
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            evaluate(runtime, EvalKind::Ignore, side_panel_call());
        }
    });
}

fn side_panel_state() -> String {
    SIDE_PANEL.with_borrow(|told| if told.is_empty() { r#"{"tabs":[]}"#.to_owned() } else { told.clone() })
}

fn side_panel_call() -> String {
    format!("(window.__dshSidePanel?.show({}),true)", side_panel_state())
}

pub(crate) fn set_modal(modal: bool) {
    MODAL.set(modal);
}

/// The sidebar over a narrow window's main column. The page's layer is above
/// both, so the page itself leaves the sidebar free and dims beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Drawer {
    pub(crate) area: Bounds<Pixels>,
    pub(crate) radius: f32,
    /// What the black mask beside it leaves of the light.
    pub(crate) light: f32,
}

thread_local! {
    static DRAWER: Cell<Option<Drawer>> = const { Cell::new(None) };
}

/// Note the drawer of the frame being built.
pub(crate) fn set_drawer(drawer: Option<Drawer>) {
    DRAWER.set(drawer);
}

#[cfg(test)]
pub(crate) fn drawer_for_test() -> Option<Drawer> {
    DRAWER.get()
}

impl Drawer {
    fn holds(&self, area: &Bounds<Pixels>) -> bool {
        self.area.contains(&area.origin) && self.area.contains(&area.bottom_right())
    }

    /// The page's style beside the drawer, which holds the surfaces `inside`.
    /// The page shows through the drawer where those are, so what lies `behind`
    /// them is cut out there.
    fn dimming(&self, inside: &[(&str, Bounds<Pixels>)], behind: &[(&str, Bounds<Pixels>)]) -> String {
        if self.light >= 1.0 {
            return String::new();
        }
        let mut rule = format!("html{{filter:brightness({:.3})}}", self.light);
        for (id, _) in inside {
            let id = serde_json::json!(id);
            rule += &format!("[data-plugin-shared-surface={id}]{{filter:brightness({:.3})}}", 1.0 / self.light);
        }
        for (id, area) in behind {
            let holes: String = inside
                .iter()
                .filter(|(_, seat)| seat.intersects(area))
                .map(|(_, seat)| {
                    let (at, width) = (seat.origin - area.origin, f32::from(seat.size.width));
                    let (x, y) = (f32::from(at.x), f32::from(at.y));
                    format!("M{x} {y}h{width}v{}h-{width}Z", f32::from(seat.size.height))
                })
                .collect();
            if !holes.is_empty() {
                let id = serde_json::json!(id);
                // A dialog of the page may reach past its place. A browser draws
                // only a part of what a far larger path leaves.
                let (right, bottom) = (f32::from(area.size.width) + 100.0, f32::from(area.size.height) + 100.0);
                rule += &format!(
                    "[data-plugin-shared-surface={id}]{{clip-path:path(evenodd,\"M-100-100H{right}V{bottom}H-100Z{holes}\")}}"
                );
            }
        }
        rule
    }
}

/// Dim the page as `drawer` does the window, or not at all.
fn dim(runtime: &Runtime, drawer: Option<Drawer>) {
    let rule = drawer.map_or_else(String::new, |drawer| {
        SURFACES.with_borrow(|surfaces| {
            let mut painted: Vec<(&str, Bounds<Pixels>)> = surfaces
                .values()
                .filter(|surface| surface.painted.get())
                .filter_map(|surface| Some((surface.id.as_str(), surface.bounds.get()?)))
                .filter(|(id, _)| !OVERLAY_SEATS.with_borrow(|seats| seats.contains(id)))
                .collect();
            painted.sort_unstable_by_key(|(id, _)| *id);
            let (inside, behind): (Vec<_>, Vec<_>) = painted.into_iter().partition(|(_, area)| drawer.holds(area));
            drawer.dimming(&inside, &behind)
        })
    });
    if *runtime.dimmed.borrow() == rule {
        return;
    }
    let text = serde_json::json!(rule);
    let script = format!(
        "(()=>{{let s=document.getElementById('dsh-drawer-dim');if(!s){{s=document.createElement('style');s.id='dsh-drawer-dim';document.head.append(s)}}s.textContent={text}}})()"
    );
    runtime.dimmed.replace(rule);
    evaluate(runtime, EvalKind::Ignore, script);
}

thread_local! {
    static FULLSCREEN_SENT: Cell<Option<bool>> = const { Cell::new(None) };
    static ACTIVE_SENT: Cell<Option<bool>> = const { Cell::new(None) };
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

/// Tell the plugins of the page beside the window whether DSH is in front. In a
/// browser the page sees that itself.
pub(crate) fn sync_active(active: bool) {
    if cfg!(target_family = "wasm") || FULL_CLIENT.load(Ordering::Relaxed) || ACTIVE_SENT.get() == Some(active) {
        return;
    }
    RUNTIME.with_borrow(|slot| {
        // Until the page is ready its script may not have run.
        if let Some(runtime) = slot.as_ref().filter(|runtime| runtime.ready.get()) {
            evaluate(runtime, EvalKind::Ignore, format!("window.__dshWindowActive?.({active})"));
            ACTIVE_SENT.set(Some(active));
        }
    });
}

/// Pages of the original's Browser tab, over the original's page.
pub(crate) fn guest_pages() -> impl IntoElement {
    #[cfg(target_os = "macos")]
    return guests::guests();
    #[cfg(not(target_os = "macos"))]
    gpui::div().absolute().size_0()
}

/// Take them off the window, which shows its own interface.
pub(crate) fn hide_guest_pages() {
    #[cfg(target_os = "macos")]
    guests::hide_guests();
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

#[cfg(target_arch = "wasm32")]
fn host_parts() -> Option<(String, String)> {
    // The browser adds the cookie itself.
    Some((crate::platform::page_origin(), String::new()))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn host_parts() -> Option<(String, String)> {
    Some((crate::transport::host_origin()?.to_owned(), crate::transport::host_cookie()?.to_owned()))
}

fn host_url(host: &str, path: &str) -> String {
    format!("{}{}", host.trim_end_matches('/'), path)
}

/// Whether a page has to be there although nothing on screen asks for one: some
/// plugin draws in the window by itself, or the full Web client is to own it.
fn page_called_for() -> bool {
    !crate::platform::plugin_index::opening_screen_packages().is_empty() || full_page::wanted()
}

/// Seconds between the looks at whether a starting Host replaced the index.
/// Close together: a window that changes late is in the way of the person.
#[cfg(not(target_arch = "wasm32"))]
const INDEX_WAITS: [u64; 16] = [1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 4, 5];
/// A browser mostly comes to a Host that runs already.
#[cfg(target_arch = "wasm32")]
const INDEX_WAITS: [u64; 3] = [5, 10, 15];

/// Load the install-time index and mount only after native content settles.
fn start_bootstrap() {
    if BOOTSTRAP_STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let scheduled = crate::platform::with_app(|cx| {
        cx.spawn(async move |cx| {
            let background = cx.background_executor().clone();
            crate::platform::plugin_index::reload(&background).await;
            for _ in 0..50 {
                if host_parts().is_some() {
                    break;
                }
                background.timer(std::time::Duration::from_millis(100)).await;
            }
            let _ = cx.update(|cx| {
                BOOTSTRAP_READY.store(true, Ordering::Relaxed);
                if MOUNT_WANTED.load(Ordering::Relaxed) || page_called_for() {
                    ensure_mounted();
                }
                for window in cx.windows() {
                    let _ = window.update(cx, |_, window, _| window.refresh());
                }
            });
            // The Host writes the index anew while it starts if packages or
            // the rules changed, and for the first time in a new profile.
            for wait in INDEX_WAITS {
                background.timer(std::time::Duration::from_secs(wait)).await;
                plugins_changed();
            }
        })
        .detach();
    });
    if !scheduled {
        BOOTSTRAP_STARTED.store(false, Ordering::Relaxed);
    }
}

/// The plugin manager installed, removed, enabled or disabled a package and has
/// written the index anew: read it again and replace the runtime page, which
/// reads the Host's package list only while it loads. A window that runs the
/// full Web client keeps its page, and any text typed into it, as long as the
/// enabled plugins still call for that client.
pub(crate) fn plugins_changed() {
    crate::platform::with_app(|cx| {
        cx.spawn(async move |cx| {
            let background = cx.background_executor().clone();
            if !crate::platform::plugin_index::reload(&background).await {
                return;
            }
            let _ = cx.update(|cx| {
                let mounted = RUNTIME.with_borrow(Option::is_some);
                if mounted && !(FULL_CLIENT.load(Ordering::Relaxed) && full_page::wanted()) {
                    release_runtime("its packages changed");
                }
                code_blocks::plugins_changed();
                PLACES.with_borrow_mut(|places| *places = None);
                CATALOG.with_borrow_mut(Vec::clear);
                EMPTY_SEATS.with_borrow_mut(HashMap::clear);
                RELEASED.set(false);
                // Only a page that has read the packages anew can tell whether
                // the theme shown now is still a plugin's.
                if super::plugin_theme::themed(cx)
                    || page_called_for()
                {
                    ensure_mounted();
                }
                for window in cx.windows() {
                    let _ = window.update(cx, |_, window, _| window.refresh());
                }
            });
        })
        .detach();
    });
}

/// The Host may have another index now. A window that still starts reads it on
/// its own, once the content is there.
pub(crate) fn look_again() {
    if BOOTSTRAP_STARTED.load(Ordering::Relaxed) {
        plugins_changed();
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
            let background = cx.background_executor().clone();
            crate::platform::plugin_index::reload(&background).await;
            // A page that is to own the window is what the person waits for.
            if !cx.update(|_| full_page::wanted()).unwrap_or(false) {
                background.timer(std::time::Duration::from_millis(4000)).await;
            }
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

/// Whether the page may be made now. Plugin chrome is non-critical, so there is
/// none before the first native frame.
fn page_allowed() -> bool {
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
    if !page_allowed() {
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
        let full = full_page::wanted();
        FULL_CLIENT.store(full, Ordering::Relaxed);
        let path = if full { FULL_CLIENT_PAGE } else { RUNTIME_PAGE };
        log::info!("plugin bridge: mounting {} runtime", if full { "full Web client" } else { "slim" });
        // The full client keeps every half: its live graph stream would
        // re-add held rows anyway.
        let deferral = if full {
            Default::default()
        } else {
            crate::platform::plugin_index::client_deferral()
        };
        log::info!(
            "plugin bridge: client halves held inert={} settings={} idle={}",
            deferral.inert.len(),
            deferral.settings.len(),
            deferral.idle.len()
        );
        #[cfg(not(target_arch = "wasm32"))]
        let page = {
            let origin = url::Url::parse(&host).expect("Host origin");
            let shell = Some(page_host::shell(full, cx));
            PageView::host_overlay(origin, RUNTIME_PAGE, sender, bridge, cx, &cookie, shell)
        };
        #[cfg(target_arch = "wasm32")]
        let page = {
            let _ = cookie;
            PageView::new(sender, bridge, full)
        };
        let page = Rc::new(RefCell::new(page));
        #[cfg(target_os = "macos")]
        page.borrow().at_start(&format!("({PAGE_NOTICES})();({PAGE_FONTS})()"));
        let tells_escape = cfg!(target_os = "macos") && !full;
        page.borrow().at_start(&format!("{PAGE_SYMBOLS};({PAGE_STYLES})();({PAGE_KEYS})({tells_escape})"));
        // The full client is the window's navigation; the slim page follows it.
        if full {
            #[cfg(target_os = "macos")]
            page.borrow().at_start(&format!("({PAGE_GUESTS})()"));
            page.borrow().at_start(&format!(
                "{}{};({PAGE_FULL})({})",
                page_parts(),
                page_start("undefined", true),
                cfg!(not(target_arch = "wasm32")),
            ));
        } else {
            let session = session_expression();
            let stock = serde_json::json!(code_blocks::STOCK_TOOLS);
            page.borrow().at_start(&format!(
                "{}{};({PAGE_SIDE_PANEL})({});({PAGE_OVERLAY_SEATS})();({PAGE_ATTENTION})({});({PAGE_WHEEL})();({PAGE_CODE_BLOCKS})();({PAGE_TOOL_VIEWS})({session},{stock})",
                page_parts(),
                page_start(&session, false),
                side_panel_state(),
                if cfg!(target_family = "wasm") { "parent.document.hasFocus(), parent" } else { "true" }
            ));
        }
        page.borrow_mut().load(&format!("{}{}", host_url(&host, path), deferral.fragment()));
        MOUNT_WANTED.store(false, Ordering::Relaxed);
        RELEASED.set(false);
        let grace = idle_close_ms(std::env::var("DSH_PLUGIN_IDLE_CLOSE_MS").ok().as_deref());
        SURFACE_ON_SCREEN.set(false);
        let mount = MOUNTS.get() + 1;
        MOUNTS.set(mount);
        RUNTIME.with_borrow_mut(|slot| {
            *slot = Some(Runtime {
                page,
                started: crate::platform::date_now(),
                receiver,
                shown: RefCell::default(),
                shown_since: Cell::new(f64::NEG_INFINITY),
                section_seat: Cell::default(),
                dimmed: RefCell::default(),
                ready: Cell::new(false),
                next_eval: Cell::new(1),
                pending: RefCell::default(),
                sections: RefCell::default(),
                catalog: RefCell::default(),
                unhosted: RefCell::new(serde_json::Value::Array(Vec::new())),
                measures: RefCell::default(),
                session: RefCell::default(),
                hit_regions: RefCell::default(),
                clear: Cell::new(false),
                overlay: Cell::default(),
                idle: IdleGate::mounted(crate::platform::date_now(), grace),
                trial: Cell::new(full.then(full_page::Trial::start)),
                usable: RefCell::default(),
                offered: Cell::new(false),
                client_mounted: Cell::new(false),
            });
        });
        for window in cx.windows() {
            let _ = window.update(cx, |_, window, _| window.refresh());
        }
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(IDLE_TICK).await;
                let Ok(keep) = cx.update(|cx| {
                    if code_blocks::give_up_kept(crate::platform::date_now()) {
                        for window in cx.windows() {
                            let _ = window.update(cx, |_, window, _| window.refresh());
                        }
                    }
                    MOUNTS.get() == mount && idle_tick(super::plugin_theme::themed(cx))
                }) else {
                    break;
                };
                if !keep {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(PUMP).await;
                let alive = cx.update(|cx| {
                    let alive = MOUNTS.get() == mount && RUNTIME.with_borrow(Option::is_some);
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
                        super::plugin_theme::apply(cx, &snapshot.to_string());
                    }
                    BridgePush::ThemeDirty => {
                        RUNTIME.with_borrow(|slot| {
                            if let Some(runtime) = slot.as_ref()
                                && !runtime.pending.borrow().values().any(|kind| matches!(kind, EvalKind::Theme))
                            {
                                evaluate(runtime, EvalKind::Theme, super::plugin_theme::expression());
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
                        RUNTIME.with_borrow(|slot| {
                            if let Some(runtime) = slot.as_ref() {
                                runtime.client_mounted.set(true);
                            }
                        });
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
                    BridgePush::CodeBlocks { looks } => {
                        if code_blocks::read_report(looks) {
                            for window in cx.windows() {
                                let _ = window.update(cx, |_, window, _| window.refresh());
                            }
                        }
                    }
                    BridgePush::Wheel { across, down } => {
                        WHEEL_USED.set((across, down));
                        for window in cx.windows() {
                            let _ = window.update(cx, |_, window, _| window.refresh());
                        }
                    }
                    BridgePush::NoticesUsed => NOTICES_USED.set(true),
                    #[cfg(target_os = "macos")]
                    BridgePush::Notice { id, title, body, tag, silent } => {
                        super::notices::show((MOUNTS.get(), id), &title, &body, &tag, silent);
                    }
                    #[cfg(target_os = "macos")]
                    BridgePush::NoticeClosed { id } => super::notices::close((MOUNTS.get(), id)),
                    #[cfg(target_os = "macos")]
                    BridgePush::LocalFonts => list_fonts(cx),
                    #[cfg(target_os = "macos")]
                    BridgePush::GuestOpen { lease, workspace } => guests::open(lease, &workspace, cx),
                    #[cfg(target_os = "macos")]
                    BridgePush::GuestGo { lease, url } => guests::go(&lease, &url),
                    #[cfg(target_os = "macos")]
                    BridgePush::GuestDo { lease, what } => guests::act(&lease, &what),
                    #[cfg(target_os = "macos")]
                    BridgePush::GuestPlace { lease, at, covers, passive } => {
                        guests::place(&lease, at, &covers, passive);
                        refresh_windows(cx);
                    }
                    #[cfg(target_os = "macos")]
                    BridgePush::GuestGone { lease } => guests::close(&lease),
                    #[cfg(target_os = "macos")]
                    BridgePush::GuestKeys { keys } => guests::keep_keys(keys),
                    #[cfg(target_os = "macos")]
                    BridgePush::GuestLeave => focus_full_client(),
                    #[cfg(not(target_os = "macos"))]
                    BridgePush::Notice { .. }
                    | BridgePush::NoticeClosed { .. }
                    | BridgePush::LocalFonts
                    | BridgePush::GuestOpen { .. }
                    | BridgePush::GuestGo { .. }
                    | BridgePush::GuestDo { .. }
                    | BridgePush::GuestPlace { .. }
                    | BridgePush::GuestGone { .. }
                    | BridgePush::GuestKeys { .. }
                    | BridgePush::GuestLeave => {}
                    BridgePush::Escape { held } => pass_escape(held, cx),
                    BridgePush::Resized => {
                        SURFACES.with_borrow(|surfaces| {
                            for surface in surfaces.values() {
                                surface.measure_at.set(0.0);
                            }
                        });
                        for window in cx.windows() {
                            let _ = window.update(cx, |_, window, _| window.refresh());
                        }
                    }
                    BridgePush::Places { slots, sections, icons } => {
                        log::info!("plugin bridge: plugins fill {slots:?}");
                        SETTINGS_PAGES.set((sections, icons));
                        PLACES.with_borrow_mut(|places| *places = Some(slots));
                        for window in cx.windows() {
                            let _ = window.update(cx, |_, window, _| window.refresh());
                        }
                    }
                    BridgePush::SectionIcon { id, active, width, height, png } => {
                        use base64::Engine as _;
                        if let Ok(png) = base64::engine::general_purpose::STANDARD.decode(png) {
                            let image = std::sync::Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png));
                            let picture = SectionPicture { image, width, height };
                            SECTION_PICTURES.with_borrow_mut(|pictures| pictures.insert((id, active), picture));
                        }
                    }
                    BridgePush::ToolViews { names } => {
                        code_blocks::read_tools(names);
                        for window in cx.windows() {
                            let _ = window.update(cx, |_, window, _| window.refresh());
                        }
                    }
                    BridgePush::OpenFile { path, line } => {
                        let open = OPEN_FILE.with_borrow(Clone::clone);
                        if let Some(open) = open {
                            open(path, line, cx);
                        }
                    }
                    BridgePush::OpenPlugins { target } => {
                        let open = OPEN_PLUGINS.with_borrow(Clone::clone);
                        if let Some(open) = open {
                            open(target, cx);
                        }
                    }
                    BridgePush::OpenSettings { section } => {
                        let open = OPEN_SETTINGS.with_borrow(Clone::clone);
                        if let Some(open) = open {
                            open(section, cx);
                        }
                    }
                    BridgePush::AddWorkspace { path } => {
                        let add = ADD_WORKSPACE.with_borrow(Clone::clone);
                        match add {
                            Some(add) => add(path, cx),
                            None => workspace_added(false),
                        }
                    }
                    BridgePush::Sidebar { call } => {
                        let caller = SIDEBAR_CALLER.with_borrow(Clone::clone);
                        if let Some(caller) = caller {
                            caller(call, cx);
                        }
                    }
                    BridgePush::OpenChat { session, blank, draft, files } => {
                        full_page::set_open_chat(OpenChat { session, blank, draft, files });
                    }
                    BridgePush::Corner { left } => {
                        if full_page::set_corner(left) {
                            for window in cx.windows() {
                                let _ = window.update(cx, |_, window, _| window.refresh());
                            }
                        }
                    }
                    BridgePush::HitRegions { rects } => {
                        let changed = RUNTIME.with_borrow(|slot| {
                            slot.as_ref().is_some_and(|runtime| {
                                let mut regions = runtime.hit_regions.borrow_mut();
                                let first = !runtime.clear.replace(true);
                                let changed = *regions != rects;
                                if changed {
                                    *regions = rects;
                                }
                                first || changed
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
    CodeBlocks { looks: Vec<code_blocks::Report> },
    Wheel { across: bool, down: bool },
    /// A plugin looks whether it may show notices.
    NoticesUsed,
    Notice { id: u32, title: String, body: String, tag: String, silent: bool },
    NoticeClosed { id: u32 },
    /// A plugin wants to know the installed fonts.
    LocalFonts,
    GuestOpen { lease: String, workspace: String },
    GuestGo { lease: String, url: String },
    GuestDo { lease: String, what: String },
    GuestPlace { lease: String, at: Option<(f32, f32, f32, f32)>, covers: Vec<(f32, f32, f32, f32, f32)>, passive: bool },
    GuestGone { lease: String },
    /// The page's shortcuts, each its modifiers and key in one order.
    GuestKeys { keys: Vec<String> },
    /// A shortcut pressed in a site opened something that wants the keyboard.
    GuestLeave,
    ToolViews { names: Vec<String> },
    Places { slots: Vec<String>, sections: HashMap<String, f64>, icons: Vec<String> },
    Resized,
    /// Escape pressed in the page, which has no use for it.
    Escape { held: bool },
    /// How a plugin's icon in the settings navigation looks, as base64 PNG.
    SectionIcon { id: String, active: bool, width: f32, height: f32, png: String },
    OpenFile { path: String, line: Option<u64> },
    OpenPlugins { target: PluginsTarget },
    OpenSettings { section: String },
    /// A button beside "Add workspace" has a folder for the window.
    AddWorkspace { path: String },
    Sidebar { call: SidebarCall },
    ClientReady,
    OpenChat { session: String, blank: bool, draft: String, files: usize },
    /// Where a page on a phone has room for the window's button.
    Corner { left: f32 },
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
    let turned = FULL_CLIENT.load(Ordering::Relaxed) && watch_full_client();
    turned || before != fingerprint()
}

/// Follow the full Web client: until it can be used the native window stays in
/// front of it, and after that it is asked for a sign of life. True when the
/// window has to be drawn again.
fn watch_full_client() -> bool {
    let now = crate::platform::date_now();
    let step = RUNTIME.with_borrow(|slot| {
        let runtime = slot.as_ref()?;
        let asked = runtime.pending.borrow().values().any(|kind| matches!(kind, EvalKind::Usable));
        let Some(mut trial) = runtime.trial.get() else {
            let was_stuck = full_page::stuck(now - PUMP.as_millis() as f64);
            if runtime.usable.take().is_some() {
                full_page::answered(now);
            }
            if full_client_active() && full_page::look_due(now) {
                evaluate(runtime, EvalKind::Usable, PAGE_USABLE.to_owned());
            }
            return Some((None, was_stuck != full_page::stuck(now)));
        };
        if runtime.client_mounted.get() && !asked {
            evaluate(runtime, EvalKind::Usable, PAGE_USABLE.to_owned());
        }
        let answer = runtime.usable.take();
        let step = trial.tick(now, runtime.page.borrow().on_screen(), answer.as_deref());
        runtime.trial.set((step == full_page::Step::Wait).then_some(trial));
        Some((Some((step, trial)), false))
    });
    match step {
        Some((Some((full_page::Step::Usable, trial)), _)) => {
            log::info!("plugin bridge: full Web client usable after {:.0}ms on screen", trial.shown_ms());
            full_page::answered(now);
            if full_page::in_use() {
                RUNTIME.with_borrow(|slot| {
                    if let Some(runtime) = slot.as_ref() {
                        runtime.offered.set(true);
                    }
                });
                full_page::offer();
            } else {
                give_window_to_full_client();
            }
            true
        }
        Some((Some((full_page::Step::GiveUp, trial)), _)) => {
            full_page::fail(Failure::Unusable, Some(&trial));
            replace_runtime("the full Web client could not be used");
            true
        }
        Some((_, turned)) => turned,
        None => false,
    }
}

fn give_window_to_full_client() {
    log::info!("plugin bridge: native shell yields to the full Web client");
    FULL_CLIENT_READY.store(true, Ordering::Relaxed);
    RUNTIME.with_borrow(|slot| {
        // A plugin's settings section would stay in the page.
        if let Some(runtime) = slot.as_ref()
            && runtime.shown.borrow_mut().take().is_some()
        {
            evaluate(runtime, EvalKind::Ignore, bridge_expression("(b.clear(),true)"));
        }
    });
}

/// The full Web client opens `session`, or a new chat of `workspace`, with the
/// unsent `draft`, and takes the keyboard. Without `draft` it keeps what it
/// has, and without any of them also the chat it shows.
pub(crate) fn enter_full_client(session: Option<&str>, workspace: Option<&str>, draft: Option<&str>) {
    RUNTIME.with_borrow(|slot| {
        let Some(runtime) = slot.as_ref() else { return };
        let mut chat = serde_json::Map::new();
        for (name, value) in [("session", session), ("workspace", workspace), ("draft", draft)] {
            if let Some(value) = value {
                chat.insert(name.into(), value.into());
            }
        }
        let chat = serde_json::Value::Object(chat);
        evaluate(runtime, EvalKind::Ignore, format!("(window.__dshFullPage?.enter({chat}),null)"));
        runtime.page.borrow().focus();
    });
}

/// Give the keyboard back to the full Web client after a click on what the
/// window draws over it.
pub(crate) fn focus_full_client() {
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref().filter(|_| full_client_active()) {
            runtime.page.borrow().focus();
        }
    });
}

/// A field of the window is to get what the person types from now on.
pub(crate) fn leave_keyboard() {
    if full_client_active() {
        return;
    }
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            runtime.page.borrow().leave_keyboard();
        }
    });
}

/// What Escape in the page does when nothing there has used it.
fn pass_escape(held: bool, cx: &mut gpui::App) {
    let Some(window) = cx.active_window().or_else(|| cx.windows().first().copied()) else {
        return;
    };
    let _ = window.update(cx, |_, window, cx| {
        let keystroke = gpui::Keystroke { key: "escape".to_owned(), ..Default::default() };
        window.dispatch_event(gpui::PlatformInput::KeyDown(gpui::KeyDownEvent { keystroke, is_held: held }), cx);
    });
}

/// The keyboard follows the focus when that goes to another field of the
/// window: a shortcut pressed in a plugin's field may have opened the search.
fn follow_focus(focused: Option<gpui::WeakFocusHandle>) {
    thread_local!(static LAST: RefCell<Option<gpui::WeakFocusHandle>> = const { RefCell::new(None) });
    if LAST.replace(focused.clone()) != focused && focused.is_some() {
        leave_keyboard();
    }
}

/// Release the runtime and mount the one the plugins, or the person, now call for.
fn replace_runtime(reason: &str) {
    release_runtime(reason);
    if page_called_for() {
        ensure_mounted();
    }
}

/// The person wants DSH's own interface. Works with a page that is blank or
/// stuck: nothing is asked of it.
pub(crate) fn use_native_interface(cx: &mut gpui::App) {
    full_page::choose(full_page::Choice::Native);
    if FULL_CLIENT.load(Ordering::Relaxed) {
        replace_runtime("the person chose the native interface");
    }
    refresh_windows(cx);
}

/// Show the native window for a while. The original's page stays as it is out
/// of sight, with the files added there, and no choice is saved.
pub(crate) fn visit_native_interface(cx: &mut gpui::App) {
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref().filter(|_| full_client_active()) {
            runtime.offered.set(true);
            FULL_CLIENT_READY.store(false, Ordering::Relaxed);
            log::info!("plugin bridge: the native window is shown for now");
        }
    });
    refresh_windows(cx);
}

/// Whether the original's page waits behind the native window, ready to use.
pub(crate) fn original_waits() -> bool {
    RUNTIME.with_borrow(|slot| slot.as_ref().is_some_and(|runtime| runtime.offered.get()))
}

/// Give the window to the page that waits for it.
pub(crate) fn return_to_original(cx: &mut gpui::App) {
    if RUNTIME.with_borrow(|slot| slot.as_ref().is_some_and(|runtime| runtime.offered.take())) {
        full_page::answered(crate::platform::date_now());
        give_window_to_full_client();
    }
    refresh_windows(cx);
}

/// The person wants the original's interface, also after it failed.
pub(crate) fn use_original_interface(cx: &mut gpui::App) {
    full_page::choose(full_page::Choice::Original);
    let offered = RUNTIME.with_borrow(|slot| slot.as_ref().is_some_and(|runtime| runtime.offered.take()));
    if offered {
        give_window_to_full_client();
    } else if !FULL_CLIENT.load(Ordering::Relaxed) {
        replace_runtime("the person chose the original interface");
    }
    refresh_windows(cx);
}

/// The choice for single plugins changed, here or in another window.
pub(crate) fn plugin_choices_changed(cx: &mut gpui::App) {
    full_page::forget_window_choice();
    if FULL_CLIENT.load(Ordering::Relaxed) != full_page::wanted() {
        replace_runtime("the person changed what a plugin gets");
    }
    refresh_windows(cx);
}

/// Whether the full Web client owns the window but does not answer.
pub(crate) fn full_client_stuck() -> bool {
    full_client_active() && full_page::stuck(crate::platform::date_now())
}

fn refresh_windows(cx: &mut gpui::App) {
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, _| window.refresh());
    }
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
        }
    });
    hasher.finish()
}

/// The page's process ended, and its content with it.
#[cfg(not(target_arch = "wasm32"))]
fn page_ended() {
    /// Times it may end within `WINDOW` milliseconds and be mounted again; past
    /// that a plugin most likely ends it each time.
    const LIMIT: usize = 3;
    const WINDOW: f64 = 60_000.0;
    thread_local! {
        static ENDS: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
    }
    let now = crate::platform::date_now();
    let again = ENDS.with_borrow_mut(|ends| {
        ends.retain(|at| now - at < WINDOW);
        ends.push(now);
        ends.len() <= LIMIT
    });
    log::warn!("plugin bridge: the page's process ended (mounting again: {again})");
    if FULL_CLIENT.load(Ordering::Relaxed) {
        full_page::fail(Failure::Ended, None);
    }
    release_runtime("its process ended");
    if again {
        ensure_mounted();
    }
}

fn runtime_event(event: Event) {
    match event {
        #[cfg(not(target_arch = "wasm32"))]
        Event::PolicyInstalled(installed) => {
            RUNTIME.with_borrow(|slot| {
                if let Some(runtime) = slot.as_ref() {
                    runtime.page.borrow_mut().install_policy(installed);
                }
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::Crashed => page_ended(),
        Event::Script { id, reply } => {
            let kind = RUNTIME.with_borrow(|slot| {
                slot.as_ref().and_then(|runtime| runtime.pending.borrow_mut().remove(&id))
            });
            match kind {
                Some(EvalKind::Sections) => read_sections_reply(reply),
                Some(EvalKind::Catalog) => read_catalog_reply(reply),
                Some(EvalKind::Unhosted) => read_unhosted_reply(reply),
                Some(EvalKind::Theme) => {
                    if let Some(reply) = reply {
                        crate::platform::with_app(move |cx| super::plugin_theme::apply(cx, &reply));
                    }
                }
                Some(EvalKind::Measure(surface)) => read_measure_reply(&surface, reply),
                Some(EvalKind::Attach { surface, content }) => read_attach_reply(&surface, &content, reply),
                Some(EvalKind::Callbacks) => read_runtime_callbacks(reply),
                Some(EvalKind::Paints) => RUNTIME.with_borrow(|slot| {
                    if let Some(runtime) = slot.as_ref() {
                        let now = crate::platform::date_now();
                        runtime.overlay.set(match reply.as_deref() {
                            Some("false") => OverlayPaint::Empty(now),
                            _ => OverlayPaint::Shows(now),
                        });
                    }
                }),
                Some(EvalKind::Usable) => RUNTIME.with_borrow(|slot| {
                    if let Some(runtime) = slot.as_ref() {
                        runtime.usable.replace(Some(reply.unwrap_or_default()));
                    }
                }),
                _ => {}
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        _ => {}
    }
}

fn read_sections_reply(reply: Option<String>) {
    let Some(reply) = reply else { return };
    let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&reply) else { return };
    let sections: Vec<PluginSection> = rows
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
            if !was {
                ACTIVE_SENT.set(None);
            }
            runtime.sections.borrow_mut().value = sections;
            if !was {
                evaluate(runtime, EvalKind::Ignore, bridge_expression(&format!("({},true)", session_call())));
                evaluate(runtime, EvalKind::Ignore, side_panel_call());
                if !runtime.pending.borrow().values().any(|kind| matches!(kind, EvalKind::Theme)) {
                    evaluate(runtime, EvalKind::Theme, super::plugin_theme::expression());
                }
                // Asked for before this document could answer.
                let shown = runtime.shown.take();
                runtime.section_seat.set(None);
                if let Some(shown) = shown {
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
                order: row.get("order").and_then(serde_json::Value::as_f64).unwrap_or_default(),
            })
        })
        .collect();
    let changed = RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            let mut cache = runtime.catalog.borrow_mut();
            let changed = cache.value != entries;
            cache.at = crate::platform::date_now();
            CATALOG.with_borrow_mut(|known| known.clone_from(&entries));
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
        let Some(surface) = surfaces.get(surface) else { return };
        surface.attach_inflight.set(false);
        if attached {
            *surface.attached.borrow_mut() = Some(content.to_owned());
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
                let Some(surface) = surfaces.get(surface_id) else { continue };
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

/// The slot a package registers its own Settings page through.
const SETTINGS_SLOT: &str = "settings.section";

/// Plugin settings sections the GPUI client does not draw natively. Only a
/// profile whose install-time slot index puts an enabled package in
/// [`SETTINGS_SLOT`] mounts the runtime here; the read still answers readiness
/// for a runtime another surface mounted. Until a runtime has listed them all,
/// what the last one listed stands, also after a restart of the app.
pub(crate) fn sections() -> Vec<PluginSection> {
    let wanted = crate::platform::plugin_index::slot_has_packages(SETTINGS_SLOT);
    if wanted {
        ensure_mounted();
    } else if !BOOTSTRAP_READY.load(Ordering::Relaxed) {
        // The index that answers `wanted` is still loading; load it so the
        // refresh it ends with asks again instead of mounting on a guess.
        start_bootstrap();
    }
    drain_runtime();
    let answered = RUNTIME.with_borrow(|slot| {
        let Some(runtime) = slot.as_ref() else { return None };
        let now = crate::platform::date_now();
        if now - runtime.sections.borrow().at > 250.0 {
            runtime.sections.borrow_mut().at = now;
            evaluate(runtime, EvalKind::Sections, bridge_expression("b.sections()"));
        }
        runtime.ready.get().then(|| (runtime.sections.borrow().value.clone(), now - runtime.started))
    });
    if !wanted {
        return Vec::new();
    }
    let (listed, page_ms) = answered.unzip();
    known_sections::complete(listed, page_ms.unwrap_or_default(), listed_order)
}

/// Whether the runtime exists but has not answered yet.
pub(crate) fn booting() -> bool {
    drain_runtime();
    RUNTIME.with_borrow(|slot| {
        RUNTIME_MOUNTING.get() || slot.as_ref().is_some_and(|runtime| !runtime.ready.get())
    })
}

fn show(runtime: &Runtime, id: &str) {
    let was = runtime.shown.replace(Some(id.to_owned()));
    if was.is_none() {
        runtime.shown_since.set(crate::platform::date_now());
    }
    if was.as_deref() != Some(id) {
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

/// A cover with the corner radius its drawing has: the window's small round
/// buttons and its menus. What reaches the window's edge has square corners.
fn outline(cover: Bounds<Pixels>, window: &gpui::Window) -> (Bounds<Pixels>, f32) {
    const ROUND: f32 = 40.0;
    const MENU: f32 = dsh_ui_prelude::metrics::radius::LG;
    let edge = window.viewport_size();
    let (width, height) = (f32::from(cover.size.width), f32::from(cover.size.height));
    let half = width.min(height) / 2.0;
    let at_edge = cover.left() <= gpui::px(0.0)
        || cover.top() <= gpui::px(0.0)
        || cover.right() >= edge.width
        || cover.bottom() >= edge.height;
    let radius = if at_edge {
        0.0
    } else if width.max(height) <= ROUND {
        half
    } else {
        half.min(MENU)
    };
    (cover, radius)
}

/// The hint and tooltip shown this frame.
fn hints(window: &gpui::Window) -> impl Iterator<Item = (Bounds<Pixels>, f32)> {
    let bubbles = dsh_ui_prelude::hint::bubble_bounds().into_iter().chain(window.tooltip_bounds());
    bubbles.map(|bubble| (bubble, dsh_ui_prelude::metrics::radius::SM))
}

/// How long the page may take to hide its seats once a settings section shows.
const SEATS_LEAVE_MS: f64 = 120.0;

/// Put the settings section at `area` of the page. The page is as large as the
/// window, as in the Web client: a page as narrow as the section would get the
/// styles plugins have for phones, and keep their dialogs inside that area.
/// The area reaches the dialog's edges and has the original's insets; in the
/// `stacked` dialog of a narrow window it is as wide as the dialog.
fn seat_section(runtime: &Runtime, area: Bounds<Pixels>, stacked: bool) {
    const CORNER: f32 = 24.0;
    let (inset, left_corner) = if stacked { (16.0, CORNER) } else { (24.0, 0.0) };
    if runtime.section_seat.replace(Some(area)) == Some(area) {
        return;
    }
    let number = |value: Pixels| f32::from(value);
    let rule = format!(
        "#dsh-plugin-surface{{inset:auto!important;left:{}px!important;top:{}px!important;width:{}px!important;height:{}px!important;box-sizing:border-box!important;padding:0 {inset}px 24px!important;border-radius:0 0 {CORNER}px {left_corner}px!important}}",
        number(area.origin.x),
        number(area.origin.y),
        number(area.size.width),
        number(area.size.height),
    );
    let script = format!(
        "(()=>{{let s=document.getElementById('dsh-section-seat');if(!s){{s=document.createElement('style');s.id='dsh-section-seat';document.head.append(s)}}s.textContent='{rule}'}})()"
    );
    evaluate(runtime, EvalKind::Ignore, script);
}

/// The area the plugin surface `id` covers; shows it there while painted.
pub(crate) fn viewport(id: String, stacked: bool) -> impl IntoElement {
    gpui::canvas(
        |bounds, window, _| window.insert_native_hitbox(bounds),
        move |bounds, hitbox, window, _cx| {
            drain_runtime();
            if MODAL.get() || FULL_CLIENT.load(Ordering::Relaxed) {
                return;
            }
            RUNTIME.with_borrow(|slot| {
                let Some(runtime) = slot.as_ref() else { return };
                let visible = bounds.intersect(&hitbox.content_mask.bounds);
                if !visible.is_empty() {
                    seat_section(runtime, visible, stacked);
                }
                dim(runtime, None);
                show(runtime, &id);
                if visible.is_empty() {
                    return;
                }
                let mut covers: Vec<(Bounds<Pixels>, f32)> = window
                    .occlusions_above(&hitbox)
                    .into_iter()
                    .map(|cover| outline(cover, window))
                    .chain(hints(window))
                    .collect();
                let whole = Bounds { origin: gpui::Point::default(), size: window.viewport_size() };
                if crate::platform::date_now() - runtime.shown_since.get() < SEATS_LEAVE_MS {
                    covers.extend(open_covers(&whole, vec![(whole, 0.0)], &[visible]));
                    window.request_animation_frame();
                }
                let number = |value: Pixels| f64::from(f32::from(value));
                let mut rects = vec![(
                    number(visible.origin.x),
                    number(visible.origin.y),
                    number(visible.size.width),
                    number(visible.size.height),
                )];
                // The section's own dialogs and menus stand where they like.
                rects.extend(runtime.hit_regions.borrow().iter().map(|rect| (rect.x, rect.y, rect.width, rect.height)));
                let height = number(whole.size.height);
                let mut page = runtime.page.borrow_mut();
                page.present(whole, window);
                page.cut_out(whole, &covers);
                page.restrict_input(height, &rects);
                page.pass_wheel(height, &[], &[]);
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
        |bounds, window, _| window.insert_native_hitbox(bounds),
        move |bounds, hitbox, window, _cx| {
            let seats = FRAME_SEATS.with_borrow_mut(std::mem::take);
            drain_runtime();
            RUNTIME.with_borrow(|slot| {
                // Mounting stays on the delayed plugin probe or on a concrete
                // plugin seat; this canvas must never put WebKit on frame one's
                // critical path.
                let Some(runtime) = slot.as_ref() else { return };
                // Settings owns the same document while one of its plugin sections
                // is on screen; the full overlay resumes when that surface hides.
                let shown = runtime.shown.borrow().is_some();
                let blocks = code_blocks::place(runtime, shown);
                if shown {
                    return;
                }
                let visible = bounds.intersect(&hitbox.content_mask.bounds);
                if visible.is_empty() {
                    return;
                }
                if !full_client_active()
                    && (FULL_CLIENT.load(Ordering::Relaxed) || !runtime.clear.get())
                {
                    // It loads at its real size, cut out as a whole: nothing
                    // of it shows and every click reaches the native window.
                    dim(runtime, None);
                    let mut page = runtime.page.borrow_mut();
                    page.present(visible, window);
                    page.cut_out(visible, &[(visible, 0.0)]);
                    page.restrict_input(f64::from(f32::from(visible.size.height)), &[]);
                    SHARED_PAINTED.set(true);
                    return;
                }
                let drawer = DRAWER.get();
                dim(runtime, drawer);
                let covers: Vec<(Bounds<Pixels>, f32)> = window
                    .occlusions_above(&hitbox)
                    .into_iter()
                    .map(|cover| outline(cover, window))
                    .chain(hints(window))
                    .chain(drawer.map(|drawer| (drawer.area, drawer.radius)))
                    .collect();
                let covers = show_through(&visible, covers, &seats, window);
                // At a code block the window knows better than the page what shows.
                let at_block = |rect: &HitRect| {
                    blocks.seats.iter().any(|&(x, y, width, height)| {
                        rect.x >= x - 1.0
                            && rect.y >= y - 1.0
                            && rect.x + rect.width <= x + width + 1.0
                            && rect.y + rect.height <= y + height + 1.0
                    })
                };
                // Beside the drawer a press closes it.
                let taken = |&(x, y, width, height): &(f64, f64, f64, f64)| {
                    let number = |value: f64| gpui::px(value as f32);
                    let area = Bounds::new(gpui::point(number(x), number(y)), gpui::size(number(width), number(height)));
                    drawer.is_none_or(|drawer| drawer.holds(&area))
                };
                let rects: Vec<(f64, f64, f64, f64)> = runtime
                    .hit_regions
                    .borrow()
                    .iter()
                    .filter(|rect| !at_block(rect))
                    .map(|rect| (rect.x, rect.y, rect.width, rect.height))
                    .chain(blocks.content.iter().copied())
                    .filter(taken)
                    .collect();
                let mut page = runtime.page.borrow_mut();
                page.present(visible, window);
                page.cut_out(visible, &covers);
                let height = f64::from(f32::from(visible.size.height));
                page.restrict_input(height, &rects);
                let used = WHEEL_USED.get();
                let boxes = SURFACES.with_borrow(boxes_in_the_window);
                let mut passed = blocks.content.clone();
                let mut kept = blocks.areas.clone();
                if used != (false, false) {
                    kept.extend(boxes.iter().map(|area| (*area, used.0, used.1)));
                }
                passed.extend(boxes);
                page.pass_wheel(height, &passed, &kept);
                SHARED_PAINTED.set(true);
            });
        },
    )
    .size_full()
}

/// Where plugins' boxes stand between things the window draws and scrolls. A
/// plugin's page, side tab, view of a chat and floating content are not in such
/// a place: they scroll by themselves.
fn boxes_in_the_window(surfaces: &HashMap<String, SharedSurface>) -> Vec<(f64, f64, f64, f64)> {
    const OWN_SCROLL: [&str; 3] = ["view-", "main-", "pane-"];
    let own = |id: &str| {
        OWN_SCROLL.iter().any(|start| id.starts_with(start)) || OVERLAY_SEATS.with_borrow(|seats| seats.contains(&id))
    };
    let number = |value: Pixels| f64::from(f32::from(value));
    surfaces
        .values()
        .filter(|surface| surface.painted.get() && !own(&surface.id))
        .filter_map(|surface| surface.bounds.get())
        .map(|area| (number(area.origin.x), number(area.origin.y), number(area.size.width), number(area.size.height)))
        .collect()
}

/// `covers` without the parts a surface is drawn over: Settings covers the page,
/// and a plugin's row in Settings is a surface above that cover.
fn show_through(
    page: &Bounds<Pixels>,
    covers: Vec<(Bounds<Pixels>, f32)>,
    seats: &[gpui::Hitbox],
    window: &gpui::Window,
) -> Vec<(Bounds<Pixels>, f32)> {
    let mut open: Vec<Bounds<Pixels>> = Vec::new();
    for seat in seats {
        let area = seat.bounds.intersect(&seat.content_mask.bounds);
        if area.is_empty() || !covers.iter().any(|(cover, _)| cover.intersects(&area)) {
            continue;
        }
        let mut parts = vec![area];
        for cover in window.occlusions_above(seat) {
            parts = parts.iter().flat_map(|part| code_blocks::without(part, &cover)).collect();
        }
        open.extend(parts.into_iter().filter(|part| !part.is_empty()));
    }
    open_covers(page, covers, &open)
}

/// `covers` as rectangles that do not overlap, with `open` taken out.
fn open_covers(page: &Bounds<Pixels>, covers: Vec<(Bounds<Pixels>, f32)>, open: &[Bounds<Pixels>]) -> Vec<(Bounds<Pixels>, f32)> {
    if open.is_empty() {
        return covers;
    }
    let mut holes = holes(page, &covers);
    for area in open {
        holes = holes
            .into_iter()
            .flat_map(|(hole, radius)| {
                if !hole.intersects(area) {
                    return vec![(hole, radius)];
                }
                code_blocks::without(&hole, area).into_iter().map(|part| (part, 0.0)).collect()
            })
            .collect();
    }
    holes
}

#[cfg(test)]
mod cover_tests {
    use super::{Bounds, Drawer, Pixels, open_covers};
    use gpui::{point, px, size};

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    #[test]
    fn beside_the_drawer_the_page_is_dimmed_and_what_is_in_it_is_not() {
        let drawer = Drawer { area: rect(8.0, 8.0, 280.0, 800.0), radius: 16.0, light: 0.76 };
        assert!(drawer.holds(&rect(28.0, 166.0, 16.0, 16.0)));
        for beside in [rect(0.0, 48.0, 390.0, 796.0), rect(300.0, 100.0, 40.0, 40.0), rect(270.0, 100.0, 40.0, 20.0)] {
            assert!(!drawer.holds(&beside), "{beside:?}");
        }
        let (row, page) = (rect(28.0, 166.0, 16.0, 16.0), rect(0.0, 48.0, 390.0, 796.0));
        assert_eq!(
            drawer.dimming(&[("row-a", row), ("row \"b\"", row)], &[]),
            "html{filter:brightness(0.760)}[data-plugin-shared-surface=\"row-a\"]{filter:brightness(1.316)}[data-plugin-shared-surface=\"row \\\"b\\\"\"]{filter:brightness(1.316)}",
        );
        // The page would show around the icon, dimmed like the rest of it.
        let cut = drawer.dimming(&[("row-a", row)], &[("main-a", page), ("view-b", rect(0.0, 300.0, 390.0, 200.0))]);
        assert!(
            cut.ends_with(
                "[data-plugin-shared-surface=\"main-a\"]{clip-path:path(evenodd,\"M-100-100H490V896H-100ZM28 118h16v16h-16Z\")}"
            ),
            "{cut}"
        );
        assert_eq!(Drawer { light: 1.0, ..drawer }.dimming(&[("row-a", row)], &[("main-a", page)]), "");
    }

    #[test]
    fn a_surface_over_a_dialog_shows_and_the_rest_stays_covered() {
        let page = rect(0.0, 0.0, 1000.0, 800.0);
        let (dialog, row) = (rect(200.0, 100.0, 600.0, 600.0), rect(400.0, 300.0, 300.0, 40.0));
        let covers = open_covers(&page, vec![(page, 0.0), (dialog, 12.0)], &[row]);
        let covered = |x: f32, y: f32| covers.iter().filter(|(cover, _)| cover.contains(&point(px(x), px(y)))).count();
        assert_eq!(covered(500.0, 320.0), 0);
        // Once each: what is cut out twice would show again.
        for (x, y) in [(10.0, 10.0), (390.0, 320.0), (710.0, 320.0), (500.0, 290.0), (500.0, 350.0)] {
            assert_eq!(covered(x, y), 1, "{x} {y}");
        }
    }

    #[test]
    fn covers_stay_as_they_are_without_a_surface_over_them() {
        let page = rect(0.0, 0.0, 500.0, 500.0);
        let menu = (rect(10.0, 10.0, 100.0, 60.0), 10.0);
        assert_eq!(open_covers(&page, vec![menu], &[]), vec![menu]);
        assert_eq!(open_covers(&page, vec![menu], &[rect(200.0, 200.0, 50.0, 50.0)]), vec![menu]);
    }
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
            .map(|(id, surface)| {
                let bounds = surface.bounds.get().map(|bounds| {
                    [
                        f32::from(bounds.origin.x),
                        f32::from(bounds.origin.y),
                        f32::from(bounds.size.width),
                        f32::from(bounds.size.height),
                    ]
                });
                let (width, height) = surface.measured.get();
                let value = serde_json::json!({
                    "id": id,
                    "state": "shared",
                    "content": surface.attached.borrow().clone(),
                    "visible": now - surface.last_painted.get() < 250.0,
                    "bounds": bounds,
                    "measured": [width, height],
                });
                (id.clone(), value)
            })
            .collect()
    });
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    serde_json::Value::Array(entries.into_iter().map(|(_, value)| value).chain(code_blocks::report()).collect())
}

/// Latch whether the finished frame showed a plugin surface. A deferred
/// surface (the Settings page) paints after `sweep`, so a frame's answer is
/// only complete once the frame ends.
fn finish_frame(painted: bool) {
    SURFACE_ON_SCREEN.set(painted || PAINTED.get());
}

/// Whether a plugin surface is on screen: the last finished frame's answer, or
/// a paint since the last sweep. The genuine Web client fills the window while
/// it runs, so it always counts. The shared overlay is drawn whether or not it
/// shows anything, so its paint does not; see [`OverlayPaint`].
fn surface_on_screen() -> bool {
    if FULL_CLIENT.load(Ordering::Relaxed) {
        return true;
    }
    SURFACE_ON_SCREEN.get()
        || PAINTED.get()
        || code_blocks::on_screen()
        || SURFACES.with_borrow(|surfaces| surfaces.values().any(|surface| surface.painted.get() && surface.roomy.get()))
}

/// Release the runtime and every surface view; the next demand mounts a fresh
/// runtime and WebKit may stop the content process once its views are gone.
fn release_runtime(reason: &str) {
    let runtime = RUNTIME.with_borrow_mut(Option::take);
    let surfaces = SURFACES.with_borrow_mut(std::mem::take);
    #[cfg(target_os = "macos")]
    guests::close_all();
    EMPTY_SEATS.with_borrow_mut(|seats| {
        *seats = surfaces
            .iter()
            .filter_map(|(id, surface)| Some((id.clone(), surface.attached.take()?)))
            .collect();
    });
    code_blocks::unsend();
    CALLS.with_borrow_mut(Vec::clear);
    MOUNT_WANTED.store(false, Ordering::Relaxed);
    PAINTED.set(false);
    SHARED_PAINTED.set(false);
    SURFACE_ON_SCREEN.set(false);
    NOTICES_USED.set(false);
    FULLSCREEN_SENT.set(None);
    ACTIVE_SENT.set(None);
    WHEEL_USED.set((true, true));
    FULL_CLIENT.store(false, Ordering::Relaxed);
    FULL_CLIENT_READY.store(false, Ordering::Relaxed);
    log::info!("plugin bridge: released the runtime: {reason}");
    drop(surfaces);
    drop(runtime);
}

/// Tell the page which fonts the Mac has.
#[cfg(target_os = "macos")]
fn list_fonts(cx: &gpui::App) {
    let listed = cx.background_executor().spawn(async { serde_json::json!(fonts::installed()) });
    cx.spawn(async move |cx| {
        let fonts = listed.await;
        let _ = cx.update(|_| {
            RUNTIME.with_borrow(|slot| {
                if let Some(runtime) = slot.as_ref() {
                    evaluate(runtime, EvalKind::Ignore, format!("window.__dshFonts?.({fonts})"));
                }
            });
        });
    })
    .detach();
}

/// What macOS reports about notice `id` of the page mounted as `page`.
#[cfg(target_os = "macos")]
pub(crate) fn notice_heard(page: u64, id: u32, what: &str) {
    if MOUNTS.get() != page {
        return;
    }
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            evaluate(runtime, EvalKind::Ignore, format!("window.__dshNotice?.({id},{what:?})"));
        }
    });
}

/// One idle tick; false once the runtime is gone and the tick can stop. A
/// plugin that themes the window (`themed`) also follows appearance changes.
fn idle_tick(themed: bool) -> bool {
    let now = crate::platform::date_now();
    code_blocks::settle(now);
    let needed = themed || TURN_RUNNING.get() || surface_on_screen() || original_waits() || NOTICES_USED.get();
    let step = RUNTIME.with_borrow_mut(|slot| {
        let runtime = slot.as_mut()?;
        let overlay = runtime.overlay.get();
        if !needed && runtime.ready.get() && overlay.due(now)
            && !runtime.pending.borrow().values().any(|kind| matches!(kind, EvalKind::Paints))
        {
            evaluate(runtime, EvalKind::Paints, include_str!("plugin_paints.js").to_owned());
        }
        Some(runtime.idle.observe(now, needed || overlay.on_screen(now)))
    });
    match step {
        None => false,
        Some(IdleStep::Keep) => true,
        Some(IdleStep::Release) => {
            release_runtime("idle");
            RELEASED.set(true);
            false
        }
    }
}

/// Hides views no viewport painted this frame and polls the asynchronous bridge.
pub(crate) fn sweep() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        |_, (), window, cx| {
            follow_focus(window.focused(cx).map(|handle| handle.downgrade()));
            drain_runtime();
            sync_active(window.is_window_active());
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
            let mut surface_painted = false;
            let expired: Vec<String> = SURFACES.with_borrow(|surfaces| {
                let mut expired = Vec::new();
                for (id, surface) in surfaces.iter() {
                    let painted = surface.painted.replace(false);
                    surface_painted |= painted && surface.roomy.get();
                    if !painted {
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
                expired
            });
            window.on_next_frame(move |_, _| finish_frame(surface_painted));
            if !expired.is_empty() {
                SURFACES.with_borrow_mut(|surfaces| {
                    for id in expired {
                        if let Some(surface) = surfaces.get(&id)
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

/// Whether the selected plugin section has not been shown yet. The native
/// sections wait for nothing: a page that never gets ready would otherwise have
/// the whole window drawn again for as long as Settings is open.
pub(crate) fn pending(id: Option<&str>) -> bool {
    let Some(id) = id else { return false };
    drain_runtime();
    RUNTIME.with_borrow(|slot| {
        let Some(runtime) = slot.as_ref() else { return true };
        !runtime.ready.get() || runtime.shown.borrow().as_deref() != Some(id)
    })
}

#[cfg(test)]
pub(crate) fn pretend_catalog(entries: Vec<SlotEntry>) {
    CATALOG.set(entries);
}

/// Lists `entries` as if the page had, on this thread.
#[cfg(test)]
pub(crate) fn list_for_test(entries: Vec<SlotEntry>) {
    CATALOG.with_borrow_mut(|known| *known = entries);
}

/// Third-party registrations of the slots GPUI hosts.
pub(crate) fn catalog() -> Vec<SlotEntry> {
    drain_runtime();
    RUNTIME.with_borrow(|slot| {
        let Some(runtime) = slot.as_ref() else { return CATALOG.with_borrow(Clone::clone) };
        let now = crate::platform::date_now();
        if now - runtime.catalog.borrow().at > 250.0 {
            runtime.catalog.borrow_mut().at = now;
            evaluate(runtime, EvalKind::Catalog, bridge_expression("b.catalog()"));
        }
        // Until a page has answered once, its predecessor's list stands.
        let answered = !runtime.catalog.borrow().value.is_empty()
            || !runtime.pending.borrow().values().any(|kind| matches!(kind, EvalKind::Catalog));
        if !runtime.ready.get() || !answered {
            return CATALOG.with_borrow(Clone::clone);
        }
        runtime.catalog.borrow().value.clone()
    })
}

thread_local! {
    /// The surfaces laid out in this frame.
    static FRAME_SEATS: RefCell<Vec<gpui::Hitbox>> = const { RefCell::new(Vec::new()) };
    /// Places without a mapping that plugins fill; `None` until a page said so.
    static PLACES: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    /// The orders of the plugins' settings pages, and the pages with an icon.
    static SETTINGS_PAGES: RefCell<(HashMap<String, f64>, Vec<String>)> = RefCell::default();
    /// Pictures of those icons, by page and whether it is the selected one.
    static SECTION_PICTURES: RefCell<HashMap<(String, bool), SectionPicture>> = RefCell::default();
}

/// A plugin's settings icon as the page last drew it.
#[derive(Clone)]
pub(crate) struct SectionPicture {
    pub(crate) image: std::sync::Arc<gpui::Image>,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

pub(crate) fn section_picture(id: &str, active: bool) -> Option<SectionPicture> {
    SECTION_PICTURES.with_borrow(|pictures| pictures.get(&(id.to_owned(), active)).cloned())
}

/// Whether a plugin gives its settings page `id` an icon.
pub(crate) fn has_section_icon(id: &str) -> bool {
    !FULL_CLIENT.load(Ordering::Relaxed) && SETTINGS_PAGES.with_borrow(|(_, icons)| icons.iter().any(|icon| icon == id))
}

/// Whether a plugin's settings page is open. The page then shows only that one.
pub(crate) fn section_open() -> bool {
    RUNTIME.with_borrow(|slot| slot.as_ref().is_some_and(|runtime| runtime.shown.borrow().is_some()))
}

/// Where a plugin wants its settings page `id`: the slot contract's order.
pub(crate) fn section_order(id: &str) -> i32 {
    listed_order(id).or_else(|| known_sections::order(id)).unwrap_or_default()
}

fn listed_order(id: &str) -> Option<i32> {
    SETTINGS_PAGES.with_borrow(|(orders, _)| orders.get(id).map(|order| *order as i32))
}

/// The same for a place the page draws through `plugin_tool_views.js`.
pub(crate) fn has_place(slot: &str) -> bool {
    !FULL_CLIENT.load(Ordering::Relaxed)
        && PLACES.with_borrow(|places| match places {
            Some(places) => places.iter().any(|place| place == slot),
            None => crate::platform::plugin_index::slot_has_packages(slot),
        })
}

/// [`catalog`] for a view that shows what `slots` hold. The page of a plugin
/// that draws only there is loaded by nothing else.
pub(crate) fn catalog_of(slots: &[&str]) -> Vec<SlotEntry> {
    let entries = catalog();
    // A page that was released with an empty list has nothing to show here.
    if entries.is_empty()
        && !RELEASED.get()
        && slots.iter().any(|slot| crate::platform::plugin_index::slot_may_have_packages(slot))
    {
        ensure_mounted();
    }
    entries
}

/// Whether some third-party plugin registered into `slot`.
pub(crate) fn has_slot(slot: &str) -> bool {
    if catalog().iter().any(|entry| entry.slot == slot) {
        return true;
    }
    crate::platform::plugin_index::slot_has_packages(slot)
}

/// Composer layout surface `id` last measured, when it hosts a composer seat.
pub(crate) fn composer_style(id: &str) -> Option<ComposerStyle> {
    if !SURFACES.with_borrow(|surfaces| surfaces.contains_key(id)) {
        return None;
    }
    RUNTIME.with_borrow(|slot| shared_measure(slot.as_ref()?, id)?.composer)
}

/// Content size of surface `id` in CSS pixels, once attached.
pub(crate) fn measure(id: &str) -> Option<(f32, f32)> {
    drain_runtime();
    let measured = SURFACES.with_borrow(|surfaces| {
        let surface = surfaces.get(id)?;
        RUNTIME.with_borrow(|slot| measure_shared(slot.as_ref()?, surface))
    });
    // A seat that was empty keeps its place until a new page measures it.
    measured.or_else(|| EMPTY_SEATS.with_borrow(|seats| seats.contains_key(id).then_some((0.0, 0.0))))
}

/// Scope session-scoped plugin entries render in.
pub(crate) fn set_session(session: Option<&str>) {
    drain_runtime();
    if SESSION_VALUE.with_borrow(|value| value.as_deref() == session) {
        return;
    }
    SESSION_VALUE.with_borrow_mut(|slot| *slot = session.map(str::to_owned));
    code_blocks::session_changed();
    let value = session_expression();
    let follow = |call: &str| bridge_expression(&format!("({call},window.__dshFollowSession?.({value}),true)"));
    RUNTIME.with_borrow(|slot| {
        if let Some(runtime) = slot.as_ref() {
            *runtime.session.borrow_mut() = session.map(str::to_owned);
            evaluate(runtime, EvalKind::Ignore, follow(&session_call()));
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
            roomy: Cell::new(false),
        }
    }
}

/// Tells the runtime page which Session its entries belong to. The bridge holds
/// that Session as a main view, and the full Web client keeps showing a Session
/// that is held so: it is told nothing.
fn session_call() -> String {
    if FULL_CLIENT.load(Ordering::Relaxed) { "0".to_owned() } else { format!("b.setSession({})", session_expression()) }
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
    let script = bridge_expression(&format!("({},b.attachShared({id},{content},{seat}))", session_call()));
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
    let Some(seat) = surface.seat.borrow().as_deref().and_then(hidden_seat) else { return };
    let Some(content) = surface.attached.borrow().clone() else { return };
    let id = serde_json::to_string(&surface.id).unwrap_or_else(|_| "\"surface\"".to_owned());
    let script = bridge_expression(&format!("(b.attachShared({id},{content},{seat}),true)"));
    evaluate(runtime, EvalKind::Ignore, script);
    // Drawn at the same place again, it has to be shown again.
    *surface.seat.borrow_mut() = Some(seat);
}

/// The hidden form of a [`shared_seat`].
fn hidden_seat(seat: &str) -> Option<String> {
    let mut seat: serde_json::Value = serde_json::from_str(seat).ok()?;
    seat["visible"] = serde_json::Value::Bool(false);
    Some(seat.to_string())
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
        surfaces.values().any(|surface| {
            HANDLERS.with_borrow(|handlers| handlers.contains_key(&surface.id))
                && surface.attached.borrow().as_deref().is_some_and(|content| content.contains("\"$callback\""))
        })
    });
    if needed {
        evaluate(runtime, EvalKind::Callbacks, bridge_expression("b.takeCallbacks?b.takeCallbacks():[]"));
    }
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
    let known_empty = RELEASED.get() && EMPTY_SEATS.with_borrow(|seats| seats.get(&id) == Some(&content));
    if !known_empty {
        MOUNT_WANTED.store(true, Ordering::Relaxed);
        if BOOTSTRAP_READY.load(Ordering::Relaxed) {
            ensure_mounted();
        }
    }
    gpui::canvas(
        |bounds, window, _| {
            let hitbox = window.insert_native_hitbox(bounds);
            FRAME_SEATS.with_borrow_mut(|seats| seats.push(hitbox.clone()));
            hitbox
        },
        move |bounds, hitbox, window, _cx| {
            drain_runtime();
            // The full Web client draws every place itself; a seat laid over it
            // would take the clicks meant for the page.
            if MODAL.get() || FULL_CLIENT.load(Ordering::Relaxed) {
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
                        surfaces.insert(id.clone(), SharedSurface::new(&id));
                    }
                    let Some(surface) = surfaces.get(&id) else { return };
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
                    surface.roomy.set(if OVERLAY_SEATS.with_borrow(|seats| seats.contains(&id.as_str())) {
                        measure_shared(runtime, surface).is_none_or(|(width, height)| width >= 1.0 && height >= 1.0)
                    } else {
                        f32::from(bounds.size.width) >= 2.0 && f32::from(bounds.size.height) >= 2.0
                    });
                    surface.painted.set(true);
                    surface.last_painted.set(crate::platform::date_now());
                    surface.bounds.set(visible.then_some(visible_bounds));
                });
            });
        },
    )
    .size_full()
}

/// A window-sized surface for overlay slots: only the rectangles its content
/// paints are visible and take input.
pub(crate) fn overlay(id: &'static str, slot: &'static str) -> impl IntoElement {
    OVERLAY_SEATS.with_borrow_mut(|seats| {
        if !seats.contains(&id) {
            seats.push(id);
        }
    });
    let content = serde_json::json!({ "kind": "slot", "slot": slot }).to_string();
    div().absolute().inset_0().child(surface(id.to_owned(), content))
}
