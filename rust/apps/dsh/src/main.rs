mod config;
#[cfg(unix)]
mod desktop;
mod desktop_remote;
mod runtime_boot;
mod settings_profile;
mod startup_surface;

use crate::runtime_boot::{
    RuntimeBoot, RuntimeBootOptions, boot_profile, discover_install_directory, harness_home,
    install_anchor,
};
use dsh_app_cli::units::u019a::{
    VersionCommand, allow_version_warning, dsh_help, initialize_profile_from_default,
    is_git_hosted_plugin_spec, parse_version_command, version_command_success,
};
use dsh_boot_app_boot::units::u093a::WebAppService;
use dsh_boot_app_boot::units::u093a::{
    self as app_boot, ComposeProfile, Platform, compose_profile, dsh_runtime_version,
    read_profile_compatibility, set_profile_version_exemption, template,
};
use dsh_boot_plugin_manager::units::u094c::{
    InstallLogStream, PackageOperationContext, PackageOperationOptions, run_plugin_command,
};
use dsh_bundle_web_app::units::u099c::{
    WEB_STARTUP_SERVICE, WebAppConfig, WebServerFacts, WebStartup, validate_web_mount,
};
use dsh_client_connection_trust::assert_trusted_authority;
use dsh_cordis::js_bridge::JsServiceValue;
use dsh_host::{
    HostOptions, HostState, resolve_bind_address, serve_until,
    shutdown::{Exit, PROCESS_SHUTDOWN_TIMEOUT, Trigger, shutdown},
};
use dsh_util_atomic_write::{FileLockOptions, with_file_lock_io};
use std::{io, path::PathBuf, process::ExitCode, sync::Arc};
use tokio::sync::oneshot;

#[tokio::main]
async fn main() -> anyhow::Result<ExitCode> {
    match config::parse(std::env::args().skip(1))? {
        config::Command::Help => {
            print!("{}", dsh_help(&dsh_runtime_version()));
            Ok(ExitCode::SUCCESS)
        }
        config::Command::PluginHelp => {
            print!("{}", config::PLUGIN_HELP);
            Ok(ExitCode::SUCCESS)
        }
        config::Command::Version => {
            println!("{}", dsh_runtime_version());
            Ok(ExitCode::SUCCESS)
        }
        config::Command::Serve {
            profile,
            args,
            overlays,
            from_default_profile,
        } => serve_web(profile, args, overlays, from_default_profile).await,
        config::Command::DumpConfig {
            profile,
            default_only,
            overlays,
            from_default_profile,
        } => run_dump_config(
            &profile,
            default_only,
            &overlays,
            from_default_profile.as_deref(),
        ),
        config::Command::DumpConfigSchema { .. } => {
            anyhow::bail!(
                "--dump-config-schema is not supported by the Rust Host yet; use the TypeScript dsh for schema dumps"
            )
        }
        config::Command::Plugin { profile, args } => run_plugin(profile, args).await,
        config::Command::DesktopHost {
            runtime_dir,
            project_dir,
        } => {
            init_tracing();
            #[cfg(unix)]
            return desktop::run(Signals::install()?, runtime_dir, project_dir).await;
            #[cfg(not(unix))]
            anyhow::bail!("desktop-host is not supported on this platform");
        }
    }
}

/// Shipped profile templates as `(name, bundles)` pairs, matching the oracle's
/// `PROFILE_TEMPLATES` table in `@deepseek-ai/dsh-official-bundles`.
fn shipped_profile_templates() -> Vec<(String, Vec<String>)> {
    ["acp", "web", "headless", "sdk", "sdk-minimal"]
        .iter()
        .filter_map(|name| {
            template(name).map(|bundles| {
                (
                    (*name).to_owned(),
                    bundles.iter().map(|bundle| (*bundle).to_owned()).collect(),
                )
            })
        })
        .collect()
}

