//! Cordis face of `@deepseek-ai/dsh-session-projection-cache`.
//!
//! The oracle service opens the `session_projcache` domain, installs the three
//! lifecycle listeners that drive the throttled write-behind, and serves the
//! cached listing reads. This port keeps the same Config surface and delegates
//! the fold bookkeeping to the owned cache; the storage domain, projection
//! registry, session store, and event payloads are host-supplied seams because
//! their owning crates are not dependencies of this lane.

use std::path::PathBuf;
use std::sync::{Arc, Weak};

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{anyhow::Result, async_trait};

use crate::units::u031c::{
    Config, ProjectionCacheError, ProjectionCacheStore, ProjectionRegistryPort,
    SessionProjectionCache, SessionStorePort,
};

/// Cordis service key published by the oracle service class.
pub const PROJECTION_CACHE_SERVICE_KEY: &str = "sessionProjectionCache";
/// Plugin name used in activation diagnostics.
pub const PLUGIN_NAME: &str = "session-projection-cache";
/// Domain the cache opens on the storage hub.
pub const PROJECTION_CACHE_DOMAIN_NAME: &str = "session_projcache";

/// Host subscription seam for the three Session lifecycle notifications the
/// write-behind reacts to.
///
/// The oracle subscribes with `ctx.on`; its payload types belong to the Session
/// crate, so the host supplies the adapter. Subscriptions registered through
/// [`Context`] are effects: teardown removes them, and every listener must
/// ignore a cache that was already dropped.
pub trait ProjectionCacheEvents: Send + Sync {
    /// Install `session/created`, `session/event`, and `session/disposed`.
    fn install(&self, ctx: &Context, cache: Weak<SessionProjectionCache>) -> Result<()>;
}

/// Mounts the persisted projection cache for one opened store.
pub struct SessionProjectionCachePlugin {
    config: Config,
    store: ProjectionCacheStore,
    projections: Arc<dyn ProjectionRegistryPort>,
    sessions: Arc<dyn SessionStorePort>,
    events: Arc<dyn ProjectionCacheEvents>,
}

impl SessionProjectionCachePlugin {
    /// Validate the throttle triggers and assemble the plugin.
    ///
    /// # Errors
    /// Fails when either trigger is zero, like the oracle's `natural().min(1)`.
    pub fn new(
        config: Config,
        store: ProjectionCacheStore,
        projections: Arc<dyn ProjectionRegistryPort>,
        sessions: Arc<dyn SessionStorePort>,
        events: Arc<dyn ProjectionCacheEvents>,
    ) -> Result<Self, ProjectionCacheError> {
        config.validate()?;
        Ok(Self {
            config,
            store,
            projections,
            sessions,
            events,
        })
    }

    /// Open the cache tree under one storage root and assemble the plugin.
    ///
    /// # Errors
    /// Fails on an invalid Config, an unreadable cache tree, or a rejected
    /// record document.
    pub fn open(
        root: impl Into<PathBuf>,
        config: Config,
        projections: Arc<dyn ProjectionRegistryPort>,
        sessions: Arc<dyn SessionStorePort>,
        events: Arc<dyn ProjectionCacheEvents>,
    ) -> Result<Self, ProjectionCacheError> {
        let store = ProjectionCacheStore::open(root)?;
        Self::new(config, store, projections, sessions, events)
    }
}

