use dsh_host::{
    desktop_runtime,
    supervisor::{BackendController, BackendState, HostLaunch, ProcessBackend},
};
use std::{path::PathBuf, process::ExitCode, time::Duration};

pub(super) fn run() -> ExitCode {
    match launch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("dsh-native: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn launch() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let preview = match args.next() {
        None => false,
        Some(arg) if arg == "--window-preview" => true,
        Some(arg) => anyhow::bail!("unexpected argument {}", arg.to_string_lossy()),
    };

    let app_data = std::env::var_os("APPDATA")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| anyhow::anyhow!("APPDATA does not name an absolute directory"))?;
    let app_dir = app_data.join("DeepSeek Harness GPUI");
    let profile_root = if preview { app_dir.join("window-preview") } else { app_dir };
    // SAFETY: this runs before creating the runtime or any other thread.
    unsafe {
        std::env::set_var("DSH_DESKTOP_USER_DATA_DIR", &profile_root);
        if !preview {
            std::env::set_var("DSH_HOME", &profile_root);
            std::env::set_var("DSH_TELEMETRY_DISABLED", "1");
            std::env::set_var("DSH_TELEMETRY_MODE", "DISABLED");
            std::env::set_var("DSH_WINDOWS_NATIVE_DESKTOP", "1");
            std::env::set_var("DSH_WINDOWS_PROTECT_CREDENTIALS", "1");
        }
    }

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
    if !preview {
        dsh::init_tracing();
    }
    gpui_platform::install();
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    if preview {
        dsh_gpui_web::run_native_bootstrapped(
            std::future::pending(),
            runtime.handle().clone(),
            profile_root,
            || {},
        );
        return Ok(());
    }

    std::fs::create_dir_all(&profile_root)?;
    let Some((_profile_owner, activations)) =
        runtime.block_on(dsh_host::windows::claim_profile(&profile_root))?
    else {
        return Ok(());
    };
    let runtime_dir = desktop_runtime::discover_runtime_dir();
    let bundled_node = runtime_dir.join("node.exe");
    let mut host_env = vec![
        ("PATH".into(), dsh_host::windows_environment::desktop_path()?),
        // Config expressions can resolve packaged dependencies through
        // CommonJS from the separate, writable profile directory.
        ("NODE_PATH".into(), runtime_dir.join("node_modules").into_os_string()),
        ("DSH_DESKTOP_RUNTIME_DIR".into(), runtime_dir.clone().into_os_string()),
    ];
    if std::env::var_os("DSH_NODE_EXECUTABLE").is_none() && bundled_node.is_file() {
        host_env.push(("DSH_NODE_EXECUTABLE".into(), bundled_node.into_os_string()));
    }
    let project_dir = profile_root.join("profiles").join("desktop");
    let program = std::env::var_os("DSH_DESKTOP_HOST")
        .map(PathBuf::from)
        .unwrap_or(std::env::current_exe()?.with_file_name("dsh.exe"));
    host_env.extend([
        ("DSH_DESKTOP_PROJECT_DIR".into(), project_dir.clone().into_os_string()),
        ("DSH_WEB_STATE_DIR".into(), project_dir.join("desktop-backend").into_os_string()),
    ]);
    let launch = HostLaunch {
        program: program.canonicalize()?,
        args: vec![
            "desktop-host".into(),
            runtime_dir.clone().into_os_string(),
            project_dir.clone().into_os_string(),
        ],
        env: host_env,
        cwd: Some(project_dir.clone()),
    };
    let backend = BackendController::new(
        move |generation, failure| ProcessBackend::new(launch.clone(), generation, failure),
        |state| match state {
            BackendState::Error { message } => log::warn!("desktop Host: {message}"),
            state => log::debug!("desktop Host state: {state:?}"),
        },
    );
    let startup = backend.clone();
    let profile = project_dir.clone();
    let wait = async move {
        tokio::time::timeout(Duration::from_secs(600), startup.start(async {
            tokio::task::spawn_blocking(move || desktop_runtime::ensure_project_profile(&profile))
                .await
                .map_err(|error| dsh_host::supervisor::HostFailure::Spawn(error.to_string()))?
                .map_err(|error| dsh_host::supervisor::HostFailure::Spawn(error.to_string()))
        }))
        .await
        .map_err(|_| "desktop backend did not start".to_owned())?
        .map_err(|error| error.to_string())?;
        let (_, host) = startup.host().ok_or_else(|| "desktop Host exited during startup".to_owned())?;
        let process = host.process().ok_or_else(|| "desktop Host process is missing".to_owned())?;
        let ready = process.ready().await.map_err(|error| error.to_string())?;
        dsh_gpui_web::mark("backend.ready");
        Ok((ready.url, ready.authentication_cookie))
    };
    dsh_gpui_web::run_windows_bootstrapped(
        wait,
        runtime.handle().clone(),
        project_dir,
        move || {
            if let Err(error) = runtime.block_on(backend.close()) {
                log::warn!("{error}");
            }
        },
        activations,
    );
    Ok(())
}
