//! Web-runtime startup surface integration for native Host launchers.
//!
//! Oracle: `packages/bundle/web-app/src/index.ts`. The composition decides
//! `printUrl` and `openBrowser`; this module applies those decisions only
//! after the launcher-owned socket is bound, because the Rust migration splits
//! the oracle's combined webserver/transport ownership at that boundary.

use dsh_bundle_web_app::units::u099c::{
    WebAppConfig, WebEntryUrl as PolicyWebEntryUrl, browser_handoff_warning, opening_browser_line,
    plan_startup_announcement, should_handoff_browser,
};
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade};
use dsh_host_webserver::units::u007c::{RegistrationGuard, WebEntryUrl, WebServer};
use std::io::{self, Write};
use std::process::Stdio;
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;

/// Captured launcher diagnostics are bounded while the pipe continues to be
/// drained, so a noisy platform opener cannot grow Host memory without bound.
const BROWSER_STDERR_CAPTURE_BYTES: usize = 4 * 1024;

/// How long the start waits for the plugins' links.
const PLUGIN_LINKS_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Where the launcher's output ends up.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// In front of the person who started it.
    Terminal,
    /// In a file that stays. The app's own link opens it with full rights, so
    /// no link is written there.
    LogFile,
}

pub struct StartupSurfaceGuard {
    /// The links plugins added, for as long as the server advertises them.
    _plugin_links: Option<RegistrationGuard>,
    browser: Option<BrowserHandoffGuard>,
}

struct BrowserHandoffGuard {
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for BrowserHandoffGuard {
    fn drop(&mut self) {
        self.cancel.cancel();
        // Dropping the tokio Child inside the aborted task kills the platform
        // launcher because the command uses kill_on_drop. This is the RAII
        // counterpart of the oracle's startup AbortController.
        self.task.abort();
    }
}

/// Whether the inherited launch environment proves an SSH launch. Oracle:
/// `launchedThroughSsh`; a non-empty inherited connection or tty variable
/// suppresses only the browser handoff, never URL printing.
pub fn process_launched_through_ssh() -> bool {
    ["SSH_CONNECTION", "SSH_TTY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// Collect entries and compute the exact oracle startup plan. Collection is
/// skipped when neither printing nor handoff is enabled, matching the oracle's
/// outer `if (config.printUrl || handoffBrowser)` gate.
pub(crate) fn collect_startup_surface(
    config: &WebAppConfig,
    advertised_url: &str,
    webserver: &WebServer,
    ssh_launch: bool,
) -> Option<dsh_bundle_web_app::units::u099c::StartupAnnouncement> {
    if !config.print_url && !should_handoff_browser(config, ssh_launch) {
        return None;
    }
    let entries = webserver
        .collect_entry_urls(advertised_url)
        .into_iter()
        .map(|entry| PolicyWebEntryUrl {
            label: entry.label,
            url: entry.url,
            open: entry.open,
        })
        .collect::<Vec<_>>();
    Some(plan_startup_announcement(config, &entries, ssh_launch))
}

/// User-visible stdout lines in oracle order: every contributed entry first,
/// then the browser-handoff notice when an eligible entry exists. Iterating
/// borrows the plan; no second unbounded copy is retained.
fn startup_output_lines(
    plan: &dsh_bundle_web_app::units::u099c::StartupAnnouncement,
    output: Output,
) -> impl Iterator<Item = &str> {
    plan.printed_lines
        .iter()
        .map(String::as_str)
        .filter(move |_| output == Output::Terminal)
        .chain(plan.browser_url.as_ref().map(|_| opening_browser_line()))
}

/// Ask the plugins that listen to `webserver/entry-url` for links to print
/// after the app's own. They are told the address without its login token.
async fn plugin_links(
    runtime: &dsh_cordis::Runtime,
    advertised_url: &str,
    webserver: &WebServer,
) -> Option<RegistrationGuard> {
    const EVENT: &str = "webserver/entry-url";
    let facade = runtime.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)?;
    let bridge = facade.bridge();
    if !bridge.listens_to(EVENT) {
        return None;
    }
    let payload = serde_json::json!({ "baseUrl": advertised_url });
    let call = bridge.invoke_waterfall(EVENT, EVENT, payload, serde_json::json!([]), None);
    let answer = match tokio::time::timeout(PLUGIN_LINKS_LIMIT, call).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(error)) => {
            eprintln!("dsh web: a plugin's links were left out: {error}");
            return None;
        }
        Err(_) => return None,
    };
    let field = |link: &serde_json::Value, name: &str| link[name].as_str().map(str::to_owned);
    let links: Vec<WebEntryUrl> = answer
        .as_array()?
        .iter()
        .filter_map(|link| {
            Some(WebEntryUrl { label: field(link, "label")?, url: field(link, "url")?, open: link["open"] == true })
        })
        .collect();
    let base = advertised_url.to_owned();
    Some(webserver.on_entry_url(std::sync::Arc::new(move |url, entries| {
        if url == base {
            entries.extend(links.iter().cloned());
        }
    })))
}

