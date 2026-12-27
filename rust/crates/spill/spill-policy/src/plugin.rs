//! The `spill-policy` plugin: token-budgeted retention of tool results.
//!
//! An oversized result is replaced with a head/tail preview and a locator for
//! the full text, like `packages/spill/spill-policy`, in two places:
//!
//! - `tools/post-execute`, for what the model receives. `read` results, blocked
//!   results and replaced values pass through, and so do text-only results of
//!   calls inside a program, which gets complete values.
//! - `tools/ptc-dispatch-log`, for the DURABLE `tool/ptc-dispatch` copy of such
//!   a call. The program already received the complete value.
//!
//! Both listeners are first in their chain. A missing recovery store or image
//! pricing keeps the original content and logs the reason.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use async_trait::async_trait;
use dsh_attachment_attachment::units::u009a::types::ImageAttachmentRef;
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_core_scope::units::u041a::{ScopeGraph, ScopeKey};
use dsh_core_tool_executor_ptc::dispatch_log::{
    PtcDispatchLog, PtcDispatchLogHooks, PtcDispatchLogOutput, PtcDispatchLogRegistration,
};
use dsh_core_tools::units::u022a::{TOOL_REGISTRATION_SCOPE_SERVICE, ToolRegistry};
use dsh_core_tools::units::u022b::{
    BoxFuture, ContentBlock, Next, PostExecuteInput, PostExecuteListener,
    PostExecuteOutput, PostToolDecision, ToolRunContext, UserMessage, WaterfallListener,
};
use dsh_llm_llm::units::u085b::MessageSource;
use dsh_llm_llm::units::u085c::runtime::LlmRuntime;
use dsh_llm_token_meter::units::u090b::estimate::estimate_content;
use dsh_spill_spill::units::u029b::{
    SERVICE_KEY as SPILL_STORE_SERVICE_KEY, SaveTextSpill, SessionId, SpillOwner, SpillRef,
    SpillSource, SpillStoreProvider, ToolCallId,
};

use crate::units::u029b::{
    ImageAttachment, Omitted, RetainableBlock, format_spill_notice, retain_content,
};

/// Plugin name, matching the TS plugin identity.
pub const PLUGIN_NAME: &str = "spill-policy";

/// Maps one result image to the path a program or tool can read it from.
pub type ImagePaths = Arc<dyn Fn(&ImageAttachmentRef) -> Option<String> + Send + Sync>;

/// Builds the image path mapping from the composition's live services.
pub type ImagePathsFactory = Arc<dyn Fn(WeakServices) -> ImagePaths + Send + Sync>;

/// Optional result-retention budget; the plugin mounts nothing without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpillPolicyConfig {
    /// Maximum estimated tokens in a retained result, including image descriptors and omission notices.
    pub max_inline_tokens: Option<u64>,
}

/// Retains oversized tool results and PTC dispatch log copies under [`SpillPolicyConfig::max_inline_tokens`].
pub struct SpillPolicyPlugin {
    max_inline_tokens: Option<u64>,
    image_paths: ImagePathsFactory,
}

impl SpillPolicyPlugin {
    /// Validate `config`.
    ///
    /// # Errors
    /// Fails when the budget exceeds the largest exactly representable integer.
    pub fn new(config: SpillPolicyConfig, image_paths: ImagePathsFactory) -> Result<Self, String> {
        if let Some(cap) = config.max_inline_tokens
            && cap > (1 << 53) - 1
        {
            return Err(format!(
                "spill-policy: maxInlineTokens must be a non-negative integer (got {cap})"
            ));
        }
        Ok(Self { max_inline_tokens: config.max_inline_tokens, image_paths })
    }
}

