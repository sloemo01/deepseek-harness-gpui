//! The `workspace-changes` row: turn snapshots, whole-file captures, and the
//! `workspaceChanges` service.
//!
//! Ported from `packages/deliverables/workspace-changes/src/index.ts`. The
//! oracle's `apply()` validates five bounds, resolves git once, publishes the
//! service, and subscribes to the Session, filesystem and tool events that drive
//! the recorder. This module owns exactly that composition; the state machine
//! itself stays in [`crate::units::u040a`].
//!
//! Two of the oracle's listeners have no native channel yet, so their entry
//! points stay on [`WorkspaceChangesRegistry`] for the owning composition:
//! `agent/turn-stopping` (the native agent loop exposes turn hooks only to its
//! own composed services) and the `fs/write-intent`, `fs/edit-intent` and
//! `fs/delete-intent` waterfalls (their native input representation is not owned
//! by a shared crate). Without them the recorder still summarizes every turn
//! from its `turn/start` and `turn/end` snapshots and records at `turn/end`
//! rather than inside the turn.

use std::sync::Arc;

use dsh_cordis::events::EventError;
use dsh_cordis::{Context, EVENT_PLANE_SERVICE_KEY, EventListener, EventPlane, Plugin};
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput, SessionEventPublication};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;

use crate::units::u040a::git::Cancellation;
use crate::units::u040a::plugin::{
    ApplyDependencies, Config, PLUGIN_NAME, SessionHeaderFacts, WorkspaceChangesRegistry, apply,
    eligible,
};
use crate::units::u040a::recorder::WorkspaceChangeEmitter;
use crate::units::u040a::types::{WORKSPACE_CHANGES_EVENT, WorkspaceChangesEventData};

/// Cordis service key of the recorder registry, exactly the oracle's
/// `ctx.workspaceChanges`.
pub const SERVICE_KEY: &str = "workspaceChanges";

/// Session notification carrying one committed Session event.
pub const SESSION_EVENT: &str = "session/event";

/// Session notification carrying the disposed live Session.
pub const SESSION_DISPOSED: &str = "session/disposed";

/// Native services the recorder needs besides its own configuration.
pub const REQUIRED_SERVICES: [&str; 1] = [EVENT_PLANE_SERVICE_KEY];

/// The oracle's `inject` list, kept for comparison against what this row reads.
pub const PLUGIN_INJECT: [&str; 2] = ["subprocess", "fs"];

/// Largest integer a JavaScript number represents exactly.
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// Read the row's config document.
///
/// Schemastery types all five fields as `number().default(...)`, so a non-number
/// fails plugin load while a number outside the positive-integer domain fails
/// with the oracle's own `apply()` text. An absent field takes the default and
/// unknown keys are ignored.
///
/// # Errors
/// Fails with the first field that is not a number, or with
/// `workspace-changes requires a positive integer <field>`.
pub fn config_from_value(config: &Value) -> Result<Config, String> {
    let defaults = Config::default();
    let document = match config {
        Value::Null => return Ok(defaults),
        Value::Object(document) => document,
        _ => return Err("workspace-changes config must be an object".to_owned()),
    };
    let read = |field: &'static str, default: u64| -> Result<u64, String> {
        let Some(value) = document.get(field) else {
            return Ok(default);
        };
        let Some(number) = value.as_f64() else {
            return Err(format!("{field} must be a number"));
        };
        // The oracle's apply() runs after the schema, so a fractional, negative,
        // zero, or unsafe value reports the positive-integer rule instead.
        if !number.is_finite()
            || number.fract() != 0.0
            || number < 1.0
            || number > MAX_SAFE_INTEGER as f64
        {
            return Err(format!(
                "workspace-changes requires a positive integer {field}"
            ));
        }
        Ok(number as u64)
    };
    Ok(Config {
        timeout_ms: read("timeoutMs", defaults.timeout_ms)?,
        output_max_bytes: usize::try_from(read(
            "outputMaxBytes",
            defaults.output_max_bytes as u64,
        )?)
        .map_err(|_| "outputMaxBytes exceeds this platform's address space".to_owned())?,
        max_files: usize::try_from(read("maxFiles", defaults.max_files as u64)?)
            .map_err(|_| "maxFiles exceeds this platform's address space".to_owned())?,
        max_file_bytes: usize::try_from(read("maxFileBytes", defaults.max_file_bytes as u64)?)
            .map_err(|_| "maxFileBytes exceeds this platform's address space".to_owned())?,
        diff_timeout_ms: read("diffTimeoutMs", defaults.diff_timeout_ms)?,
    })
}

