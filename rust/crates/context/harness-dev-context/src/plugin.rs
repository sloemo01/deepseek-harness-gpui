//! The `harness-dev-context` plugin: value-free prompt sections plus the
//! implementation checkout and Web GUI URL as runtime context.
//!
//! Port of `packages/context/harness-dev-context/src/index.ts`. `apply`
//! registers the two host-only projection units (`harnessDevLegacyPrompt`,
//! state version 2), the two prompt sections whose admitted text keeps a
//! resumed Session's logged paragraphs, and the two runtime contexts that
//! carry the live values.
//!
//! Two facts the oracle derives from its own module identity are supplied by
//! the host here: the implementation root (`SOURCE_ROOT`, four directories
//! above the package) and the Web GUI URL (`ctx.webApp.getAdvertisedUrl`).

use std::path::PathBuf;
use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_core_system_prompt::units::u042a::{
    AssembleContext, ContributionText, PromptContext, PromptSection, SystemPrompt,
};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::{ProjectionDefinition, ProjectionEvent};

use crate::units::u033a::{
    HARNESS_SOURCE, LEGACY_PROMPT_KEY, LegacyPrompt, PromptSectionFact, WEB_SURFACE,
    fold_legacy_prompt, harness_source_context, harness_source_prompt, section_text,
    web_surface_context, web_surface_prompt,
};

/// Cordis plugin identity.
pub const NAME: &str = "harness-dev-context";

/// Services the oracle injects.
pub const INJECT: [&str; 3] = ["systemPrompt", "sessionProjections", "webApp"];

/// Host-only projection key state version.
pub const LEGACY_PROMPT_STATE_VERSION: u64 = 2;

/// Owner-table keys for the centrally allocated placements.
pub const SOURCE_ORDER_KEY: &str = "HARNESS_SOURCE";
pub const WEB_SURFACE_ORDER_KEY: &str = "WEB_SURFACE";

/// The Web GUI URL the model learns, supplied by the composition that
/// advertises it (the oracle reads `ctx.webApp.getAdvertisedUrl()`).
pub trait WebSurfaceUrl: Send + Sync {
    fn advertised_url(&self) -> Result<String, String>;
}

/// Sized cordis service cell, because `dsh-cordis` stores typed `Arc` values.
pub struct WebSurfaceUrlService(pub Arc<dyn WebSurfaceUrl>);

/// Service key the host provides the advertised URL under.
pub const WEB_SURFACE_URL_SERVICE: &str = "harnessDevContext.webSurfaceUrl";

/// The row's plugin.
pub struct HarnessDevContextPlugin {
    source_root: PathBuf,
    web_surface: Option<Arc<dyn WebSurfaceUrl>>,
}

impl HarnessDevContextPlugin {
    /// Build with the checkout root the sections and context describe.
    pub fn new(source_root: PathBuf) -> Self {
        Self {
            source_root,
            web_surface: None,
        }
    }

    /// Supply the advertised Web GUI URL directly instead of through
    /// [`WEB_SURFACE_URL_SERVICE`].
    pub fn with_web_surface(mut self, web_surface: Arc<dyn WebSurfaceUrl>) -> Self {
        self.web_surface = Some(web_surface);
        self
    }
}

