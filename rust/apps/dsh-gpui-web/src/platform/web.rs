//! Browser implementations of the platform API.

use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;

pub(crate) use gpui_platform::web::{
    RendererStats, draw_with_webgpu, last_renderer_stats as renderer_stats, webgpu_in_use as webgpu,
};

fn media_matches(query: &str) -> bool {
    web_sys::window()
        .and_then(|window| window.match_media(query).ok().flatten())
        .is_some_and(|media| media.matches())
}

/// The user asked the system to minimise motion.
pub(crate) fn reduced_motion() -> bool {
    media_matches("(prefers-reduced-motion: reduce)")
}

/// The system forces a high-contrast palette.
pub(crate) fn forced_colors() -> bool {
    media_matches("(forced-colors: active)")
}

/// Monotonic milliseconds for animation clocks.
pub(crate) fn now_ms() -> Option<f64> {
    web_sys::window()?.performance().map(|clock| clock.now())
}

/// Current wasm linear-memory size in bytes.
pub(crate) fn memory_bytes() -> usize {
    core::arch::wasm32::memory_size(0) * 65_536
}

/// Milliseconds since the Unix epoch.
/// The Web client has no quit stamp; interrupted turns end at their last event.
pub(crate) fn previous_quit_at() -> Option<i64> {
    None
}

/// Colours the page around the canvas, and the browser's own bars, like the
/// app's ground: a phone shows both, and the app's theme may differ from its own.
pub(crate) fn set_page_ground(color: gpui::Rgba) {
    let byte = |part: f32| (part * 255.0).round() as u8;
    let color = format!("#{:02x}{:02x}{:02x}", byte(color.r), byte(color.g), byte(color.b));
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    // The page's `style-src 'self'` refuses a `style` attribute, but not this.
    let root = document.document_element().and_then(|root| root.dyn_into::<web_sys::HtmlElement>().ok());
    for element in [root, document.body()].into_iter().flatten() {
        let _ = element.style().set_property("background", &color);
    }
    // One tag per system theme would pick by the phone's setting.
    while let Ok(Some(tag)) = document.query_selector("meta[name=theme-color][media]") {
        if tag.remove_attribute("media").is_err() {
            break;
        }
    }
    if let Ok(Some(tag)) = document.query_selector("meta[name=theme-color]") {
        let _ = tag.set_attribute("content", &color);
    }
}

/// Whether the main pointer is a finger, as on a phone or a tablet.
pub(crate) fn touch_device() -> bool {
    thread_local! {
        static TOUCH: bool = web_sys::window()
            .and_then(|window| window.match_media("(pointer: coarse)").ok().flatten())
            .is_some_and(|query| query.matches());
    }
    TOUCH.with(|touch| *touch)
}

pub(crate) fn date_now() -> f64 {
    js_sys::Date::now()
}

/// Today's date in the local time zone.
pub(crate) fn local_today() -> jiff::civil::Date {
    let now = js_sys::Date::new_0();
    jiff::civil::Date::new(
        now.get_full_year() as i16,
        (now.get_month() + 1) as i8,
        now.get_date() as i8,
    )
    .unwrap_or(jiff::civil::Date::constant(2000, 1, 1))
}

/// An ISO timestamp as local wall-clock time; `None` when it does not parse.
pub(crate) fn local_datetime(iso: &str) -> Option<jiff::civil::DateTime> {
    let date = js_sys::Date::new(&iso.into());
    if date.get_time().is_nan() {
        return None;
    }
    jiff::civil::DateTime::new(
        date.get_full_year() as i16,
        (date.get_month() + 1) as i8,
        date.get_date() as i8,
        date.get_hours() as i8,
        date.get_minutes() as i8,
        date.get_seconds() as i8,
        0,
    )
    .ok()
}

/// Local offset from UTC, in seconds east.
pub(crate) fn utc_offset_seconds() -> i64 {
    (-js_sys::Date::new_0().get_timezone_offset() * 60.0) as i64
}

/// IANA name of the local time zone.
pub(crate) fn system_zone_name() -> String {
    let options = js_sys::Intl::DateTimeFormat::new(&js_sys::Array::new(), &js_sys::Object::new())
        .resolved_options();
    js_sys::Reflect::get(&options, &"timeZone".into())
        .ok()
        .and_then(|zone| zone.as_string())
        .unwrap_or_else(|| "UTC".to_owned())
}


