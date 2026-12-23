//! Desktop Host stub until the Windows control channel is available.

use std::{path::PathBuf, process::ExitCode};

pub(crate) fn serves_browser_page() -> bool {
    false
}

pub async fn run(
    _signals: crate::Signals,
    _runtime_dir: Option<PathBuf>,
    _project_dir: Option<PathBuf>,
) -> anyhow::Result<ExitCode> {
    anyhow::bail!("the desktop Host control channel is not available on Windows yet")
}
