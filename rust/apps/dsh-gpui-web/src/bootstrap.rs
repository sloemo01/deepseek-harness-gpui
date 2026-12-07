//! Supervised launch: the main window opens with the full app before the
//! supervised Host exists. Requests and event streams issued before the Host
//! is ready wait for it, and a submission waits for the session baselines the
//! Host serves. Native only.

use std::path::Path;

use gpui::{App, AppContext as _, PromptLevel};

use crate::app::{self, Hero, pages};
use crate::transport::Connection;

fn install_plugin_tier_index(profile_dir: &Path) {
    let started = std::time::Instant::now();
    match dsh_host_plugin_inventory::tier_index::read_binary(profile_dir) {
        Ok(Some(bytes)) => match crate::platform::plugin_index_native::install(bytes) {
            Ok(()) => log::debug!(
                "plugin tier index: {} plugins in {} µs",
                crate::platform::plugin_index_native::plugin_count(),
                started.elapsed().as_micros()
            ),
            Err(error) => log::warn!("plugin tier index is invalid: {error}"),
        },
        Ok(None) => log::debug!("plugin tier index is absent"),
        Err(error) => log::warn!("plugin tier index cannot load: {error}"),
    }
}

/// Run the app against a supervised Host: `wait` resolves to the Host origin
/// and its auth cookie once the backend is ready, or to why it never will be.
pub fn run_native_bootstrapped(
    wait: impl std::future::Future<Output = Result<(String, String), String>> + Send + 'static,
    runtime: tokio::runtime::Handle,
    profile_dir: std::path::PathBuf,
    on_quit: impl FnOnce() + 'static,
) {
    gpui::Application::new()
        .with_assets(dsh_ui_prelude::DshAssets::new())
        .run(move |cx: &mut App| {
            crate::diagnostics::init_logging();
            install_plugin_tier_index(&profile_dir);
            crate::platform::install(cx);
            app::init_ui(cx);
            crate::transport::prepare(runtime.clone(), cx.foreground_executor().clone());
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
            let window = cx
                .open_window(options, |window, cx| {
                    crate::diagnostics::install_global_hook(window.to_async(cx));
                    pages::install_pages_hook();
                    cx.new(|cx| Hero::new_before_host(window, cx))
                })
                .expect("opening the window failed");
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
