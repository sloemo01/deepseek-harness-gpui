//! Native desktop launch lifecycle: single-instance ownership, activation
//! routing, the supervised Host child, and graceful quit.
//!
//! Oracle: `apps/desktop/src/main.ts` (`open-url`, `activate`, `before-quit`)
//! and `apps/desktop/src/backend-controller.ts`. The shell reaches the Host
//! only through its external loopback protocol.

pub use dsh_host::supervisor::BackendState;
use dsh_host::{
    authentication::DesktopSecret,
    control::{self, HostEvent, ShellMessage},
    desktop_runtime,
    instance::{self, Activation, Claim},
    lifecycle::Generation,
    supervisor::{
        BackendController, BackendHost, FailureSink, HostFailure, HostLaunch, HostReady,
        ProcessBackend, StopError,
    },
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::BufReader,
    sync::{Mutex, mpsc, watch},
};

/// Upper bound on shell-side Host teardown after the user approved quitting:
/// the controller's own 10 s graceful + 5 s SIGTERM + 5 s SIGKILL ladder.
const QUIT_DEADLINE: Duration = Duration::from_secs(21);

pub enum Startup {
    Owner(Launch),
    /// A running owner was asked to focus; this process must exit.
    Forwarded,
}

type EmbeddedJoin = tokio::task::JoinHandle<anyhow::Result<std::process::ExitCode>>;
type EmbeddedReady = watch::Sender<Option<Result<HostReady, HostFailure>>>;

struct EmbeddedHost {
    ready: watch::Receiver<Option<Result<HostReady, HostFailure>>>,
    write: Arc<Mutex<tokio::net::unix::OwnedWriteHalf>>,
    task: Mutex<Option<EmbeddedJoin>>,
    stopping: Arc<AtomicBool>,
}

fn report_embedded_failure(
    ready: &EmbeddedReady,
    reported: &AtomicBool,
    on_failure: &FailureSink,
    generation: Generation,
    failure: HostFailure,
) {
    if reported.swap(true, Ordering::Relaxed) {
        return;
    }
    if let HostFailure::Fatal { message, .. } = &failure {
        eprintln!("dsh-gpui: {message}");
    }
    ready.send_if_modified(|settled| {
        if settled.is_none() {
            *settled = Some(Err(failure.clone()));
            true
        } else {
            false
        }
    });
    on_failure(generation, failure);
}

async fn read_embedded_events(
    reader: tokio::net::unix::OwnedReadHalf,
    write: Arc<Mutex<tokio::net::unix::OwnedWriteHalf>>,
    secret: DesktopSecret,
    ready: EmbeddedReady,
    generation: Generation,
    on_failure: FailureSink,
    stopping: Arc<AtomicBool>,
) {
    let mut reader = BufReader::new(reader);
    let mut frame = Vec::new();
    let mut delivered = false;
    let reported = AtomicBool::new(false);
    loop {
        let message = match control::read_frame(&mut reader, &mut frame).await {
            Ok(Some(())) => match HostEvent::decode(&frame) {
                Ok(message) => message,
                Err(_) => {
                    report_embedded_failure(
                        &ready,
                        &reported,
                        &on_failure,
                        generation,
                        HostFailure::Protocol("Host control event is invalid".into()),
                    );
                    break;
                }
            },
            Ok(None) => {
                if !stopping.load(Ordering::Relaxed) {
                    report_embedded_failure(
                        &ready,
                        &reported,
                        &on_failure,
                        generation,
                        HostFailure::Exited {
                            code: None,
                            stderr: String::new(),
                        },
                    );
                }
                break;
            }
            Err(error) => {
                report_embedded_failure(
                    &ready,
                    &reported,
                    &on_failure,
                    generation,
                    HostFailure::Protocol(error.to_string()),
                );
                break;
            }
        };
        match message {
            HostEvent::Starting { .. } => {
                let frame = ShellMessage::DesktopAuth(secret.clone()).encode();
                let mut writer = write.lock().await;
                if control::write_frame(&mut *writer, &frame).await.is_err() {
                    break;
                }
                delivered = true;
            }
            HostEvent::Ready { url, injections } => {
                if !delivered {
                    report_embedded_failure(
                        &ready,
                        &reported,
                        &on_failure,
                        generation,
                        HostFailure::Protocol("Host announced ready before authentication".into()),
                    );
                    break;
                }
                let cookie = secret.cookie();
                ready.send_if_modified(|settled| {
                    if settled.is_none() {
                        *settled = Some(Ok(HostReady {
                            url,
                            authentication_cookie: cookie,
                            injections,
                        }));
                        true
                    } else {
                        false
                    }
                });
            }
            HostEvent::Fatal {
                message,
                diagnostic,
            } => {
                report_embedded_failure(
                    &ready,
                    &reported,
                    &on_failure,
                    generation,
                    HostFailure::Fatal {
                        message,
                        diagnostic,
                    },
                );
                break;
            }
            HostEvent::ShutdownComplete
            | HostEvent::PlatformSession { .. }
            | HostEvent::PluginOperation { .. }
            | HostEvent::QuitInspection { .. }
            | HostEvent::UpdateTasks { .. }
            | HostEvent::FileDragResource { .. } => {}
        }
    }
}

