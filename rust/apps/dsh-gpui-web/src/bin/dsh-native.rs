//! Native DSH: the browser client's GPUI UI in a macOS window, backed by the
//! same supervised Host the desktop shells use.

#[cfg(not(target_arch = "wasm32"))]
#[path = "../../../dsh-gpui/src/launch.rs"]
#[allow(dead_code)]
mod launch;

#[cfg(target_arch = "wasm32")]
fn main() {}

/// Writes `log` records to stderr, which the app bundle sends to its log.
/// `DSH_LOG` picks the level (`error`, `warn`, `info`, `debug`; default `warn`).
#[cfg(not(target_arch = "wasm32"))]
struct StderrLogger;

#[cfg(not(target_arch = "wasm32"))]
impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("[{}] {}: {}", record.level(), record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    for (index, arg) in args.iter().enumerate() {
        #[cfg(target_os = "macos")]
        if let Some(key) = match arg.as_str() {
            "--snap" => Some("DSH_NATIVE_SNAP"),
            "--tree" => Some("DSH_NATIVE_TREE"),
            "--frame-dir" => Some("DSH_NATIVE_FRAME_DIR"),
            "--replay" => Some("DSH_NATIVE_REPLAY"),
            _ => None,
        } {
            let Some(path) = args.get(index + 1).filter(|path| !path.is_empty() && !path.starts_with("--")) else {
                eprintln!("dsh-native: {arg} needs a path");
                std::process::exit(2);
            };
            unsafe { std::env::set_var(key, path) };
        }
        if arg == "--host-child" {
            unsafe { std::env::set_var("DSH_NATIVE_HOST_CHILD", "1") };
        }
        if arg == "--launch-trace" && index + 1 < args.len() {
            unsafe {
                std::env::set_var("DSH_LAUNCH_TRACE", &args[index + 1]);
            }
        }
        if arg == "--launch-trace-quit" && index + 1 < args.len() {
            if let Ok(millis) = args[index + 1].parse::<u64>() {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(millis));
                    std::process::exit(0);
                });
            }
        }
    }
    dsh_gpui_web::mark("process.start");
    static LOGGER: StderrLogger = StderrLogger;
    let level = std::env::var("DSH_LOG")
        .ok()
        .and_then(|level| level.parse().ok())
        .unwrap_or(log::LevelFilter::Warn);
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(level);
    }
    dsh::init_tracing();
    // Development: attach to a running Host (such as `dsh-web`) instead of
    // supervising one, so this window and a browser show the same sessions
    // and settings. The cookie file holds the Host's `name=value` auth cookie.
    if let (Some(url), Some(cookie_file)) = (
        std::env::var_os("DSH_NATIVE_ATTACH_URL"),
        std::env::var_os("DSH_NATIVE_ATTACH_COOKIE_FILE"),
    ) {
        let cookie = match std::fs::read_to_string(&cookie_file) {
            Ok(cookie) => cookie.trim().to_owned(),
            Err(error) => {
                eprintln!("dsh-native: cookie file: {error}");
                std::process::exit(1);
            }
        };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let url = url.to_string_lossy().trim_end_matches('/').to_owned();
        eprintln!("dsh-native: attached to {url}");
        dsh_gpui_web::run_native(url, cookie, runtime.handle().clone(), move || drop(runtime));
        return;
    }
    dsh_gpui_web::mark("launch.claim.start");
    let mut launch = match launch::Launch::claim() {
        launch::Startup::Owner(launch) => launch,
        launch::Startup::Forwarded => return,
    };
    dsh_gpui_web::mark("launch.claimed");
    let _ = launch.activations();
    let mut states = launch.backend_states();
    if let Some(error) = launch.backend_error() {
        eprintln!("dsh-native: {error}");
        std::process::exit(1);
    }
    launch.start_backend();
    dsh_gpui_web::mark("backend.spawned");
    let backend = launch.backend().expect("backend exists without a launch error");
    let runtime = launch.runtime_handle();
    // The first run installs the plugin payload before the Host exists, which
    // can take minutes; the window opens immediately and shows the splash
    // until this resolves.
    let wait = async move {
        // Each backend state change wakes this; the host is available once
        // the controller reports it ready.
        let ready = async {
            loop {
                if let Some(host) = backend.host() {
                    break host;
                }
                match states.as_mut() {
                    Some(states) => {
                        if states.recv().await.is_none() {
                            std::future::pending::<()>().await
                        }
                    }
                    None => std::future::pending::<()>().await,
                }
            }
        };
        let (_, host) = tokio::time::timeout(std::time::Duration::from_secs(600), ready)
            .await
            .map_err(|_| "desktop backend did not start".to_owned())?;
        let ready = host.ready().await.map_err(|error| error.to_string())?;
        eprintln!("dsh-native: host ready at {}", ready.url);
        Ok((ready.url, ready.authentication_cookie))
    };
    let profile_dir = dsh_host::desktop_runtime::layout(&launch::instance_directory()).project_dir;
    dsh_gpui_web::run_native_bootstrapped(wait, runtime.clone(), profile_dir, move || {
        runtime.block_on(launch.quit());
    });
}