/// IANA zone names the browser knows.
pub(crate) fn time_zone_inventory() -> Option<Vec<String>> {
    let intl = js_sys::Reflect::get(&js_sys::global(), &"Intl".into()).ok()?;
    let function = js_sys::Reflect::get(&intl, &"supportedValuesOf".into()).ok()?;
    let list = function
        .dyn_into::<js_sys::Function>()
        .ok()?
        .call1(&intl, &"timeZone".into())
        .ok()?;
    Some(
        js_sys::Array::from(&list)
            .iter()
            .filter_map(|value| value.as_string())
            .collect(),
    )
}

/// The zone's locale-aware long generic name at `at` epoch milliseconds.
pub(crate) fn time_zone_name(zone: &str, locale: &str, at: i64) -> Option<String> {
    use wasm_bindgen::JsCast as _;
    let intl = js_sys::Reflect::get(&js_sys::global(), &"Intl".into()).ok()?;
    let constructor: js_sys::Function = js_sys::Reflect::get(&intl, &"DateTimeFormat".into())
        .ok()?
        .dyn_into()
        .ok()?;
    let options = js_sys::Object::new();
    js_sys::Reflect::set(&options, &"timeZone".into(), &zone.into()).ok()?;
    js_sys::Reflect::set(&options, &"timeZoneName".into(), &"longGeneric".into()).ok()?;
    let format: js_sys::Intl::DateTimeFormat =
        js_sys::Reflect::construct(&constructor, &js_sys::Array::of2(&locale.into(), &options))
            .ok()?
            .unchecked_into();
    let date = js_sys::Date::new(&(at as f64).into());
    format.format_to_parts(&date).iter().find_map(|part| {
        let field = |name: &str| {
            js_sys::Reflect::get(&part, &name.into())
                .ok()
                .and_then(|value| value.as_string())
        };
        (field("type")? == "timeZoneName").then(|| field("value"))?
    })
}

/// `value` of `unit` (`hour`, `minute` or `second`) in the locale's long words.
pub(crate) fn unit_text(value: u64, unit: &str, locale: &str) -> String {
    let options = js_sys::Object::new();
    for (key, setting) in [("style", "unit"), ("unit", unit), ("unitDisplay", "long")] {
        let _ = js_sys::Reflect::set(&options, &key.into(), &setting.into());
    }
    js_sys::Intl::NumberFormat::new(&js_sys::Array::of1(&locale.into()), &options)
        .format()
        .call1(&wasm_bindgen::JsValue::UNDEFINED, &(value as f64).into())
        .ok()
        .and_then(|text| text.as_string())
        .unwrap_or_else(|| format!("{value} {unit}"))
}


/// Epoch `seconds` as a locale date, in the browser's `medium` or `long` style.
pub(crate) fn format_date(seconds: u64, style: &str, locale: &str) -> String {
    let locales = js_sys::Array::of1(&locale.into());
    let options = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&options, &"dateStyle".into(), &style.into());
    js_sys::Intl::DateTimeFormat::new(&locales, &options)
        .format()
        .call1(
            &wasm_bindgen::JsValue::UNDEFINED,
            &wasm_bindgen::JsValue::from_f64(seconds as f64 * 1000.0),
        )
        .ok()
        .and_then(|value| value.as_string())
        .unwrap_or_default()
}

/// Locale-aware string ordering.
pub(crate) fn compare_strings(a: &str, b: &str, locale: &str) -> std::cmp::Ordering {
    let locales = js_sys::Array::of1(&locale.into());
    js_sys::Intl::Collator::new(&locales, &js_sys::Object::new())
        .compare()
        .call2(&wasm_bindgen::JsValue::UNDEFINED, &a.into(), &b.into())
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or_default()
        .partial_cmp(&0.0)
        .unwrap_or(std::cmp::Ordering::Equal)
}

/// The page's `localStorage`.
pub(crate) type Storage = web_sys::Storage;