#[async_trait]
impl Plugin for HarnessDevContextPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let prompt = ctx
            .get::<SystemPrompt>("systemPrompt")
            .ok_or_else(|| anyhow!("{NAME}: missing required service systemPrompt"))?;
        let agents = ctx.get::<LiveAgentRegistry>("agents");
        let web_surface = self
            .web_surface
            .clone()
            .or_else(|| {
                ctx.get::<WebSurfaceUrlService>(WEB_SURFACE_URL_SERVICE)
                    .map(|cell| Arc::clone(&cell.0))
            })
            .ok_or_else(|| {
                anyhow!(
                    "{NAME}: missing required service {WEB_SURFACE_URL_SERVICE}; the composition must publish the advertised Web GUI URL"
                )
            })?;

        let source_order = prompt
            .get_section_order(SOURCE_ORDER_KEY)
            .ok_or_else(|| anyhow!("unknown prompt section order key \"{SOURCE_ORDER_KEY}\""))?;
        let web_order = prompt
            .get_section_order(WEB_SURFACE_ORDER_KEY)
            .ok_or_else(|| {
                anyhow!("unknown prompt section order key \"{WEB_SURFACE_ORDER_KEY}\"")
            })?;
        let source_context_order = prompt
            .get_context_order(SOURCE_ORDER_KEY)
            .ok_or_else(|| anyhow!("unknown prompt context order key \"{SOURCE_ORDER_KEY}\""))?;
        let web_context_order =
            prompt
                .get_context_order(WEB_SURFACE_ORDER_KEY)
                .ok_or_else(|| {
                    anyhow!("unknown prompt context order key \"{WEB_SURFACE_ORDER_KEY}\"")
                })?;

        // Host-only fold: the exact paragraphs a Session admitted survive a
        // resume, so the sections below can keep an earlier prompt verbatim.
        if let Some(runtime) = ctx.get::<SessionProjectionRuntime>("sessionProjectionRuntime") {
            runtime
                .register(legacy_prompt_definition())
                .map_err(|error| anyhow!("{NAME}: {error}"))?;
        }

        let section = |name: &str,
                       order: i64,
                       current: String,
                       retirement: &str,
                       select: fn(&LegacyPrompt) -> Option<String>| {
            let agents = agents.clone();
            let retirement = retirement.to_owned();
            PromptSection {
                name: name.to_owned(),
                order,
                text: ContributionText::Dynamic(Arc::new(move |assembly: &AssembleContext| {
                    let admitted = agents
                        .as_ref()
                        .zip(assembly.scope)
                        .and_then(|(agents, scope)| agents.get_by_scope(scope))
                        .map(|agent| legacy_prompt_of(&agent));
                    Ok(match admitted.as_ref().and_then(select) {
                        Some(text) => text,
                        None => current.clone(),
                    })
                })),
                interpolate: Some(false),
                complete: None,
                replacement: None,
                retirement: Some(retirement),
            }
        };
        prompt
            .section(
                ctx,
                None,
                section(
                    HARNESS_SOURCE,
                    source_order,
                    harness_source_prompt(),
                    "The harness-development instructions no longer apply.",
                    |admitted| admitted.source.clone(),
                ),
            )
            .map_err(|error| anyhow!("{error}"))?;
        prompt
            .section(
                ctx,
                None,
                section(
                    WEB_SURFACE,
                    web_order,
                    web_surface_prompt(),
                    "The Web-client development instructions no longer apply.",
                    |admitted| admitted.web.clone(),
                ),
            )
            .map_err(|error| anyhow!("{error}"))?;

        prompt
            .context(
                ctx,
                None,
                PromptContext {
                    name: HARNESS_SOURCE.to_owned(),
                    order: source_context_order,
                    text: ContributionText::Static(harness_source_context(
                        &self.source_root.to_string_lossy(),
                    )),
                    interpolate: Some(false),
                    required: None,
                },
            )
            .map_err(|error| anyhow!("{error}"))?;
        let url = Arc::clone(&web_surface);
        prompt
            .context(
                ctx,
                None,
                PromptContext {
                    name: WEB_SURFACE.to_owned(),
                    order: web_context_order,
                    text: ContributionText::Dynamic(Arc::new(move |_assembly| {
                        let url = url.advertised_url()?;
                        Ok(web_surface_context(&url))
                    })),
                    interpolate: Some(false),
                    required: None,
                },
            )
            .map_err(|error| anyhow!("{error}"))?;
        Ok(())
    }
}

/// The admitted paragraphs of one live Agent's Session, folded from its log.
fn legacy_prompt_of(agent: &Arc<Agent>) -> LegacyPrompt {
    let mut state = LegacyPrompt::default();
    for event in agent.session().events() {
        state = fold_event(&state, &event.kind, &event.data);
    }
    state
}

/// The `harnessDevLegacyPrompt` registration, state version 2.
fn legacy_prompt_definition() -> ProjectionDefinition {
    ProjectionDefinition {
        decode: None,
        fold: None,
        key: LEGACY_PROMPT_KEY.to_owned(),
        init: Box::new(|_header, _seq| json!({"source": null, "web": null})),
        apply: Box::new(|state, event: &ProjectionEvent| {
            let previous = LegacyPrompt {
                source: state
                    .get("source")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                web: state.get("web").and_then(Value::as_str).map(str::to_owned),
            };
            let next = fold_event(&previous, &event.kind, &event.data);
            json!({"source": next.source, "web": next.web})
        }),
        wire: None,
        state_version: LEGACY_PROMPT_STATE_VERSION,
    }
}