impl EmbeddedHost {
    fn start(
        layout: &desktop_runtime::DesktopRuntimeLayout,
        generation: Generation,
        on_failure: FailureSink,
    ) -> Result<Self, HostFailure> {
        let secret = DesktopSecret::generate().map_err(|error| {
            HostFailure::Protocol(format!("desktop authentication cannot start: {error}"))
        })?;
        let (parent, child) = control::transport::pair()
            .map_err(|error| HostFailure::Protocol(format!("desktop control channel: {error}")))?;
        parent
            .set_nonblocking(true)
            .and_then(|()| child.set_nonblocking(true))
            .map_err(|error| HostFailure::Protocol(format!("desktop control channel: {error}")))?;
        let parent = tokio::net::UnixStream::from_std(parent)
            .map_err(|error| HostFailure::Protocol(format!("desktop control channel: {error}")))?;
        let child = tokio::net::UnixStream::from_std(child)
            .map_err(|error| HostFailure::Protocol(format!("desktop control channel: {error}")))?;
        dsh::own_plugin_process_groups();
        let signals = dsh::Signals::disabled();
        let runtime_dir = layout.runtime_dir.clone();
        let project_dir = layout.project_dir.clone();
        let environment = host_environment_strings(layout);
        let task = tokio::spawn(async move {
            dsh::desktop::run_with_control(
                child,
                signals,
                Some(runtime_dir),
                Some(project_dir),
                environment,
            )
            .await
        });
        let (read, write) = parent.into_split();
        let write = Arc::new(Mutex::new(write));
        let (ready_sender, ready) = watch::channel(None);
        let stopping = Arc::new(AtomicBool::new(false));
        tokio::spawn(read_embedded_events(
            read,
            write.clone(),
            secret.clone(),
            ready_sender,
            generation,
            on_failure,
            stopping.clone(),
        ));
        Ok(Self {
            ready,
            write,
            task: Mutex::new(Some(task)),
            stopping,
        })
    }

    async fn ready(&self) -> Result<HostReady, HostFailure> {
        let mut ready = self.ready.clone();
        let _ = ready.wait_for(Option::is_some).await;
        ready
            .borrow()
            .clone()
            .unwrap_or(Err(HostFailure::Unavailable("embedded Host readiness")))
    }
}

pub struct EmbeddedBackend {
    layout: desktop_runtime::DesktopRuntimeLayout,
    generation: Generation,
    on_failure: FailureSink,
    host: tokio::sync::OnceCell<EmbeddedHost>,
}

impl EmbeddedBackend {
    fn new(
        layout: desktop_runtime::DesktopRuntimeLayout,
        generation: Generation,
        on_failure: FailureSink,
    ) -> Self {
        Self {
            layout,
            generation,
            on_failure,
            host: tokio::sync::OnceCell::new(),
        }
    }

    async fn ready(&self) -> Result<HostReady, HostFailure> {
        match self.host.get() {
            Some(host) => host.ready().await,
            None => Err(HostFailure::Unavailable("embedded Host readiness")),
        }
    }
}

