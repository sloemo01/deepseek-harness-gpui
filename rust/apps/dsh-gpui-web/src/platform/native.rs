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

pub(crate) fn with_app(f: impl FnOnce(&mut gpui::App)) -> bool {
    with_app_value(f).is_some()
}

/// Run `f` with the app; `None` before startup or after shutdown.
pub(crate) fn with_app_value<R>(f: impl FnOnce(&mut gpui::App) -> R) -> Option<R> {
    APP.with_borrow(|app| app.as_ref().and_then(|app| app.update(f).ok()))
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

/// `localStorage` for the native app: one JSON object per profile, written
/// through on every change.
pub(crate) struct Storage(());

#[derive(Debug)]
pub(crate) struct StorageError(String);

struct StorageFile {
    path: std::path::PathBuf,
    items: std::collections::BTreeMap<String, String>,
}

static STORAGE: OnceLock<std::sync::Mutex<StorageFile>> = OnceLock::new();

fn storage_file() -> &'static std::sync::Mutex<StorageFile> {
    STORAGE.get_or_init(|| {
        let directory = std::env::var_os("DSH_DESKTOP_USER_DATA_DIR")
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                let home = std::env::var_os("HOME").map_or_else(std::env::temp_dir, Into::into);
                std::path::PathBuf::from(home).join("Library/Application Support/dsh-native")
            });
        let path = directory.join("local-storage.json");
        let items = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        std::sync::Mutex::new(StorageFile { path, items })
    })
}

impl StorageFile {
    fn save(&self) -> Result<(), StorageError> {
        let error = |error: std::io::Error| StorageError(error.to_string());
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(error)?;
        }
        let bytes = serde_json::to_vec(&self.items).map_err(|e| StorageError(e.to_string()))?;
        let temporary = self.path.with_extension("json.tmp");
        std::fs::write(&temporary, bytes).map_err(error)?;
        std::fs::rename(&temporary, &self.path).map_err(error)
    }
}

impl Storage {
    pub(crate) fn get_item(&self, key: &str) -> Result<Option<String>, StorageError> {
        Ok(storage_file().lock().unwrap().items.get(key).cloned())
    }

    pub(crate) fn set_item(&self, key: &str, value: &str) -> Result<(), StorageError> {
        let mut file = storage_file().lock().unwrap();
        if file.items.get(key).map(String::as_str) == Some(value) {
            return Ok(());
        }
        file.items.insert(key.to_owned(), value.to_owned());
        file.save()
    }

    pub(crate) fn remove_item(&self, key: &str) -> Result<(), StorageError> {
        let mut file = storage_file().lock().unwrap();
        if file.items.remove(key).is_some() {
            file.save()?;
        }
        Ok(())
    }
}

pub(crate) fn local_storage() -> Option<Storage> {
    Some(Storage(()))
}

/// Whether the UI lays out for the macOS window frame (traffic lights over
/// the top-left corner; the system hides them in full screen).
/// Whether `DSH_DUMP_LINES=1` asks gpui to log every shaped line to stderr,
/// for comparing native text with the browser's.
pub(crate) fn dump_shaped_lines() -> bool {
    std::env::var_os("DSH_DUMP_LINES").is_some_and(|value| value == "1")
}

pub(crate) fn darwin_frame() -> bool {
    cfg!(target_os = "macos")
}

pub(crate) fn os_platform() -> String {
    if cfg!(target_os = "macos") {
        "MacIntel"
    } else if cfg!(target_os = "windows") {
        "Win32"
    } else {
        "Linux x86_64"
    }
    .to_owned()
}

pub(crate) fn random() -> f64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(Instant::now().elapsed().as_nanos());
    (hasher.finish() >> 11) as f64 / (1u64 << 53) as f64
}

pub(crate) fn page_query() -> String {
    String::new()
}

pub(crate) fn open_url(url: &str) {
    let url = url.to_owned();
    with_app(move |cx| cx.open_url(&url));
}

pub(crate) fn decode_uri_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `encodeURIComponent`: everything but `A-Z a-z 0-9 - _ . ! ~ * ' ( )` is
/// percent-encoded as UTF-8.
pub(crate) fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Show a finished download in Finder.
pub(crate) fn reveal_downloaded(path: &std::path::Path) {
    let path = path.to_owned();
    with_app(move |cx| cx.reveal_path(&path));
}