/// Print the startup rows and begin at most one browser handoff. The returned
/// guard must stay alive for the Host lifetime; dropping it cancels an unfinished
/// launcher before profile teardown continues.
pub async fn publish_startup_surface(
    runtime: &dsh_cordis::Runtime,
    config: &WebAppConfig,
    advertised_url: &str,
    webserver: &WebServer,
    ssh_launch: bool,
    output: Output,
) -> StartupSurfaceGuard {
    let links = if config.print_url || should_handoff_browser(config, ssh_launch) {
        plugin_links(runtime, advertised_url, webserver).await
    } else {
        None
    };
    let Some(plan) = collect_startup_surface(config, advertised_url, webserver, ssh_launch) else {
        return StartupSurfaceGuard { _plugin_links: links, browser: None };
    };
    for line in startup_output_lines(&plan, output) {
        println!("{line}");
    }
    let browser = plan.browser_url.map(BrowserHandoffGuard::start);
    StartupSurfaceGuard { _plugin_links: links, browser }
}

fn browser_launcher_command(url: &str) -> tokio::process::Command {
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = tokio::process::Command::new("open");
        command.arg(url);
        command
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = tokio::process::Command::new("cmd.exe");
        command.args(["/c", "start", "", url]);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = tokio::process::Command::new("xdg-open");
        command.arg(url);
        command
    };
    #[cfg(not(any(unix, windows)))]
    let mut command = {
        let mut command = tokio::process::Command::new("xdg-open");
        command.arg(url);
        command
    };

    command
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .env_clear()
        .envs(dsh_subprocess_subprocess::units::u111c::scrubbed_parent_env());
    command
}

async fn read_bounded_stderr(mut reader: tokio::process::ChildStderr) -> Vec<u8> {
    let mut captured = Vec::with_capacity(BROWSER_STDERR_CAPTURE_BYTES);
    let mut chunk = [0u8; 1024];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => break,
            Ok(count) => {
                let remaining = BROWSER_STDERR_CAPTURE_BYTES.saturating_sub(captured.len());
                if remaining > 0 {
                    captured.extend_from_slice(&chunk[..count.min(remaining)]);
                }
            }
            Err(_) => break,
        }
    }
    captured
}

fn strip_error_prefix(line: &str) -> &str {
    let Some((prefix, rest)) = line.split_once(':') else {
        return line;
    };
    if !prefix.is_empty()
        && prefix
            .chars()
            .all(|character| character.is_ascii_alphabetic())
        && prefix.ends_with("Error")
    {
        rest.trim_start()
    } else {
        line
    }
}

fn launcher_failure_reason(stderr: &[u8], status: std::process::ExitStatus) -> String {
    let text = String::from_utf8_lossy(stderr);
    let first = text.trim().split(['\r', '\n']).next().unwrap_or_default();
    if first.is_empty() {
        let code = status
            .code()
            .map_or_else(|| "null".to_owned(), |code| code.to_string());
        format!("browser launcher exited with code {code}")
    } else {
        strip_error_prefix(first).to_owned()
    }
}

