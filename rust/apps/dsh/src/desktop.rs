//! `dsh desktop-host`: the Host child supervised by the native desktop shell.
//! Oracle: `apps/desktop-host/src/index.ts` and its `authentication.ts`.
//!
//! The production protocol stays external: the shell reaches this Host only
//! over its owned loopback HTTP listener, authenticated by the private
//! credential received on the inherited control socket.

use crate::desktop_remote::{
    install_authorization_remote, install_desktop_activation_remote, install_remote_connection,
};
use crate::runtime_boot::{
    RuntimeBoot, RuntimeBootOptions, boot_profile, discover_install_directory, harness_home,
};
use dsh_app_web::webhost::assets::AssetService;
use dsh_client_connection::{ConnectionAuthentication, HostAuthenticationProvider, HostPeer};
use dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_host::{
    HostOptions, HostState,
    authentication::{DesktopAdmission, DesktopSecret},
    control::{self, HostEvent, ShellMessage},
    rpc::RpcRouter,
    serve_until,
    shutdown::{PROCESS_SHUTDOWN_TIMEOUT, Trigger, shutdown},
};
use dsh_llm_llm::units::u085c::runtime::LlmRuntime;
use std::path::{Path, PathBuf};
use std::{io, process::ExitCode, sync::Arc};
use tokio::{
    io::BufReader,
    net::unix::{OwnedReadHalf, OwnedWriteHalf},
    sync::{Mutex, oneshot},
};
use uuid::Uuid;

const DESKTOP_PEER: &str = "desktop-owner";

struct DesktopWebAuthentication {
    secret: DesktopSecret,
    peer: Arc<HostPeer>,
}

impl HostAuthenticationProvider for DesktopWebAuthentication {
    fn authenticate(
        &self,
        request: &dsh_client_connection_trust::ConnectionTrustRequest,
    ) -> Result<Option<Arc<HostPeer>>, String> {
        Ok(request
            .header("cookie")
            .filter(|cookie| self.secret.matches_cookie_header(cookie))
            .map(|_| self.peer.clone()))
    }
}

struct Events(Mutex<OwnedWriteHalf>);

impl Events {
    async fn send(&self, event: HostEvent) -> Result<(), control::FrameError> {
        control::write_frame(&mut *self.0.lock().await, &event.encode()).await
    }
}

fn usable_web_dist(dist: &Path) -> bool {
    dist.join("index.html").is_file() || dist.join("gpui/plugin-runtime.html").is_file()
}

fn executable_web_dist(executable_dir: &Path) -> Option<PathBuf> {
    let sibling = executable_dir.join("web-dist");
    if usable_web_dist(&sibling) {
        return Some(sibling);
    }
    let resources = executable_dir.parent()?.join("Resources").join("web-dist");
    usable_web_dist(&resources).then_some(resources)
}

fn desktop_dist_index() -> Option<String> {
    let root = std::env::var_os("DSH_WEB_DIST")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| executable_web_dist(std::env::current_exe().ok()?.parent()?))
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/dist"));
    let root = std::fs::canonicalize(&root).unwrap_or(root);
    let index = root.join("index.html");
    usable_web_dist(&root).then(|| index.to_string_lossy().into_owned())
}

const DESKTOP_PORT_BASE: u16 = 20_000;
const DESKTOP_PORT_SPAN: u16 = 20_000;

fn desktop_port_seed(profile: &Path) -> u16 {
    let canonical = std::fs::canonicalize(profile).unwrap_or_else(|_| profile.to_path_buf());
    let mut hash = 2_166_136_261_u32;
    for byte in canonical.to_string_lossy().bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    DESKTOP_PORT_BASE + u16::try_from(hash % u32::from(DESKTOP_PORT_SPAN)).unwrap_or(0)
}

