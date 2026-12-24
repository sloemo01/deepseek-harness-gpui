use std::{path::PathBuf, process::ExitCode};

pub(super) fn run() -> ExitCode {
    match preview() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("dsh-native: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn preview() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--window-preview")) {
        anyhow::bail!("desktop startup is not available on Windows yet. Use --window-preview to open the native first-run window.");
    }

    let app_data = std::env::var_os("APPDATA")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| anyhow::anyhow!("APPDATA does not name an absolute directory"))?;
    let preview_dir = app_data.join("DeepSeek Harness GPUI").join("window-preview");
    // SAFETY: this runs before creating the runtime or any other thread.
    unsafe { std::env::set_var("DSH_DESKTOP_USER_DATA_DIR", &preview_dir) };

    if let Some(theme) = args.next() {
        match theme.to_str() {
            Some("--light") => gpui_platform::set_windows_preview_theme(false),
            Some("--dark") => gpui_platform::set_windows_preview_theme(true),
            _ => anyhow::bail!("expected --light or --dark after --window-preview"),
        }
    }
    anyhow::ensure!(args.next().is_none(), "too many window preview arguments");

    static LOGGER: super::StderrLogger = super::StderrLogger;
    let level = std::env::var("DSH_LOG")
        .ok()
        .and_then(|level| level.parse().ok())
        .unwrap_or(log::LevelFilter::Warn);
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(level);
    }
    dsh_gpui_web::mark("process.start");
    gpui_platform::install();
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    dsh_gpui_web::run_native_bootstrapped(
        std::future::pending(),
        runtime.handle().clone(),
        preview_dir,
        || {},
    );
    Ok(())
}
