//! The `terminal-panel` plugin: the sidebar terminal backend, its guidance, and the
//! read-only user-terminal tools.
//!
//! Port of `packages/experimental/terminal-panel/src/index.ts` `apply()`:
//! validate the configuration, register the `shell`-typed backend with the
//! `terminals` registry, add the `tool:pty-panel` system-prompt section, and —
//! when `readUserTerminals` — register `user_terminal_list` and
//! `user_terminal_read`. The behaviour lives in [`crate::units::u083a`]; this
//! module owns only the registration and the tool adapters.
//!
//! The Session's terminal controller and sandbox policy reach the row through
//! one Host adapter implementing [`PanelTerminalHost`], published as
//! [`PANEL_TERMINAL_HOST_SERVICE`]. Without it the row cannot open terminals,
//! exactly as the oracle waits for `terminalController`.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_system_prompt::units::u042a::{PromptSection, SystemPrompt};
use dsh_core_tools::units::u022a::{ToolRegistry, ToolRegistration};
use dsh_core_tools::units::u022b::{
    ContentBlock, DefineToolOptions, HarnessError, ToolCallKind, ToolCallView, ToolDefinition,
    ToolRunContext, define_tool,
};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};
use dsh_terminal_terminal::units::u114b::{BackendRegistration, TerminalService};

use crate::units::u083a::backend::PanelTerminalBackend;
use crate::units::u083a::ports::{
    PANEL_TERMINAL_HOST_SERVICE, PanelControl, PanelProcessState, PanelScreenRequest,
    PanelTerminalHost,
};
use crate::units::u083a::{
    self as panel, GUIDANCE, INJECT, PLUGIN_NAME, PROMPT_SECTION_NAME, PROMPT_SECTION_ORDER_KEY,
    TerminalPanelConfig, USER_TERMINAL_LIST_DESCRIPTION, USER_TERMINAL_LIST_TOOL,
    USER_TERMINAL_READ_DESCRIPTION, USER_TERMINAL_READ_TOOL, UserTerminalRunning,
};

/// Service keys the row injects, in `export const inject` order.
pub const TERMINALS_SERVICE: &str = INJECT[0];
pub const TOOLS_SERVICE: &str = INJECT[3];
pub const SYSTEM_PROMPT_SERVICE: &str = INJECT[4];

/// The one Host adapter the native shell owes this row.
#[derive(Clone)]
pub struct PanelTerminalHostService(pub Arc<dyn PanelTerminalHost>);

/// The row's plugin: one validated configuration, one backend registration.
pub struct TerminalPanelPlugin {
    config: TerminalPanelConfig,
}

impl TerminalPanelPlugin {
    /// Resolve one composed row's config through the schema defaults and the
    /// cross-field timing rules. The schema errors keep their exact text.
    pub fn parse(config: Value) -> Result<Self> {
        let config = TerminalPanelConfig::from_value(config).map_err(|error| anyhow!("{error}"))?;
        Ok(Self { config })
    }

    pub fn new(config: TerminalPanelConfig) -> Result<Self> {
        config.validate().map_err(|error| anyhow!("{error}"))?;
        Ok(Self { config })
    }

    pub fn config(&self) -> &TerminalPanelConfig {
        &self.config
    }
}

