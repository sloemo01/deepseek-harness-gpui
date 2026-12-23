use std::sync::{Arc, Weak};

use dsh_cordis::{Context, Plugin};
use dsh_core_agent::Agent;
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_deliverables_workspace_changes::units::u040a::plugin::ApplyDependencies;
use dsh_deliverables_workspace_changes::units::u040a::{
    Cancellation, Config, SessionHeaderFacts, WORKSPACE_CHANGES_EVENT, WorkspaceChangeEmitter,
    WorkspaceChangesRegistry, apply, validate_config,
};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::{Value, from_value, json},
};
use dsh_vendor_loader::units::u101b::NativeFactory;

pub struct WorkspaceChangesFactory;

impl NativeFactory for WorkspaceChangesFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config = if config.is_null() {
            Config::default()
        } else {
            from_value(config)?
        };
        validate_config(&config).map_err(|error| anyhow!(error))?;
        Ok(Arc::new(WorkspaceChangesPlugin(config)))
    }
}

struct WorkspaceChangesPlugin(Config);

#[async_trait]
impl Plugin for WorkspaceChangesPlugin {
    fn name(&self) -> &'static str {
        "workspace-changes"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let lifetime = Cancellation::default();
        let registry = Arc::new(
            apply(
                &self.0,
                ApplyDependencies {
                    temp_root: std::env::temp_dir().to_string_lossy().into_owned(),
                    warn: Arc::new(|message| tracing::warn!("{message}")),
                    info: Arc::new(|message| tracing::info!("{message}")),
                },
                &lifetime,
            )
            .await
            .map_err(|error| anyhow!(error))?,
        );
        ctx.provide("workspaceChanges", registry.clone())?;
        ctx.effect(move || async move {
            lifetime.cancel();
            registry.dispose_all().await;
        })?;
        Ok(())
    }
}

struct SessionEmitter(Weak<Agent>);

#[async_trait]
impl WorkspaceChangeEmitter for SessionEmitter {
    async fn append_workspace_changes(&self, turn: u64) -> Option<u64> {
        let agent = self.0.upgrade()?;
        match agent.append_event(WORKSPACE_CHANGES_EVENT, json!({ "turn": turn })) {
            Ok(event) => Some(event.seq.get()),
            Err(error) => {
                tracing::warn!(%error, "workspace change announcement failed");
                None
            }
        }
    }
}

pub(crate) fn observe_session(
    registry: Arc<WorkspaceChangesRegistry>,
    agent: &Arc<Agent>,
    session: &LiveSession,
    current_cwd: String,
) -> u64 {
    let header = session.header();
    let id = header.id;
    let facts = SessionHeaderFacts {
        cwd: header.cwd,
        origin: header.origin.map(|origin| origin.as_str().to_owned()),
        delegation_depth: header.delegation_depth,
    };
    let emitter = Arc::new(SessionEmitter(Arc::downgrade(agent)));
    let cwd = std::sync::Mutex::new(current_cwd);
    session.observe(Arc::new(move |event| {
        let turn = || event.data.get("turn").and_then(Value::as_u64);
        match event.kind.as_str() {
            "turn/start" => {
                if let Some(turn) = turn() {
                    registry.turn_start(
                        id.as_str(),
                        &facts,
                        Some(cwd.lock().expect("workspace cwd poisoned").clone()),
                        turn,
                        emitter.clone(),
                    );
                }
            }
            "workspace-root/change" => {
                if let Some(path) = event.data.get("cwd").and_then(Value::as_str) {
                    *cwd.lock().expect("workspace cwd poisoned") = path.to_owned();
                    registry.workspace_root_changed(id.as_str(), path);
                }
            }
            "tool/result" => {
                if let Some(turn) = turn() {
                    registry.observe_tool_result(id.as_str(), turn, event.seq.get() as i64);
                }
            }
            "turn/end" => {
                if let Some(turn) = turn() {
                    registry.turn_end(id.as_str(), turn);
                }
            }
            _ => {}
        }
    }))
}

pub(crate) fn install_worker_intents(
    tools: &ToolRegistry,
    registry: Arc<WorkspaceChangesRegistry>,
) {
    tools.install_mirrored_file_intent_handler(Arc::new(move |agent, path| {
        let registry = registry.clone();
        Box::pin(async move {
            if std::path::Path::new(&path).is_absolute() {
                registry
                    .capture_session_intent(agent.id().as_str(), path)
                    .await;
            }
        })
    }));
}
