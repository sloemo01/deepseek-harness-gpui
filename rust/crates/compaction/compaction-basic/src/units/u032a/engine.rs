//! Dependency-light compaction backend policy and entry points.

use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex, OnceLock},
};

use async_trait::async_trait;
use serde_json::Value;

use super::config::{
    TargetPressureConfigError, resolve_compact_spec, resolve_config, resolve_quote_tokens,
    resolve_target_policy,
};
use super::region::{
    CompactionError, CompactionResult, CompactionSummarizer, CompactionTransactionOptions,
    CompactionTransactionResult, QuoteOptions, RegionDependencies, ShadowedRange, ToolResultShortener,
    answered_route_apply, assert_no_active_compaction, compact_surface_region, select_answered_range,
    select_compactable_range,
};
use super::session::{CommandId, EpochHeader, Session, TokenMeasurement, TokenMeter};
use super::summarizer::{
    CancellationToken, HarnessError, LlmStreamProvider, SummarizationInput, SummaryResult,
    SummaryRoute, fit_summary_cap, summarize_with_llm, summary_route,
};
use super::types::{BasicCompactionConfig, ResolvedConfig, ResolvedTargetPolicy, RouteTarget};

/// Why automatic policy is asking the backend to consider compaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompactionTrigger {
    Pressure,
    ContextOverflow,
}

/// Adapter-declared context capacity and default output reservation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModelContextInfo {
    pub context_window: Option<u64>,
    pub default_max_tokens: Option<u64>,
}

/// Narrow model-info seam owned by the llm integration crate.
#[async_trait]
pub trait ModelInfoProvider: Send + Sync {
    async fn resolve_model_info(
        &self,
        provider: &str,
        model: &str,
        signal: Option<&CancellationToken>,
    ) -> Result<ModelContextInfo, HarnessError>;
}

/// Simple synchronous catalog useful in tests and replay fixtures.
#[derive(Clone, Debug, Default)]
pub struct StaticModelInfoProvider {
    entries: HashMap<(String, String), ModelContextInfo>,
}

impl StaticModelInfoProvider {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(
        &mut self,
        provider: impl Into<String>,
        model: impl Into<String>,
        info: ModelContextInfo,
    ) {
        self.entries.insert((provider.into(), model.into()), info);
    }
}

#[async_trait]
impl ModelInfoProvider for StaticModelInfoProvider {
    async fn resolve_model_info(
        &self,
        provider: &str,
        model: &str,
        signal: Option<&CancellationToken>,
    ) -> Result<ModelContextInfo, HarnessError> {
        if let Some(signal) = signal {
            signal.throw_if_cancelled()?;
        }
        self.entries
            .get(&(provider.to_owned(), model.to_owned()))
            .copied()
            .ok_or_else(|| HarnessError::plain(format!("unknown model {provider}/{model}")))
    }
}

/// Optional sibling tool-result pruner seam.  Implementations make durable
/// progress synchronously; compaction remeasures through the same token meter.
pub trait ToolResultPruner: Send + Sync {
    fn prune_session(&self, session: &Session);
}

/// Default summarizer hook used by [`BasicCompactionEngine`].  The route that
/// last answered already accepted this history; the latest header may name a
/// route whose only request overflowed, so answer route wins, then header, then
/// the engine's agent-option fallback.
struct DefaultCompactionSummarizer {
    llm: Arc<dyn LlmStreamProvider>,
    model_info: Arc<dyn ModelInfoProvider>,
    config: ResolvedConfig,
    fallback_route: Option<SummaryRoute>,
    selected: Arc<OnceLock<SelectedRoute>>,
}

/// The model selected for the next request, which may differ from the one
/// that answered last.
pub type SelectedRoute = Arc<dyn Fn() -> Option<RouteTarget> + Send + Sync>;

