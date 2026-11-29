//! Composer block registry, submission policy, and submission analytics.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use dsh_client_store::units::u139b::{FlushMode, ObservableSnapshot, SnapshotStore};
use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_prelude::serde_json::{Value, json};

pub use crate::units::u117a::input_machine::{ComposerSubmitGesture, resolve_submit_mode};
use crate::units::u117a::input_machine::{
    InputSubmitMode, MessageSubmission, MessageSubmissionState, RunMode, SubmissionModel,
};
use crate::units::u117c::content::ComposerBlock;
use crate::units::u119a::service::SnapshotStore as UploadLimitStore;

pub const BUSY_ENTER_FIELD: &str = "busyEnter";
pub const CONVERSATION_SETTINGS_NAMESPACE: &str = "ui-conversation";
pub const DEFAULT_BUSY_ENTER_BEHAVIOR: InputSubmitMode = InputSubmitMode::Queue;
/// Closed settings union accepted at the wire boundary.
pub const BUSY_ENTER_BEHAVIORS: [InputSubmitMode; 2] =
    [InputSubmitMode::Queue, InputSubmitMode::Steer];

/// Per-session composer-block registry (one instance per plugin fiber).
#[derive(Default)]
pub struct ComposerBlockRegistry {
    stores: HashMap<String, Arc<SnapshotStore<Option<ComposerBlock>>>>,
}

impl ComposerBlockRegistry {
    /// Raise or clear this session's block; identical reasons do not republish.
    pub fn set(&mut self, session_id: &str, block: Option<ComposerBlock>) {
        let store = self.store_for(session_id);
        let current = store.get_snapshot();
        if current.as_ref().map(|block| block.reason.as_str())
            == block.as_ref().map(|block| block.reason.as_str())
        {
            return;
        }
        store.set(block);
    }

    /// Resolve the identity-stable block store for one session.
    pub fn store_for(&mut self, session_id: &str) -> Arc<SnapshotStore<Option<ComposerBlock>>> {
        self.stores
            .entry(session_id.to_owned())
            .or_insert_with(|| Arc::new(SnapshotStore::new(None, FlushMode::Sync, None)))
            .clone()
    }

    /// Drop one session's store.
    pub fn forget(&mut self, session_id: &str) {
        self.stores.remove(session_id);
    }

    pub fn len(&self) -> usize {
        self.stores.len()
    }
}

/// Durable conversation settings section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSettings {
    #[serde(default = "default_busy_enter")]
    pub busy_enter: InputSubmitMode,
}

pub fn default_busy_enter() -> InputSubmitMode {
    DEFAULT_BUSY_ENTER_BEHAVIOR
}

/// Decode the volatile settings section. Values outside `queue|steer` fail
/// at the settings boundary; missing sections retain the schema default.
pub fn decode_conversation_settings(value: &Value) -> Result<ConversationSettings, String> {
    dsh_prelude::serde_json::from_value(value.clone())
        .map_err(|error| format!("invalid ui-conversation settings: {error}"))
}

/// Accepted-settings projection used by ConfigForm adapters: malformed or
/// foreign sections are unavailable rather than partially adopted.
pub fn accepted_conversation_settings(value: &Value) -> Option<ConversationSettings> {
    decode_conversation_settings(value).ok()
}