/// Stable loopback port for one profile. Occupied candidates advance within
/// the deterministic range so an unrelated service cannot prevent launch;
/// ordinary restarts reuse the first candidate and therefore the same origin.
fn desktop_port(profile: &Path) -> u16 {
    let seed = desktop_port_seed(profile);
    for offset in 0..32_u16 {
        let port = DESKTOP_PORT_BASE + (seed - DESKTOP_PORT_BASE + offset) % DESKTOP_PORT_SPAN;
        if std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok() {
            return port;
        }
    }
    seed
}

fn desktop_host_options(profile: &Path) -> HostOptions {
    let mut options = HostOptions::desktop();
    options.bind.set_port(desktop_port(profile));
    options
}

fn boot_options(
    runtime_dir: Option<PathBuf>,
    project_dir: Option<PathBuf>,
    environment_overrides: Vec<(String, String)>,
) -> anyhow::Result<RuntimeBootOptions> {
    let home = harness_home(None)?;
    let install_directory = runtime_dir.unwrap_or_else(discover_install_directory);
    let profile_directory = project_dir.unwrap_or_else(|| home.join("profiles").join("desktop"));
    Ok(RuntimeBootOptions {
        // The Desktop surface embeds the Web application with browser handoff
        // disabled and an owned ephemeral loopback listener.
        args: vec![
            "--no-open".into(),
            "--host".into(),
            "127.0.0.1".into(),
            "--port".into(),
            desktop_port(&profile_directory).to_string(),
        ],
        cwd: profile_directory.clone(),
        home,
        install_directory,
        overlays: Vec::new(),
        required_entries: None,
        profile_directory: Some(profile_directory),
        profile_name: "desktop".into(),
        composed: None,
        environment_overrides,
        agent_presets: None,
        activation: None,
    })
}

async fn finish_interrupted_boot(
    boot: tokio::task::JoinHandle<anyhow::Result<RuntimeBoot>>,
    events: &Events,
    trigger: Trigger,
) -> anyhow::Result<ExitCode> {
    // A dropped boot future can leave a partially mounted Cordis runtime owned
    // by the loader. Startup is always allowed to settle, then unwound.
    let outcome = boot.await;
    let error = match outcome {
        Ok(Ok(runtime)) => {
            runtime.shutdown().await;
            None
        }
        Ok(Err(error)) => Some(error),
        Err(error) => Some(anyhow::anyhow!("profile boot task failed to join: {error}")),
    };
    if matches!(trigger, Trigger::Natural(0)) {
        let _ = events.send(HostEvent::ShutdownComplete).await;
    }
    match error {
        Some(error) => Err(error),
        None => Ok(ExitCode::SUCCESS),
    }
}

/// Shutdown time the Session-list index refresh may take; a cut-off refresh
/// leaves the remaining rows to be decoded at the next launch.
const LIST_INDEX_REFRESH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);

/// Wait for profile activation while still honoring shell shutdown and process
/// signals. Other control requests are deferred until activation completes,
/// matching the oracle whose controllers install only after `runProfile` resolves.
async fn wait_for_boot(
    mut boot: tokio::task::JoinHandle<anyhow::Result<RuntimeBoot>>,
    reader: &mut BufReader<OwnedReadHalf>,
    events: &Events,
    signals: &mut crate::Signals,
) -> anyhow::Result<Result<RuntimeBoot, ExitCode>> {
    loop {
        let interrupted = tokio::select! {
            biased;
            joined = &mut boot => {
                let outcome = joined.map_err(|error| anyhow::anyhow!("profile boot task failed to join: {error}"))?;
                return Ok(Ok(outcome?));
            }
            code = signals.wait() => Some(Trigger::Signal(code)),
            message = next_message(reader) => match message {
                Ok(Some(ShellMessage::Shutdown)) => Some(Trigger::Natural(0)),
                Ok(None) | Err(_) => Some(Trigger::Natural(1)),
                Ok(Some(_)) => None,
            },
        };
        if let Some(trigger) = interrupted {
            return Ok(Err(finish_interrupted_boot(boot, events, trigger).await?));
        }
    }
}

