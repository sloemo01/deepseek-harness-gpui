//! Account-bound adapter and RPC facade (index.js:324–325, subscription-rpc.js:431–448).
#[path = "image_http.rs"]
mod image_http;
#[path = "web_http.rs"]
mod web_http;
use crate::{
    accounts::{Access, Accounts},
    catalog::{Catalog, Model, ULTRA},
    diagnostics::{Area, Evidence},
    locale::text,
    request,
    transport::{Call, error},
};
pub use web_http::WebFailure;
use dsh_credentials_credentials::units::u007a::CredentialProvider;
use dsh_llm_llm::units::{
    u085b::types::*,
    u085c::{
        error::LlmError,
        runtime::{BoxFutureSend, LlmAdapter, LlmStream, PreparedAdapterCall},
    },
};
use futures::StreamExt;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio_util::sync::CancellationToken;

pub const PROVIDER: &str = "openai-codex";
pub const USER_AGENT: &str = "dsh-codex-subscription/3.3.0";
pub const METHODS: &[&str] = &[
    "diagnostics",
    "status",
    "login/start",
    "login/status",
    "login/submit",
    "login/cancel",
    "logout",
    "account/select",
    "account/remove",
    "usage",
    "usage/accounts",
    "usage/history",
    "usage/profile",
    "storage/status",
    "storage/clear-forecast",
    "reset-credit/inspect",
    "reset-credit/prepare",
    "reset-credit/consume",
    "preferences/models",
    "predictions/models",
    "predictions/generate",
    "voice/catalog",
    "voice/preview",
    "runtime/status",
    "runtime/install",
    "runtime/cancel",
    "runtime/remove",
];