#[async_trait]
impl CompactionSummarizer for DefaultCompactionSummarizer {
    async fn summarize(
        &self,
        input: SummarizationInput,
        session: Session,
        signal: Option<CancellationToken>,
    ) -> Result<SummaryResult, HarnessError> {
        let mut answered = None;
        for event in session.events() {
            answered = answered_route_apply(answered, &event);
        }
        let target = answered
            .filter(|route| !route.provider.is_empty() && !route.model.is_empty())
            .or_else(|| {
                session.request_header().and_then(|header| {
                    complete_route(Some(&RouteTarget {
                        provider: header.config.provider,
                        model: header.config.model,
                    }))
                })
            })
            .or_else(|| self.fallback_route.clone());
        let first = self.summarize_on(target.as_ref(), &input, &session, signal.clone()).await;
        let error = match first {
            Ok(result) => return Ok(result),
            Err(error) => error,
        };
        let Some(target) = target else {
            return Err(error);
        };
        if signal.as_ref().is_some_and(CancellationToken::is_cancelled)
            || error.is_size_failure()
            || matches!(error.code.as_deref(), Some("IMAGE_OFFLOAD_REQUIRED" | "CANCELLED"))
            || !resolve_target_policy(&self.config, &target).summarization_provider.is_empty()
        {
            return Err(error);
        }
        let selected = self.selected.get().and_then(|selected| selected());
        let Some(selected) = complete_route(selected.as_ref()).filter(|selected| *selected != target) else {
            return Err(error);
        };
        eprintln!(
            "[compaction] compaction summary on {}/{} failed: {error}; retrying on the selected model {}/{}",
            target.provider, target.model, selected.provider, selected.model
        );
        self.summarize_on(Some(&selected), &input, &session, signal).await
    }
}

impl DefaultCompactionSummarizer {
    /// One summary request for a conversation on `target`, under its policy.
    async fn summarize_on(
        &self,
        target: Option<&RouteTarget>,
        input: &SummarizationInput,
        session: &Session,
        signal: Option<CancellationToken>,
    ) -> Result<SummaryResult, HarnessError> {
        let policy = target
            .map(|target| resolve_target_policy(&self.config, target))
            .map(|policy| {
                (
                    policy.summarization_provider,
                    policy.summarization_model,
                    policy.max_tokens,
                    policy.min_summary_tokens,
                )
            })
            .unwrap_or((
                self.config.summarization_provider.clone(),
                self.config.summarization_model.clone(),
                self.config.max_tokens,
                self.config.min_summary_tokens,
            ));
        let route = summary_route(&policy.0, &policy.1, target)?;
        let info = self
            .model_info
            .resolve_model_info(&route.provider, &route.model, signal.as_ref())
            .await?;
        let max_tokens = match info.context_window {
            Some(window) => fit_summary_cap(input, &route, window, policy.2, policy.3)?,
            None => policy.2,
        };
        summarize_with_llm(
            self.llm.as_ref(),
            &policy.0,
            &policy.1,
            max_tokens,
            input,
            session,
            target,
            signal,
        )
        .await
    }
}

fn complete_route(route: Option<&RouteTarget>) -> Option<RouteTarget> {
    let route = route?;
    if route.provider.is_empty() || route.model.is_empty() {
        None
    } else {
        Some(route.clone())
    }
}

fn routed_target(session: &Session) -> Option<RouteTarget> {
    session.request_header().and_then(|header| {
        complete_route(Some(&RouteTarget {
            provider: header.config.provider,
            model: header.config.model,
        }))
    })
}

/// Output tokens the routed request reserves, charged to the same window as the prompt.
fn reserved_completion_tokens(header: &EpochHeader, default_max_tokens: Option<u64>) -> u64 {
    header.config.max_tokens.or(default_max_tokens).unwrap_or(0)
}

/// Step-boundary compactions that failed in a row on one `provider/model`.
#[derive(Clone, Debug, Default)]
struct PressureFailures {
    target: String,
    count: u64,
    /// The last one failed for lack of space in the context window.
    too_large: bool,
}

/// Dependency-light compaction backend using one token meter for pressure,
/// retention, cited source events, and summary-convergence pricing.
pub struct BasicCompactionEngine {
    /// Resolved and validated compaction configuration.
    pub config: ResolvedConfig,
    meter: Arc<dyn TokenMeter>,
    model_info: Arc<dyn ModelInfoProvider>,
    pruner: Option<Arc<dyn ToolResultPruner>>,
    dependencies: RegionDependencies,
    fallback_route: Option<SummaryRoute>,
    /// By session id; gone once a compaction commits.
    pressure_failures: Mutex<HashMap<String, PressureFailures>>,
    selected: Arc<OnceLock<SelectedRoute>>,
}

impl BasicCompactionEngine {
    /// Construct an engine with the production-shaped summarization path.
    pub fn new(
        raw_config: &BasicCompactionConfig,
        meter: Arc<dyn TokenMeter>,
        llm: Arc<dyn LlmStreamProvider>,
        model_info: Arc<dyn ModelInfoProvider>,
        fallback_route: Option<SummaryRoute>,
    ) -> Result<Self, super::config::ConfigError> {
        let config = resolve_config(raw_config)?;
        let selected = Arc::new(OnceLock::new());
        let summarizer = Arc::new(DefaultCompactionSummarizer {
            selected: selected.clone(),
            llm,
            model_info: model_info.clone(),
            config: config.clone(),
            fallback_route: fallback_route.clone(),
        });
        Ok(Self {
            config,
            meter: meter.clone(),
            model_info,
            pruner: None,
            dependencies: RegionDependencies::new(meter, summarizer),
            fallback_route,
            pressure_failures: Mutex::default(),
            selected,
        })
    }