fn validate_control_socket(fd: i32) -> io::Result<()> {
    let mut stat = unsafe { std::mem::zeroed::<libc::stat>() };
    if unsafe { libc::fstat(fd, &mut stat) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if stat.st_mode & libc::S_IFMT != libc::S_IFSOCK {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("inherited descriptor {fd} is not a socket"),
        ));
    }
    let mut address = unsafe { std::mem::zeroed::<libc::sockaddr_storage>() };
    let mut length = size_of::<libc::sockaddr_storage>() as libc::socklen_t;
    if unsafe {
        libc::getsockname(
            fd,
            &mut address as *mut _ as *mut libc::sockaddr,
            &mut length,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    if i32::from(address.ss_family) != libc::AF_UNIX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("inherited descriptor {fd} is not a Unix-domain socket"),
        ));
    }
    Ok(())
}

pub async fn run(
    signals: crate::Signals,
    runtime_dir: Option<PathBuf>,
    project_dir: Option<PathBuf>,
) -> anyhow::Result<ExitCode> {
    // Validate before taking ownership: when a broken launcher leaves fd 3
    // absent, tokio may legitimately allocate that number for its own kqueue.
    // Treating that descriptor as the channel would double-close the runtime
    // driver and abort a worker with EBADF while polling.
    validate_control_socket(control::transport::CHILD_CONTROL_FD).map_err(|error| {
        anyhow::anyhow!(
            "desktop control channel is unavailable at fd {}: {error}",
            control::transport::CHILD_CONTROL_FD
        )
    })?;
    // SAFETY: validation above proves the shell-installed Unix socket exists;
    // the launcher contract makes this process its sole Rust owner.
    let stream = unsafe { control::transport::adopt(control::transport::CHILD_CONTROL_FD) }
        .map_err(|error| anyhow::anyhow!("desktop control channel is unavailable: {error}"))?;
    run_with_control(stream, signals, runtime_dir, project_dir, Vec::new()).await
}