/// Replace a custom profile with a fresh copy of a shipped template before it
/// is loaded. Oracle: `prepareProfile` in `apps/cli/src/profile-boot.ts`.
fn replace_profile_from_default(
    profile: &str,
    from_default_profile: Option<&str>,
) -> anyhow::Result<()> {
    let Some(template_name) = from_default_profile else {
        return Ok(());
    };
    let home = harness_home(None)?;
    initialize_profile_from_default(profile, template_name, &home, &shipped_profile_templates())
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    Ok(())
}

/// Print the composed profile tree without booting. The composition runs the
/// same loader-independent patch algorithm as the boot path, so the dump is
/// the tree the same invocation would mount. Oracle: `runDumpConfig` in
/// `apps/cli/src/dump-config.ts`.
fn run_dump_config(
    profile: &str,
    default_only: bool,
    overlays: &[PathBuf],
    from_default_profile: Option<&str>,
) -> anyhow::Result<ExitCode> {
    replace_profile_from_default(profile, from_default_profile)?;
    let home = harness_home(None)?;
    let install_directory = discover_install_directory();
    let cwd = std::env::current_dir()?;
    let composition = compose_profile(ComposeProfile {
        name: profile,
        home: &home,
        install_directory: &install_directory,
        cwd: &cwd,
        overlays,
        default_only,
        platform: Platform::current(),
        admission: None,
    })?;
    print!("{}", composition.dump());
    Ok(ExitCode::SUCCESS)
}

/// Run one `allow-version`/`revoke-version`/`version-exemptions` command under
/// the profile package lock. Oracle: `versionCommand` in `apps/cli/src/plugin.ts`.
async fn run_version_command(
    profile: &str,
    command: &VersionCommand,
    dir: &std::path::Path,
) -> anyhow::Result<ExitCode> {
    if matches!(command, VersionCommand::Allow { .. }) {
        eprint!("{}", allow_version_warning());
    }
    std::fs::create_dir_all(dir)?;
    let outcome = with_file_lock_io(
        dir.join("package.json"),
        || async {
            if !dir.join("package.json").exists() {
                let bundles: Vec<String> = template(profile)
                    .map(|bundles| bundles.iter().map(|bundle| (*bundle).to_owned()).collect())
                    .unwrap_or_else(|| vec!["@deepseek-ai/dsh-base".to_owned()]);
                let refs: Vec<&str> = bundles.iter().map(String::as_str).collect();
                app_boot::init_profile(dir, profile, &refs)
                    .map_err(|error| std::io::Error::other(error.to_string()))?;
            }
            match command {
                VersionCommand::ListExemptions => {
                    let compatibility = read_profile_compatibility(dir);
                    for warning in &compatibility.warnings {
                        eprintln!("dsh: warning: {warning}");
                    }
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&compatibility.exemptions)
                            .map_err(std::io::Error::other)?
                    );
                }
                VersionCommand::Allow {
                    package_version,
                    runtime_version,
                    accept_risk,
                } => {
                    set_profile_version_exemption(
                        dir,
                        package_version,
                        runtime_version,
                        true,
                        *accept_risk,
                        &dsh_runtime_version(),
                    )
                    .map_err(std::io::Error::other)?;
                    if let Some(line) = version_command_success(command) {
                        print!("{line}");
                    }
                }
                VersionCommand::Revoke {
                    package_version,
                    runtime_version,
                } => {
                    set_profile_version_exemption(
                        dir,
                        package_version,
                        runtime_version,
                        false,
                        false,
                        &dsh_runtime_version(),
                    )
                    .map_err(std::io::Error::other)?;
                    if let Some(line) = version_command_success(command) {
                        print!("{line}");
                    }
                }
            }
            Ok(())
        },
        FileLockOptions {
            wait_ms: Some(120_000),
        },
    )
    .await;
    match outcome {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(error) => {
            eprintln!("dsh: {error}");
            Ok(ExitCode::from(1))
        }
    }
}

