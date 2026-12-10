use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use dsh_boot_app_boot::units::u093a::lazy_recordings::{
    LazyBootSnapshot, LazyRecordingStore, cached_recording_from_activation,
    cached_recording_package_identity, recorded_lazy_module,
};
use dsh_cordis::js_bridge::*;
use dsh_core_scope::units::u041a::PRESET_REGISTRATION_SCOPE_SERVICE;
use dsh_prelude::{
    async_trait, serde_json,
    serde_json::{Value, json},
};

#[derive(Default)]
struct LateViolationState {
    activation_packages: Mutex<HashMap<String, (String, String)>>,
    untrackable_activations: Mutex<HashSet<String>>,
    pending: Mutex<HashMap<String, Vec<String>>>,
    store: Mutex<Option<LazyRecordingStore>>,
    distrusted: AtomicBool,
}

const MALFORMED_GUARD_FRAME_VIOLATION: &str = "guard/lateViolation.malformed";
const LAZY_COOL_AFTER: Duration = Duration::from_secs(300);
const LAZY_RECYCLE_AFTER: Duration = Duration::from_secs(1800);
const LAZY_MAINTENANCE_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Default, PartialEq, Eq)]
struct LazyMaintenanceReport {
    cooled_targets: Vec<String>,
    recycled_worker: bool,
}

#[derive(Default)]
struct LazyActivityState {
    targets: Mutex<HashMap<String, Weak<dyn JsLazyTarget>>>,
    activations: Mutex<HashSet<String>>,
    in_flight: Mutex<HashMap<String, usize>>,
    last_finish_unix_ms: Mutex<HashMap<String, u64>>,
    activations_starting: AtomicUsize,
    worker_operations: AtomicUsize,
    worker_activation_seen: AtomicBool,
}

fn unix_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn idle_for(last_use_unix_ms: u64, now_unix_ms: u64) -> Duration {
    Duration::from_millis(now_unix_ms.saturating_sub(last_use_unix_ms))
}

impl LazyActivityState {
    fn register_target(&self, target: &str, handler: Arc<dyn JsLazyTarget>) {
        self.targets
            .lock()
            .expect("lazy activity target lock poisoned")
            .insert(target.to_owned(), Arc::downgrade(&handler));
    }

    fn unregister_target(&self, target: &str) {
        self.targets
            .lock()
            .expect("lazy activity target lock poisoned")
            .remove(target);
        self.last_finish_unix_ms
            .lock()
            .expect("lazy activity last-finish lock poisoned")
            .remove(target);
    }

    fn target_handler(&self, target: &str) -> Option<Arc<dyn JsLazyTarget>> {
        self.targets
            .lock()
            .expect("lazy activity target lock poisoned")
            .get(target)
            .and_then(Weak::upgrade)
    }

    fn begin_use(&self, target: &str) {
        *self
            .in_flight
            .lock()
            .expect("lazy activity in-flight lock poisoned")
            .entry(target.to_owned())
            .or_insert(0) += 1;
    }

    fn finish_use(&self, target: &str) {
        let mut in_flight = self
            .in_flight
            .lock()
            .expect("lazy activity in-flight lock poisoned");
        if let Some(count) = in_flight.get_mut(target) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                in_flight.remove(target);
            }
        }
        drop(in_flight);
        self.last_finish_unix_ms
            .lock()
            .expect("lazy activity last-finish lock poisoned")
            .insert(target.to_owned(), unix_ms_now());
    }

    fn target_last_activity_unix_ms(&self, target: &str, row_last_use: Option<u64>) -> Option<u64> {
        let finish = self
            .last_finish_unix_ms
            .lock()
            .expect("lazy activity last-finish lock poisoned")
            .get(target)
            .copied();
        match (row_last_use, finish) {
            (Some(row), Some(finish)) => Some(row.max(finish)),
            (Some(row), None) => Some(row),
            (None, finish) => finish,
        }
    }

    fn target_in_flight(&self, target: &str) -> usize {
        self.in_flight
            .lock()
            .expect("lazy activity in-flight lock poisoned")
            .get(target)
            .copied()
            .unwrap_or(0)
    }

    fn has_in_flight(&self) -> bool {
        !self
            .in_flight
            .lock()
            .expect("lazy activity in-flight lock poisoned")
            .is_empty()
    }

    fn begin_activation(&self) {
        self.worker_activation_seen.store(true, Ordering::SeqCst);
        self.activations_starting.fetch_add(1, Ordering::SeqCst);
    }

    fn finish_activation(&self) {
        self.activations_starting.fetch_sub(1, Ordering::SeqCst);
    }

    fn has_starting_activations(&self) -> bool {
        self.activations_starting.load(Ordering::SeqCst) != 0
    }

    fn begin_worker_operation(&self) {
        self.worker_operations.fetch_add(1, Ordering::SeqCst);
    }

    fn finish_worker_operation(&self) {
        self.worker_operations.fetch_sub(1, Ordering::SeqCst);
    }

    fn has_worker_operations(&self) -> bool {
        self.worker_operations.load(Ordering::SeqCst) != 0
    }

    fn activation_started(&self, activation_id: &str) {
        self.activations
            .lock()
            .expect("lazy activity activation lock poisoned")
            .insert(activation_id.to_owned());
    }

    fn activation_disposed(&self, activation_id: &str) {
        self.activations
            .lock()
            .expect("lazy activity activation lock poisoned")
            .remove(activation_id);
    }

    fn has_activations(&self) -> bool {
        !self
            .activations
            .lock()
            .expect("lazy activity activation lock poisoned")
            .is_empty()
    }

    fn worker_activation_seen(&self) -> bool {
        self.worker_activation_seen.load(Ordering::SeqCst)
    }

    fn worker_exited(&self) {
        self.activations
            .lock()
            .expect("lazy activity activation lock poisoned")
            .clear();
        self.in_flight
            .lock()
            .expect("lazy activity in-flight lock poisoned")
            .clear();
        self.worker_activation_seen.store(false, Ordering::SeqCst);
    }
}

struct LazyActivityWorkerEvents {
    state: Arc<LazyActivityState>,
}

#[async_trait]
impl JsHostServiceHandler for LazyActivityWorkerEvents {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn worker_exited(&self) {
        self.state.worker_exited();
    }
}

struct LazyUseGuard {
    state: Arc<LazyActivityState>,
    target: String,
}

impl Drop for LazyUseGuard {
    fn drop(&mut self) {
        self.state.finish_use(&self.target);
    }
}

struct WorkerOperationGuard {
    state: Arc<LazyActivityState>,
}

