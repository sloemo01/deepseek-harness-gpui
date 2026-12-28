//! One upload authority for binary HTTP, the strict fallback Remote, commands,
//! prompt admission and the per-generation worker facade.
use super::*;
use dsh_api_gateway::units::u001::{
    access::{ResourceArgument, ResourceValue},
    types::ScopeDescriptor,
};
use dsh_client_file_upload::units::u167a::{
    AgentFacade, AgentRegistryFacade, AgentResolver, AgentResolverRegistration, FileUploadIntake,
    FileUploadReceiptId, FileUploadValue, FileUploads, HostUploadError, ImageUploadValue,
    LiveAgentRegistryFacade as UploadLiveAgents, RemoteError, SessionId, SessionKey,
    UploadImageStreamRequest, UploadStreamRequest, resolve_command_file_receipt,
};
use dsh_cordis::{
    Context, Plugin, WeakServices,
    js_bridge::{JS_BRIDGE_SERVICE_KEY, JsBridge, JsCompatFacade, JsServiceSource},
};
use dsh_interaction_commands::units::u007c::FileReceiptResolverRegistration;
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};
use std::sync::{
    Weak,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

const SEAT: &str = "fileUploads.backend";
static NEXT: AtomicU64 = AtomicU64::new(1);

/// This registration precedes the desktop compatibility stubs. A profile
/// without a browser backend must not advertise a worker upload capability.
pub fn register_factory(registry: &mut Registry) {
    registry.register_default(
        "@deepseek-ai/dsh-client-file-upload",
        Arc::new(Factory(Default::default())),
    );
}
type BackendLink = Arc<SyncMutex<Weak<BrowserBackend>>>;
struct Factory(BackendLink);
impl NativeFactory for Factory {
    fn required_services(&self) -> &[String] {
        &[]
    }
    fn create(&self, _: Value) -> dsh_prelude::anyhow::Result<Arc<dyn Plugin>> {
        Ok(Arc::new(Provider(self.0.clone())))
    }
}
struct Provider(BackendLink);
struct Seat {
    backend: BackendLink,
    context: SyncMutex<Option<Context>>,
    generation: u64,
}
#[async_trait]
impl Plugin for Provider {
    fn name(&self) -> &'static str {
        "file-upload"
    }
    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        let generation = NEXT.fetch_add(1, Ordering::Relaxed);
        let seat = Arc::new(Seat {
            backend: self.0.clone(),
            context: SyncMutex::new(Some(ctx.clone())),
            generation,
        });
        ctx.provide(SEAT, seat.clone())?;
        let held = seat.clone();
        ctx.effect(move || async move {
            held.context.lock().expect("upload seat poisoned").take();
            let backend = held
                .backend
                .lock()
                .expect("upload backend poisoned")
                .upgrade();
            if let Some(backend) = backend
                && let Some(retired) = backend.file_uploads.retire(Some(generation))
            {
                retired.notify().await;
            }
        })?;
        // The first activation precedes backend construction. Reapplications use
        // only a weak link, never a second attachment store or receipt map.
        let backend = self.0.lock().expect("upload backend poisoned").upgrade();
        if let Some(backend) = backend {
            seat.attach(&backend)
                .await
                .map_err(dsh_prelude::anyhow::Error::msg)?;
        }
        Ok(())
    }
}
impl Seat {
    async fn attach(&self, backend: &Arc<BrowserBackend>) -> Result<(), String> {
        let context = self
            .context
            .lock()
            .expect("upload seat poisoned")
            .take()
            .ok_or("fileUploads activation already bound or withdrawn")?;
        *self.backend.lock().expect("upload backend poisoned") = Arc::downgrade(backend);
        let bridge = context
            .get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .map(|facade| facade.bridge().clone());
        let generation = self.generation;
        if let Some(plane) =
            context.get::<dsh_cordis::EventPlane>(dsh_cordis::EVENT_PLANE_SERVICE_KEY)
        {
            let owner = Arc::downgrade(&backend.file_uploads);
            plane
                .event::<LiveSession>("session/disposed")
                .on(&context, false, move |session: &LiveSession| {
                    if let Some(owner) = owner.upgrade()
                        && owner.is_current(generation)
                    {
                        dispose(&owner.uploads, session.object_id());
                    }
                    Ok(())
                })
                .map_err(|error| error.to_string())?;
        }
        backend
            .file_uploads
            .bind(backend, generation, bridge.clone())?;
        let marker = json!({"generation":generation.to_string(),"agentResolverRegistered":true});
        let owner = Arc::downgrade(&backend.file_uploads);
        let value = marker.clone();
        let source = JsServiceSource(Box::new(move || {
            if owner
                .upgrade()
                .is_some_and(|owner| owner.is_current(generation))
            {
                value.clone()
            } else {
                Value::Null
            }
        }));
        if let Err(error) = context.provide("fileUploads", Arc::new(source)) {
            if let Some(retired) = backend.file_uploads.retire(Some(generation)) {
                retired.notify().await;
            }
            return Err(error.to_string());
        }
        if let Some(bridge) = bridge {
            bridge.push_event("fileUploads/provided", marker).await;
        }
        Ok(())
    }
}