async fn run_plugin(profile: String, args: Vec<String>) -> anyhow::Result<ExitCode> {
    let home = harness_home(None)?;
    // DSH-owned exemption commands run before anything is forwarded to pnpm.
    // Oracle: `versionCommand` in `apps/cli/src/plugin.ts`.
    match parse_version_command(&args) {
        Err(message) => {
            eprintln!("dsh: {message}");
            return Ok(ExitCode::from(1));
        }
        Ok(Some(command)) => {
            let dir = home.join("profiles").join(&profile);
            return run_version_command(&profile, &command, &dir).await;
        }
        Ok(None) => {}
    }
    let dir = home.join("profiles").join(&profile);
    if dir.join("package.json").exists() {
        for warning in read_profile_compatibility(&dir).warnings {
            eprintln!("dsh: warning: {warning}");
        }
    }
    let install_anchor = install_anchor(&discover_install_directory());
    let profile_dir = home.join("profiles").join(&profile);
    let context = PackageOperationContext {
        profile,
        dir: None,
        install_anchor,
        cwd: std::env::current_dir()?,
        home: Some(home),
    };
    let options = PackageOperationOptions {
        execution: "cli".into(),
        output_bytes: 16_384,
        lock_wait_ms: Some(120_000),
        lookup_timeout_ms: Some(120_000),
        on_output: Some(Arc::new(|text, stream| {
            if stream == InstallLogStream::Stdout {
                print!("{text}");
            } else {
                eprint!("{text}");
            }
        })),
        ..PackageOperationOptions::default()
    };
    let result = run_plugin_command(&context, &args, &options)
        .await
        .map_err(anyhow::Error::msg)?;
    if result.exit_code == 127 {
        eprintln!("dsh: pnpm was not found; install pnpm and make it available on PATH.");
    }
    if let Some(incompatible) = result.incompatible {
        for issue in incompatible {
            eprintln!(
                "dsh: to accept the risk, run: dsh plugin --profile {} allow-version {}@{} --dsh-version {} --accept-risk",
                context.profile, issue.name, issue.version, issue.runtime_version
            );
        }
    }
    if result.exit_code != 0 {
        eprintln!(
            "dsh: plugin command failed; diagnostics: {}",
            result.log_path
        );
        if args
            .iter()
            .any(|argument| is_git_hosted_plugin_spec(argument))
        {
            eprintln!(
                "dsh: git-hosted plugins build on install via their prepare script, which pnpm blocks until allowed — add the exact key pnpm printed above under allowBuilds in {}, then re-run",
                profile_dir.join("pnpm-workspace.yaml").display()
            );
        }
    }
    Ok(ExitCode::from(result.exit_code.clamp(0, 255) as u8))
}

async fn settle_interrupted_boot(
    boot: tokio::task::JoinHandle<anyhow::Result<RuntimeBoot>>,
    code: u8,
) -> anyhow::Result<ExitCode> {
    // Startup owns partially mounted effects even when a signal arrives before
    // activation settles. Let activation finish, then unwind its real stack.
    match boot.await {
        Ok(Ok(runtime)) => runtime.shutdown().await,
        Ok(Err(error)) => return Err(error),
        Err(error) => return Err(anyhow::anyhow!("profile boot task failed to join: {error}")),
    }
    Ok(ExitCode::from(code))
}

/// Listener facts the mount validation and the socket owner share.
#[derive(Debug)]
struct WebListen {
    options: HostOptions,
    /// Plain-HTTP non-loopback exposure warning, printed once the launcher owns
    /// the listener. Oracle: the web-app glue plugin's `console.warn`.
    exposure_warning: Option<String>,
}