/// The `workspaceDirectory` lookup the oracle reads through `ctx.get`.
///
/// The oracle prefers the Session's current directory from the working-directory
/// service and falls back to the header's original directory, which is what a
/// composition without that service gets here.
pub trait SessionWorkingDirectory: Send + Sync {
    /// The Session's current working directory.
    fn get(&self, session_id: &str) -> Option<String>;
}

/// Append one `workspace/changes` event to a live Session.
///
/// The summary itself stays host-side; the event carries only the turn number,
/// and its committed sequence is the key [`crate::units::u040a::WorkspaceChangesRegistry::summary`]
/// answers with.
struct LiveSessionEmitter {
    session: LiveSession,
}

#[async_trait]
impl WorkspaceChangeEmitter for LiveSessionEmitter {
    async fn append_workspace_changes(&self, turn: u64) -> Option<u64> {
        let data = serde_json::to_value(WorkspaceChangesEventData { turn }).ok()?;
        let event = SessionEventInput {
            kind: WORKSPACE_CHANGES_EVENT.to_owned(),
            data,
            surface_op: None,
            source_event_seqs: None,
            ignorable: None,
            time: None,
        };
        self.session
            .append(event)
            .ok()
            .map(|envelope| envelope.seq.get())
    }
}

/// Header facts of one live Session, in the shape the eligibility rule reads.
fn header_facts(session: &LiveSession) -> SessionHeaderFacts {
    let header = session.header();
    SessionHeaderFacts {
        cwd: header.cwd.clone(),
        origin: header.origin.map(|origin| origin.as_str().to_owned()),
        delegation_depth: header.delegation_depth,
    }
}

/// `session/event` projection: the recorder sees every committed event of a
/// top-level Session.
struct SessionEventListener {
    registry: Arc<WorkspaceChangesRegistry>,
    working_directory: Option<Arc<dyn SessionWorkingDirectory>>,
}

