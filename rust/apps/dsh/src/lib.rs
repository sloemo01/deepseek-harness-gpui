//! Host runtime surfaces shared by the `dsh` executable and embedded desktop shells.

pub mod crashing_plugins;
pub mod desktop;
pub mod desktop_remote;
pub mod runtime_boot;
pub mod settings_profile;
pub mod startup_surface;

/// App activity signals that decide when the plugin worker may stop while
/// idle and when to restart it ahead of use.
pub use dsh_cordis::js_bridge::worker_idle_signals;

use dsh_host::shutdown::Exit;
use std::{io, process::ExitCode};

/// Initialize tracing for either the CLI process or an embedding shell. In an
/// embedding shell this makes Host lifecycle and activation diagnostics visible
/// on the shell's stderr log; repeated initialization is harmless. Without
/// `RUST_LOG`, warnings and errors are written.
pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_writer(io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::builder()
                .with_default_directive(tracing_subscriber::filter::LevelFilter::WARN.into())
                .from_env_lossy(),
        )
        .try_init();
}

/// A forced exit must not wait for live handles in the runtime.
pub fn finish(exit: Exit) -> anyhow::Result<ExitCode> {
    match exit {
        Exit::Complete(code) => Ok(ExitCode::from(code)),
        Exit::Force(code) => std::process::exit(code.into()),
    }
}

/// Profile shutdown uses 0 for SIGTERM and 130 for SIGINT, after cleanup.
/// See `apps/cli/src/profile-boot.ts`.
pub struct Signals {
    #[cfg(unix)]
    interrupt: Option<tokio::signal::unix::Signal>,
    #[cfg(unix)]
    terminate: Option<tokio::signal::unix::Signal>,
    #[cfg(windows)]
    enabled: bool,
}

impl Signals {
    pub fn install() -> io::Result<Self> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            Ok(Self {
                interrupt: Some(signal(SignalKind::interrupt())?),
                terminate: Some(signal(SignalKind::terminate())?),
            })
        }
        #[cfg(windows)]
        return Ok(Self { enabled: true });
        #[cfg(not(any(unix, windows)))]
        Ok(Self {})
    }

    /// An embedded Host is owned by its shell's control channel. It must not
    /// consume process termination signals intended for the shell as a whole.
    pub fn disabled() -> Self {
        #[cfg(unix)]
        {
            Self {
                interrupt: None,
                terminate: None,
            }
        }
        #[cfg(windows)]
        return Self { enabled: false };
        #[cfg(not(any(unix, windows)))]
        Self {}
    }

    pub async fn wait(&mut self) -> u8 {
        #[cfg(unix)]
        {
            match (&mut self.interrupt, &mut self.terminate) {
                (Some(interrupt), Some(terminate)) => tokio::select! {
                    _ = interrupt.recv() => 130,
                    _ = terminate.recv() => 0,
                },
                _ => std::future::pending().await,
            }
        }
        #[cfg(not(unix))]
        {
            #[cfg(windows)]
            if !self.enabled {
                return std::future::pending().await;
            }
            if let Err(error) = tokio::signal::ctrl_c().await {
                tracing::error!(%error, "could not receive a shutdown signal");
                return 1;
            }
            130
        }
    }
}