pub(super) async fn connect(
    backend: &Arc<BrowserBackend>,
    services: Option<&WeakServices>,
) -> Result<(), String> {
    match services {
        Some(services) => {
            if let Some(seat) = services.get::<Seat>(SEAT) {
                seat.attach(backend).await?;
            }
        }
        None => backend
            .file_uploads
            .bind(backend, NEXT.fetch_add(1, Ordering::Relaxed), None)?,
    }
    Ok(())
}
struct Binding {
    generation: u64,
    bridge: Option<Arc<dyn JsBridge>>,
    worker: Option<Arc<upload_bridge::Lease>>,
    _resolver: AgentResolverRegistration,
    _commands: FileReceiptResolverRegistration,
}
struct Retired {
    generation: u64,
    bridge: Option<Arc<dyn JsBridge>>,
}
impl Retired {
    async fn notify(self) {
        if let Some(bridge) = self.bridge {
            bridge
                .push_event(
                    "fileUploads/disposed",
                    json!({"generation":self.generation.to_string()}),
                )
                .await;
        }
    }
}
pub(super) struct Owner {
    pub(super) uploads: Arc<FileUploads>,
    agents: UploadLiveAgents,
    active: Arc<AtomicBool>,
    binding: SyncMutex<Option<Binding>>,
}
impl Owner {
    pub(super) fn new(uploads: Arc<FileUploads>, agents: UploadLiveAgents) -> Arc<Self> {
        Arc::new(Self {
            uploads,
            agents,
            active: Default::default(),
            binding: Default::default(),
        })
    }
    fn is_current(&self, generation: u64) -> bool {
        self.binding
            .lock()
            .expect("uploads poisoned")
            .as_ref()
            .is_some_and(|b| b.generation == generation)
    }
    fn bind(
        &self,
        backend: &Arc<BrowserBackend>,
        generation: u64,
        bridge: Option<Arc<dyn JsBridge>>,
    ) -> Result<(), String> {
        let mut slot = self.binding.lock().expect("uploads poisoned");
        if slot.is_some() {
            return Err("duplicate fileUploads provider".into());
        }
        let resolver = self
            .uploads
            .register_agent_resolver(Arc::new(Cold(Arc::downgrade(backend))))
            .map_err(|e| e.to_string())?;
        let uploads = self.uploads.clone();
        let agents = self.agents.clone();
        let commands = backend
            .command_runtime
            .register_file_receipt_resolver(Arc::new(move |agent, receipt| {
                let target = agents.get(&SessionId::new(agent.scope_key().as_str()))?;
                let file = resolve_command_file_receipt(
                    &uploads,
                    &target,
                    &FileUploadReceiptId::new(receipt),
                )?;
                Some(dsh_interaction_commands::units::u007c::FileAttachmentRef {
                    attachment_id: file.attachment_id.0,
                    name: file.name,
                    bytes: file.bytes,
                })
            }))?;
        if !self.uploads.begin_generation(generation) {
            return Err("fileUploads receipt table already owned".into());
        }
        let worker = bridge.as_ref().map(|bridge| {
            upload_bridge::install(
                bridge.clone(),
                generation.to_string(),
                self.uploads.clone(),
                self.agents.clone(),
            )
        });
        *slot = Some(Binding {
            generation,
            bridge,
            worker,
            _resolver: resolver,
            _commands: commands,
        });
        self.active.store(true, Ordering::Release);
        Ok(())
    }
    fn retire(&self, expected: Option<u64>) -> Option<Retired> {
        let mut slot = self.binding.lock().expect("uploads poisoned");
        if expected.is_some_and(|expected| slot.as_ref().map(|b| b.generation) != Some(expected)) {
            return None;
        }
        let binding = slot.take()?;
        self.active.store(false, Ordering::Release);
        self.uploads.close_generation(binding.generation);
        if let Some(worker) = &binding.worker {
            worker.close();
        }
        Some(Retired {
            generation: binding.generation,
            bridge: binding.bridge,
        })
    }
    pub(super) fn disconnect(&self) {
        if let Some(retired) = self.retire(None)
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(retired.notify());
        }
    }
    fn ready(&self) -> Result<(), HostUploadError> {
        if self.active.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err(RemoteError::new(
                "gateway/service-unavailable",
                "fileUploads is unavailable",
                Default::default(),
            )
            .into())
        }
    }
}
#[async_trait]
impl FileUploadIntake for Owner {
    async fn upload_stream(
        &self,
        request: UploadStreamRequest,
    ) -> Result<FileUploadValue, HostUploadError> {
        self.ready()?;
        self.uploads.upload_stream(request).await
    }
    async fn upload_image_stream(
        &self,
        request: UploadImageStreamRequest,
    ) -> Result<ImageUploadValue, HostUploadError> {
        self.ready()?;
        self.uploads.upload_image_stream(request).await
    }
}
struct Cold(Weak<BrowserBackend>);
#[async_trait]
impl AgentResolver for Cold {
    async fn resolve(&self, id: SessionId) -> Result<Arc<dyn AgentFacade>, HostUploadError> {
        use dsh_api_session_controller::units::u002::agent::AgentHostFacade;
        let backend = self.0.upgrade().ok_or_else(|| {
            RemoteError::new(
                "gateway/service-unavailable",
                "backend disposed",
                Default::default(),
            )
        })?;
        let resolved = backend
            .session_agents
            .resolve_agent(id.as_str())
            .await
            .map_err(|e| {
                RemoteError::new(
                    e.code,
                    e.message,
                    dsh_client_file_upload::units::u167a::error::detail_object(e.details),
                )
            })?;
        let target = backend.file_uploads.agents.get(&id);
        let current = AgentHostFacade::live_agent(&backend.agent_host, id.as_str());
        if let Some(target) = target
            && current.is_some_and(|live| Arc::ptr_eq(&live, &resolved))
        {
            backend.forward_live_session_events(id.as_str());
            return Ok(target);
        }
        Err(not_found(&id).into())
    }
}
fn not_found(id: &SessionId) -> RemoteError {
    RemoteError::new(
        "session/not-found",
        "file upload target is no longer live",
        dsh_client_file_upload::units::u167a::error::detail_object(
            json!({"sessionId":id.as_str()}),
        ),
    )
}
pub(super) fn observe(uploads: &FileUploads, object_id: u64, event: &EventEnvelope) {
    if event.kind == "user/message"
        && event.data.pointer("/source/kind").and_then(Value::as_str) == Some("user")
    {
        uploads.observe_user_message_source(
            &SessionKey(format!("live-session:{object_id}")),
            event.data.pointer("/source/rpcId").and_then(Value::as_str),
        );
    }
}
pub(super) fn dispose(uploads: &FileUploads, object_id: u64) {
    uploads.dispose_session(&SessionKey(format!("live-session:{object_id}")));
}

