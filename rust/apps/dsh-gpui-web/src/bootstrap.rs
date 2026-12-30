//! Supervised launch: the main window opens with the full app before the
//! supervised Host exists. Requests and event streams issued before the Host
//! is ready wait for it, and a submission waits for the session baselines the
//! Host serves. Native only.

use dsh_host::instance::Activation;
use gpui::{App, AppContext as _};

use crate::app::{self, Hero, pages};
use crate::transport::Connection;

/// Run the app against a supervised Host: `wait` resolves to the Host origin
/// and its auth cookie once the backend is ready, or to why it never will be;
/// `lost` resolves when a backend that was ready fails. Later launches send
/// their focus requests to `activations`.
pub fn run_native_bootstrapped(
    wait: impl std::future::Future<Output = Result<(String, String), String>> + Send + 'static,
    lost: impl std::future::Future<Output = String> + Send + 'static,
    runtime: tokio::runtime::Handle,
    mut activations: tokio::sync::mpsc::UnboundedReceiver<Activation>,
    profile_dir: std::path::PathBuf,
    on_quit: impl FnOnce() + 'static,
) {
    crate::fonts::prewarm();
    dsh_ui_prelude::assets::prewarm_brand_fonts();
    crate::mark("gpui.app.start");
    let application = gpui::Application::new().with_assets(dsh_ui_prelude::DshAssets::new());
    application.on_reopen(crate::platform::show_main_window);
    application
        .run(move |cx: &mut App| {
            crate::mark("gpui.callback");
            crate::diagnostics::init_logging();
            crate::mark("init.logging");
            crate::platform::plugin_index::configure(profile_dir.clone());
            crate::mark("init.plugin.index");
            crate::platform::install(cx);
            crate::mark("init.platform");
            app::init_ui(cx);
            crate::mark("init.ui");
            crate::transport::prepare(runtime.clone(), cx.foreground_executor().clone());
            crate::mark("init.transport");
            let on_quit = std::cell::RefCell::new(Some(on_quit));
            cx.on_app_quit(move |_| {
                if let Some(on_quit) = on_quit.borrow_mut().take() {
                    on_quit();
                }
                async {}
            })
            .detach();
            cx.spawn(async move |cx| {
                while let Some(Activation::Focus) = activations.recv().await {
                    if cx.update(crate::platform::show_main_window).is_err() {
                        break;
                    }
                }
            }).detach();
            // Settling from the runtime thread wakes every waiting request at
            // once; the window only hears about a startup failure.
            let (failed, failure) = futures::channel::oneshot::channel::<String>();
            let host_runtime = runtime.clone();
            runtime.spawn(async move {
                let error = match wait.await {
                    Ok((base_url, cookie)) => {
                        crate::transport::ready(Connection {
                            base_url,
                            cookie,
                            runtime: host_runtime,
                        });
                        lost.await
                    }
                    Err(error) => error,
                };
                crate::transport::fail(error.clone());
                let _ = failed.send(error);
            });
            let options = app::main_window_options(cx);
            #[cfg(target_os = "macos")]
            if std::env::var("DSH_NATIVE_WEB_CLIENT").as_deref() == Ok("1") {
                crate::platform::web_client_native::open(cx, options, failure);
                cx.activate(true);
                return;
            }
            crate::mark("window.open.start");
            let window = cx
                .open_window(options, |window, cx| {
                    crate::mark("window.root.start");
                    crate::diagnostics::install_global_hook(window.to_async(cx));
                    crate::platform::keep_main_window(window, cx);
                    crate::mark("window.hooks");
                    pages::install_pages_hook();
                    cx.new(|cx| Hero::new_before_host(window, cx))
                })
                .expect("opening the window failed");
            crate::mark("window.opened");
            crate::start_failure::attend(window.into(), failure, runtime.clone(), cx);
            cx.activate(true);
        });
}