impl EventListener<SessionEventPublication> for SessionEventListener {
    fn call(&self, publication: &SessionEventPublication) -> std::result::Result<(), EventError> {
        let session_id = publication.session.id().as_str().to_owned();
        let turn = publication.event.data.get("turn").and_then(Value::as_u64);
        match publication.event.kind.as_str() {
            "turn/start" => {
                let Some(turn) = turn else { return Ok(()) };
                let header = header_facts(&publication.session);
                let current = self
                    .working_directory
                    .as_ref()
                    .and_then(|directory| directory.get(&session_id));
                let emitter: Arc<dyn WorkspaceChangeEmitter> = Arc::new(LiveSessionEmitter {
                    session: publication.session.clone(),
                });
                self.registry
                    .turn_start(session_id, &header, current, turn, emitter);
            }
            "workspace-root/change" => {
                if let Some(cwd) = publication.event.data.get("cwd").and_then(Value::as_str) {
                    self.registry.workspace_root_changed(&session_id, cwd);
                }
            }
            "tool/result" => {
                if let Some(turn) = turn {
                    self.registry.observe_tool_result(
                        &session_id,
                        turn,
                        publication.event.seq.get() as i64,
                    );
                }
            }
            "turn/end" => {
                if let Some(turn) = turn {
                    self.registry.turn_end(&session_id, turn);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// `session/disposed` projection: drop the recorder and everything it kept.
struct SessionDisposedListener {
    registry: Arc<WorkspaceChangesRegistry>,
}

impl EventListener<LiveSession> for SessionDisposedListener {
    fn call(&self, session: &LiveSession) -> std::result::Result<(), EventError> {
        let registry = Arc::clone(&self.registry);
        let session_id = session.id().as_str().to_owned();
        // Disposal is awaited by the recorder's own queue; the notification
        // channel is synchronous, so the wait runs on the runtime.
        dsh_prelude::tokio::spawn(async move {
            registry.dispose_session(&session_id).await;
        });
        Ok(())
    }
}

/// The row's Cordis plugin.
pub struct WorkspaceChangesPlugin {
    config: Config,
    working_directory: Option<Arc<dyn SessionWorkingDirectory>>,
    temp_root: String,
}

impl WorkspaceChangesPlugin {
    /// Build the row from validated config.
    pub fn new(config: Config) -> Self {
        Self {
            config,
            working_directory: None,
            temp_root: std::env::temp_dir().to_string_lossy().into_owned(),
        }
    }

    /// Read the `workingDirectory` service, when the composition mounted one.
    pub fn with_working_directory(
        mut self,
        directory: Option<Arc<dyn SessionWorkingDirectory>>,
    ) -> Self {
        self.working_directory = directory;
        self
    }

    /// Override the directory that receives each Session's temporary captures.
    pub fn with_temp_root(mut self, temp_root: impl Into<String>) -> Self {
        self.temp_root = temp_root.into();
        self
    }
}

#[async_trait]
impl Plugin for WorkspaceChangesPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let plane = ctx
            .get::<EventPlane>(EVENT_PLANE_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{PLUGIN_NAME}: cordis event plane service is unavailable"))?;
        let registry = Arc::new(
            apply(
                &self.config,
                ApplyDependencies {
                    temp_root: self.temp_root.clone(),
                    warn: Arc::new(|message| dsh_prelude::tracing::warn!("{message}")),
                    info: Arc::new(|message| dsh_prelude::tracing::info!("{message}")),
                },
                &Cancellation::default(),
            )
            .await
            .map_err(|error| anyhow!("{PLUGIN_NAME}: {error}"))?,
        );
        ctx.provide(SERVICE_KEY, Arc::clone(&registry))?;
        plane.event::<SessionEventPublication>(SESSION_EVENT).on(
            ctx,
            false,
            SessionEventListener {
                registry: Arc::clone(&registry),
                working_directory: self.working_directory.clone(),
            },
        )?;
        plane.event::<LiveSession>(SESSION_DISPOSED).on(
            ctx,
            false,
            SessionDisposedListener {
                registry: Arc::clone(&registry),
            },
        )?;
        // The oracle aborts its lifetime and disposes every recorder when the
        // plugin is unmounted.
        ctx.effect(move || async move {
            registry.dispose_all().await;
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u040a::plugin::eligible as unit_eligible;
    use dsh_cordis::{EventPlaneProvider, Runtime};
    use dsh_prelude::serde_json::json;
    use std::sync::Mutex;

    #[test]
    fn config_defaults_match_the_oracle() {
        let config = config_from_value(&Value::Null).unwrap();
        assert_eq!(config, Config::default());
        assert_eq!(config.timeout_ms, 30_000);
        assert_eq!(config.output_max_bytes, 8 * 1024 * 1024);
        assert_eq!(config.max_files, 500);
        assert_eq!(config.max_file_bytes, 2 * 1024 * 1024);
        assert_eq!(config.diff_timeout_ms, 100);
        // Unknown keys are ignored, as Schemastery ignores them.
        let config = config_from_value(&json!({"maxFiles": 12, "unrelated": true})).unwrap();
        assert_eq!(config.max_files, 12);
    }

    #[test]
    fn invalid_bounds_report_the_oracle_texts() {
        for (document, expected) in [
            (
                json!({"timeoutMs": 0}),
                "workspace-changes requires a positive integer timeoutMs",
            ),
            (
                json!({"outputMaxBytes": -1}),
                "workspace-changes requires a positive integer outputMaxBytes",
            ),
            (
                json!({"maxFiles": 1.5}),
                "workspace-changes requires a positive integer maxFiles",
            ),
            (
                json!({"maxFileBytes": 0}),
                "workspace-changes requires a positive integer maxFileBytes",
            ),
            (
                json!({"diffTimeoutMs": -2}),
                "workspace-changes requires a positive integer diffTimeoutMs",
            ),
            (json!({"maxFiles": "500"}), "maxFiles must be a number"),
            (
                json!({"timeoutMs": 1e300}),
                "workspace-changes requires a positive integer timeoutMs",
            ),
        ] {
            assert_eq!(config_from_value(&document).unwrap_err(), expected);
        }
        assert_eq!(
            config_from_value(&json!([1])).unwrap_err(),
            "workspace-changes config must be an object"
        );
    }

    #[test]
    fn eligibility_reads_the_session_header_like_the_oracle() {
        let top = SessionHeaderFacts {
            cwd: Some("/repo".into()),
            origin: None,
            delegation_depth: None,
        };
        assert_eq!(unit_eligible(&top), Some("/repo".into()));
        let suppressed = SessionHeaderFacts {
            cwd: Some("/repo".into()),
            origin: Some("subagent".into()),
            delegation_depth: None,
        };
        assert_eq!(unit_eligible(&suppressed), None);
        assert_eq!(
            unit_eligible(&SessionHeaderFacts {
                delegation_depth: Some(2),
                ..top
            }),
            None
        );
    }

    struct FakeWorkingDirectory {
        current: Mutex<Option<String>>,
    }

    impl SessionWorkingDirectory for FakeWorkingDirectory {
        fn get(&self, _session_id: &str) -> Option<String> {
            self.current.lock().expect("directory poisoned").clone()
        }
    }

    fn registry() -> Arc<WorkspaceChangesRegistry> {
        Arc::new(WorkspaceChangesRegistry::new(
            crate::units::u040a::recorder::RecorderEnvironment {
                git: crate::units::u040a::recorder::GitSource::Ready(None),
                temp_root: std::env::temp_dir().to_string_lossy().into_owned(),
                max_files: 500,
                max_file_bytes: 1024,
                diff_timeout_ms: 100,
                warn: Arc::new(|_| {}),
            },
        ))
    }

    #[test]
    fn the_row_publishes_the_service_and_tears_it_down() {
        let runtime = dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime");
        runtime.block_on(async {
            let mut running = Runtime::new();
            running
                .mount(&EventPlaneProvider::new(Arc::new(EventPlane::new())))
                .await
                .unwrap();
            let plugin = WorkspaceChangesPlugin::new(Config::default());
            running.mount(&plugin).await.unwrap();
            assert!(running.has(SERVICE_KEY));
            let service = running
                .get::<WorkspaceChangesRegistry>(SERVICE_KEY)
                .expect("workspaceChanges service");
            // A session this row never recorded answers nothing rather than failing.
            assert!(service.summary("unknown", 0).is_none());
            running.shutdown().await;
        });
    }

    #[test]
    fn the_plugin_refuses_a_runtime_without_the_event_plane() {
        let runtime = dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime");
        runtime.block_on(async {
            let mut running = Runtime::new();
            let error = running
                .mount(&WorkspaceChangesPlugin::new(Config::default()))
                .await
                .err()
                .expect("no event plane");
            assert!(
                format!("{error:#}").contains("cordis event plane service is unavailable"),
                "{error:#}"
            );
        });
    }

    fn live_session(id: &str, cwd: Option<&str>) -> LiveSession {
        let mut header =
            dsh_core_session::SessionHeader::new(dsh_core_session::SessionId::from(id), 1);
        header.cwd = cwd.map(str::to_owned);
        LiveSession::new(header, Vec::new()).expect("a valid seed log")
    }

    fn publication(session: &LiveSession, kind: &str, data: Value) -> SessionEventPublication {
        SessionEventPublication {
            session: session.clone(),
            event: dsh_core_session::EventEnvelope {
                kind: kind.to_owned(),
                seq: dsh_core_session::SessionSeq::try_from(3).unwrap(),
                time: 1,
                data: data.into(),
                ignorable: None,
                surface_op: None,
                source_event_seqs: None,
            },
        }
    }

    #[test]
    fn session_events_drive_the_recorder_in_order() {
        let runtime = dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime");
        runtime.block_on(async {
            let registry = registry();
            let directory = Arc::new(FakeWorkingDirectory {
                current: Mutex::new(Some("/workspace/current".into())),
            });
            let listener = SessionEventListener {
                registry: Arc::clone(&registry),
                working_directory: Some(directory),
            };
            let session = live_session("session-1", Some("/workspace/original"));
            // A tool result before any turn start records nothing.
            listener
                .call(&publication(&session, "tool/result", json!({"turn": 1})))
                .unwrap();
            assert!(registry.summary("session-1", 3).is_none());
            // turn/start opens the recorder; the summary still waits for turn/end.
            listener
                .call(&publication(&session, "turn/start", json!({"turn": 1})))
                .unwrap();
            assert!(registry.summary("session-1", 3).is_none());
            listener
                .call(&publication(
                    &session,
                    "workspace-root/change",
                    json!({"cwd": "/workspace/moved"}),
                ))
                .unwrap();
            listener
                .call(&publication(&session, "tool/result", json!({"turn": 1})))
                .unwrap();
            listener
                .call(&publication(&session, "turn/end", json!({"turn": 1})))
                .unwrap();
            // An unrelated event kind is ignored without disturbing the recorder.
            listener
                .call(&publication(&session, "message/user", json!({})))
                .unwrap();
            assert!(registry.summary("session-1", 3).is_none());
            registry.dispose_all().await;
        });
    }

    #[test]
    fn header_facts_report_a_delegated_child_as_a_subagent() {
        let mut header =
            dsh_core_session::SessionHeader::new(dsh_core_session::SessionId::from("child"), 1);
        header.cwd = Some("/repo".into());
        header.origin = Some(dsh_core_session::SessionOrigin::Subagent);
        let session = LiveSession::new(header, Vec::new()).expect("a valid seed log");
        let facts = header_facts(&session);
        assert_eq!(facts.origin.as_deref(), Some("subagent"));
        assert_eq!(unit_eligible(&facts), None);
        let top = live_session("top", Some("/repo"));
        assert_eq!(unit_eligible(&header_facts(&top)), Some("/repo".into()));
    }
}
