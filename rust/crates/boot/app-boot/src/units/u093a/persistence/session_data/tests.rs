use super::*;
use dsh_cordis::{Runtime, js_bridge::JsHostServiceHandler};
use dsh_core::{events::EventEnvelope, session_header::SessionHeader};
use dsh_session_session_persistence::{
    SessionAccess, SessionHandle, SessionHandleReadResult, SessionPersistenceError,
};
use dsh_vendor_loader::units::u101b::Registry;

#[test]
fn embedded_profiles_admit_exactly_one_native_data_provider() {
    use crate::units::u093a::{
        ComposeProfile, CompositionResolution, Platform, compose_profile, embedded_bundle_patches,
        inventory_composition, legacy_admission, register_builtin_factories_without_ports,
    };
    let mut registry = Registry::default();
    register_builtin_factories_without_ports(&mut registry);
    assert!(registry.has_native(PACKAGE));
    assert!(legacy_admission(PACKAGE).is_none());
    assert!(Factory.required_services().is_empty());
    for name in ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-sdk-minimal"] {
        let patches = embedded_bundle_patches(name).unwrap();
        assert_eq!(
            patches
                .iter()
                .map(|(_, text)| text.matches(PACKAGE).count())
                .sum::<usize>(),
            1
        );
    }
    for name in ["web", "headless", "sdk", "sdk-minimal", "acp"] {
        let home = tempfile::tempdir().unwrap();
        let profile = compose_profile(ComposeProfile {
            name,
            home: home.path(),
            install_directory: home.path(),
            cwd: home.path(),
            overlays: &[],
            default_only: false,
            platform: Platform::current(),
            admission: None,
        }).unwrap();
        let mut providers = inventory_composition(&profile, &registry)
            .into_iter().filter(|row| row.name == PACKAGE);
        let row = providers.next().unwrap_or_else(|| panic!("missing sessionData in {name}"));
        assert_eq!(row.resolution, CompositionResolution::NativeFactory, "{name}");
        assert!(providers.next().is_none(), "duplicate sessionData in {name}");
    }
}
fn header() -> Value {
    json!({"id":"child","version":4,"createdAt":10,"isSeeded":false})
}
fn start() -> Value {
    json!({"type":"turn/start","seq":0,"time":11,"data":{"turn":1}})
}

#[test]
fn validated_forks_and_read_repairs_are_different_from_ordinary_seeds() {
    let runtime = Runtime::new();
    let services = runtime.weak_services();
    let id = SessionId::from("child");
    let check = |request: &Value| check_log(&services, &id, request);
    let mut data = json!({"mode":"create","header":header(),"events":[start()]});
    assert_eq!(check(&data).unwrap()["events"], json!([start()]));
    for mode in ["read", "write"] {
        data["mode"] = json!(mode);
        let repaired = check(&data).unwrap();
        assert_eq!(repaired["events"][1]["type"], "turn/end");
        assert_eq!(repaired["events"][1]["seq"], 1);
        let mut again = data.clone();
        again["events"] = repaired["events"].clone();
        assert_eq!(check(&again).unwrap(), repaired);
    }
    data["mode"] = json!("fork");
    data["header"]["isSeeded"] = json!(true);
    data["at"] = json!(0);
    data["inheritedEventCount"] = json!(1);
    data["parentSource"] = json!({"sessionId":"parent","endSeq":1});
    let fork = check(&data).unwrap();
    assert_eq!(fork["events"][1]["type"], "session/end-seed");
    assert_eq!(fork["events"][1]["data"]["inherited"], true);
    assert_eq!(fork["events"][2]["type"], "turn/end");
    data["mode"] = json!("create");
    data["events"] = fork["events"].clone();
    assert_eq!(check(&data).unwrap(), fork);
    data["parentSource"]["endSeq"] = json!(2);
    assert!(check(&data).is_err());
    data["inheritedEventCount"] = json!(0);
    data.as_object_mut().unwrap().remove("parentSource");
    data.as_object_mut().unwrap().remove("events");
    assert!(check(&data).is_err());
    data["events"] = json!([]);
    assert!(check(&data).is_ok());
}

