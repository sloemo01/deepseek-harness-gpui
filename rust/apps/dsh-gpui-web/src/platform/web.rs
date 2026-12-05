//! Browser implementations of the platform API.

use wasm_bindgen::JsCast as _;

pub(crate) use gpui::web::{RendererStats, last_renderer_stats as renderer_stats};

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

/// Run a local future on the platform's foreground event loop.
pub(crate) fn spawn_local(future: impl std::future::Future<Output = ()> + 'static) -> bool {
    wasm_bindgen_futures::spawn_local(future);
    true
}

/// The page URL's query, including its `?`; empty when there is none.
pub(crate) fn page_query() -> String {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default()
}

/// Open an external URL in a new browser tab.
pub(crate) fn open_url(url: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.open_with_url_and_target(url, "_blank");
    }
}

pub(crate) fn decode_uri_component(text: &str) -> Option<String> {
    js_sys::decode_uri_component(text).ok().map(String::from)
}

pub(crate) fn encode_uri_component(text: &str) -> String {
    js_sys::encode_uri_component(text).into()
}
