//! Native `compaction-image-offload` recovery seams.
//!
//! Port of the two listeners in
//! `packages/compaction/compaction-image-offload/src/index.ts`:
//!
//! - `agent/request-error`: an image-capable route that fails a request with
//!   `IMAGE_OFFLOAD_REQUIRED` gets one durable `image/offload` decision over
//!   the oldest retained surface input occurrences, then a `retry` that spends
//!   no retry budget and logs no `llm/retry` event;
//! - `compaction/summary-error`: the same decision over the summary region,
//!   after which the compaction transaction re-derives and retries.
//!
//! The decision bodies live in `dsh_compaction_compaction_image_offload`; this
//! module adapts the live [`Agent`] to them. Both seams are gated on the
//! plugin row: the row provides [`ImageOffloadRecovery`] under
//! [`IMAGE_OFFLOAD_SERVICE`], and unmounting it switches recovery off.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use async_trait::async_trait;
use dsh_compaction_compaction_image_offload::units::u034a::{
    image_offload::{ImageOffloadSession, offload_oldest_images},
    plugin::{RequestErrorRecovery, recover_request_error},
    projection::{ImageOffloadTarget, image_offload_event_data},
};
use dsh_core::ids::SessionSeq;
use dsh_core_agent::Agent;
use dsh_core_agent_loop::{Failure, RequestErrorAction, RequestErrorHookInput};
use dsh_llm_llm::units::u085a::{IMAGE_OFFLOAD_REQUIRED_CODE, LlmFailure, Message};

use super::composer::{RequestErrorListener, RequestErrorNext};

/// Service key the `compaction-image-offload` row provides.
pub const IMAGE_OFFLOAD_SERVICE: &str = "compactionImageOffload";

/// Marker the mounted row provides. Recovery runs only while it is active;
/// the row's dispose effect clears it so a live unmount stops recovery for
/// agents whose composer captured it earlier.
#[derive(Debug)]
pub struct ImageOffloadRecovery {
    active: AtomicBool,
}

impl Default for ImageOffloadRecovery {
    fn default() -> Self {
        Self {
            active: AtomicBool::new(true),
        }
    }
}

impl ImageOffloadRecovery {
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    pub fn deactivate(&self) {
        self.active.store(false, Ordering::Release);
    }
}

/// Resolve whether recovery is mounted for `agent`: the profile row, or the
/// agent's preset scope when presets own the row.
pub(super) fn recovery_mounted(
    agent: &Agent,
    fixed: Option<&Arc<ImageOffloadRecovery>>,
    presets: Option<&dsh_preset_agent_preset_registry::units::u103b::Registry>,
) -> bool {
    if fixed.is_some_and(|recovery| recovery.is_active()) {
        return true;
    }
    presets
        .and_then(|presets| {
            presets
                .service_for_scope(agent.scope_key().id(), IMAGE_OFFLOAD_SERVICE)
                .ok()
                .flatten()
        })
        .and_then(|service| service.downcast::<ImageOffloadRecovery>().ok())
        .is_some_and(|recovery| recovery.is_active())
}

/// [`ImageOffloadSession`] over the live Agent log: reads apply every
/// committed message projection, and the decision commits through the
/// session's own validation (which replays `project_image_offload`).
pub(super) struct AgentOffloadSession<'a> {
    pub agent: &'a Agent,
    pub error: Option<String>,
}

impl AgentOffloadSession<'_> {
    fn event(&self, seq: SessionSeq) -> Option<dsh_core::events::EventEnvelope> {
        self.agent
            .session()
            .events_from(seq.get() as usize, 1)
            .into_iter()
            .next()
            .filter(|event| event.seq == seq)
    }
}

impl ImageOffloadSession for AgentOffloadSession<'_> {
    fn event_type_at(&self, seq: SessionSeq) -> Option<String> {
        self.event(seq).map(|event| event.kind)
    }

    fn derive_event_message_at(&self, seq: SessionSeq) -> Option<Message> {
        let event = self.event(seq)?;
        let value = self.agent.session().derive_event_message(&event).ok()??;
        serde_json::from_value(value).ok()
    }

    fn append_image_offload(&mut self, targets: Vec<ImageOffloadTarget>) {
        if let Err(error) = self
            .agent
            .append_event("image/offload", image_offload_event_data(&targets))
        {
            self.error = Some(error.to_string());
        }
    }
}