#[async_trait::async_trait]
impl BackendHost for EmbeddedBackend {
    async fn start(&self) -> Result<(), HostFailure> {
        let host = self
            .host
            .get_or_try_init(|| async {
                EmbeddedHost::start(&self.layout, self.generation, self.on_failure.clone())
            })
            .await?;
        host.ready().await.map(drop)
    }

    async fn stop(&self) -> Result<(), StopError> {
        let Some(host) = self.host.get() else {
            return Ok(());
        };
        host.stopping.store(true, Ordering::Relaxed);
        {
            let mut writer = host.write.lock().await;
            let frame = ShellMessage::Shutdown.encode();
            let _ = control::write_frame(&mut *writer, &frame).await;
        }
        let task = host.task.lock().await.take();
        let Some(task) = task else {
            return Ok(());
        };
        match tokio::time::timeout(QUIT_DEADLINE, task).await {
            Ok(Ok(Ok(_))) => Ok(()),
            Ok(Ok(Err(error))) => Err(StopError::Unclean(format!("embedded Host: {error}"))),
            Ok(Err(error)) => Err(StopError::Unclean(format!("embedded Host task: {error}"))),
            Err(_) => Err(StopError::Unconfirmed),
        }
    }
}

pub enum DesktopBackend {
    Process(ProcessBackend),
    Embedded(EmbeddedBackend),
}

impl DesktopBackend {
    pub async fn ready(&self) -> Result<HostReady, HostFailure> {
        match self {
            Self::Process(backend) => match backend.process() {
                Some(process) => process.ready().await,
                None => Err(HostFailure::Unavailable("desktop Host readiness")),
            },
            Self::Embedded(backend) => backend.ready().await,
        }
    }

    pub fn ready_now(&self) -> Option<HostReady> {
        match self {
            Self::Process(backend) => backend.process()?.ready_receiver().borrow().clone()?.ok(),
            Self::Embedded(backend) => backend.host.get()?.ready.borrow().clone()?.ok(),
        }
    }
}

#[async_trait::async_trait]
impl BackendHost for DesktopBackend {
    async fn start(&self) -> Result<(), HostFailure> {
        match self {
            Self::Process(backend) => backend.start().await,
            Self::Embedded(backend) => backend.start().await,
        }
    }

    async fn stop(&self) -> Result<(), StopError> {
        match self {
            Self::Process(backend) => backend.stop().await,
            Self::Embedded(backend) => backend.stop().await,
        }
    }
}

pub struct Launch {
    runtime: tokio::runtime::Runtime,
    backend: Option<Arc<BackendController<DesktopBackend>>>,
    backend_error: Option<String>,
    activations: mpsc::UnboundedSender<Activation>,
    pending: Option<mpsc::UnboundedReceiver<Activation>>,
    backend_states: Option<mpsc::UnboundedReceiver<BackendState>>,
    quitting: Arc<AtomicBool>,
}

#[cfg(any(unix, test))]
fn forward_activation(
    activations: &mpsc::UnboundedSender<Activation>,
    quitting: &AtomicBool,
    activation: Activation,
) -> bool {
    !quitting.load(Ordering::SeqCst)
        && activations.send(activation).is_ok()
        && !quitting.load(Ordering::SeqCst)
}