/// Resolve the invocation's deployment values into the listener the Rust Host
/// serves. Oracle: the `webserver` row config load in
/// packages/host/webserver/src/index.ts plus the web-app mount validation in
/// packages/bundle/web-app/src/index.ts. Bind hosts stay concrete IPv4 or
/// IPv6 literals — with an optional `%zone` interface selector — exactly as
/// the oracle's `listen` accepts them; DNS names are rejected as non-literals.
fn web_listen(startup: Option<WebStartup>) -> anyhow::Result<WebListen> {
    let mut options = HostOptions::default();
    let mut public_url: Option<String> = None;
    // The configured bind text keeps its zone for validation and fence facts,
    // as the oracle's `listen` receives the zoned literal.
    let mut host_text = options.bind.ip().to_string();
    if let Some(startup) = startup {
        for entry in &startup.trusted_hosts {
            assert_trusted_authority(entry).map_err(anyhow::Error::msg)?;
        }
        options.trusted_hosts = startup.trusted_hosts;
        public_url = startup.public_url;
        if let Some(tls) = startup.tls {
            options.tls = Some(dsh_host::TlsConfig {
                cert_file: tls.cert_file,
                key_file: tls.key_file,
            });
        }
        let mut port = options.bind.port();
        if let Some(configured) = startup.port {
            port = u16::try_from(configured).map_err(|_| {
                anyhow::anyhow!("--port must be between 0 and 65535, got {configured}")
            })?;
        }
        if let Some(host) = startup.host {
            host_text = host;
        }
        options.bind = resolve_bind_address(&host_text, port).map_err(anyhow::Error::msg)?;
    }
    let tls = options.tls.is_some();
    let facts = WebServerFacts {
        host: host_text.clone(),
        protocol: if tls { "https:" } else { "http:" }.to_owned(),
        origin: String::new(),
    };
    let app = WebAppConfig {
        public_url,
        ..WebAppConfig::default()
    };
    // A zoned non-loopback bind no URL can express requires --public-url;
    // plain HTTP off loopback warns. packages/bundle/web-app/src/index.ts.
    let exposure_warning = validate_web_mount(&app, &facts).map_err(anyhow::Error::msg)?;
    Ok(WebListen {
        options,
        exposure_warning,
    })
}

