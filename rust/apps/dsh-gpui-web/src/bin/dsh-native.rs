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
    static LOGGER: StderrLogger = StderrLogger;
    let level = std::env::var("DSH_LOG")
        .ok()
        .and_then(|level| level.parse().ok())
        .unwrap_or(log::LevelFilter::Warn);
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(level);
    }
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
    let mut launch = match launch::Launch::claim() {
        launch::Startup::Owner(launch) => launch,
        launch::Startup::Forwarded => return,
    };
    let _ = launch.activations();
    let _ = launch.backend_states();
    if let Some(error) = launch.backend_error() {
        eprintln!("dsh-native: {error}");
        std::process::exit(1);
    }
    launch.start_backend();
    let backend = launch.backend().expect("backend exists without a launch error");
    let runtime = launch.runtime_handle();
    let ready = runtime.block_on(async move {
        let mut attempts = 0_u32;
        let (_, process_backend) = loop {
            if let Some(host) = backend.host() {
                break host;
            }
            attempts += 1;
            // The first run installs the plugin payload before the Host
            // exists, which can take minutes.
            if attempts > 6_000 {
                return Err("desktop backend did not start".to_owned());
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        };
        let process = process_backend
            .process()
            .ok_or("desktop host process is not ready")?;
        process.ready().await.map_err(|error| error.to_string())
    });
    let ready = match ready {
        Ok(ready) => ready,
        Err(error) => {
            eprintln!("dsh-native: {error}");
            runtime.block_on(launch.quit());
            std::process::exit(1);
        }
    };
    eprintln!("dsh-native: host ready at {}", ready.url);
    dsh_gpui_web::run_native(ready.url, ready.authentication_cookie, runtime.clone(), move || {
        runtime.block_on(launch.quit());
    });
}
