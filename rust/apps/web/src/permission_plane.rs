use std::sync::Arc;

use dsh_core::ids::SessionId;
use dsh_core_agent::LiveAgentRegistry;
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput};
use dsh_interaction_commands::units::u007c::{
    CommandDefinition, CommandDefinitionId, CommandHandler, CommandInputDescriptor,
    CommandInvocation, CommandRegistration, CommandResult, CommandRuntime,
};
use dsh_interaction_permission_presets::units::u006b::types::{
    PERMISSION_COMMAND_DEFINITION_ID, PERMISSION_COMMAND_NAME, PERMISSIONS_PROJECTION_KEY,
    PERMISSIONS_STATE_VERSION,
};
use dsh_interaction_permission_presets::units::u006b::{
    ApprovalPolicy, CommandOutcome, LiveSessions, PermissionPresetService,
    PermissionProjectionState, PermissionSession, SessionEventView, apply_permission_event,
    wire_view,
};
use dsh_interaction_user_approval::units::u009c::{
    ApprovalAgent, ApprovalPolicy as LiveApprovalPolicy, ApprovalService,
};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{self, Value};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::{ProjectionEvent, SessionProjection};

pub(crate) struct BackendLiveSessions(pub std::sync::Weak<crate::backend::BrowserBackend>);

impl LiveSessions for BackendLiveSessions {
    fn get(&self, id: &SessionId) -> Option<Arc<dyn PermissionSession>> {
        self.0.upgrade()?.live_permission_session(id)
    }
}

pub(crate) struct LivePermissionSession {
    session: LiveSession,
    projections: Arc<SessionProjectionRuntime>,
}

impl LivePermissionSession {
    pub(crate) fn new(session: LiveSession, projections: Arc<SessionProjectionRuntime>) -> Self {
        Self {
            session,
            projections,
        }
    }
}

impl PermissionSession for LivePermissionSession {
    fn id(&self) -> SessionId {
        self.session.id()
    }

    fn append(&self, kind: &str, data: Value) {
        self.session
            .append(SessionEventInput {
                kind: kind.to_owned(),
                data,
                time: None,
                surface_op: None,
                ignorable: None,
                source_event_seqs: None,
            })
            .expect("live permission session is writable");
    }

    fn events(&self) -> Vec<SessionEventView> {
        self.session
            .events()
            .into_iter()
            .map(|event| SessionEventView {
                kind: event.kind,
                data: event.data,
            })
            .collect()
    }

    fn permission_state(&self) -> PermissionProjectionState {
        let facade = self
            .projections
            .facade_of(&self.session.id())
            .expect("live permission session is attached");
        let value = self
            .projections
            .registry()
            .state_of(PERMISSIONS_PROJECTION_KEY, facade.as_ref())
            .expect("permissions projection is registered");
        serde_json::from_value(value).expect("validated permissions state")
    }
}

struct PermissionProjection(Arc<PermissionPresetService>);

impl SessionProjection for PermissionProjection {
    fn id(&self) -> &str {
        PERMISSIONS_PROJECTION_KEY
    }

    fn version(&self) -> u32 {
        PERMISSIONS_STATE_VERSION
    }

    fn initial_state(&self) -> Value {
        serde_json::to_value(PermissionProjectionState::init())
            .expect("serializable permission state")
    }

    fn validate_state(&self, state: &Value) -> bool {
        serde_json::from_value::<PermissionProjectionState>(state.clone()).is_ok()
    }

    fn apply(&self, state: &Value, event: &ProjectionEvent) -> Value {
        let state = serde_json::from_value(state.clone()).expect("validated permissions state");
        serde_json::to_value(apply_permission_event(&state, &event.kind, &event.data))
            .expect("serializable permission state")
    }

    fn has_wire_view(&self) -> bool {
        true
    }

    fn wire_view(&self, state: &Value) -> Option<Value> {
        let state: PermissionProjectionState =
            serde_json::from_value(state.clone()).expect("validated permissions state");
        Some(
            serde_json::to_value(wire_view(self.0.derive(&state.knobs())))
                .expect("serializable permission view"),
        )
    }
}

