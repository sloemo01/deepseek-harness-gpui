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
use dsh_app_web::webhost::{assets::AssetService, desktop_browser::DesktopBrowser, phones::Phones};
#[cfg(unix)]
use dsh_app_web::webhost::{claude_code::ClaudeCode, subagent_door::SubagentDoor};
use dsh_boot_app_boot::units::u093a::approval_answers::approval_answerers::{self, ApprovalAnswerers};
use dsh_client_connection::{
    ConnectionAuthentication, HostAuthenticationProvider, HostPeer, HostPeerAdmission,
};
use dsh_core::PeerId;
use dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_host::{
    HostOptions, HostState,
    authentication::{DesktopAdmission, DesktopSecret},
    control::{self, HostEvent, ShellMessage},
    rpc::{Admission, Rejection, RpcRouter},
    serve_until,
    shutdown::{HTTP_DRAIN_GRACE, PROCESS_SHUTDOWN_TIMEOUT, Trigger, drain_http, shutdown},
};
use dsh_llm_llm::units::u085c::runtime::LlmRuntime;
use std::path::{Path, PathBuf};
use std::{io, process::ExitCode, sync::Arc};
use tokio::{
    io::BufReader,
    net::unix::{OwnedReadHalf, OwnedWriteHalf},
    sync::{Mutex, oneshot},
};
use axum::http::{HeaderMap, Method, Uri};
use uuid::Uuid;

/// How long after the plugins are up the installed packages are classified.
const TIER_INDEX_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

const DESKTOP_PEER: &str = "desktop-owner";

/// Peer of every browser session, apart from the app's own window.
const BROWSER_PEER: &str = "desktop-browser";

/// Admits the app's own window, and browsers it opened a link for.
struct DesktopOrBrowserAdmission {
    desktop: DesktopAdmission,
    browser: Arc<DesktopBrowser>,
    /// The profile's login methods, which plugins extend.
    logins: Option<Arc<ConnectionAuthentication>>,
}

impl DesktopOrBrowserAdmission {
    /// Whether a login method names this request as the owner's. A failing
    /// method admits nothing.
    fn admits_login(&self, method: &Method, target: &str, headers: &HeaderMap) -> bool {
        let Some(logins) = &self.logins else { return false };
        let request = dsh_client_connection_trust::ConnectionTrustRequest {
            headers: headers
                .iter()
                .filter_map(|(name, value)| Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned())))
                .collect(),
            method: Some(method.as_str().to_owned()),
            url: Some(target.to_owned()),
            aborted: false,
            socket_destroyed: false,
        };
        matches!(logins.authenticate(&request), HostPeerAdmission::Peer(peer)
            if peer.principal()["kind"] == "owner")
    }
}

impl Admission for DesktopOrBrowserAdmission {
    fn admit(&self, headers: &HeaderMap, method: &Method, uri: &Uri) -> Result<PeerId, Rejection> {
        let target = uri.path_and_query().map_or(uri.path(), |target| target.as_str());
        match self.desktop.admit(headers, method, uri) {
            Err(Rejection::Unauthorized)
                if self.browser.admits(method, target, headers)
                    || self.admits_login(method, target, headers) =>
            {
                Ok(BROWSER_PEER.into())
            }
            admitted => admitted,
        }
    }

    fn ended(&self, headers: &HeaderMap) -> Option<tokio_util::sync::CancellationToken> {
        self.browser.phone_ended(headers)
    }
}

/// The same sign-ins for `connection.admit` and `connection.authentication`.
struct DesktopWebAuthentication {
    secret: DesktopSecret,
    browser: Arc<DesktopBrowser>,
    window_peer: Arc<HostPeer>,
    browser_peer: Arc<HostPeer>,
}

impl DesktopWebAuthentication {
    /// Its Peers have the ids `DesktopOrBrowserAdmission` gives a plugin's
    /// route: a plugin may ask again and compare them.
    fn new(secret: DesktopSecret, browser: Arc<DesktopBrowser>) -> Self {
        let peer = |id| {
            Arc::new(HostPeer::with_id(
                id,
                dsh_prelude::serde_json::json!({ "kind": "owner" }),
                dsh_client_connection::units::u139b::ConnectionInteractions::Answer,
            ))
        };
        Self { secret, browser, window_peer: peer(DESKTOP_PEER), browser_peer: peer(BROWSER_PEER) }
    }

    fn admits_browser(
        &self,
        request: &dsh_client_connection_trust::ConnectionTrustRequest,
    ) -> Option<bool> {
        let method = Method::from_bytes(request.method.as_deref()?.as_bytes()).ok()?;
        let headers = HeaderMap::try_from(&request.headers).ok()?;
        Some(self.browser.admits(&method, request.url.as_deref()?, &headers))
    }
}