#[async_trait]
impl Plugin for TerminalPanelPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let host = ctx
            .get::<PanelTerminalHostService>(PANEL_TERMINAL_HOST_SERVICE)
            .ok_or_else(|| {
                anyhow!("{PLUGIN_NAME} requires injected service {PANEL_TERMINAL_HOST_SERVICE}")
            })?;
        let terminals = ctx
            .get::<TerminalService>(TERMINALS_SERVICE)
            .ok_or_else(|| anyhow!("{PLUGIN_NAME} requires injected service {TERMINALS_SERVICE}"))?;
        let backend = PanelTerminalBackend::new(
            Arc::clone(&host.0),
            self.config.clone(),
        );
        let registration: BackendRegistration = terminals
            .register_backend(backend)
            .map_err(|error| anyhow!("{PLUGIN_NAME}: {error}"))?;
        ctx.effect(move || async move {
            drop(registration);
        })?;

        let prompt = ctx
            .get::<SystemPrompt>(SYSTEM_PROMPT_SERVICE)
            .ok_or_else(|| {
                anyhow!("{PLUGIN_NAME} requires injected service {SYSTEM_PROMPT_SERVICE}")
            })?;
        let order = prompt
            .get_section_order(PROMPT_SECTION_ORDER_KEY)
            .ok_or_else(|| {
                anyhow!("{PLUGIN_NAME}: {PROMPT_SECTION_ORDER_KEY} has no owned section order")
            })?;
        prompt
            .section(
                ctx,
                None,
                PromptSection::static_text(PROMPT_SECTION_NAME, order, GUIDANCE),
            )
            .map_err(|error| anyhow!("{PLUGIN_NAME}: {error}"))?;

        if self.config.read_user_terminals {
            let tools = ctx
                .get::<ToolRegistry>(TOOLS_SERVICE)
                .ok_or_else(|| anyhow!("{PLUGIN_NAME} requires injected service {TOOLS_SERVICE}"))?;
            let registrations: Vec<ToolRegistration> = [
                user_terminal_list_tool(Arc::clone(&host.0)),
                user_terminal_read_tool(Arc::clone(&host.0), self.config.max_read_bytes),
            ]
            .into_iter()
            .map(|definition| tools.register_in_context(ctx, definition))
            .collect::<std::result::Result<_, _>>()
            .map_err(|error| anyhow!("{PLUGIN_NAME}: {error}"))?;
            ctx.effect(move || async move {
                drop(registrations);
            })?;
        }
        Ok(())
    }
}

/// The initiating agent, refusing subagents whose Sessions hold none of the user's terminals.
fn require_agent(agent: Option<&dsh_core_agent::live::Agent>) -> std::result::Result<String, HarnessError> {
    let agent = agent.ok_or_else(|| HarnessError::type_error(panel::missing_agent()))?;
    if agent.is_subagent() {
        return Err(HarnessError::type_error(panel::SUBAGENT_USER_TERMINALS));
    }
    Ok(agent.id().to_string())
}

fn running(
    info: &crate::units::u083a::ports::PanelTerminalInfo,
    activity: crate::units::u083a::ports::PanelActivity,
) -> UserTerminalRunning {
    if info.state != PanelProcessState::Running {
        return UserTerminalRunning::No;
    }
    match activity {
        crate::units::u083a::ports::PanelActivity::Busy => UserTerminalRunning::Yes,
        crate::units::u083a::ports::PanelActivity::Idle => UserTerminalRunning::No,
        crate::units::u083a::ports::PanelActivity::Unknown => UserTerminalRunning::Unknown,
    }
}

/// The terminals the person controls, in the controller's listing order.
fn user_terminals(
    host: &Arc<dyn PanelTerminalHost>,
    session: &str,
) -> Vec<crate::units::u083a::ports::PanelTerminalInfo> {
    host.list(session)
        .into_iter()
        .filter(|info| info.control == PanelControl::User)
        .collect()
}

fn user_terminal_list_tool(host: Arc<dyn PanelTerminalHost>) -> Arc<ToolDefinition> {
    Arc::new(
        define_tool(DefineToolOptions {
            name: USER_TERMINAL_LIST_TOOL.into(),
            description: USER_TERMINAL_LIST_DESCRIPTION.into(),
            parameters: panel::user_terminal_list_parameters(),
            output_schema: panel::user_terminal_list_output_schema(),
            render: Arc::new(|_args: &Value, value: &Value| {
                Ok(vec![ContentBlock::text_block(render_listed(value))])
            }),
            presentation_meta: None,
            defer_loading: None,
            timeout_ms: None,
            is_concurrency_safe: None,
            execute: Arc::new(move |_args: Value, exec: ToolRunContext| {
                let host = Arc::clone(&host);
                Box::pin(async move {
                    let session = require_agent(exec.agent.as_deref())?;
                    let mut rows = Vec::new();
                    for info in user_terminals(&host, &session) {
                        let activity = host.inspect_activity(&session, &info.id).await;
                        rows.push(json!({
                            "id": info.id,
                            "title": info.title,
                            "cwd": info.cwd,
                            "running": running(&info, activity).as_str(),
                        }));
                    }
                    Ok(Value::Array(rows))
                })
            }),
            project_content: None,
            finalize_content: None,
            present_call: Some(Arc::new(|_args: &Value| {
                Some(ToolCallView::Generic(
                    dsh_core_tools::units::u022b::GenericCallView {
                        title: "List user terminals".into(),
                        kind: Some(ToolCallKind::Read),
                        ..Default::default()
                    },
                ))
            })),
            present_result: None,
        })
        .expect("valid user_terminal_list definition"),
    )
}

