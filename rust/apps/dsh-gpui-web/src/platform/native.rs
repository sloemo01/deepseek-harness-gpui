//! Native (macOS) implementations of the platform API.

use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

/// Renderer counters reported by diagnostics. The Metal renderer keeps none,
/// so every value stays zero natively.
#[derive(Default, Clone, Copy)]
pub(crate) struct RendererStats {
    pub frames: u64,
    pub draw_calls: u32,
    pub uploaded_bytes: usize,
    pub gpu_buffer_bytes: usize,
    pub gpu_atlas_texture_bytes: usize,
    pub gpu_path_target_bytes: usize,
    pub gpu_backdrop_target_bytes: usize,
    pub scratch_capacity_bytes: usize,
    pub atlas_textures: [usize; 2],
    pub atlas_tiles: usize,
    pub atlas_evicted_tiles: usize,
}

pub(crate) fn renderer_stats() -> RendererStats {
    RendererStats::default()
}

/// TODO(native): read NSWorkspace accessibilityDisplayShouldReduceMotion.
pub(crate) fn reduced_motion() -> bool {
    false
}

/// TODO(native): read NSWorkspace accessibilityDisplayShouldIncreaseContrast.
pub(crate) fn forced_colors() -> bool {
    false
}

pub(crate) fn now_ms() -> Option<f64> {
    static START: OnceLock<Instant> = OnceLock::new();
    Some(START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0)
}

pub(crate) fn memory_bytes() -> usize {
    0
}

thread_local! {
    static APP: RefCell<Option<gpui::AsyncApp>> = const { RefCell::new(None) };
}

/// Give platform services access to the app. Call once on the main thread.
pub(crate) fn install(cx: &gpui::App) {
    APP.with_borrow_mut(|slot| *slot = Some(cx.to_async()));
}

fn with_app(f: impl FnOnce(&mut gpui::App)) -> bool {
    APP.with_borrow(|app| app.as_ref().map(|app| app.update(f).is_ok()))
        .unwrap_or(false)
}

pub(crate) fn copy_text(text: &str) -> bool {
    let item = gpui::ClipboardItem::new_string(text.to_owned());
    with_app(|cx| cx.write_to_clipboard(item))
}

pub(crate) fn date_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

pub(crate) fn local_today() -> jiff::civil::Date {
    jiff::ZonedDateTime::now().date()
}

pub(crate) fn local_datetime(iso: &str) -> Option<jiff::civil::DateTime> {
    let at: jiff::Timestamp = iso.parse().ok()?;
    Some(at.to_zoned_datetime(jiff::tz::TimeZone::system()).datetime())
}

pub(crate) fn utc_offset_seconds() -> i64 {
    i64::from(jiff::tz::TimeZone::system().to_offset(jiff::Timestamp::now()).seconds())
}

pub(crate) fn system_zone_name() -> String {
    jiff::tz::TimeZone::system()
        .iana_name()
        .map_or_else(|| "UTC".to_owned(), str::to_owned)
}

/// Matches `Intl.NumberFormat` unit style "long" for the shipped locales.
pub(crate) fn unit_text(value: u64, unit: &str, locale: &str) -> String {
    if locale.starts_with("zh") {
        let word = match unit {
            "hour" => "小时",
            "minute" => "分钟",
            _ => "秒",
        };
        return format!("{value}{word}");
    }
    let plural = if value == 1 { "" } else { "s" };
    format!("{value} {unit}{plural}")
}
