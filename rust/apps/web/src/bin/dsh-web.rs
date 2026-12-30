//! Loopback launcher for the Rust browser web UI host.

use std::env;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use dsh_api_gateway::TypertGateway;
use dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime;
use dsh_app_cli::profile_resolution::{
    ProfileResolution, install_anchor, prepare_profile_resolution,
};
use dsh_app_cli::units::u019a::{
    BootOutcome, LaunchLocation, ProfileInvocation, ProfileRuntime, boot_profile,
    launch_environment, prepare_profile,
};
use dsh_app_web::webhost::admission::AdmissionController;
use dsh_app_web::webhost::{
    WebHostConfig, WebHostState, init_tracing, load_web_assets, serve_until,
    validate_index_asset_links, validate_shell_html,
};
use dsh_boot_app_boot::units::u093a::agent_plane_bridge::{
    install_agent_plane_bridge, install_agent_tool_bridge, install_tool_event_bridge,
    install_tool_result_bridge,
};
use dsh_boot_app_boot::units::u093a::remote_service_bridge::{
    RemoteServiceBridge, RemoteServiceBridgeProvider,
};
use dsh_boot_app_boot::units::u093a::session_controller_bridge::{
    SessionControllerBridgeProvider, SessionControllerBridgeService,
};
use dsh_boot_app_boot::units::u093a::{
    AuthenticationTokenCredentialAdapter, Platform, Registry, register_builtin_factories,
    required_startup_entry_ids, resolve_home, subagent_service::NativeSubagentService,
};
use dsh_boot_app_boot::units::u093d::{PluginPackagesConfig, PluginPackagesPlugin};
use dsh_boot_plugin_manager::units::u094b::manager::{
    PluginManagerNativeFactory, PluginManagerProfileContext, PluginManagerProfileContextProvider,
};
use dsh_boot_plugin_manager::units::u094c::tools::PluginManagerToolNativeFactory;
use dsh_bundle_web_app::units::u099c::parse_public_url;
use dsh_cordis::js_bridge::{EvalScope, JsCompatFacade};
use dsh_credentials_credentials::units::u007a::CredentialProvider;
use dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider;
use dsh_host_authentication_token::units::u010c::{
    AuthenticationTokenRuntime, Config as AuthenticationConfig, CredentialProviderFacade,
    ProcessOwner,
};
use dsh_host_webserver::units::u007c::TlsConfig as WebTlsConfig;
use dsh_interaction_permission_presets::units::u006b::service::PermissionPresetsConfigFile;
use dsh_interaction_user_approval::units::u009c::{ApprovalService, JsApprovalBridgeHandler};

/// Bounded shell HTML input consumed once during launcher validation.
const MAX_INDEX_HTML_BYTES: u64 = 1024 * 1024;
const REQUIRED_FONT_STEMS: &[&str] = &[
    "montserrat-regular",
    "montserrat-light",
    "montserrat-medium",
];

fn font_asset_present(dist: &Path, stem: &str) -> bool {
    let exact = format!("{stem}.woff2");
    let hashed_prefix = format!("{stem}-");
    let Ok(entries) = std::fs::read_dir(dist) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        entry.file_name().to_str().is_some_and(|name| {
            name == exact || (name.starts_with(&hashed_prefix) && name.ends_with(".woff2"))
        })
    })
}

const HELP: &str = "Usage: dsh-web [options]\n\n\
Serve the DeepSeek Harness Rust/WASM browser UI.\n\n\
Options:\n\
  --host <ipv4-or-ipv6>        bind one concrete local interface address\n\
                                (default: DSH_WEB_HOST or 127.0.0.1)\n\
  --port <port>                listen port; 0 chooses an ephemeral port\n\
                                (default: DSH_WEB_PORT or 3080)\n\
  --dist <directory>           browser dist directory containing index.html\n\
                                (default: DSH_WEB_DIST or apps/web/dist)\n\
  --trusted-host <authority...>\n\
                                additional Host authority accepted by the API\n\
                                trust fence; repeatable\n\
  --public-url <url>           advertise this HTTP(S) root; grants no trust\n\
  --tls-cert <file>            PEM server certificate chain; requires --tls-key\n\
  --tls-key <file>             unencrypted PEM private key; requires --tls-cert\n\
  -h, --help                   show this help\n\n\
Build the browser dist first:\n\
  cargo run -p dsh-app-web --bin dsh-web-build\n\n\
Then launch from the Rust workspace:\n\
  cargo run -p dsh-app-web --bin dsh-web -- --port 0\n";

