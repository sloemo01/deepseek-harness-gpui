//! The `spill-policy` plugin: token-budgeted retention of PTC dispatch log copies.
//!
//! Registers a `tools/ptc-dispatch-log` listener (first in the chain) that
//! replaces an oversized settled sub-call result in the DURABLE
//! `tool/ptc-dispatch` copy with a head/tail preview and a locator for the full
//! text, like `packages/spill/spill-policy`. The program already received the
//! complete value, so only the logged event changes. A missing recovery store or
//! image pricing keeps the original content and logs the reason.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use dsh_attachment_attachment::units::u009a::types::ImageAttachmentRef;
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_core_scope::units::u041a::ScopeKey;
use dsh_core_tool_executor_ptc::dispatch_log::{
    PtcDispatchLog, PtcDispatchLogHooks, PtcDispatchLogOutput, PtcDispatchLogRegistration,
};
use dsh_core_tools::units::u022a::TOOL_REGISTRATION_SCOPE_SERVICE;
use dsh_core_tools::units::u022b::{BoxFuture, ContentBlock, Next, WaterfallListener};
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

/// Retains oversized PTC dispatch log copies under [`SpillPolicyConfig::max_inline_tokens`].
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
        let listener = Arc::new(DispatchLogRetention {
            max_tokens,
            image_paths: (self.image_paths)(services.clone()),
            services,
        });
        // The dispatch log exists only where a PTC executor is mounted, in either mount order.
        let registrations: Arc<Mutex<Vec<PtcDispatchLogRegistration>>> = Arc::default();
        let bound = registrations.clone();
        ctx.on_service::<PtcDispatchLogHooks>("ptcDispatchLog", move |hooks| {
            let registration = hooks.register(scope, listener.clone(), true);
            bound.lock().expect("spill-policy registrations poisoned").push(registration);
        })?;
        ctx.effect(move || async move {
            registrations.lock().expect("spill-policy registrations poisoned").clear();
        })?;
        Ok(())
    }
}

struct DispatchLogRetention {
    max_tokens: u64,
    image_paths: ImagePaths,
    services: WeakServices,
}

impl WaterfallListener<PtcDispatchLog, PtcDispatchLogOutput> for DispatchLogRetention {
    fn call<'a>(
        &'a self,
        dispatch: &'a PtcDispatchLog,
        next: Next<'a, PtcDispatchLogOutput>,
    ) -> BoxFuture<'a, PtcDispatchLogOutput> {
        Box::pin(async move {
            let content = next.run().await?;
            match self.bound(dispatch, &content).await {
                Ok(Some(retained)) => Ok(retained),
                Ok(None) => Ok(content),
                Err(error) => {
                    tracing::warn!("spill-policy: {error}; keeping the inline content");
                    Ok(content)
                }
            }
        })
    }
}

const GAP: &str = "\n\n[...]\n\n";

fn text_price(text: &str) -> usize {
    estimate_content(&[ContentBlock::text_block(text)]) as usize
}

impl DispatchLogRetention {
    /// The bounded replacement, or `None` when `content` fits or is not retainable.
    async fn bound(
        &self,
        dispatch: &PtcDispatchLog,
        content: &[ContentBlock],
    ) -> Result<Option<Vec<ContentBlock>>, String> {
        let Some(blocks) = retainable(content) else {
            return Ok(None);
        };
        let images: Vec<&ContentBlock> =
            content.iter().filter(|block| block.as_image().is_some()).collect();
        let costs = self.image_costs(dispatch, content)?;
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
        let agent = dispatch
            .exec
            .agent
            .as_ref()
            .ok_or_else(|| format!("no session owner for {} dispatch", dispatch.name))?;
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
                    tool_name: dispatch.name.clone(),
                    call_id: ToolCallId::new_unchecked(dispatch.sub_call_id.clone()),
                    label: "dispatch".into(),
                },
                suggested_name: format!("{}.txt", dispatch.name),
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
            return Err(format!("spill notice for {} exceeds maxInlineTokens", dispatch.name));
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
        dispatch: &PtcDispatchLog,
        content: &[ContentBlock],
    ) -> Result<HashMap<String, usize>, String> {
        let images: Vec<ContentBlock> =
            content.iter().filter(|block| block.as_image().is_some()).cloned().collect();
        if images.is_empty() {
            return Ok(HashMap::new());
        }
        let agent = dispatch.exec.agent.as_ref();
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
