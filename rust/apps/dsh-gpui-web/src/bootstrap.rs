//! Supervised launch: the main window opens with the full app before the
//! supervised Host exists. Requests and event streams issued before the Host
//! is ready wait for it, and a submission waits for the session baselines the
//! Host serves. Native only.

use gpui::{App, AppContext as _, PromptLevel};

use crate::app::{self, Hero, pages};
use crate::transport::Connection;

/// Run the app against a supervised Host: `wait` resolves to the Host origin
/// and its auth cookie once the backend is ready, or to why it never will be.
pub fn run_native_bootstrapped(
    wait: impl std::future::Future<Output = Result<(String, String), String>> + Send + 'static,
    runtime: tokio::runtime::Handle,
    profile_dir: std::path::PathBuf,
    on_quit: impl FnOnce() + 'static,
) {
    run(wait, runtime, profile_dir, on_quit, None);
}

#[cfg(windows)]
pub fn run_windows_bootstrapped(
    wait: impl std::future::Future<Output = Result<(String, String), String>> + Send + 'static,
    runtime: tokio::runtime::Handle,
    profile_dir: std::path::PathBuf,
    on_quit: impl FnOnce() + 'static,
    activations: tokio::sync::mpsc::Receiver<()>,
) {
    run(wait, runtime, profile_dir, on_quit, Some(activations));
}

fn run(
    wait: impl std::future::Future<Output = Result<(String, String), String>> + Send + 'static,
    runtime: tokio::runtime::Handle,
    profile_dir: std::path::PathBuf,
    on_quit: impl FnOnce() + 'static,
    activations: Option<tokio::sync::mpsc::Receiver<()>>,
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
            if let Some(mut activations) = activations {
                cx.spawn(async move |cx| {
                    while activations.recv().await.is_some() {
                        if cx.update(crate::platform::show_main_window).is_err() {
                            break;
                        }
                    }
                })
                .detach();
            }
            let on_quit = std::cell::RefCell::new(Some(on_quit));
            cx.on_app_quit(move |_| {
                if let Some(on_quit) = on_quit.borrow_mut().take() {
                    on_quit();
                }
                async {}
            })
            .detach();
            // Settling from the runtime thread wakes every waiting request at
            // once; the window only hears about a startup failure.
            let (failed, failure) = futures::channel::oneshot::channel::<String>();
            let host_runtime = runtime.clone();
            runtime.spawn(async move {
                match wait.await {
                    Ok((base_url, cookie)) => crate::transport::ready(Connection {
                        base_url,
                        cookie,
                        runtime: host_runtime,
                    }),
                    Err(error) => {
                        crate::transport::fail(error.clone());
                        let _ = failed.send(error);
                    }
                }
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
            cx.spawn(async move |cx| {
                let Ok(error) = failure.await else {
                    return;
                };
                eprintln!("dsh-native: {error}");
                let _ = window.update(cx, |_, window, cx| {
                    let _ = window.prompt(
                        PromptLevel::Critical,
                        "DSH could not start its backend",
                        Some(&error),
                        &["OK"],
                        cx,
                    );
                });
            })
            .detach();
            cx.activate(true);
        });
}