    /// Where a summary that failed on the answering model is tried once more.
    /// Only the first call takes effect.
    pub fn set_selected_route(&mut self, selected: SelectedRoute) {
        let _ = self.selected.set(selected);
    }

    /// Construct an engine around an explicitly supplied summarizer hook.  This
    /// is the Rust equivalent of the TypeScript subclass customization point.
    pub fn with_summarizer(
        raw_config: &BasicCompactionConfig,
        meter: Arc<dyn TokenMeter>,
        summarizer: Arc<dyn CompactionSummarizer>,
        model_info: Arc<dyn ModelInfoProvider>,
        fallback_route: Option<SummaryRoute>,
    ) -> Result<Self, super::config::ConfigError> {
        let config = resolve_config(raw_config)?;
        Ok(Self {
            config,
            meter: meter.clone(),
            model_info,
            pruner: None,
            dependencies: RegionDependencies::new(meter, summarizer),
            fallback_route,
            pressure_failures: Mutex::default(),
            selected: Arc::default(),
        })
    }

    /// Install the `compaction/summary-error` recovery listener.
    pub fn set_summary_recovery(&mut self, recovery: Arc<dyn super::region::SummaryRecovery>) {
        self.dependencies.recovery = recovery;
    }

    pub fn set_tool_result_pruner(&mut self, pruner: Arc<dyn ToolResultPruner>) {
        self.pruner = Some(pruner);
    }

    /// Lets a summary request that does not fit be sent once more with its
    /// long tool results cut.
    pub fn set_tool_result_shortener(&mut self, shortener: Arc<dyn ToolResultShortener>) {
        self.dependencies.shortener = Some(shortener);
    }

    pub fn fallback_route(&self) -> Option<&SummaryRoute> {
        self.fallback_route.as_ref()
    }

    /// Compact for replayed step-boundary pressure or one provider-confirmed
    /// context overflow. Both triggers price the latest durable routed request
    /// envelope; overflow bypasses the normal threshold and retained-tail policy.
    pub async fn compact_if_needed(
        &self,
        session: &Session,
        trigger: CompactionTrigger,
        signal: CancellationToken,
    ) -> CompactionResult<Option<CompactionTransactionResult>> {
        let header = session.request_header();
        if header.is_none() || routed_target(session).is_none() {
            return Ok(None);
        }
        let header = header.expect("checked above");
        match trigger {
            CompactionTrigger::Pressure => {
                self.compact_step_pressure(session, &header, signal).await
            }
            CompactionTrigger::ContextOverflow => {
                if let Some(pruner) = &self.pruner {
                    pruner.prune_session(session);
                }
                let measurement = self.meter.measure(session, Some(&header));
                let range = self.select_range(session, &measurement, false)?;
                match range {
                    None => Ok(None),
                    Some(range) => self
                        .compact_region(range.start, range.end, session, Some(signal))
                        .await
                        .map(Some),
                }
            }
        }
    }

    /// Step-boundary pressure on the routed model. After `max_pressure_failures`
    /// failures in a row, or one because the summary request does not fit the
    /// context window, the check is skipped until a compaction commits or the
    /// model changes. A failed attempt counts even when it committed one itself.
    async fn compact_step_pressure(
        &self,
        session: &Session,
        header: &EpochHeader,
        signal: CancellationToken,
    ) -> CompactionResult<Option<CompactionTransactionResult>> {
        let target = RouteTarget {
            provider: header.config.provider.clone(),
            model: header.config.model.clone(),
        };
        let limit = resolve_target_policy(&self.config, &target).max_pressure_failures;
        let target = format!("{}/{}", target.provider, target.model);
        let failures = self.pressure_failures(&session.id(), &target).count;
        if failures >= limit {
            return Ok(None);
        }
        let result = self.compact_pressure(session, header, signal.clone(), false).await;
        if let Err(error) = &result
            && !matches!(error, CompactionError::TargetPressure(_))
            && signal.throw_if_cancelled().is_ok()
        {
            let too_large = matches!(error, CompactionError::Harness(error) if error.is_size_failure());
            let count = if too_large { limit } else { failures + 1 };
            self.pressure_failures
                .lock()
                .expect("pressure failures poisoned")
                .insert(session.id(), PressureFailures { target, count, too_large });
        }
        result
    }

