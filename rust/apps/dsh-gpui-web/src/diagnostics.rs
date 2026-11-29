//! Console logging and the `window.dshGpui` diagnostics hook.

use std::fmt::Write as _;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

/// Bytes in one wasm linear-memory page.
const WASM_PAGE_BYTES: usize = 65_536;

/// Current wasm linear-memory size in bytes.
pub(crate) fn linear_memory_bytes() -> usize {
    core::arch::wasm32::memory_size(0) * WASM_PAGE_BYTES
}

struct ConsoleLogger;

impl log::Log for ConsoleLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = JsValue::from_str(&format!("[{}] {}", record.target(), record.args()));
        match record.level() {
            log::Level::Error => web_sys::console::error_1(&message),
            log::Level::Warn => web_sys::console::warn_1(&message),
            _ => web_sys::console::log_1(&message),
        }
    }

    fn flush(&self) {}
}

static LOGGER: ConsoleLogger = ConsoleLogger;

/// Routes `log` records to the browser console and panics to `console.error`.
pub(crate) fn init_logging() {
    console_error_panic_hook::set_once();
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

/// JSON report of linear memory and renderer counters, in bytes.
pub(crate) fn report() -> String {
    let stats = gpui::web::last_renderer_stats();
    let mut json = String::with_capacity(512);
    write!(
        json,
        "{{\"linearMemoryBytes\":{},\"frames\":{},\"drawCalls\":{},\"uploadedBytes\":{},\
         \"gpuBufferBytes\":{},\"gpuAtlasTextureBytes\":{},\"gpuPathTargetBytes\":{},\
         \"scratchCapacityBytes\":{},\"atlasTextures\":[{},{}],\"atlasTiles\":{},\
         \"atlasEvictedTiles\":{}}}",
        linear_memory_bytes(),
        stats.frames,
        stats.draw_calls,
        stats.uploaded_bytes,
        stats.gpu_buffer_bytes,
        stats.gpu_atlas_texture_bytes,
        stats.gpu_path_target_bytes,
        stats.scratch_capacity_bytes,
        stats.atlas_textures[0],
        stats.atlas_textures[1],
        stats.atlas_tiles,
        stats.atlas_evicted_tiles,
    )
    .expect("writing to a String cannot fail");
    json
}

/// Installs `window.dshGpui.report()`, which smoke tests poll.
pub(crate) fn install_global_hook() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let hook = js_sys::Object::new();
    let report = Closure::<dyn Fn() -> String>::new(report);
    js_sys::Reflect::set(&hook, &"report".into(), report.as_ref().unchecked_ref())
        .expect("setting a property on a fresh object cannot fail");
    // The hook lives for the page.
    report.forget();
    js_sys::Reflect::set(&window, &"dshGpui".into(), &hook)
        .expect("setting window.dshGpui cannot fail");
}
