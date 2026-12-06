//! Env-gated launch timing marks for native startup benchmarks.

use std::io::Write as _;
use std::sync::OnceLock;

fn path() -> Option<&'static str> {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    PATH.get_or_init(|| std::env::var("DSH_LAUNCH_TRACE").ok().filter(|path| !path.is_empty()))
        .as_deref()
}

pub fn mark(event: &str) {
    let Some(path) = path() else { return };
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default();
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{{\"event\":\"{event}\",\"time\":{millis}}}");
    }
}