/// One committed event's contribution to the fold, exactly as the oracle's
/// `foldLegacyPrompt` reads `system/message`.
fn fold_event(state: &LegacyPrompt, kind: &str, data: &Value) -> LegacyPrompt {
    if kind != "system/message" {
        return state.clone();
    }
    let Some(message) = data.get("message") else {
        return state.clone();
    };
    let content = message
        .get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let full_text: String = content
        .iter()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect();
    let source = message.get("source");
    let sections = source.and_then(|source| source.get("sections"));
    let Some(sections) = sections.and_then(Value::as_array) else {
        return fold_legacy_prompt(state, false, false, &[], &full_text);
    };
    let reset = source
        .and_then(|source| source.get("reset"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut facts = Vec::with_capacity(sections.len());
    for section in sections {
        let Some(name) = section.get("name").and_then(Value::as_str) else {
            continue;
        };
        let retired = section.get("state").and_then(Value::as_str) == Some("retired");
        let text = if retired {
            ""
        } else {
            section
                .get("contentIndex")
                .and_then(Value::as_u64)
                .and_then(|index| content.get(index as usize))
                .and_then(|block| block.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("")
        };
        facts.push(PromptSectionFact {
            name,
            retired,
            text,
        });
    }
    fold_legacy_prompt(state, true, reset, &facts, &full_text)
}

/// The admitted paragraphs of one session log, for hosts that render prompts
/// outside the registry.
pub fn admitted_legacy_prompt(agent: &Arc<Agent>) -> LegacyPrompt {
    legacy_prompt_of(agent)
}

/// Section text resolution for one admission; re-exported for host tests.
pub fn admitted_section_text(admitted: Option<&String>, current: &str) -> String {
    section_text(admitted, current)
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::ids::SessionId as CoreSessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_scope::units::u041a::ScopeKey;
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_prelude::serde_json::json;

    struct PromptProvider(Arc<SystemPrompt>);

    #[async_trait]
    impl Plugin for PromptProvider {
        fn name(&self) -> &'static str {
            "systemPrompt"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("systemPrompt", Arc::clone(&self.0))?;
            Ok(())
        }
    }

    struct FixedUrl(&'static str);

    impl WebSurfaceUrl for FixedUrl {
        fn advertised_url(&self) -> Result<String, String> {
            Ok(self.0.to_owned())
        }
    }

    fn header(cwd: Option<&str>) -> SessionHeader {
        SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: CoreSessionId::from("harness-dev-context-session"),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: cwd.map(str::to_owned),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        }
    }

    async fn mounted() -> (dsh_cordis::Runtime, Arc<SystemPrompt>) {
        let prompt = Arc::new(SystemPrompt::new());
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&PromptProvider(Arc::clone(&prompt)))
            .await
            .unwrap();
        runtime
            .mount(
                &HarnessDevContextPlugin::new(PathBuf::from("/opt/harness"))
                    .with_web_surface(Arc::new(FixedUrl("http://127.0.0.1:4567"))),
            )
            .await
            .unwrap();
        (runtime, prompt)
    }

    #[test]
    fn registers_value_free_sections_and_live_contexts() {
        dsh_prelude::futures::executor::block_on(async {
            let (runtime, prompt) = mounted().await;
            let assembly = prompt.assemble(None).unwrap();
            let source = assembly
                .sections
                .iter()
                .find(|section| section.name == HARNESS_SOURCE)
                .expect("source section");
            assert_eq!(source.text, harness_source_prompt());
            assert!(!source.text.contains("/opt/harness"));
            let web = assembly
                .sections
                .iter()
                .find(|section| section.name == WEB_SURFACE)
                .expect("web section");
            assert_eq!(web.text, web_surface_prompt());
            assert!(!web.text.contains("127.0.0.1"));
            let contexts: Vec<&str> = assembly
                .contexts
                .iter()
                .map(|context| context.text.as_str())
                .collect();
            assert_eq!(
                contexts,
                vec![
                    "Current DeepSeek Harness implementation checkout: \"/opt/harness\".",
                    "Current DeepSeek Harness Web GUI URL: \"http://127.0.0.1:4567\".",
                ]
            );
            runtime.shutdown().await;
            assert!(prompt.assemble(None).unwrap().sections.is_empty());
            assert!(prompt.assemble(None).unwrap().contexts.is_empty());
        });
    }

    #[test]
    fn a_mount_without_an_advertised_url_fails_loud() {
        dsh_prelude::futures::executor::block_on(async {
            let prompt = Arc::new(SystemPrompt::new());
            let mut runtime = dsh_cordis::Runtime::new();
            runtime
                .mount(&PromptProvider(Arc::clone(&prompt)))
                .await
                .unwrap();
            let error = runtime
                .mount(&HarnessDevContextPlugin::new(PathBuf::from("/opt/harness")))
                .await
                .err()
                .expect("missing web surface");
            assert!(
                format!("{error:#}").contains("harnessDevContext.webSurfaceUrl"),
                "{error:#}"
            );
            assert!(prompt.assemble(None).unwrap().sections.is_empty());
        });
    }

    #[test]
    fn folds_admitted_legacy_paragraphs_from_the_log() {
        let legacy_source = format!(
            "The DeepSeek Harness implementation checkout is at /old/checkout/{}",
            crate::units::u033a::LEGACY_SOURCE_SUFFIX
        );
        let message = json!({
            "message": {
                "content": [
                    {"type": "text", "text": legacy_source},
                    {"type": "reasoning", "text": "unrelated"},
                ],
                "source": {"kind": "system-prompt"},
            }
        });
        let folded = fold_event(&LegacyPrompt::default(), "system/message", &message);
        assert_eq!(folded.source.as_deref(), Some(legacy_source.as_str()));
        assert!(folded.web.is_none());
        // A retired section clears exactly its own paragraph.
        let retired = json!({
            "message": {
                "content": [{"type": "text", "text": "notice"}],
                "source": {"kind": "system-prompt", "sections": [
                    {"name": HARNESS_SOURCE, "state": "retired", "noticeIndex": [0]},
                ]},
            }
        });
        let folded = fold_event(&folded, "system/message", &retired);
        assert!(folded.source.is_none());
        // An empty or unrelated event leaves the state untouched.
        assert_eq!(
            fold_event(&folded, "turn/start", &json!({"turn": 1})),
            folded
        );
    }

    #[test]
    fn a_resumed_session_keeps_its_admitted_paragraph_in_the_section() {
        dsh_prelude::futures::executor::block_on(async {
            let prompt = Arc::new(SystemPrompt::new());
            let agents = LiveAgentRegistry::new();
            let scope = ScopeKey::from_routing_id(21);
            let legacy = format!(
                "The DeepSeek Harness implementation checkout is at /old/checkout/{}",
                crate::units::u033a::LEGACY_SOURCE_SUFFIX
            );
            let session = LiveSession::new(header(None), vec![]).unwrap();
            session
                .append(dsh_core_session::units::u023a::SessionEventInput {
                    kind: "system/message".into(),
                    data: json!({
                        "turn": 1,
                        "step": 1,
                        "message": {
                            "id": "sys-1",
                            "role": "system",
                            "content": [{"type": "text", "text": legacy}],
                            "source": {"kind": "system-prompt"},
                        }
                    }),
                    surface_op: Some(json!("append")),
                    source_event_seqs: None,
                    ignorable: None,
                    time: None,
                })
                .unwrap();
            let agent = Agent::compose_with_scope(session, AgentOptions::default(), scope).unwrap();
            agents.register(agent).unwrap();
            let mut runtime = dsh_cordis::Runtime::new();
            runtime
                .mount(&PromptProvider(Arc::clone(&prompt)))
                .await
                .unwrap();
            runtime.mount(&AgentProvider(agents)).await.unwrap();
            runtime
                .mount(
                    &HarnessDevContextPlugin::new(PathBuf::from("/opt/harness"))
                        .with_web_surface(Arc::new(FixedUrl("http://127.0.0.1:4568"))),
                )
                .await
                .unwrap();
            let assembly = prompt.assemble(Some(scope)).unwrap();
            let source = assembly
                .sections
                .iter()
                .find(|section| section.name == HARNESS_SOURCE)
                .expect("source section");
            assert_eq!(source.text, legacy);
            let web = assembly
                .sections
                .iter()
                .find(|section| section.name == WEB_SURFACE)
                .expect("web section");
            assert_eq!(web.text, web_surface_prompt());
            runtime.shutdown().await;
        });
    }

    struct AgentProvider(LiveAgentRegistry);

    #[async_trait]
    impl Plugin for AgentProvider {
        fn name(&self) -> &'static str {
            "agents"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("agents", Arc::new(self.0.clone()))?;
            Ok(())
        }
    }
}