struct PermissionCommand {
    service: Arc<PermissionPresetService>,
    approval: Arc<ApprovalService>,
    projections: Arc<SessionProjectionRuntime>,
    agents: LiveAgentRegistry,
}

#[async_trait]
impl CommandHandler for PermissionCommand {
    async fn invoke(
        &self,
        invocation: CommandInvocation,
    ) -> Result<CommandResult, Box<dyn std::error::Error + Send + Sync>> {
        let id = SessionId::from(invocation.agent.scope_key().as_str());
        let agent = self
            .agents
            .get(&id)
            .ok_or_else(|| std::io::Error::other("permission command target is not live"))?;
        let session = LivePermissionSession::new(agent.session(), self.projections.clone());
        let agent: Arc<dyn ApprovalAgent> = agent;
        let mut approval_result = Ok(());
        let outcome =
            self.service
                .handle_permission_command(&session, &invocation.raw_input, |policy| {
                    let policy = match policy {
                        ApprovalPolicy::Ask => LiveApprovalPolicy::Ask,
                        ApprovalPolicy::Never => LiveApprovalPolicy::Never,
                    };
                    approval_result = self.approval.set_policy(&agent, policy);
                })?;
        approval_result.map_err(|error| std::io::Error::other(error.to_string()))?;
        Ok(match outcome {
            CommandOutcome::Success(text) => CommandResult::Success {
                text: Some(text),
                source_event_seq: None,
            },
            CommandOutcome::Error(text) => CommandResult::Error { text },
        })
    }
}

pub(crate) struct PermissionPlane {
    _command: CommandRegistration,
    service: Arc<PermissionPresetService>,
}

impl PermissionPlane {
    pub(crate) fn install(
        service: Arc<PermissionPresetService>,
        approval: Arc<ApprovalService>,
        projections: &Arc<SessionProjectionRuntime>,
        commands: &Arc<CommandRuntime>,
        agents: LiveAgentRegistry,
    ) -> Result<Self, String> {
        projections.register_projection(Arc::new(PermissionProjection(service.clone())))?;
        let existing = agents
            .list()
            .into_iter()
            .map(|agent| {
                Arc::new(LivePermissionSession::new(
                    agent.session(),
                    projections.clone(),
                )) as Arc<dyn PermissionSession>
            })
            .collect::<Vec<_>>();
        service
            .activate(&existing)
            .map_err(|error| error.to_string())?;
        let pin_service = service.clone();
        let pin_projections = projections.clone();
        agents.observe_lifecycle_prepend(move |agent, edge| {
            if edge != dsh_core_agent::AgentLifecycleEdge::Created {
                return;
            }
            if pin_projections.facade_of(&agent.session().id()).is_none() {
                tracing::warn!(
                    "initial permission pinning skipped: session {} is not attached to projections",
                    agent.session().id()
                );
                return;
            }
            let session = LivePermissionSession::new(agent.session(), pin_projections.clone());
            if let Err(error) = pin_service.pin_initial_permission(&session) {
                tracing::warn!("initial permission pinning failed: {error}");
            }
        });
        let command = commands
            .register(
                CommandDefinition {
                    definition_id: Some(CommandDefinitionId::new(PERMISSION_COMMAND_DEFINITION_ID)),
                    name: PERMISSION_COMMAND_NAME.to_owned(),
                    description: "Switch the permission preset (sandbox mode + approval policy)"
                        .to_owned(),
                    input: Some(CommandInputDescriptor {
                        hint: "<preset>".to_owned(),
                        attachments: None,
                    }),
                    record_input: None,
                    handler: Arc::new(PermissionCommand {
                        service: service.clone(),
                        approval,
                        projections: projections.clone(),
                        agents,
                    }),
                },
                None,
            )
            .map_err(|error| error.to_string())?;
        Ok(Self { _command: command, service })
    }

    pub(crate) fn service(&self) -> Arc<PermissionPresetService> {
        self.service.clone()
    }
}