    /// The failures recorded for `target`; none when they belong to another model.
    fn pressure_failures(&self, session_id: &str, target: &str) -> PressureFailures {
        self.pressure_failures
            .lock()
            .expect("pressure failures poisoned")
            .get(session_id)
            .filter(|failures| failures.target == target)
            .cloned()
            .unwrap_or_default()
    }

    /// Why the step-boundary check is paused for the session's model, if it is.
    pub fn pressure_pause(&self, session: &Session) -> Option<String> {
        let target = routed_target(session)?;
        let limit = resolve_target_policy(&self.config, &target).max_pressure_failures;
        let failures =
            self.pressure_failures(&session.id(), &format!("{}/{}", target.provider, target.model));
        (failures.count >= limit).then(|| {
            let cause = match failures.too_large {
                true => "because the summary request does not fit the context window".to_owned(),
                false => format!("after {} consecutive failures", failures.count),
            };
            format!("step compaction is paused {cause} until a compaction succeeds or the model changes")
        })
    }

    /// The history to replace outside step-boundary pressure: without a kept
    /// tail, everything answered.
    fn select_range(
        &self,
        session: &Session,
        measurement: &TokenMeasurement,
        keep_unread: bool,
    ) -> CompactionResult<Option<ShadowedRange>> {
        let retain_tail = match routed_target(session) {
            Some(target) => resolve_target_policy(&self.config, &target).retain_tail,
            None => self.config.retain_tail,
        };
        match retain_tail {
            true => select_compactable_range(session, measurement, 0),
            false => select_answered_range(session, measurement, keep_unread),
        }
    }

    /// Whether an overflow compaction would find history to replace.
    pub fn has_compactable_range(&self, session: &Session) -> bool {
        let measurement = self
            .meter
            .measure(session, session.request_header().as_ref());
        matches!(self.select_range(session, &measurement, false), Ok(Some(_)))
    }

    /// Price the supplied header and compact while it is above threshold.
    /// `require_below_threshold` is the model-switch admission rule.
    pub async fn compact_pressure(
        &self,
        session: &Session,
        header: &EpochHeader,
        signal: CancellationToken,
        require_below_threshold: bool,
    ) -> CompactionResult<Option<CompactionTransactionResult>> {
        let target = RouteTarget {
            provider: header.config.provider.clone(),
            model: header.config.model.clone(),
        };
        let policy = resolve_target_policy(&self.config, &target);
        let mut measurement = self.meter.measure(session, Some(header));
        let info = self
            .model_info
            .resolve_model_info(&target.provider, &target.model, Some(&signal))
            .await
            .map_err(CompactionError::Harness)?;
        assert_no_active_compaction(session, "automatic pressure compaction")?;
        let target_key = format!("{}/{}", target.provider, target.model);
        let context_window = info.context_window.ok_or_else(|| {
            CompactionError::from(TargetPressureConfigError::new(
                target_key.clone(),
                format!(
                    "compaction-basic: no context capacity for {target_key}; configure contextWindow on that adapter model"
                ),
            ))
        })?;
        let spec = resolve_compact_spec(
            &policy,
            context_window,
            reserved_completion_tokens(header, info.default_max_tokens),
        )
        .map_err(CompactionError::from)?;
        if measurement.total_tokens < spec.threshold_tokens {
            return Ok(None);
        }

        let range = match spec.retain_tail {
            true => select_compactable_range(session, &measurement, spec.retain_tokens)?,
            false => select_answered_range(session, &measurement, true)?,
        };
        let Some(range) = range else {
            if !require_below_threshold {
                return Ok(None);
            }
            return Err(CompactionError::invariant(format!(
                "no safe compaction range can reduce context below threshold ({} estimated tokens >= threshold {})",
                measurement.total_tokens, spec.threshold_tokens
            )));
        };
        let range_tokens: u64 = measurement
            .nodes
            .iter()
            .skip_while(|node| node.seq != range.start)
            .scan(false, |ended, node| {
                (!std::mem::replace(ended, node.seq == range.end)).then_some(node.tokens)
            })
            .sum();
        let mut options = CompactionTransactionOptions::automatic();
        options.checkpoint_limit_tokens =
            Some(spec.threshold_tokens.saturating_sub(measurement.total_tokens.saturating_sub(range_tokens)));
        let result = self
            .compact_range(session, range.start, range.end, options, Some(signal))
            .await?;
        measurement = self.meter.measure(session, Some(header));
        if measurement.total_tokens < spec.threshold_tokens {
            return Ok(Some(result));
        }

        Err(CompactionError::invariant(format!(
            "compaction still above threshold ({} estimated tokens >= threshold {})",
            measurement.total_tokens, spec.threshold_tokens
        )))
    }