async fn wait_for_launcher(
    mut child: tokio::process::Child,
    cancel: CancellationToken,
) -> Result<(), String> {
    let stderr = child
        .stderr
        .take()
        .expect("browser launcher stderr is piped");
    let stderr_task = tokio::spawn(read_bounded_stderr(stderr));
    let waited = tokio::select! {
        waited = child.wait() => Some(waited),
        () = cancel.cancelled() => None,
    };
    let Some(waited) = waited else {
        let _ = child.kill().await;
        let _ = child.wait().await;
        let _ = stderr_task.await;
        return Err("Browser handoff cancelled".to_owned());
    };
    let status = waited.map_err(|error| error.to_string())?;
    let stderr = stderr_task.await.unwrap_or_default();
    if !status.success() {
        return Err(launcher_failure_reason(&stderr, status));
    }
    if !stderr.is_empty() {
        let _ = io::stderr().lock().write_all(&stderr);
    }
    Ok(())
}

async fn run_browser_launcher(url: String, cancel: CancellationToken) -> Result<(), String> {
    if cancel.is_cancelled() {
        return Err("Browser handoff cancelled".to_owned());
    }
    let child = browser_launcher_command(&url)
        .spawn()
        .map_err(|error| error.to_string())?;
    wait_for_launcher(child, cancel).await
}

impl BrowserHandoffGuard {
    fn start(url: String) -> Self {
        let cancel = CancellationToken::new();
        let task_cancel = cancel.clone();
        let task = tokio::spawn(async move {
            match run_browser_launcher(url.clone(), task_cancel.clone()).await {
                Ok(()) => {}
                Err(_) if task_cancel.is_cancelled() => {}
                Err(error) => eprintln!("{}", browser_handoff_warning(&error, &url)),
            }
        });
        Self { cancel, task }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_host_webserver::units::u007c::{WebCompression, WebServerConfig};
    use std::sync::Arc;

    fn webserver() -> Arc<WebServer> {
        WebServer::new(WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            tls: None,
            compression: WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        })
        .expect("test webserver config")
    }

    fn config(print_url: bool, open_browser: bool) -> WebAppConfig {
        WebAppConfig {
            print_url,
            open_browser,
            ..WebAppConfig::default()
        }
    }

    fn contribute_entry(
        webserver: &WebServer,
        label: &'static str,
        url: &'static str,
        open: bool,
    ) -> dsh_host_webserver::units::u007c::RegistrationGuard {
        webserver.on_entry_url(Arc::new(move |_, entries| {
            entries.push(dsh_host_webserver::units::u007c::WebEntryUrl {
                label: label.into(),
                url: url.into(),
                open,
            });
        }))
    }

    /// A plugin's links are printed after the app's own, and the plugin is
    /// told the address without the login token.
    #[tokio::test]
    async fn links_of_plugins_follow_the_apps_own() {
        use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsBridgeProvider, JsPluginSpec, NodeJsBridge};
        let dir = tempfile::tempdir().unwrap();
        let plugin = r#"
export function apply(ctx) {
  ctx.on('webserver/entry-url', (base, entries) => {
    entries.push({ label: 'dsh mine', url: `${base}mine?saw=${JSON.stringify(entries)}`, open: false });
  });
}
"#;
        std::fs::write(dir.path().join("links.mjs"), plugin).unwrap();
        let bridge = std::sync::Arc::new(NodeJsBridge::default());
        let mut runtime = dsh_cordis::Runtime::new();
        runtime.mount(&JsBridgeProvider::new(bridge.clone())).await.unwrap();
        let server = webserver();
        let _own = contribute_entry(&server, "dsh web", "https://web.test/?token=first", true);
        assert!(plugin_links(&runtime, "https://web.test/", &server).await.is_none());

        let spec = JsPluginSpec::new("links", "./links.mjs").with_base_url(dir.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &EvalScope::new()).await.unwrap();
        while !bridge.listens_to("webserver/entry-url") {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let _links = plugin_links(&runtime, "https://web.test/", &server).await.expect("a link");
        let plan = collect_startup_surface(&config(true, false), "https://web.test/", &server, false).unwrap();
        assert_eq!(
            plan.printed_lines,
            ["dsh web: https://web.test/?token=first", "dsh mine: https://web.test/mine?saw=[]"]
        );
        bridge.shutdown().await.unwrap();
    }