impl Drop for WorkerOperationGuard {
    fn drop(&mut self) {
        self.state.finish_worker_operation();
    }
}

struct ActivationStartGuard {
    state: Arc<LazyActivityState>,
}

impl Drop for ActivationStartGuard {
    fn drop(&mut self) {
        self.state.finish_activation();
    }
}

impl LateViolationState {
    fn set_store(&self, store: LazyRecordingStore) {
        *self
            .store
            .lock()
            .expect("late violation store lock poisoned") = Some(store);
    }

    fn invalidate(
        store: &LazyRecordingStore,
        specifier: &str,
        package_content_hash: &str,
        violation: &str,
    ) {
        store.invalidate_late(specifier, package_content_hash, violation);
        tracing::warn!(specifier = %specifier, violation = %violation, "lazy recording discarded after late guard violation");
    }

    fn record_activation(&self, activation_id: &str, specifier: &str, package_content_hash: &str) {
        let identity = (specifier.to_owned(), package_content_hash.to_owned());
        self.activation_packages
            .lock()
            .expect("late violation activation lock poisoned")
            .insert(activation_id.to_owned(), identity.clone());
        let violations = self
            .pending
            .lock()
            .expect("late violation pending lock poisoned")
            .remove(activation_id)
            .unwrap_or_default();
        let store = self
            .store
            .lock()
            .expect("late violation store lock poisoned")
            .clone();
        if let Some(store) = store {
            if self.distrusted.load(Ordering::SeqCst) {
                Self::invalidate(
                    &store,
                    &identity.0,
                    &identity.1,
                    MALFORMED_GUARD_FRAME_VIOLATION,
                );
            } else {
                for violation in violations {
                    Self::invalidate(&store, &identity.0, &identity.1, &violation);
                }
            }
        }
    }

    fn distrust_worker_run(&self) {
        if self.distrusted.swap(true, Ordering::SeqCst) {
            return;
        }
        let identities = self
            .activation_packages
            .lock()
            .expect("late violation activation lock poisoned")
            .values()
            .cloned()
            .collect::<Vec<_>>();
        let store = self
            .store
            .lock()
            .expect("late violation store lock poisoned")
            .clone();
        if let Some(store) = store {
            for (specifier, package_content_hash) in identities {
                Self::invalidate(
                    &store,
                    &specifier,
                    &package_content_hash,
                    MALFORMED_GUARD_FRAME_VIOLATION,
                );
            }
        }
        tracing::error!("malformed guard late-violation frame; distrusting the worker run");
    }

    fn worker_exited(&self) {
        self.activation_packages
            .lock()
            .expect("late violation activation lock poisoned")
            .clear();
        self.pending
            .lock()
            .expect("late violation pending lock poisoned")
            .clear();
        self.untrackable_activations
            .lock()
            .expect("late violation untrackable lock poisoned")
            .clear();
        self.distrusted.store(false, Ordering::SeqCst);
    }

    fn late_violation(&self, activation_id: &str, violation: &str) {
        let store = self
            .store
            .lock()
            .expect("late violation store lock poisoned")
            .clone();
        let Some(store) = store else {
            return;
        };
        if self
            .untrackable_activations
            .lock()
            .expect("late violation untrackable lock poisoned")
            .contains(activation_id)
        {
            return;
        }
        let package = self
            .activation_packages
            .lock()
            .expect("late violation activation lock poisoned")
            .get(activation_id)
            .cloned();
        if let Some((specifier, package_content_hash)) = package {
            Self::invalidate(&store, &specifier, &package_content_hash, violation);
            return;
        }
        let mut pending = self
            .pending
            .lock()
            .expect("late violation pending lock poisoned");
        let violations = pending.entry(activation_id.to_owned()).or_default();
        if !violations.iter().any(|item| item == violation) {
            violations.push(violation.to_owned());
        }
    }

    fn mark_activation_untrackable(&self, activation_id: &str) {
        self.activation_packages
            .lock()
            .expect("late violation activation lock poisoned")
            .remove(activation_id);
        self.pending
            .lock()
            .expect("late violation pending lock poisoned")
            .remove(activation_id);
        self.untrackable_activations
            .lock()
            .expect("late violation untrackable lock poisoned")
            .insert(activation_id.to_owned());
    }
}

fn process_guard_notify(state: &LateViolationState, notify: &Value) {
    if notify.get("event").and_then(Value::as_str) != Some("guard/lateViolation") {
        return;
    }
    let valid = notify
        .get("args")
        .and_then(Value::as_array)
        .filter(|args| args.len() == 1)
        .and_then(|args| args.first())
        .and_then(|frame| {
            Some((
                frame.get("activationId")?.as_str()?,
                frame.get("violation")?.as_str()?,
            ))
        })
        .filter(|(activation_id, violation)| {
            !activation_id.is_empty() && !violation.is_empty()
        });
    if let Some((activation_id, violation)) = valid {
        state.late_violation(activation_id, violation);
    } else {
        state.distrust_worker_run();
    }
}

struct LateViolationWorkerEvents {
    state: Arc<LateViolationState>,
}

#[async_trait]
impl JsHostServiceHandler for LateViolationWorkerEvents {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn worker_exited(&self) {
        self.state.worker_exited();
    }
}

pub struct NodeJsBridgeDiet {
    inner: Arc<NodeJsBridge>,
    legacy_active: AtomicBool,
    lazy_recordings: Option<LazyRecordingStore>,
    lazy_snapshot: Option<LazyBootSnapshot>,
    late_violations: Arc<LateViolationState>,
    lazy_activity: Arc<LazyActivityState>,
    lazy_maintenance: dsh_prelude::tokio::sync::RwLock<()>,
    lazy_reaper_started: AtomicBool,
    notify_installed: bool,
}

impl NodeJsBridgeDiet {
    /// Activity of every registered lazy target for host cool/recycle
    /// decisions, forwarded from the wrapped bridge.
    pub fn lazy_target_activity(&self) -> Vec<(String, dsh_cordis::js_bridge::JsLazyTargetActivity)> {
        self.inner.lazy_target_activity()
    }

    pub fn new(inner: Arc<NodeJsBridge>) -> Self {
        let late_violations = Arc::new(LateViolationState::default());
        let lazy_activity = Arc::new(LazyActivityState::default());
        inner.add_host_service_handler(Arc::new(LateViolationWorkerEvents {
            state: late_violations.clone(),
        }));
        inner.add_host_service_handler(Arc::new(LazyActivityWorkerEvents {
            state: lazy_activity.clone(),
        }));
        Self {
            inner,
            legacy_active: AtomicBool::new(false),
            lazy_recordings: None,
            lazy_snapshot: None,
            late_violations,
            lazy_activity,
            lazy_maintenance: dsh_prelude::tokio::sync::RwLock::new(()),
            lazy_reaper_started: AtomicBool::new(false),
            notify_installed: false,
        }
    }