async fn serve_web(
    profile: String,
    args: Vec<String>,
    overlays: Vec<PathBuf>,
    from_default_profile: Option<String>,
) -> anyhow::Result<ExitCode> {
    replace_profile_from_default(&profile, from_default_profile.as_deref())?;
    init_tracing();
    let mut signals = Signals::install()?;
    let home = harness_home(None)?;
    let install_directory = discover_install_directory();
    let cwd = std::env::current_dir()?;
    let launched_through_ssh = startup_surface::process_launched_through_ssh();
    let boot = tokio::spawn(boot_profile(RuntimeBootOptions {
        args,
        cwd,
        home,
        install_directory,
        overlays,
        required_entries: None,
        profile_directory: None,
        profile_name: profile,
        composed: None,
    }));
    let mut boot = boot;
    let runtime = tokio::select! {
        joined = &mut boot => joined.map_err(|error| anyhow::anyhow!("profile boot task failed to join: {error}"))??,
        code = signals.wait() => return settle_interrupted_boot(boot, code).await,
    };
    for warning in &runtime.warnings {
        tracing::warn!("{warning}");
    }
    runtime.log_composition_diff();
    let mut exit_events = runtime.exit_events();
    if let Some(code) = *exit_events.borrow() {
        runtime.shutdown().await;
        return Ok(ExitCode::from(code));
    }
    let startup = runtime
        .booted
        .runtime
        .get::<JsServiceValue>(WEB_STARTUP_SERVICE)
        .map(|stored| serde_json::from_value::<WebStartup>(stored.0.clone()))
        .transpose()?;
    let listen = web_listen(startup)?;
    if let Some(warning) = &listen.exposure_warning {
        tracing::warn!("{warning}");
    }

    let (stop, stopped) = oneshot::channel::<()>();
    // Plugin routes registered on the composition's `webServer` service serve
    // through the same listener, exactly as the oracle's single node server.
    let host_webserver = runtime
        .booted
        .runtime
        .get::<dsh_host_webserver::units::u007c::WebServer>("webServer");
    let entry_webserver = host_webserver.clone();
    let state = Arc::new(match host_webserver {
        Some(webserver) => HostState::default().with_webserver(webserver),
        None => HostState::default(),
    });
    let options = listen.options;
    let lifecycle = state.lifecycle().subscribe();
    let mut server = tokio::spawn(serve_until(options, state, async move {
        let _ = stopped.await;
    }));
    let bound_address = match dsh_host::lifecycle::wait_ready(lifecycle).await {
        Ok(address) => address,
        Err(_) => {
            runtime.mark_transport_failed();
            runtime.shutdown().await;
            return match server.await {
                Ok(Err(error)) => Err(anyhow::anyhow!("dsh web host could not listen: {error}")),
                Ok(Ok(())) => Err(anyhow::anyhow!("dsh web host stopped before it was ready")),
                Err(error) => Err(anyhow::anyhow!("dsh web host task failed to join: {error}")),
            };
        }
    };
    runtime.mark_transport_ready();
    let web_app = runtime.booted.runtime.get::<WebAppService>("webApp");
    let mut startup_surface = None;
    if let (Some(webserver), Some(web_app)) = (entry_webserver, web_app) {
        webserver.set_listened_port(bound_address.port());
        match web_app.advertised_url() {
            Ok(advertised) => {
                let config = web_app.startup_config();
                startup_surface = Some(startup_surface::publish_startup_surface(
                    &config,
                    &advertised,
                    &webserver,
                    launched_through_ssh,
                ));
            }
            Err(error) => {
                runtime.mark_transport_failed();
                drop(stop);
                let _ = server.await;
                runtime.shutdown().await;
                return Err(anyhow::anyhow!(
                    "web-runtime advertised URL is unavailable after the web listener became ready: {error}"
                ));
            }
        }
    }
    let trigger = loop {
        if let Some(code) = *exit_events.borrow() {
            break Trigger::Natural(code);
        }
        tokio::select! {
            code = signals.wait() => break Trigger::Signal(code),
            changed = exit_events.changed() => {
                if changed.is_err() {
                    break Trigger::Natural(1);
                }
            }
            result = &mut server => {
                result??;
                drop(startup_surface);
                runtime.shutdown().await;
                return Ok(ExitCode::SUCCESS);
            }
        }
    };
    let exit = shutdown(
        trigger,
        async {
            let _ = stop.send(());
            let drained = server
                .await
                .map_err(|error| error.to_string())?
                .map_err(|error| error.to_string());
            drop(startup_surface);
            runtime.shutdown().await;
            drained
        },
        async {
            signals.wait().await;
        },
        PROCESS_SHUTDOWN_TIMEOUT,
    )
    .await;
    finish(exit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn startup(values: WebStartup) -> Option<WebStartup> {
        Some(values)
    }

    fn base_startup() -> WebStartup {
        WebStartup {
            open_application: false,
            host: None,
            port: None,
            public_url: None,
            trusted_hosts: Vec::new(),
            tls: None,
        }
    }

    #[test]
    fn default_invocation_binds_loopback_without_warnings() {
        let listen = web_listen(None).unwrap();
        assert_eq!(listen.options.bind, "127.0.0.1:3080".parse().unwrap());
        assert!(listen.options.tls.is_none());
        assert!(listen.exposure_warning.is_none());
    }

    #[test]
    fn tls_invocation_configures_an_https_listener() {
        let mut values = base_startup();
        values.tls = Some(dsh_bundle_web_app::units::u099c::Tls {
            cert_file: "server-chain.pem".into(),
            key_file: "server-key.pem".into(),
        });
        let listen = web_listen(startup(values)).unwrap();
        let tls = listen.options.tls.expect("tls material is wired");
        assert_eq!(tls.cert_file, "server-chain.pem");
        assert_eq!(tls.key_file, "server-key.pem");
    }

    #[test]
    fn public_url_and_trusted_host_deployments_are_accepted() {
        let mut values = base_startup();
        values.host = Some("10.0.0.7".into());
        values.public_url = Some("https://app.example/ui/".into());
        values.trusted_hosts = vec!["app.example".into(), "local.example:8080".into()];
        let listen = web_listen(startup(values)).unwrap();
        assert_eq!(listen.options.bind, "10.0.0.7:3080".parse().unwrap());
        assert_eq!(
            listen.options.trusted_hosts,
            ["app.example", "local.example:8080"]
        );
        // The oracle warns on plain-HTTP non-loopback binds even when an HTTPS
        // public URL fronts them.
        let warning = listen.exposure_warning.expect("plain HTTP warning");
        assert!(warning.contains("plain HTTP"), "{warning}");
    }

    #[test]
    fn tls_non_loopback_bind_suppresses_the_plain_http_warning() {
        let mut values = base_startup();
        values.host = Some("10.0.0.7".into());
        values.tls = Some(dsh_bundle_web_app::units::u099c::Tls {
            cert_file: "chain.pem".into(),
            key_file: "key.pem".into(),
        });
        let listen = web_listen(startup(values)).unwrap();
        assert!(listen.exposure_warning.is_none());
    }

    #[test]
    fn hostname_bind_rejected_with_oracle_non_literal_error() {
        let mut values = base_startup();
        values.host = Some("app.example".into());
        let error = web_listen(startup(values)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("is not a concrete IPv4 or IPv6 address literal"),
            "{error}"
        );
    }

    #[test]
    fn zoned_non_loopback_bind_requires_a_public_url() {
        let mut values = base_startup();
        values.host = Some("fe80::1%1".into());
        let error = web_listen(startup(values)).unwrap_err();
        assert!(error.to_string().contains("--public-url"), "{error}");

        let mut advertised = base_startup();
        advertised.host = Some("fe80::1%1".into());
        advertised.public_url = Some("https://app.example/".into());
        assert!(web_listen(startup(advertised)).is_ok());
    }

    #[test]
    fn non_canonical_trusted_authorities_fail_startup() {
        let mut values = base_startup();
        values.trusted_hosts = vec!["user@harness.internal".into()];
        let error = web_listen(startup(values)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("is not a bare host[:port] authority"),
            "{error}"
        );
    }

    #[test]
    fn out_of_range_ports_are_rejected() {
        let mut values = base_startup();
        values.port = Some(65536);
        assert!(web_listen(startup(values)).is_err());
    }
}

fn init_tracing() {
    tracing_subscriber::fmt()
        .with_writer(io::stderr)
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
}

/// A forced exit must not wait for live handles in the runtime.
fn finish(exit: Exit) -> anyhow::Result<ExitCode> {
    match exit {
        Exit::Complete(code) => Ok(ExitCode::from(code)),
        Exit::Force(code) => std::process::exit(code.into()),
    }
}

/// Profile shutdown uses 0 for SIGTERM and 130 for SIGINT, after cleanup.
/// See `apps/cli/src/profile-boot.ts`.
struct Signals {
    #[cfg(unix)]
    interrupt: tokio::signal::unix::Signal,
    #[cfg(unix)]
    terminate: tokio::signal::unix::Signal,
}

impl Signals {
    fn install() -> io::Result<Self> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            Ok(Self {
                interrupt: signal(SignalKind::interrupt())?,
                terminate: signal(SignalKind::terminate())?,
            })
        }
        #[cfg(not(unix))]
        Ok(Self {})
    }

    async fn wait(&mut self) -> u8 {
        #[cfg(unix)]
        {
            let Self {
                interrupt,
                terminate,
            } = self;
            tokio::select! {
                _ = interrupt.recv() => 130,
                _ = terminate.recv() => 0,
            }
        }
        #[cfg(not(unix))]
        {
            if let Err(error) = tokio::signal::ctrl_c().await {
                tracing::error!(%error, "could not receive a shutdown signal");
                return 1;
            }
            130
        }
    }
}