fn llm_failure(failure: &Failure) -> LlmFailure {
    let mut converted = LlmFailure::new(failure.message.clone(), failure.code.clone());
    converted.offload_images = failure.provider.offload_images.map(|count| count as f64);
    converted
}

/// `agent/request-error`: record one offload decision and retry.
pub struct ImageOffloadRequestErrorListener {
    pub agent: Arc<Agent>,
    pub fixed: Option<Arc<ImageOffloadRecovery>>,
    pub presets: Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
}

#[async_trait]
impl RequestErrorListener for ImageOffloadRequestErrorListener {
    async fn call(
        &self,
        input: RequestErrorHookInput,
        next: RequestErrorNext,
    ) -> Result<Option<RequestErrorAction>, Failure> {
        if input.failure.code != IMAGE_OFFLOAD_REQUIRED_CODE
            || !recovery_mounted(&self.agent, self.fixed.as_ref(), self.presets.as_deref())
        {
            return next.run().await;
        }
        let Ok(nodes) = self.agent.session().surface_nodes() else {
            return next.run().await;
        };
        let mut session = AgentOffloadSession {
            agent: &self.agent,
            error: None,
        };
        let outcome = recover_request_error(
            &mut session,
            &nodes,
            &llm_failure(&input.failure),
            input.signal.cause().is_some(),
        );
        if let Some(error) = session.error {
            return Err(Failure::new(
                "IMAGE_OFFLOAD_APPEND_FAILED",
                format!("image/offload: {error}"),
            ));
        }
        match outcome {
            RequestErrorRecovery::Retry => Ok(Some(RequestErrorAction::Retry)),
            RequestErrorRecovery::Delegate => next.run().await,
        }
    }
}

/// Offload over a summary region; shared by the compaction recovery seam.
/// Returns `Err` when the durable append failed.
pub(super) fn offload_summary_region(
    agent: &Agent,
    source_event_seqs: &[SessionSeq],
    count: u64,
) -> Result<bool, String> {
    let mut session = AgentOffloadSession { agent, error: None };
    let recorded = offload_oldest_images(&mut session, source_event_seqs, count);
    match session.error {
        Some(error) => Err(error),
        None => Ok(recorded),
    }
}

/// `compaction/summary-error`: record one offload decision over the summary
/// region; the transaction then re-derives, re-prices, and retries.
pub struct ImageOffloadSummaryRecovery {
    pub agent: Arc<Agent>,
    pub fixed: Option<Arc<ImageOffloadRecovery>>,
    pub presets: Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
}

#[async_trait]
impl dsh_compaction_compaction_basic::units::u032a::SummaryRecovery
    for ImageOffloadSummaryRecovery
{
    async fn recover(
        &self,
        error: &dsh_compaction_compaction_basic::units::u032a::HarnessError,
        session: &dsh_compaction_compaction_basic::units::u032a::Session,
        source_event_seqs: &[i64],
        signal: Option<&dsh_compaction_compaction_basic::units::u032a::CancellationToken>,
    ) -> Result<bool, dsh_compaction_compaction_basic::units::u032a::HarnessError> {
        let Some(count) = error.offload_images else {
            return Ok(false);
        };
        // An aborted summary records nothing; the region loop then surfaces
        // the cancellation (the oracle listener's `throwIfAborted`).
        if error.code.as_deref() != Some(IMAGE_OFFLOAD_REQUIRED_CODE)
            || signal.is_some_and(|signal| signal.is_cancelled())
            || !recovery_mounted(&self.agent, self.fixed.as_ref(), self.presets.as_deref())
        {
            return Ok(false);
        }
        let seqs: Vec<SessionSeq> = source_event_seqs
            .iter()
            .filter_map(|seq| u64::try_from(*seq).ok())
            .filter_map(|seq| SessionSeq::try_from(seq).ok())
            .collect();
        Ok(match offload_summary_region(&self.agent, &seqs, count) {
            Ok(true) => {
                session.sync();
                true
            }
            Ok(false) => false,
            Err(error) => {
                eprintln!("[dsh] image/offload summary recovery failed: {error}");
                false
            }
        })
    }
}