    pub fn with_lazy_recordings(mut self, profile_dir: PathBuf) -> Self {
        let store = LazyRecordingStore::new(&profile_dir);
        self.late_violations.set_store(store.clone());
        self.lazy_recordings = Some(store);
        self.install_notify_handler();
        self
    }

    pub fn with_lazy_decision_snapshot(mut self, snapshot: LazyBootSnapshot) -> Self {
        let store = snapshot.store().clone();
        self.late_violations.set_store(store.clone());
        self.lazy_recordings = Some(store);
        self.lazy_snapshot = Some(snapshot);
        self.install_notify_handler();
        self
    }

    fn install_notify_handler(&mut self) {
        if self.notify_installed {
            return;
        }
        let (sender, receiver) = std::sync::mpsc::channel::<Value>();
        let state = self.late_violations.clone();
        std::thread::Builder::new()
            .name("js-guard-notify".to_owned())
            .spawn(move || {
                while let Ok(notify) = receiver.recv() {
                    process_guard_notify(&state, &notify);
                }
            })
            .expect("spawn js guard notify consumer");
        self.inner.set_notify_handler(Some(Arc::new(move |notify| {
            if sender.send(notify).is_err() {
                tracing::warn!("js guard notify consumer is gone");
            }
        })));
        self.notify_installed = true;
    }

    pub fn legacy_active(&self) -> bool {
        self.legacy_active.load(Ordering::SeqCst)
    }

    pub fn guard_late_violation(&self, activation_id: &str, violation: &str) {
        self.late_violations
            .late_violation(activation_id, violation);
    }

    async fn begin_worker_operation(&self) -> WorkerOperationGuard {
        let admission = self.lazy_maintenance.read().await;
        self.lazy_activity.begin_worker_operation();
        drop(admission);
        WorkerOperationGuard {
            state: self.lazy_activity.clone(),
        }
    }

    async fn begin_lazy_use(&self, callback_id: &str) -> Option<LazyUseGuard> {
        let (target, _) = parse_lazy_callback_id(callback_id)?;
        let target = target.to_owned();
        let admission = self.lazy_maintenance.read().await;
        self.lazy_activity.begin_use(&target);
        drop(admission);
        Some(LazyUseGuard {
            state: self.lazy_activity.clone(),
            target,
        })
    }

    pub fn start_lazy_reaper(self: &Arc<Self>) {
        if self.lazy_reaper_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let bridge = Arc::downgrade(self);
        dsh_prelude::tokio::spawn(async move {
            let mut interval = dsh_prelude::tokio::time::interval(LAZY_MAINTENANCE_INTERVAL);
            loop {
                interval.tick().await;
                let Some(bridge) = bridge.upgrade() else {
                    break;
                };
                let report = bridge.maintain_lazy_rows_once().await;
                if report != LazyMaintenanceReport::default() {
                    tracing::info!(
                        cooled_targets = ?report.cooled_targets,
                        recycled_worker = report.recycled_worker,
                        "lazy loader maintenance completed"
                    );
                }
            }
        });
    }

    fn ready_to_recycle_worker(
        &self,
        now_unix_ms: u64,
        activities: &[(String, JsLazyTargetActivity)],
    ) -> bool {
        if !self.lazy_activity.worker_activation_seen()
            || self.lazy_activity.has_in_flight()
            || self.lazy_activity.has_starting_activations()
            || self.lazy_activity.has_worker_operations()
            || self.lazy_activity.has_activations()
        {
            return false;
        }
        for (target, activity) in activities {
            if activity.live_activation_id.is_some() {
                return false;
            }
            if let Some(last_activity) = self
                .lazy_activity
                .target_last_activity_unix_ms(target, activity.last_use_unix_ms)
            {
                if idle_for(last_activity, now_unix_ms) < LAZY_RECYCLE_AFTER {
                    return false;
                }
            }
        }
        true
    }

    async fn maintain_lazy_rows_once(&self) -> LazyMaintenanceReport {
        let _maintenance = self.lazy_maintenance.write().await;
        let now_unix_ms = unix_ms_now();
        let activities = self.inner.lazy_target_activity();
        let mut report = LazyMaintenanceReport::default();
        if !self.lazy_activity.has_in_flight() {
            for (target, activity) in &activities {
                let Some(activation_id) = activity.live_activation_id.as_deref() else {
                    continue;
                };
                let Some(last_activity) = self
                    .lazy_activity
                    .target_last_activity_unix_ms(target, activity.last_use_unix_ms)
                else {
                    continue;
                };
                if idle_for(last_activity, now_unix_ms) < LAZY_COOL_AFTER
                    || self.lazy_activity.target_in_flight(target) > 0
                {
                    continue;
                }
                match self.inner.dispose_plugin(activation_id).await {
                    Ok(_) => {
                        self.lazy_activity.activation_disposed(activation_id);
                        if let Some(handler) = self.lazy_activity.target_handler(target) {
                            handler.reset_for_worker_exit().await;
                            report.cooled_targets.push(target.clone());
                            tracing::info!(target = %target, activation_id = %activation_id, "idle lazy row cooled");
                        }
                    }
                    Err(error) => {
                        tracing::warn!(target = %target, activation_id = %activation_id, %error, "idle lazy row cool failed");
                    }
                }
            }
        }
        if report.cooled_targets.is_empty()
            && self.ready_to_recycle_worker(now_unix_ms, &activities)
        {
            match self.inner.shutdown().await {
                Ok(()) => {
                    report.recycled_worker = true;
                    tracing::info!("idle js worker recycled");
                }
                Err(error) => {
                    tracing::warn!(%error, "idle js worker recycle failed");
                }
            }
        }
        report
    }
}

#[derive(Debug, PartialEq, Eq)]
enum RecordingRoutingScope {
    Unscoped,
    Scoped(String),
    Unmatchable,
}

fn recording_routing_scope(scope: &EvalScope) -> RecordingRoutingScope {
    if let Some(scope) = scope
        .services
        .get(dsh_boot_app_boot::units::u093a::PRESET_RECORDING_SCOPE_SERVICE)
        .and_then(Value::as_str)
    {
        return RecordingRoutingScope::Scoped(scope.to_owned());
    }
    if scope
        .services
        .contains_key(PRESET_REGISTRATION_SCOPE_SERVICE)
    {
        return RecordingRoutingScope::Unmatchable;
    }
    RecordingRoutingScope::Unscoped
}