/// Run the desktop Host over an already connected control stream. Embedding
/// shells use the same lifecycle protocol without paying for a second host
/// executable; the wire protocol the UI consumes remains loopback HTTP.
pub async fn run_with_control(
    stream: tokio::net::UnixStream,
    signals: crate::Signals,
    runtime_dir: Option<PathBuf>,
    project_dir: Option<PathBuf>,
    environment_overrides: Vec<(String, String)>,
) -> anyhow::Result<ExitCode> {
    let (read, write) = stream.into_split();
    let events = Arc::new(Events(Mutex::new(write)));
    let mut reader = BufReader::new(read);
    events
        .send(HostEvent::Starting {
            run_id: Uuid::new_v4(),
        })
        .await?;
    let secret = match next_message(&mut reader).await? {
        Some(ShellMessage::DesktopAuth(secret)) => secret,
        Some(ShellMessage::Shutdown) => {
            events.send(HostEvent::ShutdownComplete).await?;
            return Ok(ExitCode::SUCCESS);
        }
        _ => return Ok(ExitCode::SUCCESS),
    };

    let mut signals = signals;
    let mut options = boot_options(runtime_dir, project_dir, environment_overrides)?;
    let (composed, composition) = tokio::sync::watch::channel(None);
    options.composed = Some(Arc::new(composed));
    let (agent_presets, preset_roster) = tokio::sync::watch::channel(None);
    options.agent_presets = Some(Arc::new(agent_presets));
    let (activation, activation_gate) = tokio::sync::watch::channel(false);
    options.activation = Some(activation_gate);
    // DSH_WEB_STATE_DIR shares one settings and session store with a Web host
    // on the same profile; the two must not run on it at the same time.
    let backend_state_root = std::env::var_os("DSH_WEB_STATE_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            options
                .profile_directory
                .as_ref()
                .map(|directory| directory.join("desktop-backend"))
        })
        .unwrap_or_else(|| options.home.join("desktop-backend"));
    // A fresh backend store inherits the settings the profile patch already
    // carries, so choices made in another client of this profile are not
    // reset to the built-in defaults.
    if let Some(directory) = options.profile_directory.as_ref() {
        let patch = directory.join(dsh_boot_app_boot::units::u093a::PROFILE_PATCH_FILENAME);
        if let Err(error) =
            dsh_app_web::backend::seed_settings_from_profile_patch(&backend_state_root, &patch)
                .await
        {
            tracing::warn!("settings seeding from {} failed: {error}", patch.display());
        }
    }
    let launched_through_ssh = crate::startup_surface::process_launched_through_ssh();
    let host_options = options
        .profile_directory
        .as_deref()
        .map_or_else(HostOptions::desktop, desktop_host_options);
    let boot = tokio::spawn(boot_profile(options));
    // The listener binds while the profile boots. Until the composed Remote
    // surface is installed it serves the early Session list and Workspace
    // state, and every other request admitted by the desktop secret waits; a
    // boot failure abandons the stage and those requests fail.
    let list_backend = Arc::new(std::sync::OnceLock::new());
    let stores = match dsh_app_web::backend::BackendStores::open(&backend_state_root).await {
        Ok(stores) => Some(stores),
        Err(error) => {
            tracing::warn!("desktop host early stores failed to open: {error}");
            None
        }
    };
    let early = RpcRouter::new(Arc::new(DesktopAdmission::new(
        secret.clone(),
        DESKTOP_PEER.into(),
    )));
    let mut early = match &stores {
        Some(stores) => match crate::desktop_remote::install_desktop_early_remote(
            early,
            &backend_state_root,
            stores.clone(),
            composition,
            preset_roster,
        ) {
            Ok(early) => early,
            Err(error) => {
                tracing::warn!("desktop host early surface composition failed: {error:#}");
                RpcRouter::new(Arc::new(DesktopAdmission::new(
                    secret.clone(),
                    DESKTOP_PEER.into(),
                )))
            }
        },
        None => early,
    };
    install_desktop_activation_remote(&mut early, activation.clone())?;
    let (state, installer) = HostState::staged(early);
    let state = Arc::new(
        state
            .with_full_surface_demand(move || {
                activation.send_replace(true);
            })
            .with_passive_full_surface_endpoints([
                // Cold reads of existing Sessions do not need live Cordis
                // agents: their initial transcript comes from early
                // `session/events`, while a real user action wakes the profile.
                "session/follow",
                "sessionStatus/follow",
                "$events",
                // Ambient chrome probes whose answers are not part of the
                // first shell/content contract.
                "account/getState",
                "directoryPicker/list",
                "session/trashList",
                "promptSuggestion/latest",
                "speech/follow",
                "job/list",
                "terminal/watch",
                "webserver:/api/present.host",
            ]),
    );
    let (stop, stopped) = oneshot::channel::<()>();
    let server = tokio::spawn(serve_until(host_options, state.clone(), async move {
        let _ = stopped.await;
    }));
    // Announce the listener as soon as it is bound; a listener failure is
    // reported once the boot settles, as before.
    let announced = match state.lifecycle().ready().await {
        Ok(address) => {
            events
                .send(HostEvent::Ready {
                    url: format!("http://{address}"),
                    injections: None,
                })
                .await?;
            true
        }
        Err(_) => false,
    };
    let mut runtime = match wait_for_boot(boot, &mut reader, &events, &mut signals).await? {
        Ok(runtime) => runtime,
        Err(code) => return Ok(code),
    };
    for warning in &runtime.warnings {
        tracing::warn!("{warning}");
    }
    runtime.log_composition_diff();

    let web_peer = Arc::new(HostPeer::owner(
        dsh_client_connection::units::u139b::ConnectionInteractions::Answer,
    ));
    let _desktop_web_authentication = runtime
        .booted
        .runtime
        .get::<ConnectionAuthentication>("connection.authentication")
        .map(|authentication| {
            authentication.register(Arc::new(DesktopWebAuthentication {
                secret: secret.clone(),
                peer: web_peer,
            }))
        });
    let admission = DesktopAdmission::new(secret, DESKTOP_PEER.into());
    let mut router = RpcRouter::new(Arc::new(admission));
    let llm_runtime = runtime.booted.runtime.get::<LlmRuntime>("llm");
    let default_model = runtime
        .booted
        .runtime
        .get::<AgentDefaultModelConfig>("agentDefaultModel");
    let agent_presets =
        runtime
            .booted
            .runtime
            .get::<dsh_preset_agent_preset_registry::units::u103b::Registry>("agentPresets");
    let permission_presets = runtime.permission_presets.clone();
    let plugin_manager = runtime
        .booted
        .runtime
        .get::<dsh_boot_plugin_manager::units::u094b::manager::PluginManager>(
        dsh_boot_plugin_manager::units::u094b::manager::PLUGIN_MANAGER_SERVICE_KEY,
    );
    if let Some(manager) = plugin_manager.clone() {
        // Packages installed outside the manager are classified on first sight.
        tokio::task::spawn_blocking(move || {
            if let Err(error) = manager.refresh_tier_index() {
                tracing::warn!("plugin tier index refresh failed: {error}");
            }
        });
    }
    let gateway = match async {
        if let Some(remote_connection) = runtime.booted.runtime.get("remoteConnection") {
            install_remote_connection(&mut router, remote_connection)?;
        }
        let tools = runtime
            .booted
            .runtime
            .get::<ToolRegistry>("tools")
            .ok_or_else(|| anyhow::anyhow!("booted desktop profile does not provide tools"))?;
        let agents = runtime
            .booted
            .runtime
            .get::<dsh_core_agent::LiveAgentRegistry>("agents")
            .ok_or_else(|| anyhow::anyhow!("booted desktop profile does not provide agents"))?;
        let commands = runtime
            .booted
            .runtime
            .get::<dsh_interaction_commands::units::u007c::CommandRuntime>("commands")
            .ok_or_else(|| anyhow::anyhow!("booted desktop profile does not provide commands"))?;
        let approval = runtime.booted.runtime.get("approval");
        let event_broker = runtime
            .booted
            .runtime
            .get::<dsh_api_gateway::TypertGateway>("typertGateway")
            .map(|gateway| gateway.remote_event_broker());
        crate::desktop_remote::install_desktop_remote_with(
            &mut router,
            &backend_state_root,
            llm_runtime,
            default_model,
            agent_presets,
            permission_presets,
            plugin_manager,
            Some(crate::desktop_remote::DesktopProfileRuntime {
                tools,
                agents: (*agents).clone(),
                commands,
                approval,
                event_broker,
                provider_settings: runtime.provider_settings.clone(),
                credentials: runtime.booted.runtime.get::<
                    dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider,
                >("credentials.local"),
                web_bridge: runtime.booted.runtime.get::<
                    dsh_cordis::js_bridge::JsCompatFacade,
                >(dsh_cordis::js_bridge::JS_BRIDGE_SERVICE_KEY),
                event_plane: runtime
                    .booted
                    .runtime
                    .get::<dsh_cordis::EventPlane>(dsh_cordis::EVENT_PLANE_SERVICE_KEY),
            }),
            crate::desktop_remote::DesktopEarlyState {
                stores: stores.clone(),
                composition_fingerprint: runtime.composition_fingerprint.clone(),
                backend: Some(list_backend.clone()),
                session_controller: Some(runtime.session_controller.clone()),
            },
        )
        .await
    }
    .await
    {
        Ok(gateway) => gateway,
        Err(error) => {
            runtime.mark_transport_failed();
            let message = format!("dsh desktop host Remote composition failed: {error:#}");
            runtime.shutdown().await;
            events
                .send(HostEvent::Fatal {
                    message,
                    diagnostic: None,
                })
                .await?;
            return Ok(ExitCode::FAILURE);
        }
    };
    if let Some(authorization) = runtime
        .booted
        .runtime
        .get::<dsh_credentials_authorization::units::u005b::AuthorizationService>(
        "authorization",
    ) && let Err(error) = install_authorization_remote(&mut router, authorization)
    {
        runtime.mark_transport_failed();
        let message = format!("dsh desktop host authorization composition failed: {error:#}");
        runtime.shutdown().await;
        events
            .send(HostEvent::Fatal {
                message,
                diagnostic: None,
            })
            .await?;
        return Ok(ExitCode::FAILURE);
    }
    // The booted profile owns the plugin-manager service; the Host exposes its
    // exact oracle Remote namespace and forwards its Cordis lifecycle events to
    // subscribed clients before the transport opens.
    let plugin_composition =
        compose_plugin_manager_surface(&mut router, &mut runtime, &gateway).await;
    if let Err(error) = plugin_composition {
        runtime.mark_transport_failed();
        let message = format!("dsh desktop host plugin-manager composition failed: {error:#}");
        runtime.shutdown().await;
        events
            .send(HostEvent::Fatal {
                message,
                diagnostic: None,
            })
            .await?;
        return Ok(ExitCode::FAILURE);
    }
    let router = router.with_gateway(gateway);
    // Plugin routes registered on the composition's `webServer` service serve
    // through the same listener, exactly as the oracle's single node server.
    let host_webserver = runtime
        .booted
        .runtime
        .get::<dsh_host_webserver::units::u007c::WebServer>("webServer");
    let bridge = runtime
        .booted
        .runtime
        .get::<dsh_cordis::js_bridge::JsCompatFacade>(dsh_cordis::js_bridge::JS_BRIDGE_SERVICE_KEY);
    let _static_assets = host_webserver.as_ref().and_then(|webserver| {
        let dist_index = desktop_dist_index()?;
        let web_bridge = bridge.clone();
        match AssetService::install_with_bridge(webserver.clone(), dist_index, web_bridge) {
            Ok(installed) => Some(installed),
            Err(error) => {
                eprintln!("dsh desktop host static asset composition failed: {error}");
                None
            }
        }
    });
    installer.install(router, host_webserver.clone());
    let address = match state.lifecycle().ready().await {
        Ok(address) => {
            if let Some(webserver) = host_webserver.as_ref() {
                webserver.set_listened_port(address.port());
            }
            address
        }
        Err(_) => {
            runtime.mark_transport_failed();
            let message = match server.await {
                Ok(Err(error)) => format!("dsh desktop host could not listen: {error}"),
                _ => "dsh desktop host stopped before it was ready".to_owned(),
            };
            runtime.shutdown().await;
            events
                .send(HostEvent::Fatal {
                    message,
                    diagnostic: None,
                })
                .await?;
            return Ok(ExitCode::FAILURE);
        }
    };
    runtime.mark_transport_ready();
    let web_app = runtime
        .booted
        .runtime
        .get::<dsh_boot_app_boot::units::u093a::WebAppService>("webApp");
    let startup_surface = if let (Some(webserver), Some(web_app)) = (host_webserver, web_app) {
        let advertised = web_app
            .advertised_url()
            .expect("webserver origin is available after the desktop listener becomes ready");
        let config = web_app.startup_config();
        Some(crate::startup_surface::publish_startup_surface(
            &config,
            &advertised,
            &webserver,
            launched_through_ssh,
        ))
    } else {
        None
    };
    if !announced {
        events
            .send(HostEvent::Ready {
                url: format!("http://{address}"),
                injections: None,
            })
            .await?;
    }

    let mut exit_events = runtime.exit_events();
    let trigger = serve_control(&mut reader, &events, &mut signals, &mut exit_events).await;
    let exit = shutdown(
        trigger,
        async {
            let _ = stop.send(());
            server
                .await
                .map_err(|error| error.to_string())?
                .map_err(|error| error.to_string())
        },
        async {
            signals.wait().await;
        },
        PROCESS_SHUTDOWN_TIMEOUT,
    )
    .await;
    // Plugin teardown is part of the acknowledged Host shutdown. The shell's
    // deadline therefore covers both HTTP drain and the Cordis effect stack.
    // Cancel an unfinished browser launcher before that effect stack unwinds,
    // matching the oracle web-runtime disposal ordering.
    // With HTTP drained and the composition still mounted, store list rows
    // for the Sessions this run changed so the next launch lists them early.
    if let Some(backend) = list_backend.get() {
        let refresh = backend.refresh_list_index();
        if tokio::time::timeout(LIST_INDEX_REFRESH_TIMEOUT, refresh)
            .await
            .is_err()
        {
            tracing::warn!("session list index: refresh exceeded its shutdown budget");
        }
    }
    drop(list_backend);
    drop(startup_surface);
    runtime.shutdown().await;
    if let Trigger::Natural(0) = trigger {
        let _ = events.send(HostEvent::ShutdownComplete).await;
    }
    crate::finish(exit)
}