#[async_trait]
impl Plugin for SpillPolicyPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        let Some(max_tokens) = self.max_inline_tokens else {
            return Ok(());
        };
        let scope = ctx.get::<ScopeKey>(TOOL_REGISTRATION_SCOPE_SERVICE).as_deref().copied();
        let services = ctx.weak_services();
        let retention = Arc::new(Retention {
            max_tokens,
            image_paths: (self.image_paths)(services.clone()),
            services,
        });
        let attached: Arc<Mutex<Vec<(Weak<ToolRegistry>, Arc<PostExecuteListener>)>>> = Arc::default();
        ctx.on_service::<ToolRegistry>("tools", {
            let (retention, attached) = (retention.clone(), attached.clone());
            move |tools| {
                let listener: Arc<PostExecuteListener> = Arc::new(ResultRetention {
                    retention: retention.clone(),
                    graph: tools.scope_graph(),
                    scope,
                });
                tools.prepend_post_execute_listener(listener.clone());
                attached.lock().expect("spill-policy listeners poisoned").push((Arc::downgrade(&tools), listener));
            }
        })?;
        // The dispatch log exists only where a PTC executor is mounted, in either mount order.
        let registrations: Arc<Mutex<Vec<PtcDispatchLogRegistration>>> = Arc::default();
        let bound = registrations.clone();
        ctx.on_service::<PtcDispatchLogHooks>("ptcDispatchLog", move |hooks| {
            let registration = hooks.register(scope, retention.clone(), true);
            bound.lock().expect("spill-policy registrations poisoned").push(registration);
        })?;
        ctx.effect(move || async move {
            registrations.lock().expect("spill-policy registrations poisoned").clear();
            for (tools, listener) in attached.lock().expect("spill-policy listeners poisoned").drain(..) {
                if let Some(tools) = tools.upgrade() {
                    tools.remove_post_execute_listener(&listener);
                }
            }
        })?;
        Ok(())
    }
}

/// Copy of one result to bound, and whom its full text belongs to.
struct Bounded<'a> {
    exec: &'a ToolRunContext,
    name: &'a str,
    call_id: &'a str,
    label: &'static str,
    content: &'a [ContentBlock],
}

struct ResultRetention {
    retention: Arc<Retention>,
    graph: ScopeGraph,
    scope: Option<ScopeKey>,
}

impl WaterfallListener<PostExecuteInput, PostExecuteOutput> for ResultRetention {
    fn call<'a>(
        &'a self,
        input: &'a PostExecuteInput,
        next: Next<'a, PostExecuteOutput>,
    ) -> BoxFuture<'a, PostExecuteOutput> {
        Box::pin(async move {
            let decision = next.run().await?;
            let exec = &input.exec;
            let agent = exec.agent.as_ref().map(|agent| agent.scope_key());
            if exec.name == "read" || !self.graph.scope_target(agent).admits_listener(self.scope) {
                return Ok(decision);
            }
            let PostToolDecision::Accept { content, value: None, additional_contexts } = decision else {
                return Ok(decision);
            };
            let shown = content.as_deref().unwrap_or(&input.result.content);
            let has_images = |blocks: &[ContentBlock]| blocks.iter().any(|block| block.as_image().is_some());
            let (nested, images) = (exec.parent.is_some(), has_images(shown));
            let retained = if nested && !images {
                None
            } else {
                let label = if nested { "dispatch" } else { "result" };
                let copy = Bounded { exec, name: &exec.name, call_id: &exec.call_id, label, content: shown };
                self.retention.bound_or_keep(copy).await
            };
            let Some(retained) = retained else {
                return Ok(PostToolDecision::Accept { content, value: None, additional_contexts });
            };
            let mut additional_contexts = additional_contexts;
            // The executor forwards a nested result only for its images, so without any the model would see nothing.
            if nested && !input.result.is_error && !has_images(&retained) {
                additional_contexts.push(UserMessage::new(
                    format!("spill-policy-{}", exec.call_id),
                    retained.clone(),
                    MessageSource::Other(dsh_prelude::serde_json::json!({"kind": "ptc-mode"})),
                ));
            }
            Ok(PostToolDecision::Accept { content: Some(retained), value: None, additional_contexts })
        })
    }
}

struct Retention {
    max_tokens: u64,
    image_paths: ImagePaths,
    services: WeakServices,
}

impl WaterfallListener<PtcDispatchLog, PtcDispatchLogOutput> for Retention {
    fn call<'a>(
        &'a self,
        dispatch: &'a PtcDispatchLog,
        next: Next<'a, PtcDispatchLogOutput>,
    ) -> BoxFuture<'a, PtcDispatchLogOutput> {
        Box::pin(async move {
            let content = next.run().await?;
            let copy = Bounded {
                exec: &dispatch.exec,
                name: &dispatch.name,
                call_id: &dispatch.sub_call_id,
                label: "dispatch",
                content: &content,
            };
            Ok(self.bound_or_keep(copy).await.unwrap_or(content))
        })
    }
}