pub(crate) fn local_storage() -> Option<Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Whether the UI lays out for the macOS window frame (traffic lights over
/// the top-left corner). A browser tab has none;
/// `localStorage["dsh-dev-frame"] = "darwin"` makes the browser build lay out
/// as the macOS app does, so the two can be compared with the strip present.
/// Whether `localStorage["dsh-dump-lines"]` asks gpui to log every shaped
/// line to the console, for comparing the browser's text with native's.
pub(crate) fn dump_shaped_lines() -> bool {
    local_storage()
        .and_then(|storage| storage.get_item("dsh-dump-lines").ok().flatten())
        .is_some_and(|value| value == "1")
}

pub(crate) fn darwin_frame() -> bool {
    thread_local! {
        static DARWIN: bool = local_storage()
            .and_then(|storage| storage.get_item("dsh-dev-frame").ok().flatten())
            .is_some_and(|value| value == "darwin");
    }
    DARWIN.with(|darwin| *darwin)
}

/// `navigator.platform`, such as `MacIntel` or `Win32`.
pub(crate) fn os_platform() -> String {
    web_sys::window()
        .and_then(|window| js_sys::Reflect::get(&window.navigator(), &"platform".into()).ok())
        .and_then(|value| value.as_string())
        .unwrap_or_default()
}

/// A uniform sample in `[0, 1)`.
pub(crate) fn random() -> f64 {
    js_sys::Math::random()
}


/// The application's mounted base URL.
pub(crate) fn page_base_url() -> Option<gpui::http_client::Url> {
    let href = web_sys::window()?.location().href().ok()?;
    gpui::http_client::Url::parse(&href).ok()?.join("/").ok()
}


/// Origin of the application document.
pub(crate) fn page_origin() -> String {
    web_sys::window()
        .and_then(|window| window.location().origin().ok())
        .unwrap_or_default()
}

thread_local! {
    static APP: std::cell::RefCell<Option<gpui::AsyncApp>> = const { std::cell::RefCell::new(None) };
}

/// Give platform services access to the app. Call once.
pub(crate) fn install(cx: &mut gpui::App) {
    APP.set(Some(cx.to_async()));
}

/// Run `f` with the app on a later turn; `false` before startup. Callers are
/// often event handlers that already borrow the app, so `f` never runs inside
/// the call.
pub(crate) fn with_app(f: impl FnOnce(&mut gpui::App) + 'static) -> bool {
    let Some(app) = APP.with_borrow(Clone::clone) else { return false };
    app.foreground_executor()
        .clone()
        .spawn(async move {
            let _ = app.update(f);
        })
        .detach();
    true
}

/// Run a local future on the platform's foreground event loop.
pub(crate) fn spawn_local(future: impl std::future::Future<Output = ()> + 'static) -> bool {
    wasm_bindgen_futures::spawn_local(future);
    true
}



/// A preopened browser tab used by the account sign-in flow.
pub(crate) struct BrowserPopup {
    window: web_sys::Window,
}

/// Preopen a tab during the user's click; popup blocking yields `None`.
pub(crate) fn preopen_popup() -> Option<BrowserPopup> {
    let window = web_sys::window()
        .and_then(|window| window.open_with_url_and_target("about:blank", "_blank").ok())
        .flatten()?;
    let _ = js_sys::Reflect::set(&window, &"opener".into(), &wasm_bindgen::JsValue::NULL);
    Some(BrowserPopup { window })
}

impl BrowserPopup {
    pub(crate) fn close(&self) {
        let _ = self.window.close();
    }

    pub(crate) fn closed(&self) -> bool {
        self.window.closed().unwrap_or(true)
    }

    pub(crate) fn navigate(&self, url: &str) {
        let _ = self.window.location().replace(url);
    }
}

/// Open the feedback questionnaire with the oracle's hidden context fields.
pub(crate) fn open_contact_form(base_url: &str, version: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Ok(url) = web_sys::Url::new(base_url) else {
        return;
    };
    let ratio = window.device_pixel_ratio();
    let screen = window.screen().ok();
    let width = screen.as_ref().and_then(|s| s.width().ok()).unwrap_or(0) as f64 * ratio;
    let height = screen.as_ref().and_then(|s| s.height().ok()).unwrap_or(0) as f64 * ratio;
    let mut device = window.navigator().user_agent().unwrap_or_default();
    if width > 0.0 && height > 0.0 {
        device.push_str(&format!(
            "; screen_resolution={}x{}",
            width.round(),
            height.round()
        ));
    }
    let params = url.search_params();
    for (name, value) in [
        ("uid", String::new()),
        ("source", String::new()),
        ("harness_version", version.to_owned()),
        ("device_info", device),
    ] {
        params.set(&format!("hide_{name}"), "1");
        params.delete(&format!("prefill_{name}"));
        if !value.is_empty() {
            params.set(&format!("prefill_{name}"), &value);
        }
    }
    let _ =
        window.open_with_url_and_target_and_features(&url.href(), "_blank", "noopener,noreferrer");
}

/// Audio input devices visible to the browser.
pub(crate) async fn enumerate_microphones() -> Vec<dsh_experimental_client_ui_voice_input::units::u077a::EnumeratedMicrophone> {
    use dsh_experimental_client_ui_voice_input::units::u077a::EnumeratedMicrophone;
    use wasm_bindgen::JsCast;

    let Some(devices) =
        web_sys::window().and_then(|window| window.navigator().media_devices().ok())
    else {
        return Vec::new();
    };
    let Ok(promise) = devices.enumerate_devices() else {
        return Vec::new();
    };
    let Ok(list) = wasm_bindgen_futures::JsFuture::from(promise).await else {
        return Vec::new();
    };
    js_sys::Array::from(&list)
        .iter()
        .filter_map(|item| item.dyn_into::<web_sys::MediaDeviceInfo>().ok())
        .filter(|info| info.kind() == web_sys::MediaDeviceKind::Audioinput)
        .map(|info| EnumeratedMicrophone {
            device_id: info.device_id(),
            group_id: info.group_id(),
            label: info.label(),
        })
        .collect()
}

/// Write one log line to the browser console.
pub(crate) fn console_log(level: log::Level, message: &str) {
    let message = wasm_bindgen::JsValue::from_str(message);
    match level {
        log::Level::Error => web_sys::console::error_1(&message),
        log::Level::Warn => web_sys::console::warn_1(&message),
        _ => web_sys::console::log_1(&message),
    }
}

/// Install the smoke-test diagnostics object on `window`.
pub(crate) fn install_diagnostics_hook(
    window_handle: gpui::AsyncWindowContext,
    report: fn() -> String,
    text_page: fn(u32),
    turn_rail: fn() -> String,
) {
    use wasm_bindgen::{JsCast, closure::Closure};

    let Some(window) = web_sys::window() else {
        return;
    };
    let hook = js_sys::Object::new();
    let report_hook = Closure::<dyn Fn() -> String>::new(report);
    js_sys::Reflect::set(&hook, &"report".into(), report_hook.as_ref().unchecked_ref())
        .expect("setting a property on a fresh object cannot fail");
    let repaint = Closure::<dyn FnMut()>::new(move || {
        let _ = window_handle.clone().update(|window, _| window.refresh());
    });
    js_sys::Reflect::set(&hook, &"repaint".into(), repaint.as_ref().unchecked_ref())
        .expect("setting a property on a fresh object cannot fail");
    let text_page_hook = Closure::<dyn Fn(u32)>::new(text_page);
    js_sys::Reflect::set(
        &hook,
        &"setTextPage".into(),
        text_page_hook.as_ref().unchecked_ref(),
    )
    .expect("setting a property on a fresh object cannot fail");
    let turn_rail_hook = Closure::<dyn Fn() -> String>::new(turn_rail);
    js_sys::Reflect::set(&hook, &"turnRail".into(), turn_rail_hook.as_ref().unchecked_ref())
        .expect("setting a property on a fresh object cannot fail");
    turn_rail_hook.forget();
    report_hook.forget();
    repaint.forget();
    text_page_hook.forget();
    js_sys::Reflect::set(&window, &"dshGpui".into(), &hook)
        .expect("setting window.dshGpui cannot fail");
}

/// Add one function to the diagnostics object.
pub(crate) fn install_pages_hook(report: fn() -> String) {
    use wasm_bindgen::{JsCast, closure::Closure};

    let Some(window) = web_sys::window() else {
        return;
    };
    let Ok(hook) = js_sys::Reflect::get(&window, &"dshGpui".into()) else {
        return;
    };
    if !hook.is_object() {
        return;
    }
    let report = Closure::<dyn Fn() -> String>::new(report);
    let _ = js_sys::Reflect::set(&hook, &"pages".into(), report.as_ref().unchecked_ref());
    report.forget();
}

/// The page URL's query, including its `?`; empty when there is none.
pub(crate) fn page_query() -> String {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default()
}

pub(crate) fn user_agent() -> String {
    web_sys::window().and_then(|window| window.navigator().user_agent().ok()).unwrap_or_default()
}

/// Whether the browser counts this page as encrypted; only then it offers a microphone.
pub(crate) fn secure_page() -> bool {
    web_sys::window().is_some_and(|window| window.is_secure_context())
}

/// Leave this page for another of the Host.
pub(crate) fn go_to(path: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.location().assign(path);
    }
}