#[async_trait]
impl Plugin for SessionProjectionCachePlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let cache = SessionProjectionCache::with_store(
            self.store.clone(),
            self.projections.clone(),
            self.sessions.clone(),
            self.config,
        )?;
        self.events.install(ctx, Arc::downgrade(&cache))?;
        let disposable = cache.clone();
        ctx.effect(move || async move { disposable.close().await; })?;
        ctx.provide(PROJECTION_CACHE_SERVICE_KEY, cache)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u031c::{
        CheckpointRecord, ProjectionCheckpoint, ProjectionSnapshot, ProjectionValues,
        RestoredProjection, SessionHeader, SessionLogOffset, SessionRef, empty_checkpoint,
        identity_of,
    };
    use dsh_prelude::serde_json::json;
    use std::sync::Mutex;

    struct Registry;

    impl ProjectionRegistryPort for Registry {
        fn view_checkpoint(
            &self,
            checkpoint: &ProjectionCheckpoint,
            keys: Option<&[String]>,
        ) -> ProjectionValues {
            let mut values = ProjectionValues::default();
            for (key, row) in checkpoint {
                if keys.is_none_or(|keys| keys.iter().any(|wanted| wanted == key)) {
                    values.insert(key.clone(), row.val.clone());
                }
            }
            values
        }

        fn checkpoint(&self, _: &SessionRef) -> ProjectionCheckpoint {
            empty_checkpoint()
        }

        fn hydrate(
            &self,
            _: &SessionRef,
            checkpoint: &ProjectionCheckpoint,
            _: &[crate::units::u031c::EventEnvelope],
            _: SessionLogOffset,
        ) -> Result<ProjectionSnapshot, String> {
            Ok(ProjectionSnapshot {
                as_of_seq: crate::units::u031c::SessionSeqCursor::EMPTY,
                values: self.view_checkpoint(checkpoint, None),
            })
        }

        fn restore(
            &self,
            checkpoint: &ProjectionCheckpoint,
            _: &[crate::units::u031c::EventEnvelope],
            _: SessionLogOffset,
            _: &SessionHeader,
            _: SessionLogOffset,
        ) -> Result<RestoredProjection, String> {
            Ok(RestoredProjection {
                snapshot: ProjectionSnapshot {
                    as_of_seq: crate::units::u031c::SessionSeqCursor::EMPTY,
                    values: self.view_checkpoint(checkpoint, None),
                },
                checkpoint: empty_checkpoint(),
            })
        }
    }

    struct Sessions;

    #[async_trait]
    impl SessionStorePort for Sessions {
        async fn flush_live_session(&self, _: &SessionRef) -> Result<(), String> {
            Ok(())
        }
    }

    #[derive(Default)]
    struct Events {
        installed: Mutex<Vec<Weak<SessionProjectionCache>>>,
    }

    impl ProjectionCacheEvents for Events {
        fn install(&self, _: &Context, cache: Weak<SessionProjectionCache>) -> Result<()> {
            self.installed.lock().unwrap().push(cache);
            Ok(())
        }
    }

    /// Per-test cache tree under the platform temporary directory.
    struct TempRoot(std::path::PathBuf);

    impl TempRoot {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "dsh-projection-cache-{}",
                dsh_prelude::uuid::Uuid::new_v4()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future)
    }

    fn header() -> SessionHeader {
        SessionHeader {
            version: 4,
            id: crate::units::u031c::SessionId("session-1".into()),
            created_at: 1_700_000_000_000,
            cwd: Some("/tmp".into()),
            is_seeded: false,
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        }
    }

    fn plugin(root: &std::path::Path, events: Arc<Events>) -> SessionProjectionCachePlugin {
        SessionProjectionCachePlugin::open(
            root,
            Config::new(4, 250).unwrap(),
            Arc::new(Registry),
            Arc::new(Sessions),
            events,
        )
        .unwrap()
    }

    #[test]
    fn mounting_publishes_the_cache_and_installs_the_write_behind() {
        let directory = TempRoot::new();
        let events = Arc::new(Events::default());
        let mut runtime = dsh_cordis::Runtime::new();
        block_on(async {
            runtime
                .mount(&plugin(directory.path(), events.clone()))
                .await
                .unwrap();
            let cache = runtime
                .get::<SessionProjectionCache>(PROJECTION_CACHE_SERVICE_KEY)
                .expect("cache service is published");
            assert!(events.installed.lock().unwrap()[0].upgrade().is_some());
            // The cold read serves the empty fold and queues the write-back.
            let snapshot = cache
                .cold_snapshot(&header(), SessionLogOffset::ZERO, &[])
                .expect("cold snapshot");
            assert_eq!(snapshot.as_of_seq, crate::units::u031c::SessionSeqCursor::EMPTY);
            assert!(snapshot.values.is_empty());
            let record = directory.path().join("session_projcache/sessions/session-1.json");
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while !record.exists() && std::time::Instant::now() < deadline {
                dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            assert!(record.exists(), "write-back lands at <root>/session_projcache/sessions/<id>.json");
            runtime.shutdown().await;
        });
        assert!(events.installed.lock().unwrap()[0].upgrade().is_none());
    }

    #[test]
    fn zero_triggers_are_rejected_before_mounting() {
        let directory = TempRoot::new();
        let store = ProjectionCacheStore::open(directory.path()).unwrap();
        let error = SessionProjectionCachePlugin::new(
            Config {
                write_every_events: 0,
                write_interval_ms: 250,
            },
            store.clone(),
            Arc::new(Registry),
            Arc::new(Sessions),
            Arc::new(Events::default()),
        )
        .err()
        .expect("zero count rejected");
        assert!(error.to_string().contains("writeEveryEvents must be a positive integer"));
        let error = SessionProjectionCachePlugin::new(
            Config {
                write_every_events: 4,
                write_interval_ms: 0,
            },
            store,
            Arc::new(Registry),
            Arc::new(Sessions),
            Arc::new(Events::default()),
        )
        .err()
        .expect("zero interval rejected");
        assert!(error.to_string().contains("writeIntervalMs must be a positive integer"));
    }

    #[test]
    fn teardown_stops_accepting_and_closes_the_store() {
        let directory = TempRoot::new();
        let store = ProjectionCacheStore::open(directory.path()).unwrap();
        let events = Arc::new(Events::default());
        let plugin = SessionProjectionCachePlugin::new(
            Config::new(1, 1).unwrap(),
            store.clone(),
            Arc::new(Registry),
            Arc::new(Sessions),
            events,
        )
        .unwrap();
        block_on(async {
            let mut runtime = dsh_cordis::Runtime::new();
            runtime.mount(&plugin).await.unwrap();
            runtime.shutdown().await;
        });
        assert!(store.is_closed());
    }

    #[test]
    fn a_seeded_record_is_served_only_for_its_own_log_identity() {
        let directory = TempRoot::new();
        let store = ProjectionCacheStore::open(directory.path()).unwrap();
        let header = header();
        let identity = identity_of(&header, SessionLogOffset::ZERO).unwrap();
        let mut rows = empty_checkpoint();
        rows.insert(
            "title".into(),
            crate::units::u031c::CheckpointRow {
                ver: 1,
                seq: crate::units::u031c::SessionSeqCursor::EMPTY,
                val: json!("seeded title"),
            },
        );
        block_on(store.put("session-1", CheckpointRecord { identity: identity.as_checkpoint_identity(), rows })).unwrap();
        let cache = SessionProjectionCache::with_store(
            store,
            Arc::new(Registry),
            Arc::new(Sessions),
            Config::new(4, 250).unwrap(),
        )
        .unwrap();
        let snapshot = cache.cached_snapshot(&header, None).expect("record serves its lifecycle");
        assert_eq!(snapshot.values.get("title"), Some(&json!("seeded title")));
        let mut other = header.clone();
        other.created_at += 1;
        assert!(cache.cached_snapshot(&other, None).is_none());
    }
}