const GAP: &str = "\n\n[...]\n\n";

fn text_price(text: &str) -> usize {
    estimate_content(&[ContentBlock::text_block(text)]) as usize
}

impl Retention {
    /// The bounded replacement, or `None` to keep the content, also when it could not be saved.
    async fn bound_or_keep(&self, copy: Bounded<'_>) -> Option<Vec<ContentBlock>> {
        self.bound(copy).await.unwrap_or_else(|error| {
            tracing::warn!("spill-policy: {error}; keeping the inline content");
            None
        })
    }

    /// The bounded replacement, or `None` when the content fits or is not retainable.
    async fn bound(&self, copy: Bounded<'_>) -> Result<Option<Vec<ContentBlock>>, String> {
        let Bounded { exec, name, call_id, label, content } = copy;
        let Some(blocks) = retainable(content) else {
            return Ok(None);
        };
        let images: Vec<&ContentBlock> =
            content.iter().filter(|block| block.as_image().is_some()).collect();
        let costs = self.image_costs(exec, content)?;
        let price = |block: &RetainableBlock| match block {
            RetainableBlock::Text { text } => text_price(text),
            RetainableBlock::Image { attachment } => {
                costs.get(&attachment.attachment_id).copied().unwrap_or_default()
            }
        };
        let max = self.max_tokens as usize;
        if blocks.iter().map(&price).sum::<usize>() <= max {
            return Ok(None);
        }
        let agent = exec
            .agent
            .as_ref()
            .ok_or_else(|| format!("no session owner for {name} {label}"))?;
        let owner = agent.session().id().to_string();
        let store = self
            .services
            .get::<SpillStoreProvider>(SPILL_STORE_SERVICE_KEY)
            .ok_or("no ctx.spillStore backend loaded")?;
        let full_text = self.full_text(content)?;
        let reference: SpillRef = store
            .0
            .save_text(SaveTextSpill {
                owner: SpillOwner { session_id: SessionId::new_unchecked(owner) },
                source: SpillSource::Tool {
                    tool_name: name.into(),
                    call_id: ToolCallId::new_unchecked(call_id.to_owned()),
                    label: label.into(),
                },
                suggested_name: format!("{name}.txt"),
                content: full_text,
            })
            .await
            .map_err(|error| error.to_string())?;
        let total_bytes: usize = blocks
            .iter()
            .map(|block| match block {
                RetainableBlock::Text { text } => text.len(),
                RetainableBlock::Image { .. } => 0,
            })
            .sum();
        let notice = |bytes: usize, count: usize| {
            format_spill_notice(Omitted::Exact(bytes), &reference, count)
        };
        let worst = notice(total_bytes, images.len());
        let reserved = text_price(GAP) + text_price(&format!("\n\n{worst}"));
        if text_price(&worst) > max {
            return Err(format!("spill notice for {name} exceeds maxInlineTokens"));
        }
        let retained = retain_content(&blocks, max.saturating_sub(reserved), &price);
        let footer = notice(retained.omitted_bytes, retained.omitted_images);
        let head_images = count_images(&retained.head);
        let tail_images = count_images(&retained.tail);
        let mut head_originals = images.iter().take(head_images);
        let mut tail_originals = images.iter().skip(images.len() - tail_images);
        let mut result: Vec<ContentBlock> = Vec::new();
        let mut push = |block: ContentBlock| match (&block, result.last_mut()) {
            (
                ContentBlock::Text { text: next, .. },
                Some(ContentBlock::Text { text: previous, .. }),
            ) => previous.push_str(next),
            _ => result.push(block),
        };
        if retained.head.is_empty() && retained.tail.is_empty() {
            push(ContentBlock::text_block(footer));
        } else {
            for block in &retained.head {
                push(restore(block, &mut head_originals));
            }
            push(ContentBlock::text_block(GAP));
            for block in &retained.tail {
                push(restore(block, &mut tail_originals));
            }
            push(ContentBlock::text_block(format!("\n\n{footer}")));
        }
        Ok(Some(result))
    }