impl HostAuthenticationProvider for DesktopWebAuthentication {
    fn authenticate(
        &self,
        request: &dsh_client_connection_trust::ConnectionTrustRequest,
    ) -> Result<Option<Arc<HostPeer>>, String> {
        let window = request
            .header("cookie")
            .is_some_and(|cookie| self.secret.matches_cookie_header(cookie));
        if window {
            return Ok(Some(self.window_peer.clone()));
        }
        let browser = self.admits_browser(request).unwrap_or(false);
        Ok(browser.then(|| self.browser_peer.clone()))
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

/// Whether the served files include the browser version.
pub(crate) fn serves_browser_page() -> bool {
    desktop_dist_index()
        .as_deref()
        .and_then(|index| Path::new(index).parent())
        .is_some_and(|root| root.join("gpui/dsh_gpui_web_bg.wasm").is_file())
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

pub(crate) fn boot_options(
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
        saved_settings: None,
        profile_rows: Default::default(),
        crashing: Default::default(),
        host_services: Default::default(),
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
    dsh_boot_app_boot::units::u093a::directory_access::set_launch_directory(&options.cwd);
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
        dsh_app_web::settings_move::move_old_settings(directory, &options.install_directory).await;
        if let Err(error) =
            dsh_app_web::backend::seed_settings_from_profile_patch(&backend_state_root, &patch)
                .await
        {
            tracing::warn!("settings seeding from {} failed: {error}", patch.display());
        }
    }
    match dsh_app_web::backend::saved_settings_document(&backend_state_root).await {
        Ok(saved) => options.saved_settings = saved.map(Arc::new),
        Err(error) => tracing::warn!("saved plugin settings were not applied: {error}"),
    }
    let answerers = Arc::new(ApprovalAnswerers::open(&backend_state_root));
    approval_answerers::publish(answerers.clone());
    let launched_through_ssh = crate::startup_surface::process_launched_through_ssh();
    let host_options = options
        .profile_directory
        .as_deref()
        .map_or_else(HostOptions::desktop, desktop_host_options);
    let booted_profile_dir = options.profile_directory.clone();
    let (workspaces, workspace_calls) = dsh_app_web::backend::starting_workspaces();
    options.host_services.0.push(workspace_calls);
    let boot = tokio::spawn(boot_profile(options));
    // The listener binds while the profile boots. Until the composed Remote
    // surface is installed it serves the early Session list and Workspace
    // state, and every other request admitted by the desktop secret waits; a
    // boot failure abandons the stage and those requests fail.
    let list_backend = Arc::new(std::sync::OnceLock::new());
    // A task of its own: opening reads files, and until this task waits, no
    // other thread takes over the boot spawned above.
    let state_root = backend_state_root.clone();
    let opening = tokio::spawn(async move { dsh_app_web::backend::BackendStores::open(&state_root).await });
    let stores = match opening.await.unwrap_or_else(|error| Err(error.to_string())) {
        Ok(stores) => Some(stores),
        Err(error) => {
            tracing::warn!("desktop host early stores failed to open: {error}");
            None
        }
    };
    match &stores {
        Some(stores) => {
            workspaces.send_replace(Some(stores.clone()));
        }
        None => drop(workspaces),
    }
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
    let mut runtime = match wait_for_boot(boot, &mut reader, &events, &mut signals).await {
        Ok(Ok(runtime)) => runtime,
        Ok(Err(code)) => return Ok(code),
        // The window shows the reason; without it the shell only sees the channel close.
        Err(error) => {
            events
                .send(HostEvent::Fatal {
                    message: format!("{error:#}"),
                    diagnostic: None,
                })
                .await?;
            return Ok(ExitCode::FAILURE);
        }
    };
    for warning in &runtime.warnings {
        tracing::warn!("{warning}");
    }
    runtime.log_composition_diff();

    let phones = Phones::open(&backend_state_root).await;
    let phone_secret = secret.clone();
    #[cfg(unix)]
    let subagent_door = SubagentDoor::open(&backend_state_root).await;
    let browser = DesktopBrowser::create(phones.clone()).await?;
    let _desktop_web_authentication = runtime
        .booted
        .runtime
        .get::<ConnectionAuthentication>("connection.authentication")
        .map(|authentication| {
            authentication.register(Arc::new(DesktopWebAuthentication::new(secret.clone(), browser.clone())))
        });
    let admission = DesktopOrBrowserAdmission {
        desktop: DesktopAdmission::new(secret, DESKTOP_PEER.into()),
        browser: browser.clone(),
        logins: runtime
            .booted
            .runtime
            .get::<ConnectionAuthentication>("connection.authentication"),
    };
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
        let windows = runtime
            .booted
            .runtime
            .get::<dsh_api_gateway::TypertGateway>("typertGateway")
            .map(|gateway| gateway.remote_event_broker());
        // Packages installed outside the manager are classified on first sight.
        // This reads every installed package, so a message sent while the app
        // starts goes first.
        tokio::spawn(async move {
            tokio::time::sleep(TIER_INDEX_AFTER).await;
            let refreshed = tokio::task::spawn_blocking(move || manager.refresh_tier_index()).await;
            match refreshed.unwrap_or_else(|error| Err(error.to_string())) {
                // Large packages take long; a window looks at the list by
                // itself only while the app starts.
                Ok(_) => {
                    if let Some(windows) = windows {
                        windows.publish_notification("plugin-index/ready", Vec::new());
                    }
                }
                Err(error) => tracing::warn!("plugin tier index refresh failed: {error}"),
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
                profile_dir: booted_profile_dir.clone(),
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
                services: Some(runtime.booted.runtime.weak_services()),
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
    if !runtime.remote_services.install_gateway(gateway.clone()) {
        tracing::warn!("plugin Remote service bridge already had a dispatcher");
    }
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
    register_present_routes(&runtime, list_backend.clone());
    if let Some(server) = runtime.booted.runtime.get::<dsh_host_webserver::units::u007c::WebServer>("webServer") {
        register_change_routes(&server, &gateway);
        if let Err(error) = dsh_app_web::webhost::file_api::register(&server, list_backend.clone()) {
            tracing::warn!(%error, "file route not registered");
        }
    }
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
    if let Some(webserver) = runtime
        .booted
        .runtime
        .get::<dsh_host_webserver::units::u007c::WebServer>("webServer")
    {
        #[cfg(unix)]
        ClaudeCode::new(subagent_door.clone()).mount(&webserver, phone_secret.clone())?;
        phones.mount(&webserver, phone_secret)?;
        crate::desktop_remote::install_browser_link_remote(
            &mut router,
            browser.clone(),
            webserver,
            DESKTOP_PEER,
        )?;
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
    let _page_globals = host_webserver.as_ref().map(|webserver| {
        let backend = list_backend.clone();
        dsh_app_web::webhost::page_globals::register(webserver, move || {
            Some(backend.get()?.directory_picker_kind())
        })
    });
    if let Some(webserver) = host_webserver.as_ref()
        && let Err(error) = dsh_app_web::webhost::voice_page::register(webserver)
    {
        eprintln!("dsh desktop host voice page composition failed: {error}");
    }
    if let Some(webserver) = host_webserver.as_ref() {
        let backend = list_backend.clone();
        let uploads = move || Some(backend.get()?.file_uploads());
        if let Err(error) = dsh_app_web::webhost::upload_api::register(webserver, uploads) {
            eprintln!("dsh desktop host upload route composition failed: {error}");
        }
    }
    if let Some(webserver) = host_webserver.as_ref() {
        let backend = list_backend.clone();
        let assets = _static_assets.as_ref().map(|assets| assets.service.clone());
        browser.mount(webserver, assets, move || backend.get().cloned())?;
    }
    if let Some(webserver) = host_webserver.as_ref() {
        webserver.open_to_late_routes();
    }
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
    phones.serve_phones(state.clone(), address);
    #[cfg(unix)]
    if let Some(backend) = list_backend.get() {
        subagent_door.serve(backend).await;
    }
    runtime.mark_transport_ready();
    let services = runtime.booted.runtime.weak_services();
    tokio::spawn(async move { crate::runtime_boot::start_waiting_plugins(&services).await });
    let web_app = runtime
        .booted
        .runtime
        .get::<dsh_boot_app_boot::units::u093a::WebAppService>("webApp");
    let startup_surface = if let (Some(webserver), Some(web_app)) = (host_webserver, web_app) {
        let advertised = web_app
            .advertised_url()
            .expect("webserver origin is available after the desktop listener becomes ready");
        if let Some(bridge) = bridge.as_ref() {
            // Plugins that just started keep the worker busy; the app does not wait.
            let (bridge, address) = (bridge.bridge().clone(), advertised.clone());
            tokio::spawn(async move {
                if let Err(error) = bridge.set_web_app_url(&address).await {
                    eprintln!("dsh desktop host: plugins were not told the app's address: {error}");
                }
            });
        }
        let config = web_app.startup_config();
        Some(crate::startup_surface::publish_startup_surface(
            &runtime.booted.runtime,
            &config,
            &advertised,
            &webserver,
            launched_through_ssh,
            crate::startup_surface::Output::LogFile,
        )
        .await)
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
            drain_http(server, HTTP_DRAIN_GRACE).await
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
    runtime.stop_turns().await;
    // With HTTP drained and the composition still mounted, store list rows
    // for the Sessions this run changed so the next launch lists them early.
    if let Some(backend) = list_backend.get() {
        let refresh = backend.refresh_list_index(LIST_INDEX_REFRESH_TIMEOUT * 4 / 5);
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
    // No plugin runs any more: what one may have written there goes.
    if let Err(error) = answerers.keep() {
        tracing::warn!("the choice of plugins that may answer approvals was not kept: {error}");
    }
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
    register_bundle_detail_file_route(runtime);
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
    use super::{
        Admission, AssetService, ConnectionAuthentication, DESKTOP_PEER, DesktopAdmission, DesktopBrowser,
        DesktopOrBrowserAdmission, DesktopSecret, DesktopWebAuthentication, HeaderMap, HostPeerAdmission, Method,
        PeerId, Phones, Uri, desktop_port, desktop_port_seed, executable_web_dist, register_change_routes,
        validate_control_socket,
    };
    use dsh_api_gateway::units::u001::{error::RemoteFailure, gateway::TypertGatewayDispatcher, host_api::*};
    use dsh_api_gateway::units::u001::{host_events::RemoteEventBroker, types::*, uplink::UplinkInbox};
    use futures::stream::BoxStream;
    use dsh_host_webserver::units::u007c::{WebPeer, WebResourceRequest, WebServer};
    use std::os::fd::AsRawFd;
    use std::sync::Arc;

    /// A plugin's route is told who calls, and may ask `connection` again.
    #[tokio::test]
    async fn a_plugin_that_asks_again_hears_the_same_caller() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("gpui")).unwrap();
        std::fs::write(folder.path().join("index.html"), "<html></html>").unwrap();
        std::fs::write(folder.path().join("gpui/index.html"), "<html></html>").unwrap();
        let config = serde_json::json!({ "host": "127.0.0.1", "port": 0, "tls": null });
        let server = WebServer::new(serde_json::from_value(config).unwrap()).unwrap();
        let index = folder.path().join("index.html").to_string_lossy().into_owned();
        let assets = AssetService::install(server.clone(), index).unwrap();
        let browser = DesktopBrowser::create(Phones::open(folder.path()).await).await.unwrap();
        browser.mount(&server, Some(assets.service.clone()), || None).unwrap();

        let host = "127.0.0.1:39427";
        let link = browser.link("");
        let opened = server
            .serve_http(WebResourceRequest {
                method: "GET".to_owned(),
                url: format!("http://{host}{link}"),
                headers: vec![("host".to_owned(), host.to_owned())],
                body: Vec::new(),
                signal: None,
                remote_addr: None,
                local_addr: None,
            })
            .await;
        let session = opened.headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("set-cookie"));
        let session = session.unwrap().1.split(';').next().unwrap().to_owned();

        let secret = DesktopSecret::generate().unwrap();
        let admission = DesktopOrBrowserAdmission {
            desktop: DesktopAdmission::new(secret.clone(), DESKTOP_PEER.into()),
            browser: browser.clone(),
            logins: None,
        };
        let logins = ConnectionAuthentication::new();
        let _own = logins.register(Arc::new(DesktopWebAuthentication::new(secret.clone(), browser)));
        for (cookie, caller) in [(secret.cookie(), "desktop-owner"), (session, "desktop-browser")] {
            let mut headers = HeaderMap::new();
            headers.insert("host", host.parse().unwrap());
            headers.insert("cookie", cookie.parse().unwrap());
            let told = admission.admit(&headers, &Method::POST, &Uri::from_static("/plugin/api"));
            assert!(told.is_ok_and(|peer| peer == PeerId::from(caller)), "{caller}");
            let asked = logins.authenticate(&dsh_client_connection_trust::ConnectionTrustRequest {
                headers: [("host".to_owned(), host.to_owned()), ("cookie".to_owned(), cookie)].into(),
                method: Some("POST".to_owned()),
                url: Some("/plugin/api".to_owned()),
                aborted: false,
                socket_destroyed: false,
            });
            let HostPeerAdmission::Peer(peer) = asked else { panic!("{caller} is signed in") };
            assert_eq!((peer.id(), &peer.principal()["kind"]), (caller, &serde_json::json!("owner")));
        }
        let stranger = logins.authenticate(&dsh_client_connection_trust::ConnectionTrustRequest {
            headers: [("host".to_owned(), host.to_owned())].into(),
            method: Some("POST".to_owned()),
            url: Some("/plugin/api".to_owned()),
            aborted: false,
            socket_destroyed: false,
        });
        assert!(matches!(stranger, HostPeerAdmission::Rejection(401)));
    }

    /// A plugin that has the file changes of its own chat.
    struct Changes;

    #[dsh_prelude::async_trait]
    impl PluginRemotes for Changes {
        fn claims(&self, endpoint: &str) -> bool {
            endpoint.starts_with("workspaceChanges/")
        }

        async fn invoke(&self, request: InvokeRemoteRequest) -> Result<CarrierUnaryResult, RemoteFailure> {
            assert_eq!(request.peer.principal.kind, PrincipalKind::Owner);
            match request.args["sessionId"].as_str() {
                Some("mine & yours") => Ok(CarrierUnaryResult::Value {
                    value: format!("{} {} {:?}", request.method, request.args["seq"], request.args.get("index")).into(),
                    attachments: Vec::new(),
                }),
                Some("files") => Ok(CarrierUnaryResult::Value {
                    value: serde_json::json!({ "cwd": "/nowhere/at/all", "files": [{ "path": "deleted.txt" }] }),
                    attachments: Vec::new(),
                }),
                Some("gone") => Err(RemoteFailure::new("session/not-found", "gone")),
                Some("broken") => Err(RemoteFailure::new("gateway/internal", "broken")),
                _ => Ok(CarrierUnaryResult::Absent),
            }
        }

        async fn stream(
            &self,
            _: InvokeRemoteRequest,
            _: UplinkInbox,
        ) -> Result<BoxStream<'static, Result<Option<serde_json::Value>, RemoteFailure>>, RemoteFailure> {
            unreachable!("only unary calls here")
        }
    }

    #[tokio::test]
    async fn the_page_reads_file_changes_where_the_window_does() {
        let gateway = Arc::new(TypertGatewayRuntime::new(TypertGatewayDispatcher::new(), RemoteEventBroker::new(None)));
        let config = serde_json::json!({ "host": "127.0.0.1", "port": 0, "tls": null });
        let server = WebServer::new(serde_json::from_value(config).unwrap()).unwrap();
        register_change_routes(&server, &gateway);
        let ask_as = async |kind: &str, method: &str, url: &str| {
            let request = WebResourceRequest {
                method: method.to_owned(),
                url: format!("http://127.0.0.1:1{url}"),
                headers: Vec::new(),
                body: Vec::new(),
                signal: None,
                remote_addr: None,
                local_addr: None,
            };
            let principal_kind = Some(kind.to_owned());
            let peer = WebPeer { id: "page".to_owned(), signal: Default::default(), principal_kind };
            let answer = server.serve_admitted(request, Some(peer)).await;
            (answer.status, String::from_utf8(answer.body).unwrap())
        };
        let ask = async |method: &str, url: &str| ask_as("owner", method, url).await;
        // Someone a plugin signed in is not the owner.
        let foreign = "/api/changes.summary?sessionId=own&seq=4";
        assert_eq!(ask_as("guest", "GET", foreign).await, (403, "forbidden".to_owned()));
        // Nobody has the changes of any chat.
        assert_eq!(ask("GET", "/api/changes.summary?sessionId=own&seq=4").await, (404, "Change summary unavailable.".to_owned()));
        assert!(gateway.attach_plugins(Arc::new(Changes)));
        for (url, status, body) in [
            ("/api/changes.summary?sessionId=mine+%26%20yours&seq=4", 200, r#""summary 4 None""#),
            ("/api/changes.diff?sessionId=mine+%26%20yours&seq=4&index=1", 200, r#""diff 4 Some(Number(1))""#),
            ("/api/changes.summary?sessionId=own&seq=4", 404, "Change summary unavailable."),
            ("/api/changes.diff?sessionId=gone&seq=4&index=1", 404, "Change comparison unavailable."),
            ("/api/changes.diff?sessionId=broken&seq=4&index=1", 500, "Change comparison unavailable."),
            ("/api/changes.summary?sessionId=&seq=4", 400, "Invalid change summary coordinates."),
            ("/api/changes.summary?sessionId=own&seq=-4", 400, "Invalid change summary coordinates."),
            ("/api/changes.diff?sessionId=own&seq=4", 400, "Invalid changed file coordinates."),
            ("/api/changes.open?sessionId=files&seq=4", 400, "Invalid changed file coordinates."),
            ("/api/changes.open?sessionId=files&seq=4&index=0&action=print", 400, "Invalid file action."),
            ("/api/changes.open?sessionId=own&seq=4&index=0", 404, "Change summary unavailable."),
            ("/api/changes.open?sessionId=files&seq=4&index=1", 404, "Changed file not found in this summary."),
            ("/api/changes.open?sessionId=files&seq=4&index=0", 404, "Changed file unavailable."),
            ("/api/changes.open?sessionId=broken&seq=4&index=0", 500, "Changed file unavailable."),
        ] {
            assert_eq!(ask("GET", url).await, (status, body.to_owned()), "{url}");
        }
        assert_eq!(ask("POST", "/api/changes.summary?sessionId=own&seq=4").await.0, 405);
        let deleted = "/api/changes.open?sessionId=files&seq=4&index=0&action=reveal";
        assert_eq!(ask("POST", deleted).await, (404, "Changed file unavailable.".to_owned()));
        assert_eq!(ask("PUT", deleted).await.0, 405);
    }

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

/// Path of the plugin manager's bundle detail image route (oracle
/// `packages/boot/plugin-manager/src/index.ts` `DETAIL_FILE_PATH`).
const BUNDLE_DETAIL_FILE_PATH: &str = "/api/plugin-manager/detail-file";

/// Register the owner-only `GET /api/plugin-manager/detail-file?bundle=&document=&path=`
/// route on the composition's `webServer`, serving images a bundle's detail
/// document names. The Host forwards named webServer routes ahead of its
/// unary `/api` adapter, so without this route the request reaches the unary
/// adapter and is answered 404. The route lives as long as the Host.
fn register_bundle_detail_file_route(runtime: &RuntimeBoot) {
    use dsh_boot_plugin_manager::units::u094b::manager::{PLUGIN_MANAGER_SERVICE_KEY, PluginManager};
    use dsh_host_webserver::units::u007c::{
        WebAuthPolicy, WebAuthenticationRule, WebResourceRoute, WebResponse, WebRouteKind, WebServer,
        owner_resource,
    };
    let boot = &runtime.booted.runtime;
    let (Some(manager), Some(server)) = (
        boot.get::<PluginManager>(PLUGIN_MANAGER_SERVICE_KEY),
        boot.get::<WebServer>("webServer"),
    ) else {
        return;
    };
    let route = WebResourceRoute {
        kind: WebRouteKind::Exact,
        path: BUNDLE_DETAIL_FILE_PATH.to_owned(),
        resource: owner_resource(move |request| {
            let manager = manager.clone();
            async move {
                if request.method != "GET" && request.method != "HEAD" {
                    return WebResponse::new(405, Vec::new());
                }
                let query = request
                    .url
                    .split_once('?')
                    .map(|(_, query)| query_pairs(query))
                    .unwrap_or_default();
                let (Some(bundle), Some(document), Some(path)) =
                    (query.get("bundle"), query.get("document"), query.get("path"))
                else {
                    return WebResponse::new(400, Vec::new());
                };
                let (bundle, document, path) = (bundle.clone(), document.clone(), path.clone());
                match tokio::task::spawn_blocking(move || {
                    manager.read_bundle_detail_image(&bundle, &document, &path)
                })
                .await
                {
                    Ok(Ok(Some(image))) => WebResponse::new(200, image.body)
                        .header("content-type", image.media_type)
                        .header("cache-control", "no-store")
                        .header("content-security-policy", "sandbox"),
                    Ok(Err(error)) if error.reason.as_str() == "too-large" => {
                        WebResponse::new(413, Vec::new())
                    }
                    Ok(_) => WebResponse::new(404, Vec::new()),
                    Err(_) => WebResponse::new(500, Vec::new()),
                }
            }
        }),
        auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
    };
    match server.register_handler_resource(route) {
        // The Host owns the webServer for its whole lifetime; the route is
        // released with it.
        Ok(guard) => std::mem::forget(guard),
        Err(error) => tracing::warn!(%error, "bundle detail file route not registered"),
    }
}

/// Serve `/api/present.host` and `/api/present.open` on the composition's
/// webServer, as the Web host does: the desktop's file-manager metadata, and the
/// handlers for or the open/reveal of one file a `deliverables/presented` event
/// declared. The Session backend is read at request time because it is built
/// after the routes are registered; until then `present.open` answers 503.
fn register_present_routes(
    runtime: &RuntimeBoot,
    backend: Arc<std::sync::OnceLock<Arc<dsh_app_web::backend::BrowserBackend>>>,
) {
    use dsh_app_web::present_host::{self, FileAction};
    use dsh_host_webserver::units::u007c::{
        WebAuthPolicy, WebAuthenticationRule, WebResourceRoute, WebResponse, WebRouteKind, WebServer,
        owner_resource,
    };
    let Some(server) = runtime.booted.runtime.get::<WebServer>("webServer") else {
        return;
    };
    fn json(value: &serde_json::Value) -> WebResponse {
        WebResponse::new(200, value.to_string().into_bytes())
            .header("content-type", "application/json")
            .header("cache-control", "no-store")
    }
    fn text(status: u16, body: &'static str) -> WebResponse {
        WebResponse::text(status, body).header("cache-control", "no-store")
    }
    let host = WebResourceRoute {
        kind: WebRouteKind::Exact,
        path: "/api/present.host".to_owned(),
        resource: owner_resource(|request| async move {
            if request.method != "GET" {
                return text(405, "Method not allowed.");
            }
            json(&present_host::desktop())
        }),
        auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
    };
    let open = WebResourceRoute {
        kind: WebRouteKind::Exact,
        path: "/api/present.open".to_owned(),
        resource: owner_resource(move |request| {
            let backend = backend.clone();
            async move {
                if request.method != "GET" && request.method != "POST" {
                    return text(405, "Method not allowed.");
                }
                let Some(backend) = backend.get().cloned() else {
                    return text(503, "Sessions are not ready.");
                };
                let query = request
                    .url
                    .split_once('?')
                    .map(|(_, query)| query_pairs(query))
                    .unwrap_or_default();
                let action = match query.get("action").map(String::as_str).unwrap_or("open") {
                    "open" => FileAction::Open,
                    "reveal" => FileAction::Reveal,
                    _ => return text(400, "Invalid file action."),
                };
                let coordinate = |key: &str| {
                    query
                        .get(key)
                        .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
                        .and_then(|value| value.parse::<i64>().ok())
                };
                let (Some(id), Some(seq), Some(index)) = (
                    query.get("sessionId").filter(|id| !id.is_empty()),
                    coordinate("seq"),
                    coordinate("index"),
                ) else {
                    return text(400, "Invalid Presented file coordinates.");
                };
                if !present_host::available() {
                    return text(409, "Host desktop unavailable.");
                }
                let path = match backend.presented_file_path(id, seq, index as usize).await {
                    Ok(path) => path.to_string_lossy().into_owned(),
                    Err(error) => {
                        let missing = matches!(
                            error.code.as_str(),
                            "session/not-found"
                                | "workspace-file/not-found"
                                | "workspace-file/not-regular-file"
                        );
                        return text(if missing { 404 } else { 500 }, "Presented file unavailable.");
                    }
                };
                if request.method == "GET" {
                    return match present_host::applications(&path).await {
                        Ok(list) => json(&list),
                        Err(_) => text(500, "Presented file unavailable."),
                    };
                }
                let application = query.get("application").map(String::as_str);
                match present_host::open(&path, action, application).await {
                    Ok(()) => WebResponse::new(204, Vec::new()).header("cache-control", "no-store"),
                    Err(_) => text(500, "Presented file unavailable."),
                }
            }
        }),
        auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
    };
    for route in [host, open] {
        let path = route.path.clone();
        match server.register_handler_resource(route) {
            // The Host owns the webServer for its whole lifetime; the route is
            // released with it.
            Ok(guard) => std::mem::forget(guard),
            Err(error) => tracing::warn!(%error, %path, "present route not registered"),
        }
    }
}

/// Serve `/api/changes.summary`, `/api/changes.diff` and `/api/changes.open` to
/// the original's page, as its row `ui-deliverables` does.
fn register_change_routes(
    server: &dsh_host_webserver::units::u007c::WebServer,
    gateway: &Arc<dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime>,
) {
    use dsh_host_webserver::units::u007c::{
        WebAuthPolicy, WebAuthenticationRule, WebResourceRoute, WebRouteKind, owner_resource,
    };
    for path in ["/api/changes.summary", "/api/changes.diff", "/api/changes.open"] {
        let gateway = gateway.clone();
        let route = WebResourceRoute {
            kind: WebRouteKind::Exact,
            path: path.to_owned(),
            resource: owner_resource(move |request| {
                let gateway = gateway.clone();
                async move { change_answer(&gateway, &request.method, &request.url).await }
            }),
            auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
        };
        match server.register_handler_resource(route) {
            // Released with the webServer, like the present routes.
            Ok(guard) => std::mem::forget(guard),
            Err(error) => tracing::warn!(%error, %path, "changes route not registered"),
        }
    }
}

/// The answer of `workspaceChanges/*`, which a plugin gives for its own chats.
/// `/api/changes.open` finds its file there.
async fn change_answer(
    gateway: &dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime,
    method: &str,
    url: &str,
) -> dsh_host_webserver::units::u007c::WebResponse {
    use dsh_api_gateway::units::u001::{
        host_api::CarrierUnaryResult,
        types::{CancelToken, PeerScope},
    };
    use dsh_app_web::present_host::{self, FileAction};
    use dsh_host_webserver::units::u007c::{WebResponse, url_pathname};
    let text = |status: u16, body: &'static str| {
        WebResponse::text(status, body).header("cache-control", "no-store")
    };
    let json = |value: serde_json::Value| {
        WebResponse::new(200, value.to_string().into_bytes())
            .header("content-type", "application/json")
            .header("cache-control", "no-store")
    };
    let route = url_pathname(url);
    let query = query_pairs(url.split_once('?').map_or("", |(_, query)| query));
    let open = route == "/api/changes.open";
    let (endpoint, refused, unavailable) = match route.as_str() {
        "/api/changes.summary" => {
            ("workspaceChanges/summary", "Invalid change summary coordinates.", "Change summary unavailable.")
        }
        "/api/changes.diff" => {
            ("workspaceChanges/diff", "Invalid changed file coordinates.", "Change comparison unavailable.")
        }
        _ => ("workspaceChanges/summary", "Invalid changed file coordinates.", "Change summary unavailable."),
    };
    if method != "GET" && !(open && method == "POST") {
        return text(405, "Method not allowed.");
    }
    let action = match query.get("action").map(String::as_str) {
        Some("reveal") => FileAction::Reveal,
        Some(action) if open && action != "open" => return text(400, "Invalid file action."),
        _ => FileAction::Open,
    };
    let coordinate = |key: &str| {
        let digits = query.get(key).filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))?;
        digits.parse::<u64>().ok().filter(|value| *value <= 9_007_199_254_740_991)
    };
    let (id, index) = (query.get("sessionId").filter(|id| !id.is_empty()), coordinate("index"));
    let (Some(id), Some(seq)) = (id, coordinate("seq")) else {
        return text(400, refused);
    };
    let mut args = serde_json::json!({ "sessionId": id, "seq": seq });
    if route != "/api/changes.summary" && index.is_none() {
        return text(400, refused);
    }
    if endpoint == "workspaceChanges/diff" {
        args["index"] = index.into();
    }
    if open && !present_host::available() {
        return text(409, "Host desktop unavailable.");
    }
    let payload = serde_json::json!({ "args": args });
    let value = match gateway.invoke_carrier(endpoint, &payload, PeerScope::owner(), CancelToken::new()).await {
        Ok(CarrierUnaryResult::Value { value, .. }) if !value.is_null() => value,
        Ok(_) => return text(404, unavailable),
        Err(error) => {
            let missing = matches!(
                error.code.as_str(),
                "session/not-found"
                    | "workspace-file/not-found"
                    | "workspace-file/not-regular-file"
                    | "gateway/invocation-unavailable"
                    | "gateway/definition-unavailable"
            );
            return text(if missing { 404 } else { 500 }, if open { "Changed file unavailable." } else { unavailable });
        }
    };
    if !open {
        return json(value);
    }
    let file = index.and_then(|index| value["files"].get(index as usize)?["path"].as_str());
    let (Some(file), Some(cwd)) = (file, value["cwd"].as_str()) else {
        return text(404, "Changed file not found in this summary.");
    };
    let application = query.get("application").map(String::as_str);
    match present_host::changed_file(cwd, file, method == "GET", action, application).await {
        Ok(Some(applications)) => json(applications),
        Ok(None) => WebResponse::new(204, Vec::new()).header("cache-control", "no-store"),
        Err((status, refusal)) => text(status, refusal),
    }
}

/// Decode an `application/x-www-form-urlencoded` query into its last value per key.
fn query_pairs(query: &str) -> std::collections::HashMap<String, String> {
    fn decode(value: &str) -> String {
        let bytes = value.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            match bytes[index] {
                b'+' => out.push(b' '),
                b'%' if index + 3 <= bytes.len() && value.is_char_boundary(index + 3) => {
                    match u8::from_str_radix(&value[index + 1..index + 3], 16) {
                        Ok(byte) => {
                            out.push(byte);
                            index += 2;
                        }
                        Err(_) => out.push(b'%'),
                    }
                }
                byte => out.push(byte),
            }
            index += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode(key), decode(value))
        })
        .collect()
}
