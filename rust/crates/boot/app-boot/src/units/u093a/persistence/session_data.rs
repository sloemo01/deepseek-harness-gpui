//! Native lifetime for the worker's persisted SessionData facade. The provider
//! has no eager persistence dependency: the backend itself waits for agents,
//! and projections can be needed before the backend becomes available.
use super::super::session_persistence_bridge::SessionPersistenceBridgeHandler;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsServiceValue};
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_core::ids::{SessionId, SessionLogOffset};
use dsh_core_session::units::{
    u023a::{SessionStore, build_fork_seed_events, interrupted_turn_closers},
    u023b::{SurfaceManager, shared_message_projections, shared_session_log},
    u023c::{
        SessionSeedMode, check_session_log, needs_inherited_seed_marker, session_header_to_value,
        validate_seed_event,
    },
};
use dsh_prelude::serde_json::{Value, json};
use dsh_vendor_loader::units::u101b::NativeFactory;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) const PACKAGE: &str = "@deepseek-ai/dsh-session-data-persisted";
pub(super) struct Factory;
impl NativeFactory for Factory {
    fn required_services(&self) -> &[String] {
        &[]
    }
    fn create(&self, _: Value) -> dsh_prelude::anyhow::Result<Arc<dyn Plugin>> {
        Ok(Arc::new(Provider))
    }
}
struct Provider;
#[dsh_prelude::async_trait]
impl Plugin for Provider {
    fn name(&self) -> &'static str {
        "session-data-persisted"
    }
    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let generation = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        let binding = json!({"generation":generation});
        let bridge = ctx.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY);
        let lease_owner =
            ctx.get::<SessionPersistenceBridgeHandler>("sessionPersistence.workerBridge");
        let notify = bridge.clone();
        let withdrawn = binding.clone();
        // Effects run in reverse: withdraw the generation before draining its
        // leases. An open that crossed this edge must release its own lease.
        ctx.effect(move || async move {
            if let Some(owner) = lease_owner {
                owner.close_generation(&generation).await;
            }
            if let Some(bridge) = notify {
                bridge
                    .bridge()
                    .push_event("sessionData/disposed", withdrawn)
                    .await;
            }
        })?;
        ctx.provide("sessionData", Arc::new(JsServiceValue(binding.clone())))?;
        if let Some(bridge) = bridge {
            bridge
                .bridge()
                .push_event("sessionData/provided", binding)
                .await;
        }
        Ok(())
    }
}

fn coded(code: &str, message: &str) -> String {
    json!({"code":code,"message":message}).to_string()
}
pub(in super::super) fn assert_live(
    services: &WeakServices,
    generation: &str,
) -> Result<(), String> {
    if !generation.is_empty()
        && services
            .get::<JsServiceValue>("sessionData")
            .is_some_and(|value| value.0["generation"].as_str() == Some(generation))
    {
        Ok(())
    } else {
        Err(coded(
            "SESSION_DATA_SERVICE_UNAVAILABLE",
            "sessionData provider is no longer active",
        ))
    }
}

pub(in super::super) fn dispatch(
    services: &WeakServices,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    assert_live(services, params["generation"].as_str().unwrap_or_default())?;
    let id = SessionId::from(params["id"].as_str().ok_or("missing session id")?);
    match method {
        "assertLive" => Ok(Value::Bool(true)),
        "checkLog" => check_log(services, &id, params).map_err(|err| {
            if params["mode"] == "read" {
                coded("SESSION_DATA_CORRUPT", &err)
            } else {
                err
            }
        }),
        _ => Err("unknown sessionData operation".into()),
    }
}

// Never create a LiveSession or touch persistence while validating a proposed
// log. Read repair is returned in memory only. Write repair is appended once
// by the owner of the original handle, not by the live event listener.
fn check_log(services: &WeakServices, id: &SessionId, input: &Value) -> Result<Value, String> {
    let mode = input["mode"].as_str().ok_or("missing sessionData mode")?;
    let seed_mode = match mode {
        "create" | "fork" => SessionSeedMode::Snapshot,
        "read" | "write" => match input["eventState"].as_str() {
            Some("frozen" | "shared-frozen") => SessionSeedMode::SharedFrozen,
            Some("detached") | None => SessionSeedMode::Detached,
            _ => return Err("invalid persisted event state".into()),
        },
        _ => return Err("invalid sessionData mode".into()),
    };
    let cut = input
        .get("inheritedEventCount")
        .map(|value| {
            SessionLogOffset::try_from(value.as_u64().ok_or("invalid inherited event count")?)
        })
        .transpose()?;
    let source = input
        .get("events")
        .map(|v| v.as_array().ok_or("invalid session events"))
        .transpose()?;
    let mut events = source.cloned().unwrap_or_default();
    if mode != "create" {
        let source = source.ok_or("missing session events")?;
        let boundary = if mode == "fork" {
            let at = input["at"]
                .as_u64()
                .filter(|at| *at < source.len() as u64)
                .ok_or("invalid fork boundary")?;
            if cut.map(SessionLogOffset::get) != Some(at + 1) {
                return Err("invalid inherited fork cut".into());
            }
            Some(at)
        } else {
            None
        };
        let count = boundary.map_or(source.len(), |at| at as usize + 1);
        let typed = source[..count]
            .iter()
            .enumerate()
            .map(|(index, event)| validate_seed_event(event, index, seed_mode))
            .collect::<Result<Vec<_>, _>>()?;
        events.truncate(count);
        let suffix = if let Some(at) = boundary {
            build_fork_seed_events(&typed, at)
                .map_err(|e| e.to_string())?
                .split_off(count)
        } else {
            interrupted_turn_closers(&typed)
        };
        events.extend(suffix.iter().map(|event| json!(event)));
    }
    let log = shared_session_log();
    let projections = services
        .get::<SessionStore>("sessions")
        .map(|store| store.message_projections())
        .unwrap_or_default();
    let mut surface = SurfaceManager::new(
        log.clone(),
        SessionLogOffset::ZERO,
        shared_message_projections(projections),
    );
    let checked = check_session_log(
        id,
        Some(&input["header"]),
        source.map(|_| events.as_slice()),
        cut,
        seed_mode,
        &log,
        &mut surface,
    )?;
    let cut = checked.inherited_event_count;
    if let Some(parent) = input.get("parentSource") {
        if !checked.header.is_seeded || !matches!(mode, "fork" | "create") {
            return Err("a parent prefix requires a seeded child".into());
        }
        validate_parent(id, parent, cut)?;
        let log = log.read().map_err(|_| "session log lock poisoned")?;
        if needs_inherited_seed_marker(&checked.header, &log, cut) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            events.push(json!({"type":"session/end-seed","seq":events.len(),"time":now,"data":{"inherited":true}}));
        }
    }
    Ok(
        json!({"header":session_header_to_value(&checked.header),"events":events,"inheritedEventCount":cut}),
    )
}

pub(in super::super) fn validate_parent(
    id: &SessionId,
    parent: &Value,
    cut: SessionLogOffset,
) -> Result<(), String> {
    let source = parent["sessionId"]
        .as_str()
        .ok_or("missing parent session")?;
    if source.is_empty()
        || source == id.as_str()
        || !parent["endSeq"]
            .as_u64()
            .is_some_and(|end| end <= cut.get())
    {
        return Err("invalid session parent prefix".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