    /// Token price per image attachment id, from the session route's provider pricing.
    fn image_costs(
        &self,
        exec: &ToolRunContext,
        content: &[ContentBlock],
    ) -> Result<HashMap<String, usize>, String> {
        let images: Vec<ContentBlock> =
            content.iter().filter(|block| block.as_image().is_some()).cloned().collect();
        if images.is_empty() {
            return Ok(HashMap::new());
        }
        let agent = exec.agent.as_ref();
        let routed = agent.and_then(|agent| agent.request_header_config());
        let options = agent.map(|agent| agent.options());
        let field = |key: &str, fallback: Option<String>| {
            routed
                .as_ref()
                .and_then(|config| config.get(key))
                .and_then(|value| value.as_str())
                .map(str::to_owned)
                .or(fallback)
        };
        let provider = field("provider", options.as_ref().and_then(|options| options.provider.clone()));
        let model = field("model", options.as_ref().and_then(|options| options.model.clone()));
        let calculator = provider
            .zip(model)
            .and_then(|(provider, model)| {
                self.services
                    .get::<LlmRuntime>("llm")
                    .and_then(|llm| llm.image_request_pricing(&provider, &model))
            })
            .ok_or("the current model has no image token calculator")?;
        let prices = calculator.price_images(&images);
        if prices.len() != images.len() {
            return Err("image token calculator returned an inconsistent occurrence count".into());
        }
        let mut costs = HashMap::new();
        for (image, price) in images.iter().zip(prices) {
            if let Some((attachment, _)) = image.as_image() {
                costs.insert(
                    attachment.attachment_id.to_string(),
                    price.visual_tokens as usize + text_price(&price.text),
                );
            }
        }
        Ok(costs)
    }

    /// Full ordered text with a readable attachment path at each image position.
    fn full_text(&self, content: &[ContentBlock]) -> Result<String, String> {
        let mut text = String::new();
        for block in content {
            match block {
                ContentBlock::Text { text: part, .. } => text.push_str(part),
                other => {
                    let (attachment, _) = other.as_image().ok_or("unsupported content block")?;
                    let path = (self.image_paths)(attachment).ok_or_else(|| {
                        format!("image {} has no readable attachment path", attachment.attachment_id)
                    })?;
                    let quoted = dsh_prelude::serde_json::to_string(&path).map_err(|e| e.to_string())?;
                    text.push_str(&format!(
                        "\n[Image: {quoted}; {}; {}x{}. Use read_image to view it.]\n",
                        attachment.media_type, attachment.width, attachment.height
                    ));
                }
            }
        }
        Ok(text)
    }
}

/// Text and image blocks only; any other block leaves the content untouched.
fn retainable(content: &[ContentBlock]) -> Option<Vec<RetainableBlock>> {
    content
        .iter()
        .map(|block| match block {
            ContentBlock::Text { text, .. } => Some(RetainableBlock::Text { text: text.clone() }),
            other => other.as_image().map(|(attachment, _)| RetainableBlock::Image {
                attachment: ImageAttachment {
                    attachment_id: attachment.attachment_id.to_string(),
                    media_type: attachment.media_type.to_string(),
                    width: attachment.width,
                    height: attachment.height,
                },
            }),
        })
        .collect()
}

fn count_images(blocks: &[RetainableBlock]) -> usize {
    blocks.iter().filter(|block| matches!(block, RetainableBlock::Image { .. })).count()
}

