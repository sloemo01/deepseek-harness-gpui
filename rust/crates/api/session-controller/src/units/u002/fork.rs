//! Production fork primitives behind the command controller's narrow seams.
//!
//! The oracle splits fork behavior across three owners:
//! `packages/core/session/src/fork.ts` builds the exact seed (inherited
//! prefix, tagged cut marker, synthetic forked-cause closers),
//! `ctx.sessionQuery` supplies the cold/live source observation and the
//! subagent lineage trace, and `commands.ts` owns admission. This module
//! wires the first two for the native command plane so the composition root
//! never approximates them locally.

use std::sync::Arc;

use dsh_prelude::async_trait;
use dsh_session_query_session_query::units::u026b::SessionQueryEngine;
use dsh_session_query_session_query::units::u026b::types::SessionHeader as QuerySessionHeader;

use crate::units::u002::agent::{AgentHostFacade, ObserveFailure, SessionObservation};
use crate::units::u002::commands::{ForkSeedFacade, ForkSessionQueryFacade};
use crate::units::u002::live::{LiveAgentHost, core_event_to_wire, wire_event_to_core};
use crate::units::u002::wire::{SessionOrigin, SessionWireEvent, SessionWireHeader};

/// Production [`ForkSeedFacade`] over the exact core seed builder.
///
/// Wire events observed from a validated Session round-trip losslessly
/// through the core envelope; a conversion failure is an integration defect
/// in the observation pipeline and surfaces as the fork failure the oracle
/// raises from `buildForkSeed` over invalid input.
#[derive(Debug, Default, Clone, Copy)]
pub struct CoreForkSeed;

impl ForkSeedFacade for CoreForkSeed {
    fn build_fork_seed(
        &self,
        events: &[SessionWireEvent],
        boundary: i64,
    ) -> Result<Vec<SessionWireEvent>, String> {
        let core_events = events
            .iter()
            .map(wire_event_to_core)
            .collect::<Result<Vec<_>, _>>()?;
        let boundary = u64::try_from(boundary)
            .map_err(|_| format!("fork boundary {boundary} must be non-negative"))?;
        let seed = dsh_core_session::units::u023a::build_fork_seed_events(&core_events, boundary)
            .map_err(|error| error.to_string())?;
        Ok(seed.iter().map(core_event_to_wire).collect())
    }
}

/// Production [`ForkSessionQueryFacade`] over the identity-preserving live
/// host, with lineage tracing delegated to the session-query engine when the
/// deployment mounts one.
///
/// Observation stays live-preferred exactly like the oracle's
/// `observeSession`: a materialized or live Session answers from its in-memory
/// log, and only a cold identity reads through persistence. `trace_ancestors`
/// is consulted solely for subagent-origin sources inheriting a workspace; a
/// host that mounts no query engine yields no ancestors, matching the oracle
/// deployments whose workspace search simply finds none.
pub struct LiveForkSessionQuery {
    host: Arc<LiveAgentHost>,
    query: Option<Arc<SessionQueryEngine>>,
}

impl LiveForkSessionQuery {
    pub fn new(host: Arc<LiveAgentHost>, query: Option<Arc<SessionQueryEngine>>) -> Self {
        Self { host, query }
    }
}

#[async_trait]
impl ForkSessionQueryFacade for LiveForkSessionQuery {
    async fn observe_session(
        &self,
        session_id: &str,
    ) -> Result<SessionObservation, ObserveFailure> {
        self.host.observe_session(session_id).await
    }

    async fn trace_ancestors(&self, session_id: &str) -> Result<Vec<SessionWireHeader>, String> {
        let Some(query) = &self.query else {
            return Ok(Vec::new());
        };
        let trace = query
            .trace_session(&session_id.to_owned(), None)
            .await
            .map_err(|error| error.to_string())?;
        Ok(trace
            .ancestors
            .iter()
            .map(|record| query_header_to_wire(&record.header))
            .collect())
    }
}

/// Convert the session-query record header into the command-plane wire shape.
/// Both sides carry the same oracle header fields; unknown flattened fields
/// have no wire representation in either the oracle or this port.
fn query_header_to_wire(header: &QuerySessionHeader) -> SessionWireHeader {
    SessionWireHeader {
        version: i64::from(header.version),
        id: header.id.clone(),
        created_at: header.created_at,
        cwd: header.cwd.clone(),
        parent_session: header.parent_session.clone(),
        is_seeded: header.is_seeded,
        origin: header.origin.as_deref().and_then(|origin| match origin {
            "subagent" => Some(SessionOrigin::Subagent),
            "side" => Some(SessionOrigin::Side),
            "rewind" => Some(SessionOrigin::Rewind),
            _ => None,
        }),
        delegation_depth: header.delegation_depth.map(|depth| depth as i64),
        agent_preset: header.agent_preset.clone(),
    }
}
