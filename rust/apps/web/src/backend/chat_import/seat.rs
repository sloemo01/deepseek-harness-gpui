//! Publish only after both the native uploader and the desktop dispatcher
//! have attached. The worker receives limits, never an import capability.
use super::{MAX_SESSIONS, MAX_UPLOAD};
use dsh_cordis::js_bridge::JsBridge;
use dsh_host_webserver::units::u007c::RegistrationGuard;
use serde_json::{Value, json};
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(1);

pub(super) fn limits() -> Value {
    json!({"maxUploadBytes": MAX_UPLOAD, "maxSessions": MAX_SESSIONS, "account": false})
}

#[derive(Clone, Default)]
pub(in crate::backend) struct DesktopSeat {
    state: Arc<Mutex<State>>,
    // The server's route holds only a weak backend reference. Dropping the
    // backend thus removes the route; dropping the server releases it too.
    route: Arc<Mutex<Option<RegistrationGuard>>>,
}

#[derive(Default)]
struct State {
    bridge: Option<Weak<dyn JsBridge>>,
    route: Option<u64>,
    publication: Option<(u64, tokio::runtime::Handle)>,
}

impl State {
    fn publish(&mut self) {
        if self.route.is_none() || self.publication.is_some() {
            return;
        }
        let Some(bridge) = self.bridge.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let generation = NEXT.fetch_add(1, Ordering::Relaxed);
        let mut marker = limits();
        marker["generation"] = json!(generation.to_string());
        runtime.spawn(async move {
            bridge
                .push_event("deepseekChatImport/provided", marker)
                .await
        });
        self.publication = Some((generation, runtime));
    }

    fn withdraw(&mut self) {
        let Some((generation, runtime)) = self.publication.take() else {
            return;
        };
        if let Some(bridge) = self.bridge.as_ref().and_then(Weak::upgrade) {
            runtime.spawn(async move {
                bridge
                    .push_event(
                        "deepseekChatImport/disposed",
                        json!({"generation":generation.to_string()}),
                    )
                    .await;
            });
        }
    }
}

impl DesktopSeat {
    pub(in crate::backend) fn connect(&self, bridge: Arc<dyn JsBridge>) {
        let mut state = self.state.lock().expect("import seat poisoned");
        let next = Arc::downgrade(&bridge);
        if !state.bridge.as_ref().is_some_and(|old| old.ptr_eq(&next)) {
            state.withdraw();
            state.bridge = Some(next);
        }
        state.publish();
    }

    pub(super) fn lease(&self, ready: Arc<AtomicBool>) -> Arc<RouteLease> {
        Arc::new(RouteLease {
            state: self.state.clone(),
            ready,
            id: NEXT.fetch_add(1, Ordering::Relaxed),
        })
    }

    pub(super) fn mounted(&self, lease: &RouteLease, guard: RegistrationGuard) {
        let mut route = self.route.lock().expect("import route poisoned");
        let mut state = self.state.lock().expect("import seat poisoned");
        state.withdraw();
        state.route = Some(lease.id);
        lease.ready.store(true, Ordering::Release);
        state.publish();
        drop(state);
        *route = Some(guard);
    }
}

pub(super) struct RouteLease {
    state: Arc<Mutex<State>>,
    ready: Arc<AtomicBool>,
    id: u64,
}

impl Drop for RouteLease {
    fn drop(&mut self) {
        let mut state = self.state.lock().expect("import seat poisoned");
        if state.route == Some(self.id) {
            self.ready.store(false, Ordering::Release);
            state.route = None;
            state.withdraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::NodeJsBridge;
    use dsh_host_webserver::units::u007c::{
        WebAuthPolicy, WebAuthenticationRule, WebCompression, WebResourceRoute, WebResponse,
        WebRouteKind, WebServer, WebServerConfig, resource,
    };

    #[tokio::test]
    async fn only_an_owned_route_and_dispatcher_can_publish_import_limits() {
        let seat = DesktopSeat::default();
        let ready = Arc::new(AtomicBool::new(false));
        let bridge = Arc::new(NodeJsBridge::default());
        let make_server = || {
            WebServer::new(WebServerConfig {
                host: "127.0.0.1".into(),
                port: 0,
                tls: None,
                compression: WebCompression::None,
                compression_level: 1,
                compression_threshold_bytes: 1024,
            })
            .unwrap()
        };
        let server = make_server();
        let mount = |server: &WebServer| {
            let lease = seat.lease(ready.clone());
            let held = lease.clone();
            let guard = server.register_handler_resource(WebResourceRoute {
                kind: WebRouteKind::Exact,
                path: super::super::import::UPLOAD_PATH.to_string(),
                auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
                resource: resource(move |_, _| {
                    let _ = &held;
                    async { WebResponse::empty(403) }
                }),
            });
            if let Ok(guard) = guard {
                seat.mounted(&lease, guard);
            }
        };
        let generation = || seat.state.lock().unwrap().publication.as_ref().map(|p| p.0);
        mount(&server);
        assert!(ready.load(Ordering::Acquire));
        assert_eq!(generation(), None);
        seat.connect(bridge.clone());
        let first = generation().unwrap();
        mount(&server); // Duplicate claim did not own (or withdraw) the route.
        seat.connect(bridge.clone());
        assert_eq!(generation(), Some(first));
        drop(server);
        assert!(!ready.load(Ordering::Acquire));
        assert_eq!(generation(), None);
        let server = make_server();
        mount(&server);
        assert!(generation().unwrap() > first);
        drop(seat);
        assert!(!ready.load(Ordering::Acquire));
        assert!(!server.has_named_route(super::super::import::UPLOAD_PATH));
    }
}