    /// Compact one inclusive positional range from the agent-owned surface using
    /// whole-surface stability, matching in-turn automatic compaction.
    pub async fn compact_region(
        &self,
        start: super::session::SessionSeq,
        end: super::session::SessionSeq,
        session: &Session,
        signal: Option<CancellationToken>,
    ) -> CompactionResult<CompactionTransactionResult> {
        self.compact_range(session, start, end, CompactionTransactionOptions::automatic(), signal)
            .await
    }

    /// Run one region transaction under the routed model's summary retry
    /// limits. A committed checkpoint ends a pause of the step-boundary check.
    async fn compact_range(
        &self,
        session: &Session,
        start: super::session::SessionSeq,
        end: super::session::SessionSeq,
        options: CompactionTransactionOptions,
        signal: Option<CancellationToken>,
    ) -> CompactionResult<CompactionTransactionResult> {
        let routed: Option<ResolvedTargetPolicy> =
            routed_target(session).map(|target| resolve_target_policy(&self.config, &target));
        let (max_summary_omissions, tool_result_limits) = match &routed {
            Some(policy) => (policy.max_summary_omissions, policy.summary_tool_result_limits),
            None => (self.config.max_summary_omissions, self.config.summary_tool_result_limits),
        };
        let quote = self.quote_options(session, routed.as_ref(), signal.as_ref()).await;
        let options = CompactionTransactionOptions { max_summary_omissions, tool_result_limits, quote, ..options };
        let result =
            compact_surface_region(&self.dependencies, session, start, end, options, signal).await?;
        self.pressure_failures
            .lock()
            .expect("pressure failures poisoned")
            .remove(&session.id());
        Ok(result)
    }

    /// The quote settings of the routed model, sized to its context window.
    async fn quote_options(
        &self,
        session: &Session,
        routed: Option<&ResolvedTargetPolicy>,
        signal: Option<&CancellationToken>,
    ) -> QuoteOptions {
        let window = match routed_target(session) {
            // A model that can't be looked up leaves the absolute cap.
            Some(target) => self
                .model_info
                .resolve_model_info(&target.provider, &target.model, signal)
                .await
                .ok()
                .and_then(|info| info.context_window),
            None => None,
        };
        match routed {
            Some(policy) => QuoteOptions {
                tokens: resolve_quote_tokens(policy, window),
                before_summary: policy.quote_before_summary,
                include_failed_tool_calls: policy.include_failed_tool_calls,
            },
            None => QuoteOptions {
                tokens: if self.config.retain_tail { 0 } else { self.config.quote_tokens },
                before_summary: self.config.quote_before_summary,
                include_failed_tool_calls: self.config.include_failed_tool_calls,
            },
        }
    }

    /// Force one useful idle-session compaction and resolve only after its
    /// standalone marker pair is durably checkpointed by the supplied flush seam.
    pub async fn compact_now<F, Fut>(
        &self,
        session: &Session,
        signal: CancellationToken,
        source_command_id: Option<CommandId>,
        flush: Option<F>,
    ) -> CompactionResult<Option<CompactionTransactionResult>>
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), HarnessError>> + Send + 'static,
    {
        signal.throw_if_cancelled()?;
        let measurement = self
            .meter
            .measure(session, session.request_header().as_ref());
        let Some(range) = self.select_range(session, &measurement, true)? else {
            return Ok(None);
        };
        let flush = flush.map(|flush| {
            Arc::new(
                move || -> Pin<Box<dyn Future<Output = Result<(), HarnessError>> + Send>> {
                    Box::pin(flush())
                },
            ) as super::region::FlushCallback
        });
        let options = CompactionTransactionOptions::manual(source_command_id, flush);
        self.compact_range(session, range.start, range.end, options, Some(signal))
            .await
            .map(Some)
    }
}

impl From<TargetPressureConfigError> for CompactionError {
    fn from(value: TargetPressureConfigError) -> Self {
        CompactionError::TargetPressure(value)
    }
}

/// Whether an overflow retry is permitted and whether durable surface progress
/// proves that retrying is useful.  Agent-loop integration supplies its retry
/// count; this pure decision preserves the externally visible cap semantics.
pub fn overflow_retry_decision(
    retries: u64,
    max_overflow_retries: u64,
    replace_generation_before: u64,
    replace_generation_after: u64,
) -> bool {
    retries < max_overflow_retries && replace_generation_after > replace_generation_before
}

#[allow(dead_code)]
fn _assert_json_value_send_sync(value: &Value) -> &Value {
    value
}