fn restore<'a>(
    block: &RetainableBlock,
    images: &mut impl Iterator<Item = &'a &'a ContentBlock>,
) -> ContentBlock {
    match block {
        RetainableBlock::Text { text } => ContentBlock::text_block(text.clone()),
        RetainableBlock::Image { .. } => {
            (*images.next().expect("retained image has an original")).clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::ids::SessionId as CoreSessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::Agent;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_core_tools::units::u022a::ToolRegistry;
    use dsh_core_tools::units::u022b::{
        DefineToolOptions, ToolExecutionInput, ToolRunContext, ToolSignal, define_tool,
    };
    use dsh_cordis::Runtime;
    use dsh_spill_spill::units::u029b::{SpillLocator, SpillStore};

    #[derive(Default)]
    struct MemoryStore {
        saved: Mutex<Vec<SaveTextSpill>>,
        fail: bool,
    }

    #[async_trait]
    impl SpillStore for MemoryStore {
        async fn save_text(&self, input: SaveTextSpill) -> std::io::Result<SpillRef> {
            if self.fail {
                return Err(std::io::Error::other("disk full"));
            }
            let bytes = input.content.len();
            self.saved.lock().unwrap().push(input);
            Ok(SpillRef {
                locator: SpillLocator::new_unchecked("/spill/echo.txt"),
                bytes,
                retrieval_hint: "Use read with offset/limit.".into(),
            })
        }
    }

    struct Provider {
        hooks: Arc<PtcDispatchLogHooks>,
        store: Option<Arc<MemoryStore>>,
    }

    #[async_trait]
    impl Plugin for Provider {
        fn name(&self) -> &'static str {
            "provider"
        }
        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            ctx.provide("ptcDispatchLog", self.hooks.clone())?;
            if let Some(store) = &self.store {
                ctx.provide(SPILL_STORE_SERVICE_KEY, Arc::new(SpillStoreProvider(store.clone())))?;
            }
            Ok(())
        }
    }

    fn agent() -> Arc<Agent> {
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: CoreSessionId::from("spill-session"),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        Agent::compose(LiveSession::new(header, vec![]).unwrap(), AgentOptions::default()).unwrap()
    }

    /// A real run context captured from a tool executed through the registry.
    async fn run_context(agent: &Arc<Agent>) -> ToolRunContext {
        let captured: Arc<Mutex<Option<ToolRunContext>>> = Arc::default();
        let slot = captured.clone();
        let registry = ToolRegistry::new();
        let _registration = registry
            .register(Arc::new(
                define_tool(DefineToolOptions {
                    name: "capture".into(),
                    description: "capture".into(),
                    parameters: dsh_prelude::serde_json::json!({}),
                    output_schema: dsh_prelude::serde_json::json!({"type": "object", "additionalProperties": true}),
                    render: Arc::new(|_, _| Ok(vec![ContentBlock::text_block("ok")])),
                    presentation_meta: None,
                    defer_loading: None,
                    timeout_ms: None,
                    is_concurrency_safe: None,
                    execute: Arc::new(move |args, exec| {
                        *slot.lock().unwrap() = Some(exec);
                        Box::pin(async move { Ok(args) })
                    }),
                    project_content: None,
                    finalize_content: None,
                    present_call: None,
                    present_result: None,
                })
                .unwrap(),
            ))
            .unwrap();
        let mut input = ToolExecutionInput::root(
            "call-1",
            "capture",
            dsh_prelude::serde_json::json!({}),
            ToolSignal::new(),
        );
        input.agent = Some(agent.clone());
        input.tool_set = Some(registry.resolve_for_agent(agent));
        registry.execute_input(input).await;
        let exec = captured.lock().unwrap().take().expect("tool body ran");
        exec
    }

    fn dispatch(exec: ToolRunContext, content: Vec<ContentBlock>) -> PtcDispatchLog {
        PtcDispatchLog {
            exec,
            sub_call_id: "call-1:ptc:1".into(),
            name: "echo".into(),
            is_error: false,
            content,
        }
    }

    fn no_images() -> ImagePathsFactory {
        Arc::new(|_| Arc::new(|_| None))
    }

    async fn mounted(
        max_inline_tokens: Option<u64>,
        store: Option<Arc<MemoryStore>>,
    ) -> (Runtime, Arc<PtcDispatchLogHooks>) {
        let hooks = Arc::new(PtcDispatchLogHooks::new(ToolRegistry::new().scope_graph()));
        let mut runtime = Runtime::new();
        // The policy mounts first: the dispatch log appears later, as in a late-bound composition.
        runtime
            .mount(
                &SpillPolicyPlugin::new(SpillPolicyConfig { max_inline_tokens }, no_images()).unwrap(),
            )
            .await
            .unwrap();
        runtime.mount(&Provider { hooks: hooks.clone(), store }).await.unwrap();
        (runtime, hooks)
    }

    fn text(blocks: &[ContentBlock]) -> String {
        blocks.iter().filter_map(ContentBlock::text).collect::<Vec<_>>().join("")
    }

    #[tokio::test]
    async fn oversized_dispatch_content_is_spilled_and_previewed_in_the_durable_copy() {
        let store = Arc::new(MemoryStore::default());
        let (runtime, hooks) = mounted(Some(120), Some(store.clone())).await;
        let agent = agent();
        let exec = run_context(&agent).await;
        let body = "x".repeat(4000);
        let shaped = hooks.shape(&dispatch(exec, vec![ContentBlock::text_block(body.clone())])).await;
        let shaped = text(&shaped);
        assert!(shaped.contains("[...]"), "{shaped}");
        assert!(shaped.contains("Full formatted result stored at: /spill/echo.txt. Use read with offset/limit."));
        assert!(shaped.len() < body.len());
        let saved = store.saved.lock().unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].content, body, "the spill holds the complete text");
        assert_eq!(saved[0].owner.session_id.as_str(), "spill-session");
        assert_eq!(saved[0].suggested_name, "echo.txt");
        drop(saved);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_budget_smaller_than_the_notice_logs_the_notice_alone() {
        let store = Arc::new(MemoryStore::default());
        let (runtime, hooks) = mounted(Some(40), Some(store)).await;
        let exec = run_context(&agent()).await;
        let shaped = hooks.shape(&dispatch(exec, vec![ContentBlock::text_block("z".repeat(4000))])).await;
        assert_eq!(
            text(&shaped),
            "(Omitted 4000 bytes. Full formatted result stored at: /spill/echo.txt. Use read with offset/limit.)"
        );
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn content_within_the_budget_is_logged_unchanged() {
        let store = Arc::new(MemoryStore::default());
        let (runtime, hooks) = mounted(Some(10_000), Some(store.clone())).await;
        let exec = run_context(&agent()).await;
        let shaped = hooks.shape(&dispatch(exec, vec![ContentBlock::text_block("short")])).await;
        assert_eq!(text(&shaped), "short");
        assert!(store.saved.lock().unwrap().is_empty());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_missing_or_failing_spill_store_keeps_the_inline_content() {
        for store in [None, Some(Arc::new(MemoryStore { fail: true, ..Default::default() }))] {
            let (runtime, hooks) = mounted(Some(40), store).await;
            let exec = run_context(&agent()).await;
            let body = "y".repeat(4000);
            let shaped = hooks.shape(&dispatch(exec, vec![ContentBlock::text_block(body.clone())])).await;
            assert_eq!(text(&shaped), body);
            runtime.shutdown().await;
        }
    }

    #[tokio::test]
    async fn without_a_budget_no_listener_is_registered_and_disposal_removes_it() {
        let (runtime, hooks) = mounted(None, None).await;
        assert!(!hooks.has_listeners());
        runtime.shutdown().await;

        let (runtime, hooks) = mounted(Some(40), None).await;
        assert!(hooks.has_listeners());
        runtime.shutdown().await;
        assert!(!hooks.has_listeners());
    }

    struct Tools(Arc<ToolRegistry>, Option<Arc<MemoryStore>>);

    #[async_trait]
    impl Plugin for Tools {
        fn name(&self) -> &'static str {
            "tools-provider"
        }
        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            ctx.provide("tools", self.0.clone())?;
            if let Some(store) = &self.1 {
                ctx.provide(SPILL_STORE_SERVICE_KEY, Arc::new(SpillStoreProvider(store.clone())))?;
            }
            Ok(())
        }
    }

    fn long_tool(name: &str, text: String) -> DefineToolOptions {
        DefineToolOptions {
            name: name.into(),
            description: name.into(),
            parameters: dsh_prelude::serde_json::json!({}),
            output_schema: dsh_prelude::serde_json::json!({"type": "object", "additionalProperties": true}),
            render: Arc::new(move |_, _| Ok(vec![ContentBlock::text_block(text.clone())])),
            presentation_meta: None,
            defer_loading: None,
            timeout_ms: None,
            is_concurrency_safe: None,
            execute: Arc::new(|args, _| Box::pin(async move { Ok(args) })),
            project_content: None,
            finalize_content: None,
            present_call: None,
            present_result: None,
        }
    }

    /// What the model gets from `tool`, called by the agent itself or by a program of it.
    async fn result_of(registry: &ToolRegistry, agent: &Arc<Agent>, tool: &str, nested: bool) -> String {
        let mut input = ToolExecutionInput::root("call-9", tool, dsh_prelude::serde_json::json!({}), ToolSignal::new());
        input.agent = Some(agent.clone());
        input.tool_set = Some(registry.resolve_for_agent(agent));
        if nested {
            input.parent = Some(run_context(agent).await.token);
        }
        let result = registry.execute_input(input).await;
        assert!(!result.is_error, "{:?}", result.error);
        text(&result.content)
    }

    #[tokio::test]
    async fn the_model_gets_a_preview_of_an_oversized_result_and_the_place_of_the_rest() {
        let store = Arc::new(MemoryStore::default());
        let registry = Arc::new(ToolRegistry::new());
        let body = "x".repeat(4000);
        let _tools: Vec<_> = [("lookup", body.clone()), ("read", body.clone()), ("small", "short".into())]
            .map(|(name, text)| registry.register(Arc::new(define_tool(long_tool(name, text)).unwrap())).unwrap())
            .into();
        let mut runtime = Runtime::new();
        let config = SpillPolicyConfig { max_inline_tokens: Some(120) };
        runtime.mount(&SpillPolicyPlugin::new(config, no_images()).unwrap()).await.unwrap();
        runtime.mount(&Tools(registry.clone(), Some(store.clone()))).await.unwrap();
        let agent = agent();

        let shown = result_of(&registry, &agent, "lookup", false).await;
        assert!(shown.starts_with("xxx") && shown.contains("[...]"), "{shown}");
        assert!(shown.ends_with("stored at: /spill/echo.txt. Use read with offset/limit.)"), "{shown}");
        {
            let saved = store.saved.lock().unwrap();
            assert_eq!((saved.len(), saved[0].content.as_str()), (1, body.as_str()));
            assert_eq!(saved[0].suggested_name, "lookup.txt");
            let SpillSource::Tool { call_id, label, .. } = &saved[0].source else { panic!("a tool's text") };
            assert_eq!((call_id.as_str(), label.as_str()), ("call-9", "result"));
        }
        // Reading the saved text must not save it again, a program gets everything, and short results stay.
        assert_eq!(result_of(&registry, &agent, "read", false).await, body);
        assert_eq!(result_of(&registry, &agent, "lookup", true).await, body);
        assert_eq!(result_of(&registry, &agent, "small", false).await, "short");
        assert_eq!(store.saved.lock().unwrap().len(), 1);

        runtime.shutdown().await;
        assert_eq!(result_of(&registry, &agent, "lookup", false).await, body, "gone with the plugin");
    }

    #[tokio::test]
    async fn the_model_gets_the_whole_result_when_the_rest_cannot_be_saved() {
        let registry = Arc::new(ToolRegistry::new());
        let body = "y".repeat(4000);
        let _tool = registry.register(Arc::new(define_tool(long_tool("lookup", body.clone())).unwrap())).unwrap();
        let mut runtime = Runtime::new();
        let config = SpillPolicyConfig { max_inline_tokens: Some(120) };
        runtime.mount(&SpillPolicyPlugin::new(config, no_images()).unwrap()).await.unwrap();
        let store = Arc::new(MemoryStore { fail: true, ..Default::default() });
        runtime.mount(&Tools(registry.clone(), Some(store))).await.unwrap();
        assert_eq!(result_of(&registry, &agent(), "lookup", false).await, body);
        runtime.shutdown().await;
    }

    #[test]
    fn budgets_beyond_the_safe_integer_range_are_rejected() {
        let error = SpillPolicyPlugin::new(
            SpillPolicyConfig { max_inline_tokens: Some(1 << 60) },
            no_images(),
        )
        .err()
        .expect("rejected");
        assert!(error.contains("maxInlineTokens must be a non-negative integer"));
    }
}