#[derive(Clone)]
pub struct Subscription {
    images: Option<dsh_llm_llm_pi_ai::units::u084b::context::PiImageRequestContext>,
    pub(crate) evidence: Evidence,
    failover: Arc<crate::failover::Failover>,
    wake: tokio::sync::watch::Sender<()>,
    quota: Arc<crate::quota::Quota>,
    pub(crate) accounts: Accounts,
    catalog: Arc<Catalog>,
    /// The models of the latest catalog.
    known: Arc<std::sync::RwLock<HashMap<String, Model>>>,
    pub(crate) held: crate::remote::Held,
    pub(crate) client: reqwest::Client,
    /// Model requests take their own proxy when `DSH_CODEX_SSE_PROXY` names one.
    /// A bad one fails those requests only.
    model_proxy: Option<Result<reqwest::Client, LlmError>>,
    pub(crate) connectors: Arc<crate::connectors::Connectors>,
    settings: Arc<dyn Fn(Option<&str>) -> Value + Send + Sync>,
    language: Arc<dyn Fn() -> String + Send + Sync>,
    /// Tells pickers to read the models again.
    updated: Arc<std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>>,
    /// The models open chats use, then the default one.
    pinned: Arc<std::sync::OnceLock<Pins>>,
    refreshing: Arc<AtomicBool>,
    reasoning: Arc<crate::reasoning::Reasoning>,
    predictions: Arc<crate::predictions::Predictions>,
    samples: Arc<crate::voice::Samples>,
    pub(crate) subtasks: Arc<crate::subtasks::Subtasks>,
    /// `CODEX_HOME` of subtasks, apart from the user's own Codex.
    pub(crate) native_home: std::path::PathBuf,
    sockets: Arc<crate::sockets::Sockets>,
    /// The speed each chat's last request really had.
    speeds: Arc<Mutex<HashMap<String, String>>>,
}
type Pins = Box<dyn Fn() -> (Vec<String>, Option<String>) + Send + Sync>;
/// The models other pickers list. A hidden model stays while a chat or the
/// default uses it, and the list never becomes empty (hidden-model-directory.js:21-31).
fn visible(models: Vec<Model>, hidden: &Value, pins: (Vec<String>, Option<String>)) -> Vec<Model> {
    let hidden: Vec<&str> = hidden.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let (used, default) = pins;
    let keeps = |m: &Model| {
        !hidden.contains(&m.id.as_str()) || used.contains(&m.id) || default.as_ref() == Some(&m.id)
    };
    if models.iter().any(keeps) {
        return models.into_iter().filter(keeps).collect();
    }
    models.into_iter().take(1).collect()
}
/// Whether DSH asks here if a pending tool call may run. It sends a fixed
/// system prompt (pi-ai-runtime.js:102,119-121).
fn is_review(options: &GenerateOptions) -> bool {
    const POLICY: &str = "REVIEW_POLICY\nYou are the final authorization reviewer";
    if let Some(system) = &options.system {
        return system.starts_with(POLICY);
    }
    options.messages.first().is_some_and(|message| {
        message.role() == "system"
            && message.content().first().and_then(ContentBlock::text).is_some_and(|text| text.starts_with(POLICY))
    })
}
const REVIEW_RETRIES: u32 = 2;
fn through(proxy: &str) -> Result<reqwest::Client, LlmError> {
    let refused =
        || LlmError::new("Invalid DSH_CODEX_SSE_PROXY. Use an HTTP or HTTPS CONNECT proxy.", "INVALID_CONFIG");
    let proxy = if proxy.contains("://") { proxy.to_owned() } else { format!("http://{proxy}") };
    let url = url::Url::parse(&proxy)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
        .ok_or_else(refused)?;
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(30))
        .proxy(reqwest::Proxy::all(url).map_err(|_| refused())?)
        .build()
        .map_err(|_| refused())
}
/// Let Codex's own reviewer answer. DSH's prompt and answer format stay
/// (pi-ai-runtime.js:264-280).
fn route_review(body: &mut Value, (id, effort): (String, Option<String>)) {
    body["model"] = json!(id);
    if let Some(fields) = body.as_object_mut() {
        for field in ["temperature", "service_tier", "text"] {
            fields.remove(field);
        }
    }
    if let Some(effort) = effort {
        body["reasoning"]["effort"] = json!(effort);
    }
}
/// model-catalog.js:174, in seconds; the first attempt is immediate.
const REFRESH: [u64; 7] = [0, 5, 15, 30, 60, 120, 300];
impl Subscription {
    pub fn on_models_updated(&self, notify: impl Fn() + Send + Sync + 'static) {
        let _ = self.updated.set(Box::new(notify));
    }
    /// Names the models open chats use and the default one.
    pub fn on_pinned(&self, pins: impl Fn() -> (Vec<String>, Option<String>) + Send + Sync + 'static) {
        let _ = self.pinned.set(Box::new(pins));
    }
    pub fn models_updated(&self) {
        if let Some(notify) = self.updated.get() {
            notify();
        }
    }
    /// Refresh models restored from disk once in the background
    /// (index.js:540, model-catalog.js:271-278).
    fn freshen(&self) {
        if self.refreshing.swap(true, Ordering::SeqCst) {
            return;
        }
        let this = self.clone();
        tokio::spawn(async move {
            if let Ok(access) = this.accounts.active().await
                && this.catalog.restored(&access).await
            {
                let before = this.load(false).await.ok();
                for delay in REFRESH {
                    tokio::time::sleep(Duration::from_secs(delay)).await;
                    if !matches!(this.accounts.selected_id().await, Ok(Some(id)) if id == access.id)
                    {
                        break;
                    }
                    if let Ok((_, after)) = this.load(true).await {
                        let rows = |models: &[Model]| serde_json::to_value(models).ok();
                        if before.is_none_or(|(_, before)| rows(&before) != rows(&after)) {
                            this.models_updated();
                        }
                        break;
                    }
                }
            }
            this.refreshing.store(false, Ordering::SeqCst);
        });
    }
    /// The speed this chat's last request really had (session-preferences.js:112-117).
    pub fn speed_of(&self, session: &str) -> Option<String> {
        self.speeds.lock().expect("speeds poisoned").get(session).cloned()
    }
    /// Reads a chat's replaced-history count and, when asked, its messages.
    pub fn on_history(
        &self,
        read: impl Fn(&str, bool) -> Option<(u64, Option<Vec<Value>>)> + Send + Sync + 'static,
    ) {
        self.reasoning.on_history(read);
    }
    pub fn with_images(
        mut self,
        mut images: dsh_llm_llm_pi_ai::units::u084b::context::PiImageRequestContext,
    ) -> Self {
        // index.js:108-110,311-315: 20 images share 20 MiB of base64, so each
        // gets an even part of it.
        images.max_request_image_bytes = Some(20 * 1024 * 1024);
        images.max_request_images = Some(images.max_request_images.unwrap_or(20).min(20));
        images.request_image_policy =
            Some(dsh_llm_llm_pi_ai::units::u084b::context::PiImageRequestBudget {
                max_pixels: 2048 * 2048,
                max_width: Some(2000),
                max_height: Some(2000),
                max_image_bytes: 1024 * 1024 / 4 * 3,
            });
        self.images = Some(images);
        self
    }
    pub fn tool_message(&self, key: &str) -> String {
        text(&(self.language)(), key).to_owned()
    }
    pub fn tool_settings(&self) -> Value {
        (self.settings)(None)
    }
    /// Whether an account is selected; makes no request.
    pub async fn signed_in(&self) -> bool {
        matches!(self.accounts.selected_id().await, Ok(Some(_)))
    }
    /// The model that answers a web request: the chat's own model when the
    /// subscription serves it, else the newest Luna (index.js:342–346).
    pub async fn web_model(&self, provider: Option<&str>, model: Option<&str>) -> String {
        if let (Some(PROVIDER), Some(model)) = (provider, model) {
            return model.to_owned();
        }
        let models = self.load(false).await.map(|(_, models)| models);
        crate::catalog::latest_luna(&models.unwrap_or_default())
            .unwrap_or("gpt-5.6-luna")
            .to_owned()
    }
    pub fn new(
        provider: Arc<dyn CredentialProvider>,
        root: &Path,
        settings: impl Fn(Option<&str>) -> Value + Send + Sync + 'static,
        language: impl Fn() -> String + Send + Sync + 'static,
    ) -> Result<Self, LlmError> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| error(&language(), "runtimeFailed", "TRANSPORT"))?;
        let model_proxy = match std::env::var("DSH_CODEX_SSE_PROXY") {
            Ok(proxy) if !proxy.trim().is_empty() => Some(through(proxy.trim())),
            _ => None,
        };
        Ok(Self {
            model_proxy,
            images: None,
            evidence: Default::default(),
            failover: Default::default(),
            known: Default::default(),
            held: Default::default(),
            connectors: Default::default(),
            wake: tokio::sync::watch::channel(()).0,
            updated: Default::default(),
            pinned: Default::default(),
            refreshing: Default::default(),
            speeds: Default::default(),
            reasoning: Default::default(),
            predictions: Default::default(),
            samples: Default::default(),
            subtasks: Default::default(),
            native_home: root.join("codex-subscription/native-subagent"),
            sockets: Default::default(),
            quota: Arc::new(crate::quota::Quota::at(root)),
            accounts: Accounts::new(provider),
            catalog: Arc::new(Catalog::with_cache_dir(
                root.join("codex-subscription/model-catalog"),
            )),
            client,
            settings: Arc::new(settings),
            language: Arc::new(language),
        })
    }
    /// The effort a request to `model` uses when `effort`, or the saved default
    /// without one, is Ultra (ultra-execution.js:72–76).
    pub fn ultra_effort(&self, model: &str, effort: Option<&str>) -> Option<String> {
        let prefs;
        let level = match effort {
            Some(level) => level,
            None => {
                prefs = (self.settings)(None);
                prefs["defaultReasoningEffort"].as_str()?
            }
        };
        if level != ULTRA {
            return None;
        }
        self.known_model(model)?.ultra_effective_effort
    }
    /// What `model` is told while a chat uses it with the persistent `effort`.
    pub fn persistent(&self, model: &str, effort: Option<&str>) -> Option<crate::catalog::Persistent> {
        if effort != Some(crate::catalog::PERSISTENT) {
            return None;
        }
        self.known_model(model)?.persistent
    }
    pub(crate) fn known_model(&self, id: &str) -> Option<Model> {
        self.known.read().expect("known models").get(id).cloned()
    }
    pub(crate) fn settings_of(&self, session: Option<&str>) -> Value {
        let mut settings = (self.settings)(session);
        self.held.apply(session, &mut settings);
        settings
    }
    pub(crate) async fn load(&self, force: bool) -> Result<(Access, Vec<Model>), LlmError> {
        let lang = (self.language)();
        let access = self
            .accounts
            .active()
            .await
            .map_err(|e| error(&lang, e.key(), "AUTH"))?;
        let attempt = self.evidence.start(Area::Catalog);
        let result = self.catalog.models(&self.client, &access, force).await;
        match &result {
            Ok(_) => attempt.finish(true),
            Err(e) => attempt.fail(e.key(), None),
        }
        let mut models = result.map_err(|e| error(&lang, e.key(), "CODEX_CATALOG"))?;
        if self
            .accounts
            .selected_id()
            .await
            .map_err(|e| error(&lang, e.key(), "AUTH"))?
            .as_ref()
            != Some(&access.id)
        {
            return Err(error(&lang, "failed_account_mismatch", "AUTH"));
        }
        self.dress(&mut models);
        Ok((access, models))
    }
    /// Apply the user's settings and language to catalog models.
    fn dress(&self, models: &mut [Model]) {
        let lang = (self.language)();
        let prefs = (self.settings)(None);
        for model in models.iter_mut() {
            if let Some(level) = prefs["defaultReasoningEffort"]
                .as_str()
                .filter(|level| model.efforts.iter().any(|id| id == level))
            {
                model.default_effort = Some(level.into());
            }
            model.localize(&lang);
        }
        *self.known.write().expect("known models") =
            models.iter().map(|model| (model.id.clone(), model.clone())).collect();
    }
    /// The models to show in Settings and how current they are. A failed refresh
    /// keeps the models already known (plugin-preferences-service.js:133).
    async fn listing(&self, cached: bool) -> (Vec<Model>, Value) {
        let state = |source: &str, refresh: &str, timeout: bool| {
            json!({"source":source,"refresh":refresh,"timeout":timeout})
        };
        let Ok(access) = self.accounts.active().await else {
            // Only a missing account is a quiet state; an expired one is a failure.
            let refresh = if self.signed_in().await { "failed" } else { "idle" };
            return (Vec::new(), state("unavailable", refresh, false));
        };
        let known = if cached { self.catalog.known(&access).await } else { None };
        let failed = match known {
            Some(_) => None,
            None => self.load(!cached).await.err(),
        };
        let Some((mut models, online)) = self.catalog.known(&access).await else {
            let timeout = failed.is_some_and(|e| self.timed_out(&e));
            return (Vec::new(), state("unavailable", "failed", timeout));
        };
        self.dress(&mut models);
        let refresh = match &failed {
            Some(_) => "failed",
            None if online => "ok",
            None => "idle",
        };
        let timeout = failed.is_some_and(|e| self.timed_out(&e));
        (models, state(if online { "online" } else { "cached" }, refresh, timeout))
    }
    fn timed_out(&self, error: &LlmError) -> bool {
        error.message() == text(&(self.language)(), "catalogTimeout")
    }
    async fn bind(
        &self,
        id: &str,
        signal: Option<CancellationToken>,
    ) -> Result<(Access, Model), LlmError> {
        let signal = signal.unwrap_or_default();
        let (access, models) = tokio::select! {
            biased;
            _=signal.cancelled()=>return Err(error(&(self.language)(),"runtimeFailed","ABORTED")),
            result=self.load(false)=>result?,
        };
        let mut model = models
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| error(&(self.language)(), "catalogFailed", "MODEL_NOT_FOUND"))?;
        model.apply_budget(&(self.settings)(None));
        Ok((access, model))
    }
    fn dispatch(&self, opts: GenerateOptions, bound: Option<(String, Model)>) -> LlmStream {
        if !is_review(&opts) {
            return self.send(opts, bound, false);
        }
        // pi-ai-runtime.js:284-311. A review that cannot be read blocks the tool
        // call, so a dropped connection is tried again. Nothing of a failed
        // attempt may reach the reader.
        let this = self.clone();
        Box::pin(async_stream::stream! {
            for attempt in 0.. {
                let mut items: Vec<_> = this.send(opts.clone(), bound.clone(), true).collect().await;
                let dropped = matches!(items.last(), Some(Err(e)) if matches!(e.code(), "TRANSPORT" | "STREAM_CLOSED"));
                if dropped && attempt < REVIEW_RETRIES {
                    continue;
                }
                for item in items.drain(..) {
                    yield item;
                }
                break;
            }
        })
    }
    fn send(&self, mut opts: GenerateOptions, bound: Option<(String, Model)>, review: bool) -> LlmStream {
        let this = self.clone();
        Box::pin(async_stream::try_stream! {
            let lang=(this.language)();
            let signal=opts.signal.clone().unwrap_or_default();
            let (access,model)=if let Some((id,model))=bound {
                let current=tokio::select!{
                    biased;
                    _=signal.cancelled()=>Err(error(&lang,"runtimeFailed","ABORTED")),
                    result=this.accounts.active()=>result.map_err(|e|error(&lang,e.key(),"AUTH")),
                }?;
                if current.id!=id || opts.model!=model.id { Err(error(&lang,"failed_account_mismatch","AUTH"))?; }
                (current,model)
            }else{this.bind(&opts.model,opts.signal.clone()).await?};
            if opts.reasoning_effort.is_none(){opts.reasoning_effort=model.default_effort.clone();}
            if let Some(level)=&opts.reasoning_effort {
                let effort=model.own_effort(level).ok_or_else(||error(&lang,"catalogFailed","INVALID_REASONING_EFFORT"))?;
                opts.reasoning_effort=Some(effort.into());
            }
            // pi-ai-runtime.js:169–187. No extra instructions or unrecorded messages.
            let current=this.settings_of(opts.session_id.as_deref());
            let mut prefs=crate::preferences::resolve(&current,&model);
            if let Some(id)=&opts.session_id {
                this.speeds.lock().expect("speeds poisoned").insert(id.clone(),prefs.speed.clone());
            }
            // Titles and compaction are the host's requests (pi-ai-runtime.js:442).
            if opts.purpose.is_some()||review {prefs.instructions.clear();}
            if !model.input.contains(&ModelModality::Image) && opts.messages.iter().any(request::has_image) {
                Err(LlmError::new(format!("model \"{}\" does not support image input",model.id),"UNSUPPORTED_CONTENT"))?;
            }
            let now=||chrono::Utc::now().timestamp_millis();
            let cloud=current["compactionMode"]=="cloud";
            let mut compaction=None;
            if cloud {
                let window=model.resolved().context.map(|c|c.context_window as u64);
                let limit=crate::compaction::threshold(window,opts.max_tokens.unwrap_or_default() as u64)
                    .ok_or_else(||LlmError::new("Codex context budget is too small for the requested output reservation and compaction headroom","INVALID_REQUEST"))?;
                let (request,items)=crate::compaction::Request::begin(&mut opts,&access.account_id,now());
                this.evidence.compaction(|c|{c.requests+=1; c.reused+=u64::from(!items.is_empty());});
                compaction=Some((request,items,limit));
            }
            let mut body=match this.images {
                Some(images) if opts.messages.iter().any(request::has_image)=> request::body_with_images(&opts,&prefs,images).await?,
                _=>request::body(&opts,&prefs).map_err(|e|error(&lang,e.key(),"CODEX_REQUEST"))?,
            };
            // subscription-reasoning.js:31-39. The host's own requests and an
            // endless retry go out as they are.
            if let Some((_,items,limit))=&mut compaction {
                crate::compaction::prepare(&mut body,std::mem::take(items),*limit);
            }
            if review&&current["reviewModel"]=="official"
                &&let Some(reviewer)=this.catalog.reviewer(&access,&model.id).await {
                route_review(&mut body,reviewer);
            }
            let keeps=!review&&!cloud&&current["reasoningCache"]=="on"&&current["retryPolicy"]!="unlimited"
                &&model.supports_reasoning_effort_updates;
            if !keeps && !review && let Some(id)=&opts.session_id {this.reasoning.forget(id);}
            let mut pinned=(keeps&&opts.purpose.is_none())
                .then(||this.reasoning.begin(&opts,&access.account_id)).flatten();
            let body=match &mut pinned {
                Some(pinned)=>pinned.prepare(body).ok_or_else(||LlmError::new("Reasoning effort changed while retrying the same input. Keep the original effort for this retry, or send a new message.","UNSUPPORTED_OPTION"))?,
                None=>body,
            };
            let turn=opts.session_id.clone().map(|id|(id,access.id.clone()));
            if let Some((session,account))=&turn {this.failover.began(session,account);}
            let socket=opts.session_id.as_deref()
                .filter(|_|this.model_proxy.is_none()&&!cloud&&!review&&opts.purpose.is_none()&&current["connectionMode"]=="websocket")
                .and_then(|id|this.sockets.lease(id,&access.account_id));
            let mut attempt=Some(this.evidence.start(Area::Model));
            if let Some(a)=&mut attempt {
                let route=if this.model_proxy.is_some(){"model-proxy"}else{"host"};
                a.model(&model.id,route,if socket.is_some(){"websocket"}else{"sse"});
            }
            let mut stream=Call{socket,client:this.model_proxy.unwrap_or(Ok(this.client))?,access,body,session:opts.session_id,signal,lang,idle_minutes:current["streamIdleTimeoutMinutes"].as_u64().unwrap_or(10)}.stream();
            while let Some(item)=stream.next().await {
                if let Err(e)=&item {
                    if let Some((session,_))=&turn {
                        this.failover.failed(session,e.cause.as_deref());
                    }
                    if let Some(a)=attempt.take(){
                        if e.code()=="ABORTED"{a.cancel();}else{a.fail(e.code(),e.failure.status);}
                    }
                }
                let mut item=item?;
                if let Some(a)=&mut attempt {a.delivered();}
                if let Some((compaction,..))=&mut compaction
                    &&let Some(saved)=compaction.observe(&mut item,now()) {
                    this.evidence.compaction(|c|{c.received+=1; c.saved+=u64::from(saved);});
                }
                if let Some(pinned)=&mut pinned {pinned.observe(&mut item);}
                yield item;
            }
            if let Some((session,account))=&turn {this.failover.succeeded(session,account);}
            if let Some(a)=attempt{a.finish(true);}
        })
    }
    /// Attach subscription metadata only to its own provider group, never to a
    /// similarly named model from a user-configured endpoint.
    pub async fn enrich(&self, catalog: &mut Value) {
        let Some(group) = catalog
            .get_mut("groups")
            .and_then(Value::as_array_mut)
            .and_then(|groups| groups.iter_mut().find(|g| g["id"] == PROVIDER))
        else {
            return;
        };
        let Some(rows) = group.get_mut("models").and_then(Value::as_array_mut) else {
            return;
        };
        let Ok((_, models)) = self.load(false).await else {
            return;
        };
        for row in rows {
            if let Some(m) = models.iter().find(|m| row["id"] == m.id) {
                row["codex"] = json!({"supportsFast":m.supports_fast,"supportsUltrafast":m.supports_ultrafast,"supportVerbosity":m.support_verbosity,"serviceTiers":m.service_tiers});
            }
        }
    }
    /// Whether a signed-in account has this id.
    pub async fn has_account(&self, id: &str) -> bool {
        self.accounts.slot_ids().await.is_ok_and(|ids| ids.iter().any(|known| known == id))
    }
    pub fn wake_retries(&self) {
        self.wake.send_replace(());
    }
    /// Try another signed-in account for a failed request, before any wait for
    /// this one to reset. A switch drops what was cached for the old account and
    /// gives the new one's catalog a head start.
    pub async fn fail_over(&self, failed: &crate::failover::Failed) -> crate::failover::Decision {
        use crate::failover::Decision;
        if self.tool_settings()["accountFailover"] != true {
            return Decision::Pass;
        }
        let before = self.accounts.selected_id().await.ok().flatten();
        let decision = self
            .failover
            .recover(
                failed,
                &self.accounts,
                chrono::Utc::now().timestamp_millis(),
            )
            .await;
        if matches!(decision, Decision::Retry { .. })
            && self.accounts.selected_id().await.ok().flatten() != before
        {
            self.quota.invalidate_usage().await;
            self.wake_retries();
            let _ = tokio::time::timeout(Duration::from_secs(15), self.load(true)).await;
        }
        decision
    }
    // quota-retry.js:169–257. Return the countdown and an unspawned wait so the
    // host can record the schedule before parking and drop it on cancellation.
    pub async fn quota_wait(&self) -> Option<(u64, BoxFutureSend<bool>)> {
        let mut wake = self.wake.subscribe();
        let prefs = self.tool_settings();
        if prefs["autoQuotaRetry"] != true {
            return None;
        }
        let owner = self.accounts.selected_id().await.ok()??;
        let value = self
            .quota
            .rpc(
                &self.accounts,
                &self.client,
                "usage",
                &json!({"force":true}),
                &(self.language)(),
                prefs,
            )
            .await
            .ok()?;
        let usage = serde_json::from_value::<crate::quota::Usage>(value).ok()?;
        let delay = usage.reset_wait(chrono::Utc::now().timestamp())?;
        if self.accounts.selected_id().await.ok()?? != owner
            || self.tool_settings()["autoQuotaRetry"] != true
        {
            return None;
        }
        let host = self.clone();
        Some((
            delay,
            Box::pin(async move {
                let timer = tokio::time::sleep(Duration::from_millis(delay));
                tokio::pin!(timer);
                loop {
                    let elapsed = tokio::select! {_= &mut timer=>true,changed=wake.changed()=>{if changed.is_err(){return false;}false}};
                    if host.tool_settings()["autoQuotaRetry"] != true {
                        return false;
                    }
                    let Ok(Some(active)) = host.accounts.selected_id().await else {
                        return false;
                    };
                    if active != owner {
                        return host
                            .load(true)
                            .await
                            .is_ok_and(|(a, models)| a.id == active && !models.is_empty());
                    }
                    if elapsed {
                        host.quota.invalidate_usage().await;
                        return true;
                    }
                }
            }),
        ))
    }
    /// The support report. A part that does not answer in time is named in it
    /// instead of holding it up (diagnostic-checks.js).
    async fn report(&self) -> Value {
        const WAIT: Duration = Duration::from_millis(1500);
        let account = async {
            let id = self.accounts.selected_id().await.map_err(|_| "inspection-failed")?;
            Ok((id.is_some(), self.accounts.login_phase().await))
        };
        let account = tokio::time::timeout(WAIT, account).await.unwrap_or(Err("inspection-timeout"));
        let (signed_in, login) = match account {
            Ok((signed_in, login)) => (Ok(signed_in), login),
            Err(reason) => (Err(reason), None),
        };
        let catalog = tokio::time::timeout(WAIT, async {
            let access = self.accounts.active().await.ok()?;
            Some(self.catalog.known(&access).await?.1)
        });
        let source = match catalog.await.ok().flatten() {
            Some(true) => "online",
            Some(false) => "cached",
            None => "unavailable",
        };
        let facts = crate::diagnostics::Facts {
            signed_in,
            login,
            catalog: Some(json!({"source":source})),
            websocket: json!(self.sockets.counts()),
        };
        self.evidence.report(facts, &self.tool_settings())
    }
    /// Suggested next messages, and the models that can write them
    /// (subscription-rpc.js:366-372).
    async fn predict(&self, method: &str, payload: &Value) -> Result<Value, &'static str> {
        use crate::predictions::{Input, Refusal};
        let on = || self.tool_settings()["composerPredictions"] == "on";
        let read = method == "predictions/generate";
        if read && !on() {
            return Ok(json!({"prediction":null,"reason":"disabled"}));
        }
        let input = if read { Some(Input::read(payload).map_err(|_| "INVALID_ARGUMENT")?) } else { None };
        let Ok(access) = self.accounts.active().await else {
            return Ok(if read { json!({"prediction":null,"reason":"authentication"}) } else { json!([]) });
        };
        let (models, _) = self.catalog.known(&access).await.unwrap_or_default();
        let result = match input {
            None => {
                let models = models.into_iter().map(|model| (model.id, model.name)).collect();
                self.predictions.names(&self.client, &access, models).await.map(|names| json!(names))
            }
            Some(input) if !models.iter().any(|model| model.id == input.model) => {
                return Ok(json!({"prediction":null,"reason":"unavailable"}));
            }
            Some(input) => {
                let found = self.predictions.generate(&self.client, &access, &input, on).await;
                found.map(|prediction| json!({"prediction":prediction}))
            }
        };
        result.map_err(|refusal| match refusal {
            Refusal::Invalid => "INVALID_ARGUMENT",
            Refusal::Failed => "TRANSPORT",
            Refusal::Stale => "ABORTED",
        })
    }
    /// The voices a call can have, and how one sounds.
    async fn sample(&self, method: &str, payload: &Value) -> Result<Value, crate::voice::Missing> {
        let access = self.accounts.active().await.map_err(|_| crate::voice::Missing::Auth)?;
        let language = payload["language"].as_str().unwrap_or("auto");
        if method == "voice/catalog" {
            return Ok(json!({"voices":self.samples.available(&self.client, &access, language).await?}));
        }
        let voice = payload["voice"].as_str().unwrap_or("");
        self.samples.preview(&self.client, &access, voice, language).await
    }
    /// Whether someone who says this in a voice call wants to end it. A
    /// request that fails leaves the call open.
    pub async fn hangs_up(&self, text: &str) -> bool {
        let Ok(access) = self.accounts.active().await else { return false };
        let (models, _) = self.catalog.known(&access).await.unwrap_or_default();
        let mini = || models.iter().any(|model| model.id == "gpt-5.4-mini").then_some("gpt-5.4-mini");
        let model = crate::catalog::latest_luna(&models).or_else(mini).unwrap_or("gpt-5.6-luna");
        crate::voice::hangs_up(&self.client, &access, model, text).await.unwrap_or(false)
    }
    pub async fn rpc(&self, method: &str, payload: Value) -> Value {
        let lang = (self.language)();
        let attempt = match method {
            "login/start" | "login/submit" => Some(Area::Login),
            "usage" | "usage/history" | "usage/profile" | "usage/accounts" => Some(Area::Quota),
            "reset-credit/inspect" | "reset-credit/prepare" | "reset-credit/consume" => {
                Some(Area::Reset)
            }
            _ => None,
        }
        .map(|area| self.evidence.start(area));
        let result = if !METHODS.contains(&method) || !(payload.is_null() || payload.is_object()) {
            Err(error(&lang, "runtimeFailed", "INVALID_ARGUMENT"))
        } else if method == "diagnostics" {
            Ok(self.report().await)
        } else if ["usage", "reset-credit/", "storage/"]
            .iter()
            .any(|area| method.starts_with(area))
        {
            self.quota
                .rpc(
                    &self.accounts,
                    &self.client,
                    method,
                    &payload,
                    &lang,
                    (self.settings)(None),
                )
                .await
                .map_err(|key| error(&lang, key, key))
        } else if method.starts_with("runtime/") {
            self.subtasks.rpc(method).map_err(|code| error(&lang, "runtimeFailed", code))
        } else if method.starts_with("predictions/") {
            self.predict(method, &payload).await.map_err(|code| error(&lang, "runtimeFailed", code))
        } else if method.starts_with("voice/") {
            self.sample(method, &payload).await.map_err(|missing| error(&lang, "voicePreviewFailed", missing.code()))
        } else if method == "preferences/models" {
            let (models,status)=self.listing(payload["cached"]==true).await;
            Ok({
                let ids=|pred:fn(&Model)->bool|models.iter().filter(|m|pred(m)).map(|m|m.id.clone()).collect::<Vec<_>>();
                json!({"availableModels":models,"contextModels":Model::budget_groups(&models),"verbosityModels":ids(|m|m.support_verbosity),"fastModels":ids(|m|m.supports_fast),"ultrafastModels":ids(|m|m.supports_ultrafast),"ultraModels":ids(|m|m.ultra_effective_effort.is_some()),"subagentModels":self.subtasks.list(&models,&self.tool_settings()),"subagentBackendAvailable":self.subtasks.available(),"subagentRuntimeInstalled":self.subtasks.installed(),"catalogStatus":status})
            })
        } else {
            self.accounts
                .rpc(method, payload.clone())
                .await
                .map_err(|e| error(&lang, e.key(), e.key()))
        };
        if let Some(a) = attempt {
            match &result {
                Ok(_) => a.finish(true),
                Err(e) => a.fail(e.code(), e.failure.status),
            }
        }
        self.evidence.acted(method, result.as_ref().err().map(LlmError::code));
        if result.is_ok()
            && (matches!(method, "account/select" | "account/remove" | "logout")
                || (method == "login/status"
                    && result.as_ref().is_ok_and(|v| v["phase"] == "authenticated")))
        {
            self.failover.clear();
            self.predictions.clear();
            self.samples.clear();
            self.sockets.clear();
            self.quota
                .account_changed(method, payload["id"].as_str())
                .await;
            self.connectors.clear().await;
            self.wake_retries();
        }
        match result {
            Ok(value) => json!({"ok":true,"value":value}),
            Err(e) => {
                json!({"ok":false,"error":{"code":e.code(),"message":e.message(),"details":{"issues":[]}}})
            }
        }
    }
}
#[async_trait::async_trait]
impl LlmAdapter for Subscription {
    fn call_retry_policy(
        &self,
    ) -> Option<dsh_llm_llm::units::u085b::retry_policy::ResolvedRetryPolicy> {
        use dsh_llm_llm::units::u085b::retry_policy::resolve_retry_policy_json;
        let policy = match (self.settings)(None)["retryPolicy"].as_str()? {
            "unlimited" => json!({"mode":"always"}),
            s @ ("10" | "20" | "off") => {
                json!({"mode":"normal","maxRetries":s.parse::<u32>().unwrap_or(0)})
            }
            _ => return None,
        };
        resolve_retry_policy_json(Some(&policy), "codex-subscription retryPolicy").ok()
    }
    fn provider_info(&self, provider: &str) -> LlmProviderInfo {
        LlmProviderInfo {
            id: provider.into(),
            name: text(&(self.language)(), "title").into(),
        }
    }
    async fn list_models(&self, _: &str) -> Result<Vec<LlmModelInfo>, LlmError> {
        if self
            .accounts
            .selected_id()
            .await
            .map_err(|e| error(&(self.language)(), e.key(), "AUTH"))?
            .is_none()
        {
            return Ok(vec![]);
        }
        let models = self.load(false).await?.1;
        self.freshen();
        let pins = self.pinned.get().map(|pins| pins()).unwrap_or_default();
        let hidden = &(self.settings)(None)["disabledModels"];
        Ok(visible(models, hidden, pins).iter().map(Model::info).collect())
    }
    async fn resolve_model(
        &self,
        _: &str,
        model: &str,
        signal: Option<CancellationToken>,
    ) -> Result<LlmResolvedModelInfo, LlmError> {
        Ok(self.bind(model, signal).await?.1.resolved())
    }
    fn stream(&self, options: GenerateOptions) -> LlmStream {
        self.dispatch(options, None)
    }
    fn prepare_call(
        self: Arc<Self>,
        _: String,
        id: String,
        signal: Option<CancellationToken>,
    ) -> BoxFutureSend<Result<PreparedAdapterCall, LlmError>> {
        Box::pin(async move {
            let (access, model) = self.bind(&id, signal).await?;
            let account = access.id;
            Ok(PreparedAdapterCall {
                model: model.resolved(),
                dispatch: Arc::new(move |opts| {
                    self.dispatch(opts, Some((account.clone(), model.clone())))
                }),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_http_proxy_is_taken() {
        for good in ["http://127.0.0.1:8080", "127.0.0.1:8080"] {
            assert!(through(good).is_ok());
        }
        for bad in ["socks5://127.0.0.1:1080", "http://"] {
            assert_eq!(through(bad).unwrap_err().code(), "INVALID_CONFIG");
        }
    }

    // tests/transport-contract.test.mjs: the official reviewer keeps DSH's contract.
    #[test]
    fn a_review_is_recognised_and_routed() {
        let asks = |system: &str| {
            let options: GenerateOptions = serde_json::from_value(json!({"provider":PROVIDER,"model":"gpt-6-sol",
                "messages":[{"role":"system","id":"s","content":[{"type":"text","text":system}],"source":{"kind":"system-prompt"}}]})).unwrap();
            is_review(&options)
        };
        assert!(asks("REVIEW_POLICY\nYou are the final authorization reviewer for exactly one pending tool call."));
        assert!(!asks("You are a coding agent."));
        let mut body = json!({"model":"gpt-6-sol","input":[],"service_tier":"priority","text":{"verbosity":"low"},
            "reasoning":{"effort":"high","summary":"auto"}});
        route_review(&mut body, ("codex-auto-review".into(), Some("low".into())));
        assert_eq!(body, json!({"model":"codex-auto-review","input":[],"reasoning":{"effort":"low","summary":"auto"}}));
    }
}