struct LauncherOptions {
    bind_host: IpAddr,
    port: u16,
    dist: PathBuf,
    trusted_hosts: Vec<String>,
    public_url: Option<String>,
    tls: Option<WebTlsConfig>,
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("apps/web is two directories below the Rust workspace root")
        .to_path_buf()
}

fn parse_ip(value: &str) -> Result<IpAddr, String> {
    let ip = value
        .parse::<IpAddr>()
        .map_err(|_| format!("--host must be a concrete IPv4 or IPv6 literal, got {value:?}"))?;
    if ip.is_unspecified() {
        return Err(format!(
            "--host {value} is an unspecified (wildcard) address; bind one concrete IPv4 or IPv6 address instead"
        ));
    }
    Ok(ip)
}

fn parse_port(value: &str) -> Result<u16, String> {
    value
        .parse::<u16>()
        .map_err(|_| format!("--port must be an integer between 0 and 65535, got {value:?}"))
}

fn parse_args() -> Result<Option<LauncherOptions>, String> {
    let root = workspace_root();
    let mut host_text = env::var("DSH_WEB_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let mut port_text = env::var("DSH_WEB_PORT").unwrap_or_else(|_| "3080".into());
    let mut dist = env::var_os("DSH_WEB_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("dist"));
    let mut trusted_hosts = Vec::new();
    let mut public_url = None;
    let mut tls_cert = None;
    let mut tls_key = None;
    let args = env::args().skip(1).collect::<Vec<_>>();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => return Ok(None),
            "--host" => {
                index += 1;
                host_text = args
                    .get(index)
                    .ok_or("option '--host <ipv4-or-ipv6>' argument missing")?
                    .clone();
            }
            "--port" => {
                index += 1;
                port_text = args
                    .get(index)
                    .ok_or("option '--port <port>' argument missing")?
                    .clone();
            }
            "--dist" => {
                index += 1;
                dist = args
                    .get(index)
                    .ok_or("option '--dist <directory>' argument missing")?
                    .into();
            }
            "--trusted-host" => {
                index += 1;
                let start = index;
                while index < args.len() && !args[index].starts_with('-') {
                    trusted_hosts.push(args[index].clone());
                    index += 1;
                }
                if start == index {
                    return Err(
                        "option '--trusted-host <authority...>' argument missing".to_owned()
                    );
                }
                index -= 1;
            }
            "--public-url" => {
                index += 1;
                public_url = Some(
                    args.get(index)
                        .ok_or("option '--public-url <url>' argument missing")?
                        .clone(),
                );
            }
            "--tls-cert" => {
                index += 1;
                tls_cert = Some(
                    args.get(index)
                        .ok_or("option '--tls-cert <file>' argument missing")?
                        .clone(),
                );
            }
            "--tls-key" => {
                index += 1;
                tls_key = Some(
                    args.get(index)
                        .ok_or("option '--tls-key <file>' argument missing")?
                        .clone(),
                );
            }
            unknown if unknown.starts_with('-') => {
                return Err(format!("unknown option '{unknown}'"));
            }
            positional => return Err(format!("unexpected argument '{positional}'")),
        }
        index += 1;
    }
    if dist.is_relative() {
        dist = root.join(dist);
    }
    let tls = match (tls_cert, tls_key) {
        (Some(cert_file), Some(key_file)) => Some(WebTlsConfig {
            cert_file,
            key_file,
        }),
        (None, None) => None,
        _ => return Err("--tls-cert and --tls-key must be supplied together".to_owned()),
    };
    let public_url = public_url
        .as_deref()
        .map(|value| parse_public_url(value, "--public-url").map(|url| url.href))
        .transpose()?;
    Ok(Some(LauncherOptions {
        bind_host: parse_ip(&host_text)?,
        port: parse_port(&port_text)?,
        dist,
        trusted_hosts,
        public_url,
        tls,
    }))
}

