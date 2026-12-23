//! Bounded, escalating process shutdown. Oracle: `apps/cli/src/process-shutdown.ts`.

use std::{future::Future, time::Duration};

/// Grace allowed for the application tree to dispose before forced exit.
pub const PROCESS_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

/// How long the HTTP server may finish open requests before plugins are torn down.
///
/// The oracle cuts every connection at once (`packages/host/webserver/src/index.ts`,
/// `closeAllConnections`). Here a request that is being answered may finish.
/// An answer its plugin is still writing ends when the Host stops; a long poll
/// ends only with its plugin, so waiting the whole [`PROCESS_SHUTDOWN_TIMEOUT`]
/// for it would only delay the exit.
pub const HTTP_DRAIN_GRACE: Duration = Duration::from_secs(2);

/// Wait for a stopping HTTP server, at most `grace`. A server still busy then
/// keeps running beside the rest of the shutdown and ends with the process.
pub async fn drain_http<E: std::fmt::Display, J: std::fmt::Display>(
    server: impl Future<Output = Result<Result<(), E>, J>>,
    grace: Duration,
) -> Result<(), String> {
    match tokio::time::timeout(grace, server).await {
        Ok(Ok(served)) => served.map_err(|error| error.to_string()),
        Ok(Err(joined)) => Err(joined.to_string()),
        Err(_) => {
            tracing::info!(?grace, "requests still open at shutdown are cut");
            Ok(())
        }
    }
}

/// How the process should end after a shutdown request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// Disposal reached quiescence; return normally with this code.
    Complete(u8),
    /// Exit immediately with this code: disposal failed, timed out, was
    /// interrupted again, or a signal requested the exit and live handles must
    /// not keep the process alive.
    Force(u8),
}

impl Exit {
    pub fn code(self) -> u8 {
        match self {
            Self::Complete(code) | Self::Force(code) => code,
        }
    }
}

/// What started shutdown. Signal-initiated shutdown force-exits even after
/// successful disposal, matching `interrupt()` in the oracle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Natural(u8),
    Signal(u8),
}

/// Drive one disposal. A further interrupt while disposal runs escalates to a
/// forced exit with the original code.
pub async fn shutdown(
    trigger: Trigger,
    dispose: impl Future<Output = Result<(), impl std::fmt::Display>>,
    interrupted_again: impl Future<Output = ()>,
    timeout: Duration,
) -> Exit {
    let (code, force_after_dispose) = match trigger {
        Trigger::Natural(code) => (code, false),
        Trigger::Signal(code) => (code, true),
    };
    tokio::select! {
        result = dispose => match result {
            Ok(()) if !force_after_dispose => Exit::Complete(code),
            Ok(()) => Exit::Force(code),
            Err(error) => {
                tracing::error!(%error, "shutdown disposal failed");
                Exit::Force(code)
            }
        },
        () = tokio::time::sleep(timeout) => {
            tracing::error!(?timeout, "shutdown disposal timed out");
            Exit::Force(code)
        }
        () = interrupted_again => Exit::Force(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::{pending, ready};

    type Disposal = Result<(), &'static str>;

    #[tokio::test(start_paused = true)]
    async fn natural_completion_waits_for_disposal() {
        let exit = shutdown(
            Trigger::Natural(0),
            async {
                tokio::time::sleep(Duration::from_secs(1)).await;
                Disposal::Ok(())
            },
            pending(),
            PROCESS_SHUTDOWN_TIMEOUT,
        )
        .await;
        assert_eq!(exit, Exit::Complete(0));
    }

    #[tokio::test(start_paused = true)]
    async fn signals_failures_timeouts_and_repeats_force_exit() {
        let signal = shutdown(
            Trigger::Signal(130),
            ready(Disposal::Ok(())),
            pending(),
            PROCESS_SHUTDOWN_TIMEOUT,
        );
        assert_eq!(signal.await, Exit::Force(130));
        let failed = shutdown(
            Trigger::Natural(0),
            ready(Disposal::Err("x")),
            pending(),
            PROCESS_SHUTDOWN_TIMEOUT,
        );
        assert_eq!(failed.await, Exit::Force(0));
        let hung = shutdown(
            Trigger::Natural(0),
            pending::<Disposal>(),
            pending(),
            PROCESS_SHUTDOWN_TIMEOUT,
        );
        assert_eq!(hung.await, Exit::Force(0));
        let repeated = shutdown(
            Trigger::Signal(130),
            pending::<Disposal>(),
            ready(()),
            PROCESS_SHUTDOWN_TIMEOUT,
        );
        assert_eq!(repeated.await, Exit::Force(130));
    }
}