/// Whether the live session holds uploads its draft has not sent.
pub(super) fn has_unsent(uploads: &FileUploads, object_id: u64) -> bool {
    uploads.has_unsent(&SessionKey(format!("live-session:{object_id}")))
}

#[derive(Debug)]
enum UploadCodec {
    Request,
    Result,
}
impl StrictCodec for UploadCodec {
    fn parse(&self, value: Value) -> Result<Value, String> {
        match self {
            Self::Request => {
                let data = value
                    .get("data")
                    .and_then(Value::as_str)
                    .ok_or("file data must be a string")?;
                let mut request = json!({"data":data});
                if let Some(name) = value.get("name") {
                    request["name"] = Value::String(
                        name.as_str()
                            .ok_or("file name must be a string")?
                            .to_owned(),
                    );
                }
                Ok(request)
            }
            Self::Result => serde_json::from_value::<FileUploadValue>(value)
                .and_then(serde_json::to_value)
                .map_err(|e| e.to_string()),
        }
    }
    fn encode(&self, value: Value) -> Result<Value, String> {
        self.parse(value)
    }
    fn type_symbol(&self) -> &str {
        match self {
            Self::Request => "@deepseek-ai/dsh-client-file-upload/types#EncodedFileUploadRequest",
            Self::Result => "@deepseek-ai/dsh-client-file-upload/types#FileUploadValue",
        }
    }
}