fn service<'a>(scope: &'a EvalScope, name: &str) -> Option<&'a Value> {
    scope.services.get(name)
}

fn service_present(scope: &EvalScope, name: &str) -> bool {
    service(scope, name).is_some() || scope.service_names.iter().any(|item| item == name)
}

fn profile_name(scope: &EvalScope) -> Option<&str> {
    service(scope, "profileContext")?.get("name")?.as_str()
}

fn env<'a>(scope: &'a EvalScope, name: &str) -> Option<&'a str> {
    scope.env.get(name).map(String::as_str)
}

fn undefined_or(value: Option<Value>) -> EvalValue {
    value.map_or(EvalValue::Undefined, EvalValue::Value)
}

fn env_truthy(scope: &EvalScope, name: &str) -> bool {
    env(scope, name).is_some_and(|value| !value.is_empty())
}

fn home_path(scope: &EvalScope, segments: &[&str]) -> EvalValue {
    let Some(home) = scope
        .dsh_home
        .clone()
        .or_else(|| env(scope, "DSH_HOME").map(PathBuf::from))
    else {
        return EvalValue::Undefined;
    };
    let mut path = home;
    for segment in segments {
        path.push(segment);
    }
    EvalValue::Value(Value::String(path.display().to_string()))
}

fn service_property(scope: &EvalScope, service_name: &str, property: &str) -> EvalValue {
    undefined_or(
        service(scope, service_name)
            .and_then(|value| value.get(property))
            .cloned(),
    )
}

fn eval_known_expression(expr: &str, scope: &EvalScope) -> Option<EvalValue> {
    let source = expr.trim();
    let string = |value: &str| Some(EvalValue::Value(Value::String(value.to_owned())));
    let boolean = |value: bool| Some(EvalValue::Value(Value::Bool(value)));
    match source {
        "!ctx.get('profileContext')" => return boolean(!service_present(scope, "profileContext")),
        "ctx.get('profileContext')?.name !== 'desktop'" => {
            return boolean(profile_name(scope) != Some("desktop"));
        }
        "ctx.get('profileContext')?.name === 'desktop'" => {
            return boolean(profile_name(scope) == Some("desktop"));
        }
        "process.cwd()" => {
            return scope
                .cwd
                .as_ref()
                .map(|cwd| EvalValue::Value(Value::String(cwd.display().to_string())));
        }
        "process.platform === 'win32'" => return boolean(cfg!(windows)),
        "process.platform !== 'win32'" => return boolean(!cfg!(windows)),
        "dshHomePath('sessions')" => return Some(home_path(scope, &["sessions"])),
        "dshHomePath('storages')" => return Some(home_path(scope, &["storages"])),
        "dshHomePath('office-kit', 'outputs')" => {
            return Some(home_path(scope, &["office-kit", "outputs"]));
        }
        "dshHomePath('dsh-runtimes', 'dsh-primary-runtime')" => {
            return Some(home_path(scope, &["dsh-runtimes", "dsh-primary-runtime"]));
        }
        "process.env.DSH_PERMISSION_MODE ?? 'workspace-write'" => {
            return string(env(scope, "DSH_PERMISSION_MODE").unwrap_or("workspace-write"));
        }
        "(process.env.DSH_PERMISSION_MODE ?? 'workspace-write') === 'danger-full-access' ? 'never' : 'ask'" =>
        {
            let mode = env(scope, "DSH_PERMISSION_MODE").unwrap_or("workspace-write");
            return string(if mode == "danger-full-access" {
                "never"
            } else {
                "ask"
            });
        }
        "process.env.DSH_TELEMETRY_MODE || 'FEEDBACK_ONLY'" => {
            let value = env(scope, "DSH_TELEMETRY_MODE").filter(|value| !value.is_empty());
            return string(value.unwrap_or("FEEDBACK_ONLY"));
        }
        "process.env.DSH_TELEMETRY_OTLP_URL ?? 'https://dsh-otel-collector.deepseeksvc.com/v1/logs'" =>
        {
            return string(
                env(scope, "DSH_TELEMETRY_OTLP_URL")
                    .unwrap_or("https://dsh-otel-collector.deepseeksvc.com/v1/logs"),
            );
        }
        "process.env.DSH_SYSTEM_PROMPT ?? 'You are a helpful software engineer assistant.'" => {
            return string(
                env(scope, "DSH_SYSTEM_PROMPT")
                    .unwrap_or("You are a helpful software engineer assistant."),
            );
        }
        "Number(process.env.DSH_CONTEXT_WINDOW ?? 1000000)" => {
            let parsed = env(scope, "DSH_CONTEXT_WINDOW")
                .unwrap_or("1000000")
                .parse::<f64>()
                .unwrap_or(f64::NAN);
            return Some(EvalValue::Value(json!(parsed)));
        }
        "process.env.DSH_CLIENT_VERSION" => {
            return Some(undefined_or(
                env(scope, "DSH_CLIENT_VERSION").map(|value| Value::String(value.to_owned())),
            ));
        }
        "process.env.DSH_PRODUCT_ANALYTICS_OTLP_URL" => {
            return Some(undefined_or(
                env(scope, "DSH_PRODUCT_ANALYTICS_OTLP_URL")
                    .map(|value| Value::String(value.to_owned())),
            ));
        }
        "process.env.DSH_PRIMARY_RUNTIME" => {
            return Some(undefined_or(
                env(scope, "DSH_PRIMARY_RUNTIME").map(|value| Value::String(value.to_owned())),
            ));
        }
        "!process.env.DSH_PRIMARY_RUNTIME" => {
            return boolean(!env_truthy(scope, "DSH_PRIMARY_RUNTIME"));
        }
        "ctx.get('profileContext')?.name !== 'desktop' || !process.env.DSH_PRIMARY_RUNTIME" => {
            return boolean(
                profile_name(scope) != Some("desktop") || !env_truthy(scope, "DSH_PRIMARY_RUNTIME"),
            );
        }
        "ctx.get('profileContext')?.name === 'desktop' && process.env.DSH_PRIMARY_RUNTIME ? 'workspace-dependencies' : 'user'" =>
        {
            let primary = env_truthy(scope, "DSH_PRIMARY_RUNTIME");
            return string(if profile_name(scope) == Some("desktop") && primary {
                "workspace-dependencies"
            } else {
                "user"
            });
        }
        "process.env.DSH_PRIMARY_RUNTIME ? 'workspace-dependencies' : 'user'" => {
            let primary = env_truthy(scope, "DSH_PRIMARY_RUNTIME");
            return string(if primary {
                "workspace-dependencies"
            } else {
                "user"
            });
        }
        "ctx.get('profileContext')?.name === 'desktop' && ['darwin', 'win32'].includes(process.platform) ? process.platform : null" =>
        {
            let platform = if cfg!(target_os = "macos") {
                Some("darwin")
            } else if cfg!(windows) {
                Some("win32")
            } else {
                None
            };
            return Some(EvalValue::Value(
                if profile_name(scope) == Some("desktop") {
                    platform.map_or(Value::Null, |value| Value::String(value.to_owned()))
                } else {
                    Value::Null
                },
            ));
        }
        "ctx.webStartup.host ?? '127.0.0.1'" => {
            let value = service_property(scope, "webStartup", "host");
            return Some(match value {
                EvalValue::Undefined => EvalValue::Value(Value::String("127.0.0.1".into())),
                EvalValue::Value(Value::Null) => {
                    EvalValue::Value(Value::String("127.0.0.1".into()))
                }
                other => other,
            });
        }
        "ctx.webStartup.port ?? 3080" => {
            let value = service_property(scope, "webStartup", "port");
            return Some(match value {
                EvalValue::Undefined => EvalValue::Value(json!(3080)),
                EvalValue::Value(Value::Null) => EvalValue::Value(json!(3080)),
                other => other,
            });
        }
        "ctx.webStartup.tls" => return Some(service_property(scope, "webStartup", "tls")),
        "ctx.webStartup.publicUrl" => {
            return Some(service_property(scope, "webStartup", "publicUrl"));
        }
        "ctx.webStartup.openBrowser" => {
            return Some(service_property(scope, "webStartup", "openBrowser"));
        }
        "ctx.webStartup.trustedHosts" => {
            return Some(service_property(scope, "webStartup", "trustedHosts"));
        }
        "ctx.headlessStartup.task" => {
            return Some(service_property(scope, "headlessStartup", "task"));
        }
        "ctx.headlessStartup.sessionId" => {
            return Some(service_property(scope, "headlessStartup", "sessionId"));
        }
        "ctx.headlessStartup.json" => {
            return Some(service_property(scope, "headlessStartup", "json"));
        }
        "ctx.headlessStartup.additionalWritableRoots" => {
            return Some(service_property(
                scope,
                "headlessStartup",
                "additionalWritableRoots",
            ));
        }
        "process.env.DSH_MAX_TOKENS_AS_SUCCESS === undefined ? true : JSON.parse(process.env.DSH_MAX_TOKENS_AS_SUCCESS)" =>
        {
            let value = match env(scope, "DSH_MAX_TOKENS_AS_SUCCESS") {
                None => Value::Bool(true),
                Some(raw) => serde_json::from_str(raw).ok()?,
            };
            return Some(EvalValue::Value(value));
        }
        "process.getBuiltinModule('node:path').resolve(process.env.DSH_PRIMARY_RUNTIME ?? '')" => {
            let raw = env(scope, "DSH_PRIMARY_RUNTIME").unwrap_or("");
            let path = if PathBuf::from(raw).is_absolute() || raw.is_empty() {
                if raw.is_empty() {
                    scope.cwd.clone().unwrap_or_default()
                } else {
                    PathBuf::from(raw)
                }
            } else {
                scope.cwd.clone().unwrap_or_default().join(raw)
            };
            return string(&path.display().to_string());
        }
        _ => {}
    }
    None
}