/// Bind the booted profile's plugin-manager service to the Host transport and
/// mount the forwarded-event contribution its lifecycle events stream through.
/// The service is absent only in a profile genuinely composed without plugin
/// management; the oracle equally exposes no Remote surface there, so transport
/// composition continues and every call to the namespace fails as unknown.
async fn compose_plugin_manager_surface(
    _router: &mut dsh_host::rpc::RpcRouter,
    runtime: &mut RuntimeBoot,
    gateway: &Arc<dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime>,
) -> anyhow::Result<()> {
    use dsh_boot_plugin_manager::units::u094b::manager::{
        PLUGIN_MANAGER_SERVICE_KEY, PluginManager,
    };
    if runtime
        .booted
        .runtime
        .get::<PluginManager>(PLUGIN_MANAGER_SERVICE_KEY)
        .is_none()
    {
        tracing::warn!(
            "profile composition provides no `pluginManager` service; its Remote namespace is unserved"
        );
    }
    if !gateway.events.has_remote_event_source() {
        runtime
            .booted
            .runtime
            .mount(&dsh_api_remotes::units::u010b::host::ApiRemotesPlugin::new(
                gateway.clone(),
            ))
            .await?;
    }
    let boot = &runtime.booted.runtime;
    let tools = boot
        .get::<ToolRegistry>("tools")
        .ok_or_else(|| anyhow::anyhow!("booted desktop profile does not provide tools"))?;
    let agents = boot
        .get::<dsh_core_agent::LiveAgentRegistry>("agents")
        .ok_or_else(|| anyhow::anyhow!("booted desktop profile does not provide agents"))?;
    let plane = boot
        .get::<dsh_cordis::EventPlane>(dsh_cordis::EVENT_PLANE_SERVICE_KEY)
        .ok_or_else(|| {
            anyhow::anyhow!("booted desktop profile does not provide the event plane")
        })?;
    dsh_boot_app_boot::units::u093a::agent_plane_bridge::install_tool_event_bridge(
        &tools,
        (*agents).clone(),
        plane,
    );
    Ok(())
}

