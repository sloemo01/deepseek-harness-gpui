//! A profile row owns the worker projection, not the recovery process. The
//! backend opens the one storage domain and owns the queue and settle timer.
use super::{decode, failure};
use crate::session_auto_resume::{BUNDLE, Decision, SessionAutoResume};
use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_boot_app_boot::units::u093a::remote_service_bridge::recovery::{BINDING, Binding};
use dsh_cordis::{
    Context, Plugin, WeakServices,
    js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsServiceValue},
};
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};
use futures::{StreamExt, stream::BoxStream};
use serde_json::json;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicU64, Ordering},
};

const SEAT: &str = "sessionAutoResume.backend";
const SERVICE: &str = "sessionAutoResume";

pub(super) trait Owner: Send + Sync {
    fn live(&self) -> bool;
    fn watch_view(&self) -> BoxStream<'static, serde_json::Value>;
    fn apply_decision(self: Arc<Self>, decision: Decision);
}

impl Owner for SessionAutoResume {
    fn live(&self) -> bool {
        self.is_running()
    }
    fn watch_view(&self) -> BoxStream<'static, serde_json::Value> {
        self.watch().boxed()
    }
    fn apply_decision(self: Arc<Self>, decision: Decision) {
        self.decide(decision);
    }
}

/// Keep the weak link across a row reapplication, scoped to this profile.
type Link = Arc<Mutex<Option<Weak<dyn Owner>>>>;
struct Factory(Link);
struct Row(Link);
struct Seat {
    link: Link,
    pending: Mutex<Option<Context>>,
}

pub fn register_factory(registry: &mut Registry) {
    registry.register_default(BUNDLE, Arc::new(Factory(Link::default())));
}
impl NativeFactory for Factory {
    fn required_services(&self) -> &[String] {
        &[]
    }
    fn create(&self, _: serde_json::Value) -> dsh_prelude::anyhow::Result<Arc<dyn Plugin>> {
        Ok(Arc::new(Row(self.0.clone())))
    }
}

#[async_trait::async_trait]
impl Plugin for Row {
    fn name(&self) -> &'static str {
        "session-auto-resume"
    }
    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        let seat = Arc::new(Seat {
            link: self.0.clone(),
            pending: Mutex::new(Some(ctx.clone())),
        });
        ctx.provide(SEAT, seat.clone())?;
        let held = seat.clone();
        ctx.effect(move || async move {
            held.pending.lock().unwrap().take();
        })?;
        let existing = self.0.lock().unwrap().as_ref().and_then(Weak::upgrade);
        if let Some(owner) = existing {
            seat.attach(owner).await?;
        }
        Ok(())
    }
}

pub(super) async fn connect(services: &WeakServices, owner: Arc<dyn Owner>) -> Result<(), String> {
    if let Some(seat) = services.get::<Seat>(SEAT) {
        seat.attach(owner)
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn inactive() -> RemoteFailure {
    failure(
        "gateway/service-unavailable",
        "Session auto-resume is not active",
    )
}

impl Seat {
    async fn attach(&self, owner: Arc<dyn Owner>) -> dsh_prelude::anyhow::Result<()> {
        let Some(ctx) = self.pending.lock().unwrap().take() else {
            return Ok(());
        };
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let generation = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        let marker = json!({"nativeSessionAutoResume":true, "generation":generation});
        let weak = Arc::downgrade(&owner);
        *self.link.lock().unwrap() = Some(weak.clone());
        let watch = weak.clone();
        let decide = weak.clone();
        let binding = Binding {
            marker: marker.clone(),
            lifetime: ctx.cancellation(),
            alive: Box::new(move || weak.upgrade().is_some_and(|owner| owner.live())),
            watch: Box::new(move || Ok(watch.upgrade().ok_or_else(inactive)?.watch_view())),
            decide: Box::new(move |value| {
                let input = decode(&[value], 0, "sessionAutoResume/decide decision")?;
                decide.upgrade().ok_or_else(inactive)?.apply_decision(input);
                Ok(())
            }),
        };
        let bridge = ctx
            .get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .map(|facade| facade.bridge().clone());
        let notify = bridge.clone();
        let withdrawn = marker.clone();
        // Effects run in reverse, so remove public and native access first.
        ctx.effect(move || async move {
            if let Some(bridge) = notify {
                bridge
                    .push_event("sessionAutoResume/disposed", withdrawn)
                    .await;
            }
        })?;
        ctx.provide(BINDING, Arc::new(binding))?;
        ctx.provide(SERVICE, Arc::new(JsServiceValue(marker.clone())))?;
        if let Some(bridge) = bridge {
            bridge
                .push_event("sessionAutoResume/provided", marker)
                .await;
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests;