fn render_listed(value: &Value) -> String {
    let listed = value
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(panel::user_terminal_of_value)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    panel::render_user_terminals(&listed)
}

fn user_terminal_read_tool(
    host: Arc<dyn PanelTerminalHost>,
    max_read_bytes: usize,
) -> Arc<ToolDefinition> {
    Arc::new(
        define_tool(DefineToolOptions {
            name: USER_TERMINAL_READ_TOOL.into(),
            description: USER_TERMINAL_READ_DESCRIPTION.into(),
            parameters: panel::user_terminal_read_parameters(),
            output_schema: panel::user_terminal_read_output_schema(),
            render: Arc::new(move |_args: &Value, value: &Value| {
                Ok(vec![ContentBlock::text_block(render_page(value, max_read_bytes))])
            }),
            presentation_meta: None,
            defer_loading: None,
            timeout_ms: None,
            is_concurrency_safe: None,
            execute: Arc::new(move |args: Value, exec: ToolRunContext| {
                let host = Arc::clone(&host);
                Box::pin(async move {
                    let session = require_agent(exec.agent.as_deref())?;
                    let id = args
                        .get("id")
                        .and_then(Value::as_str)
                        .ok_or_else(|| HarnessError::type_error("id must be a string"))?
                        .to_owned();
                    let lines = args
                        .get("lines")
                        .and_then(Value::as_u64)
                        .map(|lines| u32::try_from(lines).unwrap_or(u32::MAX))
                        .map(Some)
                        .unwrap_or(None);
                    let lines =
                        panel::validate_read_lines(lines).map_err(HarnessError::type_error)?;
                    if !user_terminals(&host, &session)
                        .iter()
                        .any(|info| info.id == id)
                    {
                        return Err(HarnessError::type_error(panel::unknown_user_terminal(&id)));
                    }
                    let page = host
                        .read_screen(
                            &session,
                            &id,
                            PanelScreenRequest {
                                offset: 0,
                                count: lines as usize,
                                max_bytes: max_read_bytes,
                            },
                        )
                        .map_err(|error| HarnessError::type_error(error.model_message()))?;
                    Ok(json!({
                        "text": page.text,
                        "totalLines": page.total_lines,
                        "lineBegin": page.line_begin,
                        "lineEnd": page.line_end,
                        "truncated": page.truncated,
                    }))
                })
            }),
            project_content: None,
            finalize_content: None,
            present_call: Some(Arc::new(|args: &Value| {
                let id = args.get("id").and_then(Value::as_str).unwrap_or_default();
                Some(ToolCallView::Generic(
                    dsh_core_tools::units::u022b::GenericCallView {
                        title: format!("Read user terminal {id}"),
                        kind: Some(ToolCallKind::Read),
                        ..Default::default()
                    },
                ))
            })),
            present_result: None,
        })
        .expect("valid user_terminal_read definition"),
    )
}