/// Answer correlated shell requests until shutdown, a signal, or a closed channel.
async fn serve_control(
    reader: &mut BufReader<OwnedReadHalf>,
    events: &Events,
    signals: &mut crate::Signals,
    exit_events: &mut tokio::sync::watch::Receiver<Option<u8>>,
) -> Trigger {
    if let Some(code) = *exit_events.borrow() {
        return Trigger::Natural(code);
    }
    loop {
        let message = tokio::select! {
            code = signals.wait() => return Trigger::Signal(code),
            changed = exit_events.changed() => {
                if changed.is_ok() {
                    if let Some(code) = *exit_events.borrow() {
                        return Trigger::Natural(code);
                    }
                }
                continue;
            }
            message = next_message(reader) => message,
        };
        let reply = match message {
            Ok(Some(ShellMessage::Shutdown)) => return Trigger::Natural(0),
            // A closed channel means the shell died; the Host must not outlive it.
            Ok(None) | Err(_) => return Trigger::Natural(1),
            Ok(Some(ShellMessage::DesktopAuth(_) | ShellMessage::FileDragCancel { .. })) => {
                continue;
            }
            // No native task registry exists yet, so no work can be active.
            Ok(Some(ShellMessage::QuitInspection { request_id })) => HostEvent::QuitInspection {
                request_id,
                active_tasks: false,
                scheduled_tasks: false,
                error: None,
            },
            Ok(Some(ShellMessage::UpdateTasks { request_id, .. })) => HostEvent::UpdateTasks {
                request_id,
                active: false,
                error: None,
            },
            Ok(Some(ShellMessage::FileDragResource { request_id, .. })) => {
                HostEvent::FileDragResource {
                    request_id,
                    resource: None,
                    error: Some("File drag is not supported by the native Host yet".into()),
                }
            }
        };
        if events.send(reply).await.is_err() {
            return Trigger::Natural(1);
        }
    }
}

