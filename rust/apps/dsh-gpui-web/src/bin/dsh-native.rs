//! Native DSH: the browser client's GPUI UI in a macOS window, backed by the
//! same supervised Host the desktop shells use.

#[cfg(not(target_arch = "wasm32"))]
#[path = "../../../dsh-gpui/src/launch.rs"]
#[allow(dead_code)]
mod launch;

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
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