#[async_trait]
impl JsBridge for NodeJsBridgeDiet {
    fn version(&self) -> JsBridgeVersion {
        self.inner.version()
    }

    fn backend_name(&self) -> &'static str {
        self.inner.backend_name()
    }

    async fn push_event(&self, name: &str, args: Value) {
        self.inner.push_event(name, args).await;
    }

    async fn eval_expression(
        &self,
        expr: &str,
        scope: &EvalScope,
    ) -> Result<EvalValue, JsBridgeError> {
        if let Some(value) = eval_known_expression(expr, scope) {
            return Ok(value);
        }
        let _worker_operation = self.begin_worker_operation().await;
        self.inner.eval_expression(expr, scope).await
    }

    async fn invoke_cordis_inspect(
        &self,
        invocation_id: &str,
        request: Value,
    ) -> Result<Value, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        self.inner
            .invoke_cordis_inspect(invocation_id, request)
            .await
    }

    async fn invoke_waterfall(
        &self,
        invocation_id: &str,
        name: &str,
        input: Value,
        fallback: Value,
    ) -> Result<Value, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        self.inner
            .invoke_waterfall(invocation_id, name, input, fallback)
            .await
    }

    async fn inspect_plugin(
        &self,
        specifier: &str,
        base_url: Option<&str>,
    ) -> Result<JsPluginMetadata, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        self.inner.inspect_plugin(specifier, base_url).await
    }

    async fn inert_module(
        &self,
        specifier: &str,
        base_url: Option<&str>,
    ) -> Option<JsPluginMetadata> {
        if self
            .lazy_recordings
            .as_ref()
            .is_some_and(|store| store.specifier_has_recording(specifier))
        {
            return None;
        }
        let _worker_operation = self.begin_worker_operation().await;
        self.inner.inert_module(specifier, base_url).await
    }

    async fn lazy_module(
        &self,
        row: &str,
        specifier: &str,
        base_url: Option<&str>,
        config: &Value,
    ) -> Option<dsh_cordis::js_bridge::JsLazyModule> {
        if let Some(snapshot) = &self.lazy_snapshot {
            return snapshot
                .decision(row, specifier, None, config)
                .and_then(|decision| decision.lazy_module);
        }
        if let Some(store) = &self.lazy_recordings
            && let Some(module) =
                recorded_lazy_module(store, row, specifier, base_url, None, config)
        {
            return Some(module);
        }
        let _worker_operation = self.begin_worker_operation().await;
        self.inner
            .lazy_module(row, specifier, base_url, config)
            .await
    }

    async fn record_lazy(
        &self,
        row: &str,
        specifier: &str,
        base_url: Option<&str>,
        config: &Value,
        activation: &JsActivation,
    ) {
        // Full recordings are written when the activation result arrives in
        // activate_plugin. The older reduced snapshot path cannot represent
        // guard verdicts, routing scopes or non-tool captures.
        let _ = (row, specifier, base_url, config, activation);
    }

    fn promote_lazy(&self, key: &str) {
        if let Some(store) = &self.lazy_recordings {
            store.promote(key);
        } else {
            self.inner.promote_lazy(key);
        }
    }

    fn register_lazy_target(
        &self,
        target: &str,
        handler: Arc<dyn dsh_cordis::js_bridge::JsLazyTarget>,
    ) {
        self.lazy_activity.register_target(target, handler.clone());
        self.inner.register_lazy_target(target, handler)
    }

    fn add_host_service_handler(
        &self,
        handler: Arc<dyn dsh_cordis::js_bridge::JsHostServiceHandler>,
    ) {
        self.inner.add_host_service_handler(handler)
    }

    fn unregister_lazy_target(&self, target: &str) {
        self.lazy_activity.unregister_target(target);
        self.inner.unregister_lazy_target(target)
    }


    async fn activate_plugin(
        &self,
        spec: &JsPluginSpec,
        scope: &EvalScope,
    ) -> Result<JsActivation, JsBridgeError> {
        let admission = self.lazy_maintenance.read().await;
        self.lazy_activity.begin_activation();
        drop(admission);
        let activation_start = ActivationStartGuard {
            state: self.lazy_activity.clone(),
        };
        let activation_result = self.inner.activate_plugin(spec, scope).await;
        if let Ok(activation) = &activation_result {
            self.lazy_activity
                .activation_started(&activation.activation_id);
        }
        drop(activation_start);
        let activation = activation_result?;
        if let Some(store) = &self.lazy_recordings {
            match recording_routing_scope(scope) {
                RecordingRoutingScope::Unmatchable => {
                    self.late_violations
                        .mark_activation_untrackable(&activation.activation_id);
                    tracing::info!(row = %spec.id, "lazy recording skipped: scoped activation has no stable recording scope");
                }
                routing_scope => {
                    let routing_scope = match routing_scope {
                        RecordingRoutingScope::Unscoped => None,
                        RecordingRoutingScope::Scoped(scope) => Some(scope),
                        RecordingRoutingScope::Unmatchable => unreachable!(),
                    };
                    let store = store.clone();
                    let late_violations = self.late_violations.clone();
                    let spec = spec.clone();
                    let activation = activation.clone();
                    drop(dsh_prelude::tokio::task::spawn_blocking(move || {
                        if let Some((specifier, package_content_hash)) =
                            cached_recording_package_identity(
                                &store,
                                &spec.specifier,
                                spec.base_url.as_deref(),
                            )
                        {
                            late_violations.record_activation(
                                &activation.activation_id,
                                &specifier,
                                &package_content_hash,
                            );
                        } else {
                            late_violations.mark_activation_untrackable(&activation.activation_id);
                        }
                        match cached_recording_from_activation(
                            &store,
                            &spec.id,
                            &spec.specifier,
                            spec.base_url.as_deref(),
                            routing_scope,
                            &spec.config,
                            &activation,
                        ) {
                            Some(recording) => {
                                let key = recording.key.clone();
                                let row = recording.key_inputs.row.clone();
                                if let Err(error) = store.record(recording) {
                                    tracing::warn!(row = %row, key = %key, %error, "lazy recording write failed");
                                }
                            }
                            None => {
                                tracing::debug!(row = %spec.id, specifier = %spec.specifier, "lazy recording skipped: no stable installed package key");
                            }
                        }
                    }));
                }
            }
        }
        self.legacy_active.store(true, Ordering::SeqCst);
        Ok(activation)
    }

    async fn dispose_plugin(&self, activation_id: &str) -> Result<JsDisposeReport, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        let report = self.inner.dispose_plugin(activation_id).await?;
        self.lazy_activity.activation_disposed(activation_id);
        Ok(report)
    }

    async fn unavailable_agent_tools(
        &self,
        agent_id: &str,
        routing_key: Option<u64>,
        model_selection: Value,
        session: JsSessionSuffix,
    ) -> Result<Vec<String>, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        self.inner
            .unavailable_agent_tools(agent_id, routing_key, model_selection, session)
            .await
    }

    async fn invoke_agent_pre_step(
        &self,
        invocation: JsPreStepInvocation,
        host: Arc<dyn JsToolInvocationHost>,
    ) -> Result<JsPreStepOutcome, JsBridgeError> {
        if self.legacy_active() {
            let _worker_operation = self.begin_worker_operation().await;
            return self.inner.invoke_agent_pre_step(invocation, host).await;
        }
        Ok(JsPreStepOutcome {
            decision: json!({
                "kind": "enter",
                "messages": invocation.fallback_messages,
                "startsRequestSeries": false,
            }),
            inbox_edits: Vec::new(),
            prompt_sections: Vec::new(),
        })
    }

    async fn set_web_app_url(&self, url: &str) -> Result<(), JsBridgeError> {
        if self.legacy_active() {
            let _worker_operation = self.begin_worker_operation().await;
            self.inner.set_web_app_url(url).await
        } else {
            Ok(())
        }
    }

    async fn invoke_tool(
        &self,
        callback_id: &str,
        invocation_id: &str,
        args: Value,
        facts: JsToolExecFacts,
        host: Option<Arc<dyn JsToolInvocationHost>>,
    ) -> Result<JsToolInvokeOutcome, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        let _lazy_use = self.begin_lazy_use(callback_id).await;
        self.inner
            .invoke_tool(callback_id, invocation_id, args, facts, host)
            .await
    }

    async fn invoke_command(
        &self,
        callback_id: &str,
        invocation_id: &str,
        facts: JsCommandInvocationFacts,
    ) -> Result<Value, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        let _lazy_use = self.begin_lazy_use(callback_id).await;
        self.inner
            .invoke_command(callback_id, invocation_id, facts)
            .await
    }

    async fn abort_invocation(
        &self,
        invocation_id: &str,
        reason: Option<String>,
    ) -> Result<(), JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        self.inner.abort_invocation(invocation_id, reason).await
    }

    async fn invoke_web_route(
        &self,
        callback_id: &str,
        request: JsWebRouteRequest,
    ) -> Result<JsWebRouteResponse, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        let _lazy_use = self.begin_lazy_use(callback_id).await;
        self.inner.invoke_web_route(callback_id, request).await
    }

    async fn invoke_web_upgrade(
        &self,
        callback_id: &str,
        request: JsWebUpgradeRequest,
    ) -> Result<(), JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        let _lazy_use = self.begin_lazy_use(callback_id).await;
        self.inner.invoke_web_upgrade(callback_id, request).await
    }

    fn attach_web_upgrade_socket(
        &self,
        socket_id: &str,
        socket: Arc<dyn JsWebUpgradeSocketSink>,
    ) -> Result<(), String> {
        self.inner.attach_web_upgrade_socket(socket_id, socket)
    }

    fn detach_web_upgrade_socket(&self, socket_id: &str) {
        self.inner.detach_web_upgrade_socket(socket_id);
    }

    async fn push_web_upgrade_socket_event(
        &self,
        socket_id: &str,
        event: &str,
        payload: Option<String>,
    ) -> Result<(), JsBridgeError> {
        self.inner
            .push_web_upgrade_socket_event(socket_id, event, payload)
            .await
    }

    async fn collect_desktop_index_injections(
        &self,
        peer_id: &str,
    ) -> Result<Vec<Value>, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        self.inner.collect_desktop_index_injections(peer_id).await
    }

    async fn invoke_web_index_tap(
        &self,
        callback_id: &str,
        html: &str,
    ) -> Result<String, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        let _lazy_use = self.begin_lazy_use(callback_id).await;
        self.inner.invoke_web_index_tap(callback_id, html).await
    }

    async fn render_tool(
        &self,
        callback_id: &str,
        args: Value,
        value: Value,
    ) -> Result<Value, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        let _lazy_use = self.begin_lazy_use(callback_id).await;
        self.inner.render_tool(callback_id, args, value).await
    }

    async fn project_tool_meta(
        &self,
        callback_id: &str,
        args: Value,
        value: Value,
    ) -> Result<Value, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        let _lazy_use = self.begin_lazy_use(callback_id).await;
        self.inner.project_tool_meta(callback_id, args, value).await
    }

    async fn invoke_llm_adapter(
        &self,
        callback_id: &str,
        operation: &str,
        payload: Value,
    ) -> Result<Value, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        let _lazy_use = self.begin_lazy_use(callback_id).await;
        self.inner
            .invoke_llm_adapter(callback_id, operation, payload)
            .await
    }

    async fn invoke_model_fetch(
        &self,
        operation: &str,
        payload: Value,
    ) -> Result<Value, JsBridgeError> {
        let _worker_operation = self.begin_worker_operation().await;
        self.inner.invoke_model_fetch(operation, payload).await
    }

    fn set_llm_topology_handler(&self, handler: Option<Arc<dyn JsLlmTopologyHandler>>) {
        self.inner.set_llm_topology_handler(handler);
    }

    fn set_web_route_mirror(&self, mirror: Arc<dyn JsWebRouteMirror>, bridge: Arc<dyn JsBridge>) {
        self.inner.set_web_route_mirror(mirror, bridge);
    }

    async fn shutdown(&self) -> Result<(), JsBridgeError> {
        self.inner.shutdown().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeLazyTarget {
        activity: Mutex<JsLazyTargetActivity>,
        reset: AtomicBool,
    }

    #[async_trait]
    impl JsLazyTarget for FakeLazyTarget {
        async fn live_callback(&self, placeholder: &str) -> Result<String, JsBridgeError> {
            Err(JsBridgeError::RuntimeTransport {
                message: format!("unexpected live callback request for {placeholder}"),
            })
        }

        async fn reset_for_worker_exit(&self) {
            self.reset.store(true, Ordering::SeqCst);
            self.activity
                .lock()
                .expect("fake lazy activity lock poisoned")
                .live_activation_id = None;
        }

        fn activity(&self) -> JsLazyTargetActivity {
            self.activity
                .lock()
                .expect("fake lazy activity lock poisoned")
                .clone()
        }
    }

    #[test]
    fn idle_lazy_row_cools_only_after_use_finishes_then_recycles_the_worker() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let bridge = NodeJsBridgeDiet::new(Arc::new(NodeJsBridge::default()));
                let target = Arc::new(FakeLazyTarget {
                    activity: Mutex::new(JsLazyTargetActivity::default()),
                    reset: AtomicBool::new(false),
                });
                bridge.register_lazy_target("lazy-row#1", target.clone());
                let directory = tempfile::tempdir().unwrap();
                let plugin = directory.path().join("index.mjs");
                std::fs::write(&plugin, "export function apply(ctx) {}\n").unwrap();
                let activation = bridge
                    .activate_plugin(
                        &JsPluginSpec::new("lazy-row", plugin.to_string_lossy().into_owned()),
                        &EvalScope::default(),
                    )
                    .await
                    .unwrap();
                let idle_unix_ms = unix_ms_now() - LAZY_RECYCLE_AFTER.as_millis() as u64 - 1;
                {
                    let mut activity = target.activity.lock().unwrap();
                    activity.live_activation_id = Some(activation.activation_id.clone());
                    activity.last_use_unix_ms = Some(idle_unix_ms);
                }

                bridge.lazy_activity.begin_use("lazy-row#1");
                let report = bridge.maintain_lazy_rows_once().await;
                assert_eq!(report, LazyMaintenanceReport::default());
                assert!(!target.reset.load(Ordering::SeqCst));
                bridge.lazy_activity.finish_use("lazy-row#1");

                let report = bridge.maintain_lazy_rows_once().await;
                assert_eq!(report, LazyMaintenanceReport::default());
                assert!(!target.reset.load(Ordering::SeqCst));
                bridge
                    .lazy_activity
                    .last_finish_unix_ms
                    .lock()
                    .unwrap()
                    .insert("lazy-row#1".to_owned(), idle_unix_ms);

                let report = bridge.maintain_lazy_rows_once().await;
                assert_eq!(report.cooled_targets, ["lazy-row#1"]);
                assert!(!report.recycled_worker);
                assert!(target.reset.load(Ordering::SeqCst));
                assert!(!bridge.lazy_activity.has_activations());

                let operation = bridge.begin_worker_operation().await;
                let report = bridge.maintain_lazy_rows_once().await;
                assert!(!report.recycled_worker);
                drop(operation);

                let report = bridge.maintain_lazy_rows_once().await;
                assert!(report.recycled_worker);
            });
    }

    #[test]
    fn late_violations_pending_before_activation_mapping_invalidate_plugin_content() {
        let directory = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(directory.path());
        let state = LateViolationState::default();
        state.set_store(store.clone());
        state.late_violation("activation-1", "service:workspace.readFile");
        state.record_activation("activation-1", "plugin-specifier", "package-hash");
        assert_eq!(
            store.late_violations_for("plugin-specifier", "package-hash"),
            ["service:workspace.readFile"]
        );
    }

    #[test]
    fn valid_guard_notify_invalidates_the_activation_package() {
        let directory = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(directory.path());
        let state = LateViolationState::default();
        state.set_store(store.clone());
        state.record_activation("activation-1", "plugin-specifier", "package-hash");
        process_guard_notify(
            &state,
            &json!({
                "event": "guard/lateViolation",
                "args": [{"activationId": "activation-1", "violation": "service:workspace.readFile"}],
            }),
        );
        assert_eq!(
            store.late_violations_for("plugin-specifier", "package-hash"),
            ["service:workspace.readFile"]
        );
    }

    #[test]
    fn malformed_guard_notify_distrusts_the_worker_run_until_exit() {
        let directory = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(directory.path());
        let state = LateViolationState::default();
        state.set_store(store.clone());
        state.record_activation("activation-1", "plugin-specifier", "package-hash");
        process_guard_notify(
            &state,
            &json!({"event": "guard/lateViolation", "args": [{"activationId": "activation-1"}]}),
        );
        assert_eq!(
            store.late_violations_for("plugin-specifier", "package-hash"),
            [MALFORMED_GUARD_FRAME_VIOLATION]
        );
        state.record_activation("activation-2", "same-run-plugin", "same-run-hash");
        assert_eq!(
            store.late_violations_for("same-run-plugin", "same-run-hash"),
            [MALFORMED_GUARD_FRAME_VIOLATION]
        );
        state.worker_exited();
        state.record_activation("activation-3", "next-run-plugin", "next-run-hash");
        assert!(
            store
                .late_violations_for("next-run-plugin", "next-run-hash")
                .is_empty()
        );
    }

    #[test]
    fn worker_late_violation_notify_invalidates_plugin_content() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let directory = tempfile::tempdir().unwrap();
                let package = directory.path().join("package");
                std::fs::create_dir_all(&package).unwrap();
                std::fs::write(
                    package.join("package.json"),
                    r#"{"name":"late","version":"1.0.0","type":"module","main":"./late.mjs"}"#,
                )
                .unwrap();
                let plugin = package.join("late.mjs");
                std::fs::write(
                    &plugin,
                    r#"
export function apply(ctx) {
  setTimeout(() => {
    ctx.on('session/created', () => {});
  }, 0);
}
"#,
                )
                .unwrap();
                let profile = directory.path().join("profile");
                let bridge = NodeJsBridgeDiet::new(Arc::new(NodeJsBridge::default()))
                    .with_lazy_recordings(profile);
                let activation = bridge
                    .activate_plugin(
                        &JsPluginSpec::new("late", plugin.to_string_lossy().into_owned())
                            .with_base_url(package.to_string_lossy().into_owned()),
                        &EvalScope::default(),
                    )
                    .await
                    .unwrap();
                let store = bridge.lazy_recordings.clone().unwrap();
                let (specifier, package_content_hash) = cached_recording_package_identity(
                    &store,
                    &plugin.to_string_lossy(),
                    Some(package.to_string_lossy().as_ref()),
                )
                .unwrap();
                let mut violations = Vec::new();
                for _ in 0..200 {
                    violations = store.late_violations_for(&specifier, &package_content_hash);
                    if violations
                        .iter()
                        .any(|violation| violation == "ctx.on:session/created")
                    {
                        break;
                    }
                    dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                bridge
                    .dispose_plugin(&activation.activation_id)
                    .await
                    .unwrap();
                bridge.shutdown().await.unwrap();
                assert!(
                    violations
                        .iter()
                        .any(|violation| violation == "ctx.on:session/created"),
                    "late violation did not reach the recording store: {violations:?}"
                );
            });
    }

    #[test]
    fn recording_scope_uses_stable_preset_identity_or_rejects_random_only_scopes() {
        assert_eq!(
            recording_routing_scope(&EvalScope::default()),
            RecordingRoutingScope::Unscoped
        );
        let random_only = EvalScope::default()
            .with_service(PRESET_REGISTRATION_SCOPE_SERVICE, Value::from(7_u64));
        assert_eq!(
            recording_routing_scope(&random_only),
            RecordingRoutingScope::Unmatchable
        );
        let stable = random_only.with_service(
            dsh_boot_app_boot::units::u093a::PRESET_RECORDING_SCOPE_SERVICE,
            Value::from("preset:standard"),
        );
        assert_eq!(
            recording_routing_scope(&stable),
            RecordingRoutingScope::Scoped("preset:standard".to_owned())
        );
    }

    #[test]
    fn collects_index_injections_through_the_desktop_bridge() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let bridge = NodeJsBridgeDiet::new(Arc::new(NodeJsBridge::default()));
                let directory = tempfile::tempdir().unwrap();
                let plugin = directory.path().join("index.mjs");
                std::fs::write(
                    &plugin,
                    r#"
export function apply(ctx) {
  ctx.on('webserver/index-inject', (rows, peer) => {
    rows.push({ kind: 'global', name: 'peer', value: peer.id });
  });
}
"#,
                )
                .unwrap();
                let activation = bridge
                    .activate_plugin(
                        &JsPluginSpec::new("desktop-index", plugin.to_string_lossy().into_owned()),
                        &EvalScope::default(),
                    )
                    .await
                    .unwrap();
                assert_eq!(
                    bridge
                        .collect_desktop_index_injections("desktop")
                        .await
                        .unwrap(),
                    vec![json!({ "kind": "global", "name": "peer", "value": "desktop" })],
                );
                bridge
                    .dispose_plugin(&activation.activation_id)
                    .await
                    .unwrap();
                bridge.shutdown().await.unwrap();
            });
    }

    #[test]
    fn evaluates_shipped_profile_expressions() {
        let scope = EvalScope::default()
            .with_dsh_home("/tmp/dsh-home")
            .with_cwd("/tmp/work")
            .with_env("DSH_PERMISSION_MODE", "danger-full-access")
            .with_service("profileContext", json!({"name":"desktop"}));
        assert_eq!(
            eval_known_expression("dshHomePath('sessions')", &scope),
            Some(EvalValue::Value(json!("/tmp/dsh-home/sessions")))
        );
        assert_eq!(
            eval_known_expression(
                "(process.env.DSH_PERMISSION_MODE ?? 'workspace-write') === 'danger-full-access' ? 'never' : 'ask'",
                &scope
            ),
            Some(EvalValue::Value(json!("never")))
        );
        assert_eq!(
            eval_known_expression("!ctx.get('profileContext')", &scope),
            Some(EvalValue::Value(json!(false)))
        );
    }
}