/// Next valid shell message; invalid frames are ignored like the oracle's
/// `isDesktopControlMessage` filter, except a malformed credential.
async fn next_message(
    reader: &mut BufReader<OwnedReadHalf>,
) -> anyhow::Result<Option<ShellMessage>> {
    let mut frame = Vec::new();
    loop {
        match control::read_frame(reader, &mut frame).await? {
            None => return Ok(None),
            Some(()) => {
                if let Some(message) = ShellMessage::decode(&frame)? {
                    return Ok(Some(message));
                }
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::{desktop_port, desktop_port_seed, executable_web_dist, validate_control_socket};
    use std::os::fd::AsRawFd;

    #[test]
    fn executable_web_dist_prefers_the_sibling_tree() {
        let directory = tempfile::tempdir().unwrap();
        let sibling = directory.path().join("web-dist");
        std::fs::create_dir_all(&sibling).unwrap();
        std::fs::write(sibling.join("index.html"), "shell").unwrap();
        assert_eq!(executable_web_dist(directory.path()), Some(sibling));
    }

    #[test]
    fn executable_web_dist_falls_back_to_the_macos_resources_tree() {
        let directory = tempfile::tempdir().unwrap();
        let macos = directory.path().join("Contents").join("MacOS");
        let resources = directory.path().join("Contents").join("Resources").join("web-dist");
        std::fs::create_dir_all(resources.join("gpui")).unwrap();
        std::fs::create_dir_all(&macos).unwrap();
        std::fs::write(resources.join("gpui").join("plugin-runtime.html"), "runtime").unwrap();
        assert_eq!(executable_web_dist(&macos), Some(resources));
    }

    #[test]
    fn control_socket_validation_rejects_absent_non_socket_and_non_unix_descriptors() {
        assert!(validate_control_socket(-1).is_err());

        let file = tempfile::tempfile().unwrap();
        let error = validate_control_socket(file.as_raw_fd()).unwrap_err();
        assert!(error.to_string().contains("is not a socket"));

        let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let error = validate_control_socket(tcp.as_raw_fd()).unwrap_err();
        assert!(error.to_string().contains("is not a Unix-domain socket"));
    }

    #[test]
    fn desktop_port_is_stable_per_profile_and_in_user_range() {
        let directory = tempfile::tempdir().unwrap();
        let profile = directory.path().join("profiles").join("desktop");
        std::fs::create_dir_all(&profile).unwrap();
        let first = desktop_port_seed(&profile);
        assert_eq!(first, desktop_port_seed(&profile));
        assert!((20_000..40_000).contains(&first));
        assert_eq!(desktop_port(&profile), desktop_port(&profile));
        assert!((20_000..40_000).contains(&desktop_port(&profile)));
    }

    #[test]
    fn control_socket_validation_accepts_a_unix_socketpair() {
        let (_parent, child) = std::os::unix::net::UnixStream::pair().unwrap();
        validate_control_socket(child.as_raw_fd()).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn control_socket_validation_rejects_a_kqueue_without_owning_it() {
        let kqueue = unsafe { libc::kqueue() };
        assert!(kqueue >= 0);
        let error = validate_control_socket(kqueue).unwrap_err();
        assert!(error.to_string().contains("is not a socket"));
        assert_eq!(unsafe { libc::close(kqueue) }, 0);
    }
}