fn render_page(value: &Value, max_bytes: usize) -> String {
    let page = panel::TerminalScreenPage {
        text: value
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        total_lines: value
            .get("totalLines")
            .and_then(Value::as_u64)
            .and_then(|lines| u32::try_from(lines).ok())
            .unwrap_or_default(),
        line_begin: value
            .get("lineBegin")
            .and_then(Value::as_u64)
            .and_then(|lines| u32::try_from(lines).ok())
            .unwrap_or_default(),
        line_end: value
            .get("lineEnd")
            .and_then(Value::as_u64)
            .and_then(|lines| u32::try_from(lines).ok())
            .unwrap_or_default(),
        truncated: value
            .get("truncated")
            .and_then(Value::as_bool)
            .unwrap_or_default(),
    };
    panel::render_user_screen(&page, max_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_cordis::Runtime;
    use dsh_core_system_prompt::units::u042a::render::TOOL_PTY_PANEL_ORDER;
    use dsh_core_tools::units::u022b::{ToolExecutionInput, ToolSignal};
    use dsh_prelude::serde_json::json;
    use dsh_terminal_terminal::units::u114b::TerminalService;

    use crate::units::u083a::ports::{
        PanelActivity, PanelHostError, PanelOpenRequest, PanelOrigin, PanelScreenRequest,
        PanelTerminal, PanelTerminalInfo,
    };

    struct HostFixture {
        terminals: Vec<PanelTerminalInfo>,
        activity: PanelActivity,
        page: panel::TerminalScreenPage,
    }

    #[async_trait]
    impl PanelTerminalHost for HostFixture {
        fn origin_of(&self, _session: &str) -> Option<PanelOrigin> {
            Some(PanelOrigin::Main)
        }
        fn policy_of(&self, _session: &str) -> panel::SandboxPolicySummary {
            panel::SandboxPolicySummary {
                mode: "workspace-write".into(),
                workspace_root: "/repo".into(),
                additional_writable_roots: Vec::new(),
            }
        }
        async fn open(
            &self,
            _session: &str,
            _request: PanelOpenRequest,
            _cancellation: &dsh_terminal_terminal::units::u114b::CancellationToken,
        ) -> std::result::Result<
            Arc<dyn PanelTerminal>,
            PanelHostError,
        > {
            Err(PanelHostError::other("the fixture opens no terminals"))
        }
        fn list(&self, _session: &str) -> Vec<PanelTerminalInfo> {
            self.terminals.clone()
        }
        fn read_screen(
            &self,
            _session: &str,
            _id: &str,
            _request: PanelScreenRequest,
        ) -> std::result::Result<panel::TerminalScreenPage, PanelHostError> {
            Ok(self.page.clone())
        }
        async fn inspect_activity(&self, _session: &str, _id: &str) -> PanelActivity {
            self.activity
        }
    }

    struct Service<T: Send + Sync + 'static> {
        key: &'static str,
        value: Arc<T>,
    }

    #[async_trait]
    impl<T: Send + Sync + 'static> Plugin for Service<T> {
        fn name(&self) -> &'static str {
            self.key
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide_dynamic(self.key, Arc::clone(&self.value))?;
            Ok(())
        }
    }

    fn terminal(id: &str, control: PanelControl) -> PanelTerminalInfo {
        PanelTerminalInfo {
            id: id.into(),
            title: format!("{id} title"),
            cwd: "/repo".into(),
            state: PanelProcessState::Running,
            exit_code: None,
            control,
        }
    }

    fn hosts() -> (Runtime, Arc<TerminalService>, Arc<ToolRegistry>, Arc<SystemPrompt>) {
        let terminals = Arc::new(TerminalService::default());
        let tools = Arc::new(ToolRegistry::new());
        let prompt = Arc::new(SystemPrompt::new());
        let mut runtime = Runtime::new();
        dsh_prelude::futures::executor::block_on(async {
            runtime
                .mount(&Service {
                    key: TERMINALS_SERVICE,
                    value: Arc::clone(&terminals),
                })
                .await
                .unwrap();
            runtime
                .mount(&Service {
                    key: TOOLS_SERVICE,
                    value: Arc::clone(&tools),
                })
                .await
                .unwrap();
            runtime
                .mount(&Service {
                    key: SYSTEM_PROMPT_SERVICE,
                    value: Arc::clone(&prompt),
                })
                .await
                .unwrap();
        });
        (runtime, terminals, tools, prompt)
    }

    fn host_service(fixture: HostFixture) -> Arc<PanelTerminalHostService> {
        Arc::new(PanelTerminalHostService(Arc::new(fixture)))
    }

    #[test]
    fn parse_keeps_the_schema_defaults_and_rejects_bad_timings() {
        let plugin = TerminalPanelPlugin::parse(json!({})).expect("defaults");
        assert_eq!(plugin.config(), &TerminalPanelConfig::default());
        assert_eq!(
            TerminalPanelPlugin::parse(json!({"promptSilenceMs": 9_000}))
                .err()
                .expect("bad timings")
                .to_string(),
            "terminal-panel: promptSilenceMs must not exceed idleSilenceMs"
        );
    }

    #[tokio::test]
    async fn apply_registers_the_backend_guidance_and_tools() {
        let (mut runtime, terminals, tools, prompt) = hosts();
        let fixture = HostFixture {
            terminals: vec![
                terminal("t1", PanelControl::User),
                terminal("t2", PanelControl::Agent),
            ],
            activity: PanelActivity::Busy,
            page: panel::TerminalScreenPage {
                text: "boom".into(),
                total_lines: 1,
                line_begin: 0,
                line_end: 1,
                truncated: false,
            },
        };
        runtime
            .mount(&Service {
                key: PANEL_TERMINAL_HOST_SERVICE,
                value: host_service(fixture),
            })
            .await
            .expect("host adapter mounts");
        runtime
            .mount(&TerminalPanelPlugin::new(TerminalPanelConfig::default()).unwrap())
            .await
            .expect("terminal panel mounts");
        assert_eq!(terminals.list_backends(), vec!["shell".to_owned()]);
        assert!(tools.get(USER_TERMINAL_LIST_TOOL, None).is_some());
        assert!(tools.get(USER_TERMINAL_READ_TOOL, None).is_some());
        let assembly = prompt.assemble(None).expect("assembles");
        let section = assembly
            .sections
            .iter()
            .find(|section| section.name == PROMPT_SECTION_NAME)
            .expect("guidance section");
        assert_eq!(section.order, TOOL_PTY_PANEL_ORDER);
        assert!(section.text.starts_with("Terminals you open with terminal_open"));
        assert_eq!(
            prompt.get_section_order(PROMPT_SECTION_ORDER_KEY),
            Some(TOOL_PTY_PANEL_ORDER)
        );
        let listing = tools
            .execute_input(ToolExecutionInput::root(
                "call-1",
                USER_TERMINAL_LIST_TOOL,
                json!({}),
                ToolSignal::default(),
            ))
            .await;
        // Without an initiating agent the tool refuses exactly as `requireAgent` does.
        assert!(
            listing
                .error
                .as_ref()
                .is_some_and(|error| error.message.contains("initiating agent")),
            "{listing:?}"
        );
        runtime.shutdown().await;
        assert!(terminals.list_backends().is_empty());
        assert!(tools.get(USER_TERMINAL_LIST_TOOL, None).is_none());
    }

    #[tokio::test]
    async fn read_user_terminals_false_registers_no_tools() {
        let (mut runtime, terminals, tools, _prompt) = hosts();
        let fixture = HostFixture {
            terminals: Vec::new(),
            activity: PanelActivity::Idle,
            page: panel::TerminalScreenPage {
                text: String::new(),
                total_lines: 0,
                line_begin: 0,
                line_end: 0,
                truncated: false,
            },
        };
        runtime
            .mount(&Service {
                key: PANEL_TERMINAL_HOST_SERVICE,
                value: host_service(fixture),
            })
            .await
            .unwrap();
        let config = TerminalPanelConfig {
            read_user_terminals: false,
            ..TerminalPanelConfig::default()
        };
        runtime
            .mount(&TerminalPanelPlugin::new(config).unwrap())
            .await
            .expect("mounts without tools");
        assert_eq!(terminals.list_backends(), vec!["shell".to_owned()]);
        assert!(tools.get(USER_TERMINAL_LIST_TOOL, None).is_none());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_missing_host_adapter_fails_loud() {
        let (mut runtime, _terminals, _tools, _prompt) = hosts();
        let failure = runtime
            .mount(&TerminalPanelPlugin::new(TerminalPanelConfig::default()).unwrap())
            .await
            .expect_err("no host adapter");
        assert!(
            format!("{failure:#}").contains(PANEL_TERMINAL_HOST_SERVICE),
            "{failure:#}"
        );
    }

    #[test]
    fn tool_renderers_keep_the_bounded_envelopes() {
        assert_eq!(render_listed(&json!([])), "(no user terminals)");
        assert_eq!(
            render_listed(&json!([{
                "id": "t1", "title": "dev", "cwd": "/repo", "running": "yes"
            }])),
            "t1 · dev · /repo · command running: yes"
        );
        assert_eq!(
            render_page(
                &json!({
                    "text": "boom", "totalLines": 3, "lineBegin": 0,
                    "lineEnd": 1, "truncated": true,
                }),
                1024,
            ),
            "boom\n[lines: 0-1 of 3]\n[output truncated]"
        );
    }
}