pub(crate) fn reload() {
    if let Some(window) = web_sys::window() {
        let _ = window.location().reload();
    }
}

/// Whether the page's address ends in `fragment`, which it then loses.
pub(crate) fn take_fragment(fragment: &str) -> bool {
    let Some(location) = web_sys::window().map(|window| window.location()) else {
        return false;
    };
    let there = location.hash().is_ok_and(|hash| hash == fragment);
    if there {
        let _ = location.replace("#");
    }
    there
}

/// Whether the page was opened from its icon on the Home Screen. Another
/// address opens in a browser from there.
pub(crate) fn home_screen() -> bool {
    media_matches("(display-mode: standalone)")
}

/// Ends after `ms` milliseconds.
pub(crate) async fn sleep_ms(ms: i32) {
    let wait = js_sys::Promise::new(&mut |done, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
        }
    });
    let _ = JsFuture::from(wait).await;
}

/// Whether the browser shows none of this page, as in a tab behind another.
pub(crate) fn page_hidden() -> bool {
    web_sys::window().and_then(|window| window.document()).is_some_and(|document| document.hidden())
}

/// Reports from [`watch_page`]; they end when this is dropped.
pub(crate) struct PageWatch {
    window: web_sys::Window,
    document: web_sys::Document,
    listener: Closure<dyn FnMut()>,
}