async fn wait_for_shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let interrupt = signal(SignalKind::interrupt());
        let terminate = signal(SignalKind::terminate());
        match (interrupt, terminate) {
            (Ok(mut interrupt), Ok(mut terminate)) => {
                tokio::select! {
                    _ = interrupt.recv() => {},
                    _ = terminate.recv() => {},
                }
            }
            _ => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Join a server whose lifecycle can never become ready and preserve the
/// listener/TLS failure in the user-facing launcher diagnostic.
async fn pre_readiness_server_failure(
    server: tokio::task::JoinHandle<std::io::Result<()>>,
) -> String {
    match server.await {
        Ok(Err(error)) => format!("web host failed: {error}"),
        Ok(Ok(())) => "web host stopped before publishing readiness".to_owned(),
        Err(error) => format!("web host task failed to join: {error}"),
    }
}

async fn run(options: LauncherOptions) -> Result<(), String> {
    init_tracing();
    if let Err(error) = dsh_host::open_files::raise_open_file_limit() {
        tracing::warn!("the limit on open files stays as it is: {error}");
    }
    let dist = options.dist.canonicalize().map_err(|error| {
        format!(
            "dist directory {} is unavailable: {error}",
            options.dist.display()
        )
    })?;
    let index = dist.join("index.html");
    if !index.is_file() {
        return Err(format!(
            "dist directory {} does not contain index.html; build it with `cargo run -p dsh-app-web --bin dsh-web-build`",
            dist.display()
        ));
    }
    let index_metadata = std::fs::metadata(&index)
        .map_err(|error| format!("cannot inspect {}: {error}", index.display()))?;
    if index_metadata.len() > MAX_INDEX_HTML_BYTES {
        return Err(format!(
            "{} is {} bytes, above the {MAX_INDEX_HTML_BYTES} byte shell HTML validation budget",
            index.display(),
            index_metadata.len()
        ));
    }
    let index_html = std::fs::read_to_string(&index)
        .map_err(|error| format!("cannot read {}: {error}", index.display()))?;
    validate_shell_html(&index_html).map_err(|error| error.to_string())?;
    validate_index_asset_links(&index_html).map_err(|error| error.to_string())?;
    let web_assets = load_web_assets(&dist)
        .await
        .map_err(|error| error.to_string())?;
    for required in web_assets.required_dist_files() {
        if !dist.join(&required).is_file() {
            return Err(format!(
                "dist directory {} is missing required install asset {required}",
                dist.display()
            ));
        }
    }
    if !dist.join("Montserrat-OFL.txt").is_file() {
        return Err(format!(
            "dist directory {} is missing required font license Montserrat-OFL.txt",
            dist.display()
        ));
    }
    for stem in REQUIRED_FONT_STEMS {
        if !font_asset_present(&dist, stem) {
            return Err(format!(
                "dist directory {} is missing required font asset {stem}.woff2 or its hashed build artifact",
                dist.display()
            ));
        }
    }

    let mut config = WebHostConfig {
        bind: SocketAddr::new(options.bind_host, options.port),
        dist_index: Some(index.to_string_lossy().into_owned()),
        trusted_hosts: options.trusted_hosts,
        tls: options.tls,
        ..WebHostConfig::default()
    };
    config.app.public_url = options.public_url.clone();

    let (profile, permissions, profile_dir, session_controller, remote_services) =
        open_profile(&config).await?;
    let result = serve_profile(
        config,
        options.public_url,
        &profile,
        permissions,
        &profile_dir,
        session_controller,
        remote_services,
    )
    .await;
    profile.shutdown().await;
    result
}

async fn open_profile(
    config: &WebHostConfig,
) -> Result<
    (
        ProfileRuntime,
        Option<PermissionPresetsConfigFile>,
        PathBuf,
        Arc<SessionControllerBridgeService>,
        Arc<RemoteServiceBridge>,
    ),
    String,
> {
    let cwd = env::current_dir().map_err(|error| error.to_string())?;
    let user_home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    let inherited = env::var("DSH_HOME").ok();
    let home =
        resolve_home(None, inherited.as_deref(), &user_home).map_err(|error| error.to_string())?;
    let root = workspace_root();
    let installation = env::var_os("DSH_RUNTIME_DIR")
        .or_else(|| env::var_os("DSH_INSTALL_DIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|| root.parent().unwrap_or(&root).to_path_buf());
    if let Ok(dir) = dsh_boot_app_boot::units::u093a::profile_directory(&home, "web") {
        dsh_boot_plugin_manager::units::u094b::recover_interrupted_update(&dir).await;
        dsh_app_web::settings_move::move_old_settings(&dir, &installation).await;
    }
    let admission = dsh_boot_app_boot::units::u093a::CompatibilityAdmission::for_profile(
        dsh_boot_app_boot::units::u093a::profile_directory(&home, "web")
            .map_err(|error| error.to_string())?,
    );
    let location = LaunchLocation {
        home: &home,
        cwd: &cwd,
        install_directory: &installation,
        platform: Platform::current(),
        bundle_admission: Some(&admission),
    };
    let invocation = ProfileInvocation {
        profile: "web".into(),
        from_default_profile: None,
        patches: Vec::new(),
        args: vec![
            "--no-open".into(),
            "--port".into(),
            config.bind.port().to_string(),
        ],
        dump: None,
    };
    // Oracle `reportSkippedBundles` prints boot warnings to stderr.
    let mut profile = prepare_profile(&invocation, &location, |warning| eprintln!("{warning}"))
    .map_err(|error| error.to_string())?;
    let profile_dir = profile.directory.clone();
    let profile_rows = Arc::<dsh_app_web::backend::ProfileRows>::default();
    dsh_app_web::backend::apply_saved_plugin_settings(
        &dsh_app_web::backend::state_root(),
        &mut profile.tree.entries,
        &profile_rows,
    )
    .await?;
    let environment = launch_environment(&location, &invocation.profile, env::vars(), |warning| {
        tracing::warn!("{warning}");
    })
    .map_err(|error| error.to_string())?;
    let mut registry = Registry::default();
    dsh_app_cli::browser_surface_factories::keep_packaged_forge_together(
        &mut registry,
        &installation,
        &profile.tree.entries,
    );
    register_builtin_factories(&mut registry);
    dsh_app_web::backend::file_uploads::register_factory(&mut registry);
    dsh_app_web::backend::resume_projection::register_factory(&mut registry);
    registry.register_default(
        "@deepseek-ai/dsh-workspace-changes",
        Arc::new(dsh_app_web::workspace_changes::WorkspaceChangesFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-plugin-manager",
        Arc::new(PluginManagerNativeFactory::default()),
    );
    registry.register_default(
        "@deepseek-ai/dsh-plugin-manager/tools",
        Arc::new(PluginManagerToolNativeFactory::default()),
    );
    let ProfileResolution {
        profile: resolution_profile,
        resolution,
        bridge: node_bridge,
        lazy_snapshot,
    } = prepare_profile_resolution(&profile, &installation, &home, &mut registry)
        .map_err(|error| error.to_string())?;
    let session_controller = Arc::new(SessionControllerBridgeService::default());
    let session_controller_bridge =
        SessionControllerBridgeProvider::new(node_bridge.clone(), session_controller.clone());
    let remote_services = Arc::new(RemoteServiceBridge::default());
    let remote_service_bridge = RemoteServiceBridgeProvider {
        bridge: node_bridge.clone(),
        service: remote_services.clone(),
    };
    let session_persistence_bridge =
        dsh_boot_app_boot::units::u093a::session_persistence_bridge::SessionPersistenceBridgeProvider {
            bridge: node_bridge.clone(),
            profile_dir: None,
        };
    let bridge = Arc::new(
        dsh_app_cli::js_bridge_diet::NodeJsBridgeDiet::new(node_bridge.clone())
            .with_lazy_decision_snapshot(lazy_snapshot),
    );
    bridge.start_lazy_reaper();
    let permissions = if let Some(row) = profile.tree.entries.iter().rev().find(|row| {
        row.get("name").and_then(serde_json::Value::as_str)
            == Some("@deepseek-ai/dsh-permission-presets")
            && row.get("disabled").and_then(serde_json::Value::as_bool) != Some(true)
    }) {
        let scope = EvalScope {
            env: environment.values(),
            cwd: Some(cwd.clone()),
            dsh_home: Some(home.clone()),
            ..EvalScope::default()
        }
        .with_service(
            "profileContext",
            serde_json::json!({"name": profile.name, "dir": profile.directory}),
        );
        let resolved = JsCompatFacade::new(bridge.clone())
            .interpolate_value(row.get("config").unwrap_or(&serde_json::json!({})), &scope)
            .await
            .map_err(|error| error.to_string())?;
        Some(serde_json::from_value(resolved).map_err(|error| error.to_string())?)
    } else {
        None
    };
    let plugin_packages = PluginPackagesPlugin::new(PluginPackagesConfig {
        resolution: Some(resolution),
    });
    let profile_context = PluginManagerProfileContextProvider {
        context: PluginManagerProfileContext {
            name: profile.name.clone(),
            dir: profile.directory.clone(),
            patch_path: resolution_profile.patch_path,
            install_anchor: install_anchor(&installation),
            started_bundles: resolution_profile
                .layers
                .into_iter()
                .map(|layer| layer.package_name)
                .collect(),
            cwd: cwd.clone(),
            home: home.clone(),
            overlay_paths: Vec::new(),
            telemetry_disabled_env: env::var("DSH_TELEMETRY_DISABLED").ok(),
        },
    };
    let models_source = dsh_app_web::profile_settings::ProfileModelsSource::new(
        profile_context.context.clone(),
        &profile,
    );
    let live_profile = LiveProfileProvider {
        home: home.clone(),
        cwd: cwd.clone(),
        installation: installation.clone(),
        rows: profile_rows,
    };
    let required = required_startup_entry_ids()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    match boot_profile(
        profile,
        invocation.args,
        &location,
        &environment,
        &registry,
        bridge.clone(),
        &required,
        &[
            &session_controller_bridge,
            &session_persistence_bridge,
            &remote_service_bridge,
            &plugin_packages,
            &profile_context,
            &live_profile,
        ],
    )
    .await
    .map_err(|error| error.to_string())?
    {
        BootOutcome::Running(mut profile) => {
            if let Err(error) = models_source.mount(&mut profile.booted).await {
                profile.shutdown().await;
                return Err(format!("mount native profile settings: {error:#}"));
            }
            let runtime = &profile.booted.runtime;
            if let (Some(agents), Some(subagents)) = (
                runtime.get::<dsh_core_agent::LiveAgentRegistry>("agents"),
                runtime.get::<NativeSubagentService>("subagents.runtime"),
            ) {
                if let Some(approval) = runtime.get::<ApprovalService>("approval") {
                    node_bridge.set_approval_handler(Some(Arc::new(JsApprovalBridgeHandler::new(
                        approval,
                        (*agents).clone(),
                    ))));
                }
                if let Some(tools) = runtime.get::<dsh_core_tools::units::u022a::ToolRegistry>("tools") {
                    install_tool_result_bridge(&node_bridge, &tools);
                }
                install_agent_plane_bridge(
                    &node_bridge,
                    (*agents).clone(),
                    subagents,
                    None,
                    runtime.get("deepseekAuth"),
                    runtime.get("sandboxPolicy"),
                    runtime.get("approval"),
                );
                if let Some(mirror) = runtime.get_str::<dsh_cordis::js_bridge::JsToolMirrorService>(
                    dsh_cordis::js_bridge::JS_TOOL_MIRROR_SERVICE_KEY,
                ) {
                    install_agent_tool_bridge(
                        &node_bridge,
                        bridge.clone(),
                        mirror.0.clone(),
                        runtime.get_str(dsh_cordis::js_bridge::JS_COMMAND_MIRROR_SERVICE_KEY),
                        (*agents).clone(),
                    );
                } else {
                    tracing::warn!("no JS tool mirror is composed; agent.ctx tools stay worker-only");
                }
            }
            dsh_boot_app_boot::units::u093a::directory_access::install_directory_access(&node_bridge, runtime);
            dsh_boot_app_boot::units::u093a::host_events::install_host_events(&node_bridge, runtime);
            tracing::info!(services = ?profile.booted.runtime.service_names(), "web root services after profile boot");
            Ok((profile, permissions, profile_dir, session_controller, remote_services))
        }
        BootOutcome::Exited(code) => Err(format!(
            "web profile exited before the server started ({code})"
        )),
    }
}

async fn serve_profile(
    config: WebHostConfig,
    public_url: Option<String>,
    profile: &ProfileRuntime,
    permissions: Option<PermissionPresetsConfigFile>,
    profile_dir: &std::path::Path,
    session_controller: Arc<SessionControllerBridgeService>,
    remote_services: Arc<RemoteServiceBridge>,
) -> Result<(), String> {
    let credentials = profile
        .booted
        .runtime
        .get::<LocalCredentialProvider>("credentials.local")
        .ok_or_else(|| "web profile does not mount credentials.local".to_owned())?;
    let provider: Arc<dyn CredentialProvider> = credentials;
    let credentials = AuthenticationTokenCredentialAdapter::new(provider);
    let authentication = AuthenticationTokenRuntime::create(
        &ProcessOwner::new(),
        &credentials as &dyn CredentialProviderFacade,
        AuthenticationConfig::resolve(Some(config.cookie_max_age_days))
            .map_err(|error| error.to_string())?,
    )
    .await
    .map_err(|error| error.to_string())?;
    let template = authentication
        .entry_url("http://dsh.invalid/")
        .map_err(|error| error.to_string())?
        .url;
    let query = template
        .split_once('?')
        .map(|(_, query)| query)
        .ok_or_else(|| "authentication runtime did not produce a launch token".to_owned())?;
    let tls_enabled = config.tls.is_some();
    let admission = AdmissionController::from_runtime(&config, authentication);
    if let Some(logins) = profile
        .booted
        .runtime
        .get::<dsh_client_connection::ConnectionAuthentication>("connection.authentication")
    {
        admission.accept_logins(logins);
    }
    let (dispatcher, backend) = dsh_app_web::backend::compose_dispatcher_for_profile_host(
        &config.bind.ip().to_string(),
        config
            .trusted_hosts
            .iter()
            .any(|entry| dsh_client_connection::units::u139a::trust::is_remote_authority(entry)),
        Some(&profile.booted.runtime),
        permissions,
        Some(profile_dir),
    )
    .await?;
    if !session_controller.install_backend(backend.clone().session_controller_backend()) {
        tracing::warn!("sessionController backend was already installed");
    }
    let events = profile
        .booted
        .runtime
        .get::<TypertGateway>("typertGateway")
        .ok_or_else(|| "web profile has no Typert gateway".to_owned())?
        .remote_event_broker();
    backend.install_settings_event_broker(events.clone());
    let event_plane = profile
        .booted
        .runtime
        .get::<dsh_cordis::EventPlane>(dsh_cordis::EVENT_PLANE_SERVICE_KEY)
        .ok_or_else(|| "web profile has no Cordis event plane".to_owned())?;
    let runtime = &profile.booted.runtime;
    if let (Some(tools), Some(agents)) = (
        runtime.get::<dsh_core_tools::units::u022a::ToolRegistry>("tools"),
        runtime.get::<dsh_core_agent::LiveAgentRegistry>("agents"),
    ) {
        install_tool_event_bridge(&tools, (*agents).clone(), event_plane.clone());
    }
    backend.install_host_event_bus(Arc::new(
        dsh_app_web::backend::WebHostEventBus::forwarding_to_event_plane(event_plane),
    ));
    let gateway = Arc::new(TypertGatewayRuntime::new(dispatcher, events));
    if !remote_services.install_gateway(gateway.clone()) {
        tracing::warn!("plugin Remote service bridge already had a dispatcher");
    }
    let state = WebHostState::with_admission_and_uploads(
        config,
        Some(gateway),
        Some(admission),
        Some(backend.file_uploads()),
    )
    .map_err(|error| error.to_string())?;

    state.install_backend(backend.clone());
    state.install_pairing(backend.remote_connection_state().pairing());
    if let Some(routes) = profile
        .booted
        .runtime
        .get::<dsh_host_webserver::units::u007c::WebServer>("webServer")
    {
        state.install_plugin_routes(routes);
    }
    let server_state = state.clone();
    let server = tokio::spawn(serve_until(server_state, async move {
        wait_for_shutdown().await;
    }));
    let address = match state.lifecycle().ready().await {
        Ok(address) => address,
        Err(_) => return Err(pre_readiness_server_failure(server).await),
    };
    let advertised = public_url.unwrap_or_else(|| {
        let protocol = if tls_enabled { "https:" } else { "http:" };
        format!("{protocol}//{address}/")
    });
    // Publish the remote-connection deployment the oracle's webApp service
    // owns: the advertised URL without its trailing slash, and the
    // token-bearing entry URL the settings panel copies.
    let deployment_url = advertised.trim_end_matches('/').to_owned();
    backend.publish_web_surface_url(deployment_url.clone());
    backend.remote_connection_state().publish(
        dsh_app_web::remote_connection::RemoteConnectionDeployment {
            entry_url: format!("{deployment_url}/?{query}"),
            url: deployment_url.clone(),
        },
    );
    let bridge = profile
        .booted
        .runtime
        .get::<dsh_cordis::js_bridge::JsCompatFacade>(dsh_cordis::js_bridge::JS_BRIDGE_SERVICE_KEY);
    let projection = match bridge {
        Some(bridge) => bridge
            .bridge()
            .set_web_app_url(&deployment_url)
            .await
            .map_err(|error| error.to_string()),
        None => Err("web profile has no JS compatibility bridge".to_owned()),
    };
    if let Err(error) = projection {
        server.abort();
        let _ = server.await;
        return Err(error);
    }
    profile.ready.settle(true);
    println!("dsh web: {advertised}?{query}");
    println!("dsh web: press Ctrl+C to stop");
    match server.await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(format!("web host failed: {error}")),
        Err(error) => Err(format!("web host task failed to join: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn pre_readiness_join_preserves_tls_material_error() {
        let mut config = WebHostConfig::ephemeral();
        config.tls = Some(WebTlsConfig {
            cert_file: "/definitely/missing/dsh-web-launcher-cert.pem".to_owned(),
            key_file: "/definitely/missing/dsh-web-launcher-key.pem".to_owned(),
        });
        let state = WebHostState::isolated(config).unwrap();
        let server = tokio::spawn(serve_until(state, async {}));
        let message = pre_readiness_server_failure(server).await;
        assert!(
            message.contains(
                "webserver: cannot read tls.certFile /definitely/missing/dsh-web-launcher-cert.pem: "
            ),
            "{message}"
        );
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    match parse_args() {
        Ok(None) => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Ok(Some(options)) => match run(options).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("dsh-web: error: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("dsh-web: error: {error}\n\n{HELP}");
            ExitCode::FAILURE
        }
    }
}

/// Publishes the web profile's live reload for the plugin manager (oracle
/// `Hmr.reconcileProfile`): the profile is composed again from its manifest
/// and patches, saved plugin settings are applied, and the booted loader
/// mounts the rows the composition adds and disposes those it drops or
/// disables, so install, enable, disable and remove take effect without a
/// restart.
struct LiveProfileProvider {
    home: PathBuf,
    cwd: PathBuf,
    installation: PathBuf,
    rows: Arc<dsh_app_web::backend::ProfileRows>,
}

#[async_trait::async_trait]
impl dsh_cordis::Plugin for LiveProfileProvider {
    fn name(&self) -> &'static str {
        "web-live-profile"
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
        ctx.provide(dsh_app_web::backend::PROFILE_ROWS, self.rows.clone())?;
        let facade: Arc<dyn dsh_boot_plugin_manager::units::u094b::manager::PluginHmrFacade> =
            Arc::new(LiveProfileReload {
                home: self.home.clone(),
                cwd: self.cwd.clone(),
                installation: self.installation.clone(),
                rows: self.rows.clone(),
                services: ctx.weak_services(),
                exclusive: tokio::sync::Mutex::new(()),
            });
        ctx.provide(
            dsh_boot_plugin_manager::units::u094b::manager::PLUGIN_HMR_SERVICE_KEY,
            Arc::new(facade),
        )?;
        Ok(())
    }
}

struct LiveProfileReload {
    home: PathBuf,
    cwd: PathBuf,
    installation: PathBuf,
    rows: Arc<dsh_app_web::backend::ProfileRows>,
    services: dsh_cordis::WeakServices,
    /// One recomposition at a time, as the oracle's `runExclusive`.
    exclusive: tokio::sync::Mutex<()>,
}

impl LiveProfileReload {
    fn compose(&self) -> Result<Vec<serde_json::Value>, String> {
        let admission = dsh_boot_app_boot::units::u093a::CompatibilityAdmission::for_profile(
            dsh_boot_app_boot::units::u093a::profile_directory(&self.home, "web")
                .map_err(|error| error.to_string())?,
        );
        let location = LaunchLocation {
            home: &self.home,
            cwd: &self.cwd,
            install_directory: &self.installation,
            platform: Platform::current(),
            bundle_admission: Some(&admission),
        };
        let invocation = ProfileInvocation {
            profile: "web".into(),
            from_default_profile: None,
            patches: Vec::new(),
            args: Vec::new(),
            dump: None,
        };
        let profile = prepare_profile(&invocation, &location, |warning| {
            tracing::warn!("{warning}")
        })
        .map_err(|error| error.to_string())?;
        Ok(profile.tree.entries)
    }
}

#[async_trait::async_trait]
impl dsh_boot_plugin_manager::units::u094b::manager::PluginHmrFacade for LiveProfileReload {
    async fn reconcile_profile(
        &self,
        required: &[String],
    ) -> Result<
        (
            Vec<String>,
            Option<dsh_boot_plugin_manager::units::u094c::types::RestartReason>,
        ),
        String,
    > {
        let _exclusive = self.exclusive.lock().await;
        let live = self
            .services
            .get::<dsh_vendor_loader::units::u101b::LiveLoader>(
                dsh_vendor_loader::units::u101b::LIVE_LOADER_SERVICE_KEY,
            )
            .ok_or_else(|| "the web profile loader is not running".to_owned())?;
        let mut entries = self.compose()?;
        dsh_app_web::backend::apply_saved_plugin_settings(
            &dsh_app_web::backend::state_root(),
            &mut entries,
            &self.rows,
        )
        .await?;
        let change = live
            .reconcile(entries)
            .await
            .map_err(|error| format!("{error:#}"))?;
        tracing::info!(added = ?change.added, removed = ?change.removed, "web profile reloaded live");
        if change
            .warnings
            .iter()
            .any(|warning| required.contains(&warning.id))
        {
            return Err(dsh_vendor_loader::units::u101b::activation_diagnostic(
                "dsh",
                &change.warnings,
            ));
        }
        Ok((
            change
                .warnings
                .iter()
                .map(dsh_vendor_loader::units::u101b::inactive_diagnostic_line)
                .collect(),
            None,
        ))
    }
}