/// Native Agent Arcs cannot travel in a JSON argument vector. Resolve the
/// lookup identity to a live object witness here, then check it again at the
/// handler boundary. A cold lookup is completed by the registered resolver
/// there (where cancellation and typed Session errors are available).
struct AgentLookup(UploadLiveAgents);
impl std::fmt::Debug for AgentLookup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UploadAgentLookup")
    }
}
#[async_trait]
impl LookupProvider for AgentLookup {
    fn key(&self) -> &str {
        "agent"
    }
    fn wire(&self) -> &str {
        "agentId"
    }
    fn wire_type_symbol(&self) -> Option<&str> {
        Some("@deepseek-ai/dsh-session/types#SessionId")
    }
    async fn resolve(&self, identity: Value) -> Result<Option<Value>, RemoteFailure> {
        let Some(id) = identity.as_str() else {
            return Ok(None);
        };
        let witness = self.0.get(&SessionId::new(id)).map(|a| a.session_key().0);
        Ok(Some(json!({"id":id,"session":witness})))
    }
}
fn remote(error: HostUploadError) -> RemoteFailure {
    match error {
        HostUploadError::Remote(e) => RemoteFailure::with_details(e.code, e.message, e.details),
        HostUploadError::Exception(_) => internal("file upload failed"),
    }
}
pub(super) fn register(dispatcher: &mut TypertGatewayDispatcher, owner: &Owner) {
    if owner.active.load(Ordering::Acquire) {
        register_on(
            dispatcher,
            owner.uploads.clone(),
            owner.agents.clone(),
            owner.active.clone(),
        );
    }
}
fn register_on(
    dispatcher: &mut TypertGatewayDispatcher,
    uploads: Arc<FileUploads>,
    agents: UploadLiveAgents,
    active: Arc<AtomicBool>,
) {
    dispatcher
        .providers
        .register_lookup(Arc::new(AgentLookup(agents)));
    let mut descriptor = descriptor("fileUploads", "upload", vec![], false);
    descriptor.service = "fileUploads".into();
    descriptor.scope = Some(ScopeDescriptor {
        context: "agent".into(),
        wire: "agentId".into(),
    });
    descriptor.parameters = vec![
        InvocationParameterDescriptor {
            name: "agent".into(),
            wire: "agentId".into(),
            source: InvocationParameterSource::Lookup,
            lookup: Some("agent".into()),
            codec: TypertCodec::Strict(Arc::new(SessionIdWireCodec)),
            accepts_undefined: false,
        },
        InvocationParameterDescriptor {
            name: "request".into(),
            wire: "request".into(),
            source: InvocationParameterSource::Json,
            lookup: None,
            codec: TypertCodec::Strict(Arc::new(UploadCodec::Request)),
            accepts_undefined: false,
        },
    ];
    descriptor.cancellation = true;
    descriptor.result = TypertCodec::Strict(Arc::new(UploadCodec::Result));
    let function: UnitHandlerFn = Arc::new(move |args, invocation| {
        let uploads = uploads.clone();
        let active = active.clone();
        Box::pin(async move {
            if !active.load(Ordering::Acquire) {
                return Err(failure(
                    "gateway/service-unavailable",
                    "fileUploads is not active",
                ));
            }
            let target = args
                .first()
                .ok_or_else(|| bad_request("missing upload target"))?;
            let id = SessionId::new(
                target["id"]
                    .as_str()
                    .ok_or_else(|| bad_request("missing agentId"))?,
            );
            let request = decode(&args, 1, "fileUploads/upload request")?;
            let cancelled = || invocation.signal.is_cancelled();
            let save = uploads.upload_to(&id, target["session"].as_str(), request, &cancelled);
            tokio::select! {
                biased;
                _ = invocation.signal.wait() => Err(failure("gateway/cancelled", "upload cancelled")),
                result = save => {
                    let value = result.map_err(remote)?;
                    if cancelled() {
                        uploads.revoke_receipt(&value.receipt_id);
                        return Err(failure("gateway/cancelled", "upload cancelled"));
                    }
                    encode(value)
                }
            }
        })
    });
    // Readers run against validated wire identities *before* lookup. Non-owners
    // require an explicit policy grant for exactly this session.
    dispatcher.register(RegisteredRemoteMethod {
        descriptor,
        resources: vec![(
            "session".into(),
            Arc::new(|args| match args.first() {
                Some(ResourceArgument::Value(id)) if id.is_string() => {
                    Ok(ResourceValue::Value(id.clone()))
                }
                _ => Err("missing session resource".into()),
            }),
        )],
        handler: Arc::new(UnaryHandler { function }),
    });
}

#[cfg(test)]
#[tokio::test]
async fn dormant_factory_does_not_advertise_a_backend() {
    let mut runtime = dsh_cordis::Runtime::new();
    let plugin = Factory(Default::default()).create(Value::Null).unwrap();
    runtime.mount(plugin.as_ref()).await.unwrap();
    assert!(runtime.get::<Seat>(SEAT).is_some());
    assert!(!runtime.service_names().iter().any(|s| s == "fileUploads"));
    let services = runtime.weak_services();
    runtime.shutdown().await;
    assert!(services.get::<Seat>(SEAT).is_none());
}

#[cfg(test)]
mod tests;