impl Drop for PageWatch {
    fn drop(&mut self) {
        let callback = self.listener.as_ref().unchecked_ref();
        let _ = self.window.remove_event_listener_with_callback("focus", callback);
        let _ = self.document.remove_event_listener_with_callback("visibilitychange", callback);
    }
}

/// Tell `seen` whether the page is hidden, each time that changes and each time
/// the browser window gets the focus.
pub(crate) fn watch_page(mut seen: impl FnMut(bool) + 'static) -> Option<PageWatch> {
    let window = web_sys::window()?;
    let document = window.document()?;
    let page = document.clone();
    let listener = Closure::<dyn FnMut()>::new(move || seen(page.hidden()));
    let callback = listener.as_ref().unchecked_ref();
    let _ = window.add_event_listener_with_callback("focus", callback);
    let _ = document.add_event_listener_with_callback("visibilitychange", callback);
    Some(PageWatch { window, document, listener })
}

/// Whether a WebSocket to `url` opens within a few seconds.
pub(crate) async fn opens_socket(url: &str) -> bool {
    const PATIENCE_MS: i32 = 4000;
    let Ok(socket) = web_sys::WebSocket::new(url) else {
        return false;
    };
    let answer = js_sys::Promise::new(&mut |resolve, _| {
        let says = |opened: bool| -> js_sys::Function {
            resolve.bind1(&JsValue::UNDEFINED, &opened.into()).unchecked_into()
        };
        socket.set_onopen(Some(&says(true)));
        socket.set_onerror(Some(&says(false)));
        socket.set_onclose(Some(&says(false)));
        if let Some(window) = web_sys::window() {
            let _ = window
                .set_timeout_with_callback_and_timeout_and_arguments_0(&says(false), PATIENCE_MS);
        }
    });
    let opened = JsFuture::from(answer).await;
    socket.set_onopen(None);
    socket.set_onerror(None);
    socket.set_onclose(None);
    let _ = socket.close();
    opened.is_ok_and(|opened| opened == JsValue::TRUE)
}

/// How many pictures a second the browser takes from this page. `None` while it
/// takes none, as in a tab that is not shown.
pub(crate) async fn frame_rate() -> Option<f64> {
    const PICTURES: usize = 45;
    const PATIENCE_MS: i32 = 1000;
    let window = web_sys::window()?;
    let mut times = Vec::with_capacity(PICTURES);
    while times.len() < PICTURES {
        let next = js_sys::Promise::new(&mut |resolve, _| {
            let _ = window.request_animation_frame(&resolve);
            let _ = window
                .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, PATIENCE_MS);
        });
        // The timeout passes no time.
        times.push(JsFuture::from(next).await.ok()?.as_f64()?);
    }
    super::rate_of(&times)
}

/// Open an external URL in a new browser tab.
pub(crate) fn open_url(url: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.open_with_url_and_target(url, "_blank");
    }
}

/// Open an external URL in a new browser tab that cannot reach this page and is
/// not told its address.
pub(crate) fn open_url_apart(url: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.open_with_url_and_target_and_features(url, "_blank", "noopener,noreferrer");
    }
}

pub(crate) fn decode_uri_component(text: &str) -> Option<String> {
    js_sys::decode_uri_component(text).ok().map(String::from)
}

pub(crate) fn encode_uri_component(text: &str) -> String {
    js_sys::encode_uri_component(text).into()
}

/// Browser entry point exported by wasm-bindgen.
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    crate::app::start_web();
}