struct StubHandle(SessionHeader, Arc<AtomicU64>);
#[dsh_prelude::async_trait]
impl SessionHandle for StubHandle {
    fn id(&self) -> &SessionId {
        &self.0.id
    }
    fn header(&self) -> &SessionHeader {
        &self.0
    }
    fn inherited_event_count(&self) -> SessionLogOffset {
        SessionLogOffset::ZERO
    }
    fn access(&self) -> SessionAccess {
        SessionAccess::Write
    }
    async fn read(
        &self,
        _: u64,
        _: Option<usize>,
    ) -> Result<SessionHandleReadResult, SessionPersistenceError> {
        panic!("unexpected read")
    }
    async fn append(&self, _: &[EventEnvelope]) -> Result<(), SessionPersistenceError> {
        panic!("unexpected append")
    }
    async fn flush(&self) -> Result<(), SessionPersistenceError> {
        panic!("unexpected flush")
    }
    async fn close(&self) -> Result<(), SessionPersistenceError> {
        self.1.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}
struct Owner(Arc<SessionPersistenceBridgeHandler>, Arc<SessionStore>);
#[dsh_prelude::async_trait]
impl Plugin for Owner {
    fn name(&self) -> &'static str {
        "fixture"
    }
    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        ctx.provide("sessionPersistence.workerBridge", self.0.clone())?;
        ctx.provide("sessions", self.1.clone())?;
        Ok(())
    }
}

#[tokio::test]
async fn generation_is_checked_before_storage_and_withdrawal_only_closes_owned_channels() {
    let mut runtime = Runtime::new();
    let handler = Arc::new(SessionPersistenceBridgeHandler::new(
        runtime.weak_services(),
    ));
    let store = Arc::new(SessionStore::new());
    runtime
        .mount(&Owner(handler.clone(), store.clone()))
        .await
        .unwrap();
    let plugin = Factory.create(Value::Null).unwrap();
    runtime.mount(plugin.as_ref()).await.unwrap();
    assert!(runtime.mount(&Provider).await.is_err());
    let generation = runtime.get::<JsServiceValue>("sessionData").unwrap().0["generation"]
        .as_str()
        .unwrap()
        .to_owned();
    let current = json!({"generation":generation,"id":"child"});
    assert_eq!(
        handler
            .call("sessionData/assertLive", current.clone())
            .await
            .unwrap(),
        Some(json!(true))
    );
    let mut corrupt = json!({"generation":generation,"id":"child","mode":"read","header":header(),"events":[start()]});
    corrupt["events"][0]["seq"] = json!(3);
    assert!(
        handler
            .call("sessionData/checkLog", corrupt)
            .await
            .unwrap_err()
            .contains("SESSION_DATA_CORRUPT")
    );
    for operation in ["sessionPersistence/open", "sessionPersistence/create"] {
        let mut params =
            json!({"sessionDataGeneration":"old","header":header(),"id":"child","access":"write"});
        assert!(
            handler
                .call(operation, params.clone())
                .await
                .unwrap_err()
                .contains("SESSION_DATA_SERVICE_UNAVAILABLE")
        );
        params["sessionDataGeneration"] = json!(generation);
        if store.get(&SessionId::from("child")).is_none() {
            store
                .create(SessionHeader::new(SessionId::from("child"), 10), vec![])
                .unwrap();
        }
        assert!(
            handler
                .call(operation, params)
                .await
                .unwrap_err()
                .contains("SESSION_ALREADY_OWNED")
        );
    }
    let count = Arc::new(AtomicU64::new(0));
    let handle = || {
        Box::new(StubHandle(
            SessionHeader::new(SessionId::from("detached"), 10),
            count.clone(),
        )) as Box<dyn SessionHandle>
    };
    let legacy = handler
        .adopt(handle(), None, handler.worker_epoch())
        .await
        .unwrap();
    let owned = handler
        .adopt(handle(), Some(&generation), handler.worker_epoch())
        .await
        .unwrap();
    runtime.shutdown().await;
    assert_eq!(count.load(Ordering::Relaxed), 1);
    assert!(
        handler
            .call("sessionData/assertLive", current)
            .await
            .unwrap_err()
            .contains("SESSION_DATA_SERVICE_UNAVAILABLE")
    );
    assert!(
        handler
            .adopt(handle(), Some(&generation), handler.worker_epoch())
            .await
            .is_err()
    );
    assert_eq!(count.load(Ordering::Relaxed), 2);
    for facts in [owned, legacy.clone(), legacy] {
        handler
            .call("sessionPersistence/handle/close", facts)
            .await
            .unwrap();
    }
    assert_eq!(count.load(Ordering::Relaxed), 3);
}