    #[test]
    fn disabled_print_and_open_skip_entry_collection() {
        let server = webserver();
        let collected = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let observed = collected.clone();
        let _collection_seat = server.on_entry_url(Arc::new(move |_, _| {
            observed.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        assert!(
            collect_startup_surface(&config(false, false), "http://127.0.0.1:1/", &server, false)
                .is_none()
        );
        assert!(!collected.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn print_false_still_allows_the_browser_handoff_line_and_first_open_entry() {
        let server = webserver();
        let _entries = [
            contribute_entry(&server, "dsh remote", "https://remote.test/", false),
            contribute_entry(&server, "dsh web", "https://web.test/?token=first", true),
            contribute_entry(&server, "dsh other", "https://other.test/", true),
        ];
        let plan =
            collect_startup_surface(&config(false, true), "https://web.test/", &server, false)
                .expect("handoff plans startup");
        assert_eq!(plan.printed_lines, Vec::<String>::new());
        assert_eq!(
            plan.browser_url.as_deref(),
            Some("https://web.test/?token=first")
        );
        assert_eq!(
            startup_output_lines(&plan, Output::Terminal).collect::<Vec<_>>(),
            [opening_browser_line()]
        );
    }

    #[test]
    fn print_and_open_output_orders_entries_before_the_handoff_notice() {
        let server = webserver();
        let _entries = [
            contribute_entry(&server, "dsh remote", "https://remote.test/invite", false),
            contribute_entry(&server, "dsh web", "https://web.test/?token=first", true),
            contribute_entry(&server, "dsh other", "https://other.test/", true),
        ];
        let plan =
            collect_startup_surface(&config(true, true), "https://web.test/", &server, false)
                .expect("print and open plan startup");
        assert_eq!(
            startup_output_lines(&plan, Output::Terminal).collect::<Vec<_>>(),
            [
                "dsh remote: https://remote.test/invite",
                "dsh web: https://web.test/?token=first",
                "dsh other: https://other.test/",
                opening_browser_line(),
            ]
        );
    }

    #[test]
    fn a_log_file_gets_no_link() {
        let server = webserver();
        let _entries = [
            contribute_entry(&server, "dsh web", "https://web.test/?token=first", true),
            contribute_entry(&server, "dsh mine", "https://web.test/mine?key=second", false),
        ];
        let plan = collect_startup_surface(&config(true, true), "https://web.test/", &server, false)
            .expect("the links are still collected");
        assert_eq!(startup_output_lines(&plan, Output::LogFile).collect::<Vec<_>>(), [opening_browser_line()]);
    }

    #[test]
    fn print_true_open_false_prints_every_entry_without_opening() {
        let server = webserver();
        let _entries = [
            contribute_entry(&server, "dsh remote", "https://remote.test/", false),
            contribute_entry(&server, "dsh web", "https://web.test/", true),
        ];
        let plan =
            collect_startup_surface(&config(true, false), "https://web.test/", &server, false)
                .expect("printing plans startup");
        assert_eq!(
            plan.printed_lines,
            [
                "dsh remote: https://remote.test/",
                "dsh web: https://web.test/"
            ]
        );
        assert_eq!(plan.browser_url, None);
    }

    #[test]
    fn ssh_suppresses_only_the_handoff() {
        let server = webserver();
        let _entry = contribute_entry(&server, "dsh web", "https://web.test/", true);
        let plan = collect_startup_surface(&config(true, true), "https://web.test/", &server, true)
            .expect("ssh printing still plans startup");
        assert_eq!(plan.printed_lines, ["dsh web: https://web.test/"]);
        assert_eq!(plan.browser_url, None);
    }

    #[test]
    fn opener_error_prefix_is_stripped_like_the_oracle() {
        assert_eq!(
            strip_error_prefix("Error: desktop unavailable"),
            "desktop unavailable"
        );
        assert_eq!(strip_error_prefix("TypeError: bad URL"), "bad URL");
        assert_eq!(strip_error_prefix("xdg-open: missing"), "xdg-open: missing");
    }

    #[tokio::test]
    #[ignore = "opens the host default browser; run manually on a graphical host"]
    async fn live_default_browser_handoff() {
        run_browser_launcher("about:blank".into(), CancellationToken::new())
            .await
            .expect("platform browser handoff");
    }
}
