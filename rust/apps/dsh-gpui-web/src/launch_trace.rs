//! Env-gated launch timing marks for native startup benchmarks.
//!
//! Pass `dsh-native --launch-trace <jsonl>` to record:
//! - `input.ready`: composer construction.
//! - `focus.ready`: the main composer's first focus-in event.
//! - `shell.live`: the first presented scene with an open,
//!   backend-reconciled sidebar containing a real session row.
//! - `content.live`: transcript row rendering, not sidebar readiness.
//! - `scroll.presented`: presentation after a replayed scroll event.

use std::io::Write as _;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

static SHELL_LIVE: AtomicBool = AtomicBool::new(false);
static FOCUS_READY: AtomicBool = AtomicBool::new(false);

fn path() -> Option<&'static str> {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    PATH.get_or_init(|| std::env::var("DSH_LAUNCH_TRACE").ok().filter(|path| !path.is_empty()))
        .as_deref()
}

pub(crate) fn enabled() -> bool {
    path().is_some()
}

pub(crate) fn observe_shell_frame(window: &mut gpui::Window) {
    if enabled() && !SHELL_LIVE.load(Ordering::Relaxed) {
        window.observe_scene_presentation(|| {
            if !SHELL_LIVE.swap(true, Ordering::Relaxed) {
                mark("shell.live");
            }
        });
    }
}

pub(crate) fn composer_focused() {
    if !FOCUS_READY.swap(true, Ordering::Relaxed) {
        mark("focus.ready");
    }
}

pub fn mark(event: &str) {
    let Some(path) = path() else { return };
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default();
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let row = format!("{{\"event\":\"{event}\",\"time\":{millis}}}\n");
        let _ = file.write_all(row.as_bytes());
    }
}