/// Convert the live `modelSelection` projection into the analytics model
/// identity at the instant one composer submission starts. Pending `next`
/// wins over `lastUsed`, and a missing/foreign projection contributes no
/// model exactly like the browser shell's optional spread.
pub fn submission_model_from_projection_json(value: Option<&Value>) -> Option<SubmissionModel> {
    let projection = value?.as_object()?;
    let selection = ["next", "lastUsed"]
        .iter()
        .filter_map(|field| projection.get(*field))
        .find(|selection| selection.is_object())?;
    Some(SubmissionModel {
        provider: selection.get("provider")?.as_str()?.to_owned(),
        name: selection.get("model")?.as_str()?.to_owned(),
        effort: selection
            .get("reasoningEffort")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

/// Facts copied out of session and projection snapshots at submit time.
/// Keeping this conversion pure lets native shell owners preserve the oracle's
/// read-at-submit lifecycle without reimplementing its precedence rules.
#[derive(Clone, Debug, Default)]
pub struct SubmissionStateFacts {
    pub session_id: String,
    pub blank: bool,
    pub running: bool,
    pub plan_active: bool,
    pub goal_active: bool,
    pub agent_preset: Option<String>,
    pub model_projection: Option<Value>,
}

/// Build the immutable message-submission state the input machine attaches to
/// one analytics submission: blank sessions omit `sessionId`, plan outranks
/// goal, and the current model selection is read at submit time.
pub fn message_submission_state(facts: &SubmissionStateFacts) -> MessageSubmissionState {
    MessageSubmissionState {
        session_id: (!facts.blank).then(|| facts.session_id.clone()),
        model: submission_model_from_projection_json(facts.model_projection.as_ref()),
        run_mode: if facts.plan_active {
            RunMode::Plan
        } else if facts.goal_active {
            RunMode::Goal
        } else {
            RunMode::Default
        },
        running: facts.running,
        new_session: facts.blank,
        agent_preset: facts.agent_preset.clone(),
    }
}

/// Host plugin configuration exposed by the oracle plugin. `busyEnter` is
/// volatile and mirrored through the settings form; upload concurrency is a
/// deployment-tunable host setting with default 2.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationHostConfig {
    #[serde(default = "default_busy_enter")]
    pub busy_enter: InputSubmitMode,
    #[serde(default = "default_max_concurrent_file_uploads")]
    pub max_concurrent_file_uploads: u32,
}

pub fn default_max_concurrent_file_uploads() -> u32 {
    2
}

impl Default for ConversationHostConfig {
    fn default() -> Self {
        Self {
            busy_enter: DEFAULT_BUSY_ENTER_BEHAVIOR,
            max_concurrent_file_uploads: default_max_concurrent_file_uploads(),
        }
    }
}

/// Narrow native facade of the settings `ConfigForm` owned by the settings lane.
pub trait ConversationSettingsForm: Send + Sync {
    /// Accepted durable section; absent while the form has not loaded one.
    fn settings_snapshot(&self) -> Option<ConversationSettings>;
    /// Observe form invalidation.
    fn subscribe_settings(
        &self,
        listener: Box<dyn Fn() + Send + Sync>,
    ) -> Box<dyn Fn() + Send + Sync>;
    /// Durable write. It is intentionally infallible at this facade because the
    /// TypeScript call is fire-and-forget (`void host.set`).
    fn set_setting(&self, field: &str, value: InputSubmitMode);
}

/// Busy-Enter preference shared by the composer bar and its settings row.
pub struct ComposerSubmissionPolicy {
    pub busy_enter: Arc<SnapshotStore<InputSubmitMode>>,
    host: Option<Arc<dyn ConversationSettingsForm>>,
    unsubscribe: Option<Box<dyn Fn() + Send + Sync>>,
}

impl ComposerSubmissionPolicy {
    pub fn new(host: Option<Arc<dyn ConversationSettingsForm>>) -> Self {
        let busy_enter = Arc::new(SnapshotStore::new(
            DEFAULT_BUSY_ENTER_BEHAVIOR,
            FlushMode::Sync,
            None,
        ));
        let mut unsubscribe = None;
        if let Some(host) = &host {
            if let Some(section) = host.settings_snapshot() {
                if busy_enter.get_snapshot() != section.busy_enter {
                    busy_enter.set(section.busy_enter);
                }
            }
            let weak_host = Arc::downgrade(host);
            let live = Arc::clone(&busy_enter);
            unsubscribe = Some(host.subscribe_settings(Box::new(move || {
                let Some(host) = weak_host.upgrade() else {
                    return;
                };
                if let Some(section) = host.settings_snapshot() {
                    if live.get_snapshot() != section.busy_enter {
                        live.set(section.busy_enter);
                    }
                }
            })));
        }
        Self {
            busy_enter,
            host,
            unsubscribe,
        }
    }

    /// Release the preference subscription.
    pub fn dispose(&mut self) {
        if let Some(unsubscribe) = self.unsubscribe.take() {
            unsubscribe();
        }
    }

    /// Change busy-state submission behavior; the live value publishes before
    /// the durable write starts. Identical writes are ignored.
    pub fn set_busy_enter(&self, behavior: InputSubmitMode) {
        if self.busy_enter.get_snapshot() == behavior {
            return;
        }
        self.busy_enter.set(behavior);
        if let Some(host) = &self.host {
            host.set_setting(BUSY_ENTER_FIELD, behavior);
        }
    }
}

/// Decode one synced `maxConcurrentFileUploads` JSON value. Browser plugins
/// treat an unsent, malformed, zero, fractional, or negative field as absent:
/// the schema normally prevents those values, but a Host/browser version skew
/// must never zero or crash the upload pump.
pub fn decode_upload_concurrency_value(value: Option<&Value>) -> Option<usize> {
    let value = value?.as_u64()?;
    if value < 1 || value > usize::MAX as u64 {
        return None;
    }
    Some(value as usize)
}

/// JSON wire view of the synced upload-concurrency field. Subscription
/// identity and notification timing stay on the underlying synced reference;
/// only each read is decoded into the typed optional browser value.
pub struct UploadConcurrencyJsonRef {
    inner: Arc<dyn ObservableSnapshot<Option<Value>>>,
}

impl UploadConcurrencyJsonRef {
    pub fn new(inner: Arc<dyn ObservableSnapshot<Option<Value>>>) -> Self {
        Self { inner }
    }
}

impl ObservableSnapshot<Option<usize>> for UploadConcurrencyJsonRef {
    fn get_snapshot(&self) -> Option<usize> {
        decode_upload_concurrency_value(self.inner.get_snapshot().as_ref())
    }

    fn subscribe(&self, listener: Box<dyn Fn() + Send + Sync>) -> Box<dyn Fn() + Send + Sync> {
        self.inner.subscribe(listener)
    }
}

/// Live binding from a synced volatile Config field to the conversation
/// service's upload-limit store.
///
/// The initial read is adopted before the subscription is installed. Every
/// later publication writes the complete optional value, including absence, so
/// a field that stops being sent restores the oracle's fallback limit of two.
/// Raising the limit starts queued uploads through the controller's existing
/// store subscription; lowering it never cancels uploads already in flight.
pub struct UploadConcurrencyBinding {
    unsubscribe: Option<Box<dyn Fn() + Send + Sync>>,
}

impl UploadConcurrencyBinding {
    pub fn new(
        source: Arc<dyn ObservableSnapshot<Option<usize>>>,
        target: UploadLimitStore<Option<usize>>,
    ) -> Self {
        let initial = source.get_snapshot();
        if target.snapshot() != initial {
            target.set(initial);
        }
        let live_source = Arc::clone(&source);
        let unsubscribe = source.subscribe(Box::new(move || {
            let next = live_source.get_snapshot();
            if target.snapshot() != next {
                target.set(next);
            }
        }));
        Self {
            unsubscribe: Some(unsubscribe),
        }
    }

    /// End reconciliation. The last accepted limit remains published, matching
    /// plugin disposal while its service quiesces.
    pub fn dispose(&mut self) {
        if let Some(unsubscribe) = self.unsubscribe.take() {
            unsubscribe();
        }
    }
}

impl Drop for UploadConcurrencyBinding {
    fn drop(&mut self) {
        self.dispose();
    }
}

/// Composition root for Conversation's settings consumers. It mirrors the
/// browser plugin apply ordering: one shared submission policy serves both the
/// composer and its Settings row, while one upload-limit store is passed into
/// `ConversationController` and continuously reconciled from synced Config.
pub struct ConversationSettingsConsumers {
    pub submission_policy: ComposerSubmissionPolicy,
    pub upload_limit: UploadLimitStore<Option<usize>>,
    upload_binding: UploadConcurrencyBinding,
}

impl ConversationSettingsConsumers {
    pub fn new(
        form: Option<Arc<dyn ConversationSettingsForm>>,
        upload_source: Arc<dyn ObservableSnapshot<Option<usize>>>,
    ) -> Self {
        let submission_policy = ComposerSubmissionPolicy::new(form);
        let upload_limit = UploadLimitStore::new(None);
        let upload_binding = UploadConcurrencyBinding::new(upload_source, upload_limit.clone());
        Self {
            submission_policy,
            upload_limit,
            upload_binding,
        }
    }

    pub fn dispose(&mut self) {
        self.submission_policy.dispose();
        self.upload_binding.dispose();
    }
}

impl Drop for ConversationSettingsConsumers {
    fn drop(&mut self) {
        self.dispose();
    }
}

/// Validate Host plugin config at its wire/config boundary.
pub fn decode_conversation_host_config(value: &Value) -> Result<ConversationHostConfig, String> {
    let config: ConversationHostConfig = dsh_prelude::serde_json::from_value(value.clone())
        .map_err(|error| format!("invalid ui-conversation config: {error}"))?;
    if config.max_concurrent_file_uploads < 1 {
        return Err(
            "invalid ui-conversation config: maxConcurrentFileUploads must be at least 1".into(),
        );
    }
    Ok(config)
}

/// Settings presentation registrar owned by the settings lane.
pub trait ConversationSettingsConfigurator: Send + Sync {
    /// Register this plugin's settings form. `auto` is always false in the oracle.
    fn configure(&self, auto: bool);
}

/// Register browser conversation preferences for the injected settings child.
///
/// Cordis injection is owned by the assembly lane; this function is the exact
/// effect body (`settings.configure({ auto: false }, fiber)`) adapted to the
/// narrow effect facade used by the registries.
pub fn apply_conversation_settings(
    ctx: &std::sync::Arc<dyn super::registries::EffectScope>,
    settings: std::sync::Arc<dyn ConversationSettingsConfigurator>,
) -> super::registries::RegistrationDisposer {
    let cleanup = ctx.effect(
        Box::new(move || {
            settings.configure(false);
            Box::new(|| {})
        }),
        "uiConversation.settings.configure",
    );
    super::registries::RegistrationDisposer::new(cleanup)
}

/// Analytics preset category; custom ids never leave the client.
fn analytics_preset(id: &str) -> &'static str {
    match id {
        "cordis" => "creator",
        "ptc" => "ptc",
        "minimal" => "minimal",
        "standard" => "standard",
        _ => "other",
    }
}

/// Narrow product-analytics sink owned by the analytics lane.
pub trait ProductAnalyticsSink {
    fn track(&self, event: &str, payload: BTreeMap<String, Value>, timestamp: u64);
}

/// Report the original message occurrence without reading newer Session facts.
pub fn report_message_submission(
    analytics: Option<&dyn ProductAnalyticsSink>,
    submission: &MessageSubmission,
) {
    let Some(state) = &submission.state else {
        return;
    };
    let Some(analytics) = analytics else { return };
    let mut payload = BTreeMap::new();
    if let Some(session_id) = &state.session_id {
        payload.insert("session_id".into(), json!(session_id));
    }
    if let Some(model) = &state.model {
        payload.insert(
            "model_name".into(),
            json!(format!("{}/{}", model.provider, model.name)),
        );
        if let Some(effort) = &model.effort {
            payload.insert("thinking_effort".into(), json!(effort));
        }
    }
    payload.insert("run_mode".into(), json!(state.run_mode));
    payload.insert(
        "msg_type".into(),
        if state.running {
            json!(submission.mode)
        } else {
            json!("default")
        },
    );
    payload.insert("is_new_session".into(), json!(state.new_session));
    if let Some(preset) = &state.agent_preset {
        payload.insert("agent_preset".into(), json!(analytics_preset(preset)));
    }
    analytics.track("send_button_click", payload, submission.timestamp);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn block_registry_is_identity_stable_and_dedupes_reason() {
        let mut registry = ComposerBlockRegistry::default();
        let store = registry.store_for("s");
        assert!(Arc::ptr_eq(&store, &registry.store_for("s")));
        let notifications = Arc::new(Mutex::new(0usize));
        let count = Arc::clone(&notifications);
        let _unsubscribe = store.subscribe(Box::new(move || *count.lock().unwrap() += 1));
        registry.set(
            "s",
            Some(ComposerBlock {
                reason: "blocked".into(),
            }),
        );
        registry.set(
            "s",
            Some(ComposerBlock {
                reason: "blocked".into(),
            }),
        );
        assert_eq!(*notifications.lock().unwrap(), 1);
        registry.forget("s");
        assert_eq!(registry.len(), 0);
    }

    #[test]
    fn submit_mode_matrix_matches_oracle() {
        use ComposerSubmitGesture::{Accelerated, Enter};
        use InputSubmitMode::{Queue, Steer};
        assert_eq!(resolve_submit_mode(Queue, false, Enter, true), Queue);
        assert_eq!(resolve_submit_mode(Queue, false, Accelerated, true), Queue);
        assert_eq!(resolve_submit_mode(Queue, true, Enter, true), Queue);
        assert_eq!(resolve_submit_mode(Queue, true, Accelerated, true), Steer);
        assert_eq!(resolve_submit_mode(Queue, true, Enter, false), Queue);
        assert_eq!(resolve_submit_mode(Queue, true, Accelerated, false), Queue);
        assert_eq!(resolve_submit_mode(Steer, true, Enter, true), Steer);
        assert_eq!(resolve_submit_mode(Steer, true, Accelerated, true), Queue);
        assert_eq!(resolve_submit_mode(Steer, false, Enter, true), Queue);
        assert_eq!(resolve_submit_mode(Steer, true, Enter, false), Queue);
    }

    struct Form {
        value: Mutex<Option<ConversationSettings>>,
        writes: Mutex<Vec<(String, InputSubmitMode, InputSubmitMode)>>,
        live: Mutex<Option<InputSubmitMode>>,
    }

    impl ConversationSettingsForm for Form {
        fn settings_snapshot(&self) -> Option<ConversationSettings> {
            self.value.lock().unwrap().clone()
        }
        fn subscribe_settings(
            &self,
            _listener: Box<dyn Fn() + Send + Sync>,
        ) -> Box<dyn Fn() + Send + Sync> {
            Box::new(|| {})
        }
        fn set_setting(&self, field: &str, value: InputSubmitMode) {
            self.writes.lock().unwrap().push((
                field.into(),
                value,
                self.live.lock().unwrap().unwrap(),
            ));
        }
    }

    #[test]
    fn policy_publishes_before_durable_write() {
        let form = Arc::new(Form {
            value: Mutex::new(None),
            writes: Mutex::new(vec![]),
            live: Mutex::new(None),
        });
        let facade: Arc<dyn ConversationSettingsForm> = form.clone();
        let policy = ComposerSubmissionPolicy::new(Some(facade));
        *form.live.lock().unwrap() = Some(policy.busy_enter.get_snapshot());
        // Observe publication inside the facade through the live field updated by a subscriber.
        let live_form = Arc::clone(&form);
        let store = Arc::clone(&policy.busy_enter);
        let callback_store = Arc::clone(&store);
        let _unsub = store.subscribe(Box::new(move || {
            *live_form.live.lock().unwrap() = Some(callback_store.get_snapshot())
        }));
        policy.set_busy_enter(InputSubmitMode::Steer);
        assert_eq!(
            form.writes.lock().unwrap().as_slice(),
            [(
                "busyEnter".into(),
                InputSubmitMode::Steer,
                InputSubmitMode::Steer
            )]
        );
    }

    #[test]
    fn upload_concurrency_binding_reconciles_initial_absence_updates_and_dispose() {
        let source = Arc::new(SnapshotStore::new(Some(1usize), FlushMode::Sync, None));
        let target = UploadLimitStore::new(None);
        let mut binding = UploadConcurrencyBinding::new(source.clone(), target.clone());
        assert_eq!(target.snapshot(), Some(1));
        source.set(Some(3));
        assert_eq!(target.snapshot(), Some(3));
        source.set(None);
        assert_eq!(target.snapshot(), None);
        binding.dispose();
        source.set(Some(4));
        assert_eq!(target.snapshot(), None);
    }

    #[test]
    fn settings_consumers_compose_shared_policy_and_live_upload_limit() {
        let source = Arc::new(SnapshotStore::new(Some(2usize), FlushMode::Sync, None));
        let mut consumers = ConversationSettingsConsumers::new(None, source.clone());
        consumers
            .submission_policy
            .set_busy_enter(InputSubmitMode::Steer);
        assert_eq!(
            consumers.submission_policy.busy_enter.get_snapshot(),
            InputSubmitMode::Steer
        );
        assert_eq!(consumers.upload_limit.snapshot(), Some(2));
        source.set(Some(5));
        assert_eq!(consumers.upload_limit.snapshot(), Some(5));
        consumers.dispose();
        source.set(Some(1));
        assert_eq!(consumers.upload_limit.snapshot(), Some(5));
    }

    #[test]
    fn json_upload_ref_decodes_reads_without_changing_subscription_timing() {
        let raw = Arc::new(SnapshotStore::new(Some(json!(2)), FlushMode::Sync, None));
        let typed = Arc::new(UploadConcurrencyJsonRef::new(raw.clone()));
        let target = UploadLimitStore::new(None);
        let _binding = UploadConcurrencyBinding::new(typed, target.clone());
        assert_eq!(target.snapshot(), Some(2));
        raw.set(Some(json!(0)));
        assert_eq!(target.snapshot(), None);
        raw.set(Some(json!(4)));
        assert_eq!(target.snapshot(), Some(4));
    }

    #[test]
    fn upload_binding_suppresses_decoded_unchanged_values() {
        let raw = Arc::new(SnapshotStore::new(Some(json!(0)), FlushMode::Sync, None));
        let typed = Arc::new(UploadConcurrencyJsonRef::new(raw.clone()));
        let target = UploadLimitStore::new(None);
        let notifications = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = notifications.clone();
        let _target_subscription = target.subscribe(move || {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        let _binding = UploadConcurrencyBinding::new(typed, target);
        assert_eq!(notifications.load(std::sync::atomic::Ordering::SeqCst), 0);
        raw.set(Some(json!(-1)));
        assert_eq!(notifications.load(std::sync::atomic::Ordering::SeqCst), 0);
        raw.set(Some(json!(2)));
        assert_eq!(notifications.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn upload_concurrency_wire_decode_accepts_only_positive_integers() {
        assert_eq!(decode_upload_concurrency_value(None), None);
        assert_eq!(decode_upload_concurrency_value(Some(&json!(2))), Some(2));
        for invalid in [json!(0), json!(-1), json!(1.5), json!("2"), json!(null)] {
            assert_eq!(decode_upload_concurrency_value(Some(&invalid)), None);
        }
    }

    #[test]
    fn submission_state_reads_pending_model_and_run_mode_precedence() {
        let facts = SubmissionStateFacts {
            session_id: "s1".into(),
            blank: false,
            running: true,
            plan_active: true,
            goal_active: true,
            agent_preset: Some("preset".into()),
            model_projection: Some(json!({
                "lastUsed": {"provider":"old","model":"old-model"},
                "next": {"provider":"new","model":"new-model","reasoningEffort":"high"},
            })),
        };
        let state = message_submission_state(&facts);
        assert_eq!(state.session_id.as_deref(), Some("s1"));
        assert_eq!(state.run_mode, RunMode::Plan);
        assert_eq!(
            state.model,
            Some(SubmissionModel {
                provider: "new".into(),
                name: "new-model".into(),
                effort: Some("high".into()),
            })
        );
    }

    #[test]
    fn submission_state_uses_last_used_and_omits_blank_session_id() {
        let facts = SubmissionStateFacts {
            session_id: "blank-session".into(),
            blank: true,
            goal_active: true,
            model_projection: Some(json!({
                "next": null,
                "lastUsed": {"provider":"deepseek","model":"chat"},
            })),
            ..SubmissionStateFacts::default()
        };
        let state = message_submission_state(&facts);
        assert_eq!(state.session_id, None);
        assert!(state.new_session);
        assert_eq!(state.run_mode, RunMode::Goal);
        assert_eq!(
            state.model,
            Some(SubmissionModel {
                provider: "deepseek".into(),
                name: "chat".into(),
                effort: None,
            })
        );
        assert_eq!(
            message_submission_state(&SubmissionStateFacts::default()).model,
            None
        );
    }

    struct SubscribingForm {
        value: Mutex<Option<ConversationSettings>>,
        listeners: Arc<Mutex<std::collections::HashMap<usize, Arc<dyn Fn() + Send + Sync>>>>,
        next_listener: Mutex<usize>,
    }

    impl SubscribingForm {
        fn notify(&self) {
            let listeners: Vec<_> = self.listeners.lock().unwrap().values().cloned().collect();
            for listener in listeners {
                listener();
            }
        }
    }

    impl ConversationSettingsForm for SubscribingForm {
        fn settings_snapshot(&self) -> Option<ConversationSettings> {
            self.value.lock().unwrap().clone()
        }

        fn subscribe_settings(
            &self,
            listener: Box<dyn Fn() + Send + Sync>,
        ) -> Box<dyn Fn() + Send + Sync> {
            let id = {
                let mut next = self.next_listener.lock().unwrap();
                *next += 1;
                *next
            };
            self.listeners
                .lock()
                .unwrap()
                .insert(id, Arc::from(listener));
            let listeners = Arc::downgrade(&self.listeners);
            Box::new(move || {
                if let Some(listeners) = listeners.upgrade() {
                    listeners.lock().unwrap().remove(&id);
                }
            })
        }

        fn set_setting(&self, _field: &str, _value: InputSubmitMode) {}
    }

    #[test]
    fn policy_adopts_initial_and_live_accepted_values_until_disposed() {
        let form = Arc::new(SubscribingForm {
            value: Mutex::new(Some(ConversationSettings {
                busy_enter: InputSubmitMode::Steer,
            })),
            listeners: Arc::new(Mutex::new(std::collections::HashMap::new())),
            next_listener: Mutex::new(0),
        });
        let facade: Arc<dyn ConversationSettingsForm> = form.clone();
        let mut policy = ComposerSubmissionPolicy::new(Some(facade));
        assert_eq!(policy.busy_enter.get_snapshot(), InputSubmitMode::Steer);
        assert_eq!(form.listeners.lock().unwrap().len(), 1);

        form.value.lock().unwrap().as_mut().unwrap().busy_enter = InputSubmitMode::Queue;
        form.notify();
        assert_eq!(policy.busy_enter.get_snapshot(), InputSubmitMode::Queue);

        policy.dispose();
        assert!(form.listeners.lock().unwrap().is_empty());
        form.value.lock().unwrap().as_mut().unwrap().busy_enter = InputSubmitMode::Steer;
        form.notify();
        assert_eq!(policy.busy_enter.get_snapshot(), InputSubmitMode::Queue);
    }

    struct SettingsRecorder {
        calls: Mutex<Vec<bool>>,
    }
    impl ConversationSettingsConfigurator for SettingsRecorder {
        fn configure(&self, auto: bool) {
            self.calls.lock().unwrap().push(auto);
        }
    }

    #[test]
    fn host_config_defaults_and_rejects_zero_upload_concurrency() {
        let config = decode_conversation_host_config(&json!({})).unwrap();
        assert_eq!(config.max_concurrent_file_uploads, 2);
        assert_eq!(config.busy_enter, InputSubmitMode::Queue);
        let config = decode_conversation_host_config(&json!({
            "busyEnter":"steer",
            "maxConcurrentFileUploads":3
        }))
        .unwrap();
        assert_eq!(config.busy_enter, InputSubmitMode::Steer);
        assert_eq!(config.max_concurrent_file_uploads, 3);
        assert!(decode_conversation_host_config(&json!({"maxConcurrentFileUploads":0})).is_err());
    }

    #[test]
    fn settings_registration_is_an_effect_and_never_auto_registers() {
        let scope: std::sync::Arc<dyn super::super::registries::EffectScope> =
            std::sync::Arc::new(super::super::registries::LocalEffectScope);
        let settings = std::sync::Arc::new(SettingsRecorder {
            calls: Mutex::new(Vec::new()),
        });
        let registration = apply_conversation_settings(&scope, settings.clone());
        assert_eq!(settings.calls.lock().unwrap().as_slice(), [false]);
        registration.dispose();
        registration.dispose();
        assert_eq!(settings.calls.lock().unwrap().as_slice(), [false]);
    }
}
