//! The `terminal` plugin: publish the owner-scoped PTY registry.
//!
//! Port of `packages/terminal/terminal/src/index.ts`: the row is a Cordis
//! `Service` whose constructor publishes `terminals` and registers one effect
//! that disposes the registry. Backends register through
//! [`TerminalService::register_backend`]; owner admission and retirement are the
//! composition's calls to [`TerminalService::register_owner`] and
//! [`TerminalService::dispose_owner`], which the oracle performs from each
//! Agent's own scope effect.
//!
//! The row reads no config: `TerminalSessionService` declares no schema.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::Result;
use dsh_prelude::async_trait;
use dsh_prelude::tracing::warn;

use crate::units::u114b::TerminalService;

/// Cordis plugin identity. The TypeScript module exports no `name`; the row is
/// named after its package.
pub const NAME: &str = "terminal";

/// Service key the oracle's `super(ctx, 'terminals')` publishes.
pub const TERMINAL_SERVICE_KEY: &str = "terminals";

/// The PTY registry service.
#[derive(Debug, Clone, Copy, Default)]
pub struct TerminalPlugin;

#[async_trait]
impl Plugin for TerminalPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let service = Arc::new(TerminalService::default());
        ctx.provide(TERMINAL_SERVICE_KEY, Arc::clone(&service))?;
        // The oracle's constructor effect awaits `disposeAll()`; teardown is
        // best-effort there too, so a close failure is reported and swallowed.
        ctx.effect(move || async move {
            if let Err(error) = service.dispose().await {
                warn!("terminal: PTY teardown reported a failure: {error}");
            }
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::units::u114b::{
        Backend, BackendSession, CancellationToken, OwnerId, ReadRequest, SendOperation,
        SendRequest, Signal, SpawnRequest, SpawnSpec, Status, TerminalError,
    };
    use dsh_cordis::Runtime;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Backend that records close calls and never touches a real terminal.
    struct FakeBackend {
        closes: Arc<AtomicUsize>,
    }

    struct FakeSession {
        closes: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl BackendSession for FakeSession {
        fn motd(&self) -> &str {
            "fake"
        }

        fn pid(&self) -> Option<u32> {
            Some(4242)
        }

        fn start_send(&self, _request: SendRequest) -> Result<Arc<dyn SendOperation>, TerminalError> {
            Err(TerminalError::plain("fake backend has no send"))
        }

        fn read(&self, _request: ReadRequest) -> crate::units::u114b::ReadResult {
            crate::units::u114b::ReadResult::default()
        }

        async fn signal(&self, _signal: Signal) -> Result<u32, TerminalError> {
            Ok(4242)
        }

        fn status(&self) -> Status {
            Status::Running
        }

        async fn close(&self, _reason: &str) -> Result<(), TerminalError> {
            self.closes.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[async_trait]
    impl Backend for FakeBackend {
        fn kind(&self) -> &str {
            "fake"
        }

        async fn spawn(
            &self,
            _spec: SpawnSpec,
            _cancellation: &CancellationToken,
        ) -> Result<Arc<dyn BackendSession>, TerminalError> {
            Ok(Arc::new(FakeSession {
                closes: Arc::clone(&self.closes),
            }))
        }
    }

    fn spawn_request() -> SpawnRequest {
        SpawnRequest {
            backend: "fake".into(),
            name: None,
            cwd: None,
        }
    }

    async fn mounted() -> (Runtime, Arc<TerminalService>) {
        let mut runtime = Runtime::new();
        runtime.mount(&TerminalPlugin).await.unwrap();
        let service = runtime
            .get::<TerminalService>(TERMINAL_SERVICE_KEY)
            .expect("terminals is provided");
        (runtime, service)
    }

    #[test]
    fn plugin_identity_and_service_key_match_the_source() {
        assert_eq!(NAME, "terminal");
        assert_eq!(TERMINAL_SERVICE_KEY, "terminals");
    }

    #[tokio::test]
    async fn publishes_an_empty_registry() {
        let (runtime, service) = mounted().await;
        assert!(service.list_backends().is_empty());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn backends_register_by_type_and_reject_duplicates() {
        let (runtime, service) = mounted().await;
        let closes = Arc::new(AtomicUsize::new(0));
        let registration = service
            .register_backend(Arc::new(FakeBackend {
                closes: Arc::clone(&closes),
            }))
            .unwrap();
        assert_eq!(service.list_backends(), ["fake"]);
        let duplicate = service.register_backend(Arc::new(FakeBackend { closes }));
        match duplicate {
            Ok(_) => panic!("a repeated backend type must be rejected"),
            Err(error) => assert_eq!(
                error.code,
                crate::units::u114b::error_codes::DUPLICATE_BACKEND
            ),
        }
        // Dropping the contribution removes exactly that backend type.
        drop(registration);
        assert!(service.list_backends().is_empty());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn an_unregistered_owner_cannot_spawn() {
        let (runtime, service) = mounted().await;
        service
            .register_backend(Arc::new(FakeBackend {
                closes: Arc::new(AtomicUsize::new(0)),
            }))
            .unwrap();
        let owner = OwnerId("agent-1".into());
        let failure = service
            .spawn(
                &owner,
                spawn_request(),
                &CancellationToken::default(),
            )
            .await
            .unwrap_err();
        assert_eq!(
            failure.code,
            crate::units::u114b::error_codes::OWNER_NOT_LIVE
        );
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn teardown_disposes_published_sessions() {
        let (runtime, service) = mounted().await;
        let closes = Arc::new(AtomicUsize::new(0));
        // Keep the contribution: dropping it removes the backend type.
        let _backend = service
            .register_backend(Arc::new(FakeBackend {
                closes: Arc::clone(&closes),
            }))
            .unwrap();
        let owner = OwnerId("agent-1".into());
        service.register_owner(owner.clone()).unwrap();
        let spawned = service
            .spawn(
                &owner,
                spawn_request(),
                &CancellationToken::default(),
            )
            .await
            .expect("the fake backend spawns");
        assert_eq!(service.list(&owner).len(), 1);
        runtime.shutdown().await;
        assert_eq!(
            closes.load(Ordering::SeqCst),
            1,
            "PTY teardown closes every published session exactly once"
        );
        let _ = spawned;
    }
}