// Park a synthetic writer inside the backend, after lookup and before adoption.
// Neither the provider generation nor the underlying service is withdrawn.
struct PendingBackend {
    entered: tokio::sync::Notify,
    resume: tokio::sync::Notify,
    closed: Arc<AtomicU64>,
}

use dsh_session_session_persistence::{
    SessionPersistence, SessionPersistenceCreateOptions, SessionPersistenceService,
    SessionPersistenceSnapshot,
};
#[dsh_prelude::async_trait]
impl SessionPersistence for PendingBackend {
    async fn open(
        &self,
        id: &SessionId,
        access: SessionAccess,
    ) -> Result<Box<dyn SessionHandle>, SessionPersistenceError> {
        assert_eq!(access, SessionAccess::Write);
        let writer = StubHandle(SessionHeader::new(id.clone(), 10), self.closed.clone());
        self.entered.notify_one();
        self.resume.notified().await;
        Ok(Box::new(writer))
    }
    async fn create(
        &self,
        _: SessionHeader,
        _: SessionPersistenceCreateOptions,
    ) -> Result<Box<dyn SessionHandle>, SessionPersistenceError> {
        panic!("unexpected create")
    }
    async fn stat(
        &self,
        _: &SessionId,
    ) -> Result<Option<SessionPersistenceSnapshot>, SessionPersistenceError> {
        Ok(None)
    }
    async fn list(&self) -> Result<Vec<SessionPersistenceSnapshot>, SessionPersistenceError> {
        panic!("unexpected list")
    }
    async fn flush(&self) -> Result<(), SessionPersistenceError> {
        panic!("unexpected flush")
    }
}
struct BackendOwner(Arc<PendingBackend>);
#[dsh_prelude::async_trait]
impl Plugin for BackendOwner {
    fn name(&self) -> &'static str {
        "pending-backend"
    }
    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        ctx.provide(
            "sessionPersistence",
            Arc::new(SessionPersistenceService::new(self.0.clone())),
        )?;
        Ok(())
    }
}

#[tokio::test]
async fn worker_exit_rejects_pending_open_without_reloading_the_provider() {
    let mut runtime = Runtime::new();
    let backend = Arc::new(PendingBackend {
        entered: tokio::sync::Notify::new(),
        resume: tokio::sync::Notify::new(),
        closed: Arc::new(AtomicU64::new(0)),
    });
    runtime.mount(&BackendOwner(backend.clone())).await.unwrap();
    runtime.mount(&Provider).await.unwrap();
    let binding = runtime.get::<JsServiceValue>("sessionData").unwrap();
    let handler = SessionPersistenceBridgeHandler::new(runtime.weak_services());
    let open = || {
        handler.call("sessionPersistence/open",json!({"sessionDataGeneration":binding.0["generation"],"id":"pending","access":"write"}))
    };
    for suspend in [false, true] {
        let pending = open();
        tokio::pin!(pending);
        tokio::select! {
            result=&mut pending=>panic!("open finished before release: {result:?}"),
            _=backend.entered.notified()=>{}
        }
        if suspend {
            handler.worker_suspended()
        } else {
            handler.worker_exited()
        }
        backend.resume.notify_one();
        assert!(pending.await.unwrap_err().contains("retired worker"));
    }
    assert_eq!(backend.closed.load(Ordering::Relaxed), 2);
    // A fresh worker is allowed to acquire a new handle on the same generation.
    backend.resume.notify_one();
    let channel = open().await.unwrap().unwrap();
    handler
        .call("sessionPersistence/handle/close", channel)
        .await
        .unwrap();
    assert_eq!(backend.closed.load(Ordering::Relaxed), 3);
    runtime.shutdown().await;
}