impl Launch {
    /// Claim ownership before any profile state is touched.
    pub fn claim() -> Startup {
        let (activations, pending) = mpsc::unbounded_channel();
        let quitting = Arc::new(AtomicBool::new(false));
        #[cfg(unix)]
        match instance::claim(&instance_directory(), &Activation::Focus) {
            Ok(Claim::Forwarded) => return Startup::Forwarded,
            Ok(Claim::Primary(owner)) => {
                let activations = activations.clone();
                let quitting = quitting.clone();
                owner.accept(move |activation| forward_activation(&activations, &quitting, activation));
            }
            Err(error) => {
                tracing_error(&format!("single-instance ownership unavailable: {error}"));
                // Two copies would write the same chats and settings.
                if error.kind() == std::io::ErrorKind::TimedOut {
                    return Startup::Forwarded;
                }
            }
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            // The host runs here: its start, the window's requests and every chat.
            .worker_threads(4)
            .thread_name("dsh-launch")
            .enable_all()
            .build()
            .expect("desktop launch runtime");
        let (states, backend_states) = mpsc::unbounded_channel();
        let host_child = std::env::var_os("DSH_NATIVE_HOST_CHILD")
            .is_some_and(|value| value != "0" && value != "false");
        let instance = instance_directory();
        let (backend, backend_error) = if host_child {
            match host_launch(&instance) {
                Ok(launch) => (
                    Some(BackendController::new(
                        move |generation, on_failure| {
                            DesktopBackend::Process(ProcessBackend::new(
                                launch.clone(),
                                generation,
                                on_failure,
                            ))
                        },
                        move |state: &BackendState| {
                            let _ = states.send(state.clone());
                        },
                    )),
                    None,
                ),
                Err(error) => {
                    tracing_error(&error);
                    (None, Some(error))
                }
            }
        } else {
            match host_layout(&instance) {
                Ok(layout) => (
                    Some(BackendController::new(
                        move |generation, on_failure| {
                            DesktopBackend::Embedded(EmbeddedBackend::new(
                                layout.clone(),
                                generation,
                                on_failure,
                            ))
                        },
                        move |state: &BackendState| {
                            let _ = states.send(state.clone());
                        },
                    )),
                    None,
                ),
                Err(error) => {
                    tracing_error(&error);
                    (None, Some(error))
                }
            }
        };
        Startup::Owner(Self {
            runtime,
            backend,
            backend_error,
            activations,
            pending: Some(pending),
            backend_states: Some(backend_states),
            quitting,
        })
    }

    /// Start the first backend generation.
    pub fn start_backend(&self) {
        if let Some(backend) = self.backend.clone() {
            self.runtime.spawn(async move {
                let environment = async {
                    for failure in dsh_host::login_shell::adopt_login_shell_environment().await {
                        eprintln!("dsh: login shell {} failed ({})", failure.shell, failure.reason);
                    }
                    Ok(())
                };
                let _ = backend.start(environment).await;
            });
        }
    }

    /// Route a platform URL; only `dsh://open` focuses the owner.
    pub fn open_urls(&self, urls: Vec<String>) {
        for activation in urls.iter().filter_map(|url| instance::deep_link(url)) {
            let _ = self.activations.send(activation);
        }
    }

    pub fn activations(&mut self) -> Option<mpsc::UnboundedReceiver<Activation>> {
        self.pending.take()
    }

    pub fn backend_states(&mut self) -> Option<mpsc::UnboundedReceiver<BackendState>> {
        self.backend_states.take()
    }

    pub fn backend(&self) -> Option<Arc<BackendController<DesktopBackend>>> {
        self.backend.clone()
    }

    /// Exact launch-time reason no backend child can exist in this process.
    pub fn backend_error(&self) -> Option<String> {
        self.backend_error.clone()
    }

    /// Host-capable runtime used by verified native services whose public APIs
    /// are async tokio operations (notably open-in-app resolution/launching).
    pub fn runtime_handle(&self) -> tokio::runtime::Handle {
        self.runtime.handle().clone()
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    /// Begin quitting once; resolves after the Host child has stopped or the
    /// deadline expired. Later calls resolve immediately.
    pub fn quit(&self) -> impl Future<Output = ()> + Send + 'static {
        let first = !self.quitting.swap(true, Ordering::SeqCst);
        let backend = self.backend.clone().filter(|_| first);
        let teardown = self.runtime.spawn(async move {
            if let Some(backend) = backend {
                match tokio::time::timeout(QUIT_DEADLINE, backend.close()).await {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => tracing_error(&format!("desktop backend close: {error}")),
                    Err(_) => tracing_error("desktop backend close timed out"),
                }
                // A plugin worker that hangs is still there, with what it
                // started. The app exits now, so this is the last chance.
                dsh::end_plugin_processes();
            }
        });
        async move {
            let _ = teardown.await;
        }
    }
}

#[cfg(test)]
#[test]
fn a_later_launch_is_acknowledged_only_while_the_window_can_receive_it() {
    let (activations, mut window) = mpsc::unbounded_channel();
    let quitting = AtomicBool::new(false);
    assert!(forward_activation(&activations, &quitting, Activation::Focus));
    assert_eq!(window.try_recv().unwrap(), Activation::Focus);

    quitting.store(true, Ordering::SeqCst);
    assert!(!forward_activation(&activations, &quitting, Activation::Focus));
    assert!(window.try_recv().is_err());

    quitting.store(false, Ordering::SeqCst);
    drop(window);
    assert!(!forward_activation(&activations, &quitting, Activation::Focus));
}

fn host_layout(
    instance_dir: &std::path::Path,
) -> Result<desktop_runtime::DesktopRuntimeLayout, String> {
    let layout = desktop_runtime::layout(instance_dir);
    if let Err(error) = desktop_runtime::ensure_project_profile(&layout.project_dir) {
        return Err(format!(
            "desktop project profile initialization failed at {}: {error}",
            layout.project_dir.display()
        ));
    }
    Ok(layout)
}

fn host_environment(
    layout: &desktop_runtime::DesktopRuntimeLayout,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    // Without a bundled Python, the Office skills use the user's own.
    let bundled = layout.runtime_dir.join("runtime/primary-runtime");
    let primary_runtime = std::env::var_os("DSH_PRIMARY_RUNTIME")
        .filter(|value| !value.is_empty())
        .or_else(|| bundled.join("runtime.json").is_file().then(|| bundled.into()));
    let mut env = vec![
        (
            "DSH_DESKTOP_RUNTIME_DIR".into(),
            layout.runtime_dir.clone().into(),
        ),
        (
            "DSH_DESKTOP_PROJECT_DIR".into(),
            layout.project_dir.clone().into(),
        ),
    ];
    env.extend(primary_runtime.map(|value| ("DSH_PRIMARY_RUNTIME".into(), value)));
    for key in ["DSH_INSTALL_DIR", "DSH_RUNTIME_DIR", "DSH_HOME"] {
        if let Some(value) = std::env::var_os(key).filter(|value| !value.is_empty()) {
            env.push((key.into(), value));
        }
    }
    env
}

fn host_environment_strings(
    layout: &desktop_runtime::DesktopRuntimeLayout,
) -> Vec<(String, String)> {
    host_environment(layout)
        .into_iter()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

/// `DSH_DESKTOP_HOST` names the fallback Host executable; otherwise a sibling
/// `dsh` binary is used. `--host-child` keeps this process boundary available
/// for debugging while the default cold path embeds the same Rust Host plane.
fn host_launch(instance_dir: &std::path::Path) -> Result<HostLaunch, String> {
    let program = std::env::var_os("DSH_DESKTOP_HOST")
        .map(PathBuf::from)
        .or_else(|| {
            let sibling = std::env::current_exe().ok()?.with_file_name("dsh");
            sibling.is_file().then_some(sibling)
        })
        .ok_or_else(|| {
            "desktop backend executable is unavailable: set DSH_DESKTOP_HOST or place a dsh binary beside dsh-gpui".to_owned()
        })?;
    let layout = host_layout(instance_dir)?;
    Ok(HostLaunch {
        program,
        args: vec![
            "desktop-host".into(),
            layout.runtime_dir.clone().into_os_string(),
            layout.project_dir.clone().into_os_string(),
        ],
        env: host_environment(&layout),
        cwd: Some(layout.project_dir),
    })
}

/// Profile-scoped ownership directory, overridable for isolated profiles.
pub(crate) fn instance_directory() -> PathBuf {
    if let Some(directory) = std::env::var_os("DSH_DESKTOP_INSTANCE_DIR") {
        return directory.into();
    }
    let home = std::env::var_os("HOME").map_or_else(std::env::temp_dir, PathBuf::from);
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/dsh-gpui")
    } else if let Some(state) = std::env::var_os("XDG_STATE_HOME") {
        PathBuf::from(state).join("dsh-gpui")
    } else {
        home.join(".local/state/dsh-gpui")
    }
}

fn tracing_error(message: &str) {
    eprintln!("dsh-gpui: {message}");
}
