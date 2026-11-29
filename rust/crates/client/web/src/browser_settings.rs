//! Browser settings persistence contracts mirrored from the TypeScript oracle.
//!
//! The welcome notice constants are the shell-owned consumer surface. The
//! mirror and write-queue types below are the oracle `ConfigFormController`
//! mutation contract factored so browser shells cannot invent a second write
//! ordering: writes are FIFO per namespace, fenced by the newest accepted
//! revision, only the latest settlement is folded live, and only the latest
//! refusal performs a recovery describe. Retained documents and queued values
//! use the same hard browser memory budgets as the platform settings lane.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::task::{Context, Poll};

use futures::channel::oneshot;
use futures::future::{FutureExt, LocalBoxFuture, Shared, poll_fn};
use serde_json::{Value, json};

use crate::webclient::settings::{
    BrowserSettingsRemote, BrowserUnaryRemote, MAX_PENDING_SETTINGS_WRITES,
    MAX_SETTINGS_MUTATION_VALUE_BYTES, SettingsDescribeValue, SettingsNamespaceView,
    SettingsPanelError, SettingsPathOp, validate_settings_describe,
};

pub const WELCOME_NOTICE_SETTINGS_NAMESPACE: &str = "ui-settings-general";
pub const WELCOME_NOTICE_ACK_FIELD: &str = "welcomeNoticeVersion";
pub const WELCOME_NOTICE_VERSION: &str = "2026-09-28.1";

/// Read `(namespace available, exact-version acknowledged, revision)` from a
/// `settings/describe` value.
pub fn welcome_projection(value: &Value) -> (bool, bool, Option<u64>) {
    let Some(namespace) =
        value
            .get("namespaces")
            .and_then(Value::as_array)
            .and_then(|namespaces| {
                namespaces.iter().find(|namespace| {
                    namespace.get("ns").and_then(Value::as_str)
                        == Some(WELCOME_NOTICE_SETTINGS_NAMESPACE)
                })
            })
    else {
        return (false, false, None);
    };
    let acknowledged = namespace
        .get("value")
        .and_then(|value| value.get(WELCOME_NOTICE_ACK_FIELD))
        .and_then(Value::as_str)
        == Some(WELCOME_NOTICE_VERSION);
    let revision = namespace.get("revision").and_then(Value::as_u64);
    (true, acknowledged, revision)
}

/// Object-shaped arguments passed as the single `args` object to
/// `settings/mutate`. Typert parameter names are wire contract keys; positional
/// arrays are not accepted by the generated Host endpoint.
pub fn welcome_acknowledge_args(expected_revision: Option<u64>) -> Value {
    let mut args = json!({
        "ns": WELCOME_NOTICE_SETTINGS_NAMESPACE,
        "ops": [{
            "op": "set",
            "path": [WELCOME_NOTICE_ACK_FIELD],
            "value": WELCOME_NOTICE_VERSION,
        }],
    });
    if let Some(revision) = expected_revision {
        args["expectedRevision"] = json!(revision);
    }
    args
}

/// Exact-version readback required before the notice may close.
pub fn welcome_acknowledgement_persisted(namespace: &Value) -> bool {
    namespace
        .get("value")
        .and_then(|value| value.get(WELCOME_NOTICE_ACK_FIELD))
        .and_then(Value::as_str)
        == Some(WELCOME_NOTICE_VERSION)
}

/// Host `settings/describe` outcome. Application refusals stay distinguishable
/// from carrier/protocol failure even though the browser unary adapter flattens
/// both into `SettingsPanelError` at its outer boundary.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsDescribeAnswer {
    Ready(SettingsDescribeValue),
    Refused(SettingsPanelError),
}

/// Host `settings/mutate` outcome. `Refused` is the oracle's `response.ok =
/// false` path and therefore participates in recovery; a carrier/protocol error
/// remains `Err` and does not fabricate a recovery write-read cycle.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsMutationAnswer {
    Accepted(SettingsNamespaceView),
    Refused(SettingsPanelError),
}

/// Settings wire operations needed by the oracle mirror/write queue.
#[async_trait::async_trait(?Send)]
pub trait OracleSettingsWire {
    async fn describe(&self) -> Result<SettingsDescribeAnswer, SettingsPanelError>;
    async fn mutate(
        &self,
        ns: &str,
        ops: &[SettingsPathOp],
        expected_revision: Option<u64>,
    ) -> Result<SettingsMutationAnswer, SettingsPanelError>;
}

fn is_carrier_or_protocol_failure(error: &SettingsPanelError) -> bool {
    matches!(
        error.code.as_str(),
        "gateway/internal" | "gateway/result-invalid"
    ) || error.code.starts_with("transport/")
        || error.code.starts_with("connection/")
}

/// Implement the oracle write face over the canonical unary Remote client.
/// Host application errors keep their Remote code and are refusals; the gateway
/// errors synthesized for carrier loss and malformed results stay errors.
#[async_trait::async_trait(?Send)]
impl<T: BrowserUnaryRemote> OracleSettingsWire for BrowserSettingsRemote<T> {
    async fn describe(&self) -> Result<SettingsDescribeAnswer, SettingsPanelError> {
        match self.settings_describe().await {
            Ok(value) => Ok(SettingsDescribeAnswer::Ready(value)),
            Err(error) if is_carrier_or_protocol_failure(&error) => Err(error),
            Err(error) => Ok(SettingsDescribeAnswer::Refused(error)),
        }
    }

    async fn mutate(
        &self,
        ns: &str,
        ops: &[SettingsPathOp],
        expected_revision: Option<u64>,
    ) -> Result<SettingsMutationAnswer, SettingsPanelError> {
        match self.settings_mutate(ns, ops, expected_revision).await {
            Ok(view) => Ok(SettingsMutationAnswer::Accepted(view)),
            Err(error) if is_carrier_or_protocol_failure(&error) => Err(error),
            Err(error) => Ok(SettingsMutationAnswer::Refused(error)),
        }
    }
}

/// Publication status of the shared settings describe mirror.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsMirrorStatus {
    #[default]
    Idle,
    Loading,
    Ready,
}

/// Immutable mirror snapshot consumed by every browser settings surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingsMirrorSnapshot {
    pub status: SettingsMirrorStatus,
    pub view: Option<SettingsDescribeValue>,
    pub error: Option<String>,
}

struct MirrorState {
    snapshot: SettingsMirrorSnapshot,
    in_flight: bool,
    rerun: bool,
    generation: u64,
    completion: u64,
    wakers: Vec<std::task::Waker>,
    listeners: BTreeMap<u64, Rc<dyn Fn()>>,
    next_listener: u64,
}

impl Default for MirrorState {
    fn default() -> Self {
        Self {
            snapshot: SettingsMirrorSnapshot::default(),
            in_flight: false,
            rerun: false,
            generation: 0,
            completion: 0,
            wakers: Vec::new(),
            listeners: BTreeMap::new(),
            next_listener: 0,
        }
    }
}

fn wake_waiters(wakers: &mut Vec<std::task::Waker>) {
    for waker in wakers.drain(..) {
        waker.wake();
    }
}

const MAX_SETTINGS_MIRROR_SUBSCRIBERS: usize = 64;

/// RAII removal of one mirror listener. Listeners are owned subscriptions, not
/// process-global state; dropping this guard is the disposer required by the
/// oracle snapshot-store contract.
pub struct SettingsMirrorSubscription {
    state: Rc<RefCell<MirrorState>>,
    id: u64,
}

impl Drop for SettingsMirrorSubscription {
    fn drop(&mut self) {
        self.state.borrow_mut().listeners.remove(&self.id);
    }
}

/// Shared Host settings document mirror. It serializes describe reads, coalesces
/// invalidations into one rerun, and folds only write answers into an already
/// held document. A write answer never materializes a partial document.
pub struct SettingsDescribeMirror {
    transport: Rc<dyn OracleSettingsWire>,
    state: Rc<RefCell<MirrorState>>,
}

impl Clone for SettingsDescribeMirror {
    fn clone(&self) -> Self {
        Self {
            transport: self.transport.clone(),
            state: self.state.clone(),
        }
    }
}

impl SettingsDescribeMirror {
    pub fn new<T: OracleSettingsWire + 'static>(transport: Rc<T>) -> Self {
        let transport: Rc<dyn OracleSettingsWire> = transport;
        Self {
            transport,
            state: Rc::new(RefCell::new(MirrorState::default())),
        }
    }

    /// Observe every committed mirror publication. At most 64 live listeners
    /// are accepted so a registration leak cannot grow browser memory without
    /// bound; listener panics are contained exactly like the oracle store's
    /// subscriber isolation, keeping later listeners and writes usable.
    pub fn subscribe(
        &self,
        listener: Rc<dyn Fn()>,
    ) -> Result<SettingsMirrorSubscription, SettingsPanelError> {
        let mut state = self.state.borrow_mut();
        if state.listeners.len() >= MAX_SETTINGS_MIRROR_SUBSCRIBERS {
            return Err(bounded_failure(
                "settings mirror subscribers",
                MAX_SETTINGS_MIRROR_SUBSCRIBERS,
                state.listeners.len() + 1,
            ));
        }
        let id = state.next_listener;
        state.next_listener = state.next_listener.wrapping_add(1);
        state.listeners.insert(id, listener);
        Ok(SettingsMirrorSubscription {
            state: self.state.clone(),
            id,
        })
    }

    fn publish(&self, update: impl FnOnce(&mut SettingsMirrorSnapshot)) {
        let listeners = {
            let mut state = self.state.borrow_mut();
            update(&mut state.snapshot);
            state.listeners.values().cloned().collect::<Vec<_>>()
        };
        for listener in listeners {
            let _ = catch_unwind(AssertUnwindSafe(|| listener()));
        }
    }

    pub fn snapshot(&self) -> SettingsMirrorSnapshot {
        self.state.borrow().snapshot.clone()
    }

    pub fn namespace_revision(&self, ns: &str) -> Option<u64> {
        self.state
            .borrow()
            .snapshot
            .view
            .as_ref()?
            .namespaces
            .iter()
            .find(|namespace| namespace.ns == ns)
            .map(|namespace| namespace.revision)
    }

    /// Resolve once an answer is held, reading only from the oracle `idle`
    /// state. A held error without an answer also returns to `idle`, matching
    /// the TypeScript mirror's retry behavior.
    pub async fn ensure(&self) {
        let waiting = {
            let state = self.state.borrow();
            state.in_flight.then_some(state.completion)
        };
        if let Some(completion) = waiting {
            wait_for_mirror_completion(self.state.clone(), completion).await;
            return;
        }
        if self.state.borrow().snapshot.status == SettingsMirrorStatus::Idle {
            self.load().await;
        }
    }

    /// Refresh the document. Calls landing while one read is in flight mark a
    /// single rerun and then wait for the full freshness loop to settle.
    pub async fn load(&self) {
        enum Role {
            Driver,
            Waiter(u64),
        }
        let role = {
            let mut state = self.state.borrow_mut();
            if state.in_flight {
                state.rerun = true;
                Role::Waiter(state.completion)
            } else {
                state.in_flight = true;
                Role::Driver
            }
        };
        match role {
            Role::Driver => {
                self.run_reads().await;
                let mut state = self.state.borrow_mut();
                state.in_flight = false;
                state.completion = state.completion.wrapping_add(1);
                wake_waiters(&mut state.wakers);
            }
            Role::Waiter(completion) => {
                wait_for_mirror_completion(self.state.clone(), completion).await;
            }
        }
    }

    /// Fold one accepted write view into the held document, invalidating every
    /// describe read that may have started before that write committed. Returns
    /// `false` when no complete document is held yet; the write is still an
    /// invalidation, but no partial document is published.
    pub fn accept_view(&self, view: SettingsNamespaceView) -> Result<bool, SettingsPanelError> {
        let mut state = self.state.borrow_mut();
        state.generation = state.generation.wrapping_add(1);
        if state.in_flight {
            state.rerun = true;
        }
        let Some(document) = state.snapshot.view.clone() else {
            return Ok(false);
        };
        let mut namespaces = document.namespaces.clone();
        if let Some(existing) = namespaces
            .iter_mut()
            .find(|namespace| namespace.ns == view.ns)
        {
            *existing = view;
        } else {
            namespaces.push(view);
        }
        let next = SettingsDescribeValue {
            namespaces,
            ..document
        };
        validate_settings_describe(&next)?;
        drop(state);
        self.publish(|snapshot| snapshot.view = Some(next));
        Ok(true)
    }

    async fn run_reads(&self) {
        loop {
            if self.state.borrow().snapshot.status == SettingsMirrorStatus::Idle {
                self.publish(|snapshot| snapshot.status = SettingsMirrorStatus::Loading);
            }
            let generation = {
                let mut state = self.state.borrow_mut();
                state.rerun = false;
                state.generation = state.generation.wrapping_add(1);
                state.generation
            };
            let outcome = match self.transport.describe().await {
                Ok(SettingsDescribeAnswer::Ready(view)) => validate_settings_describe(&view)
                    .map(|_| view)
                    .map_err(|error| error.message),
                Ok(SettingsDescribeAnswer::Refused(error)) => Err(error.message),
                Err(error) => Err(error.message),
            };
            let current_generation = self.state.borrow().generation;
            if generation == current_generation {
                match outcome {
                    Ok(view) => {
                        self.publish(|snapshot| {
                            *snapshot = SettingsMirrorSnapshot {
                                status: SettingsMirrorStatus::Ready,
                                view: Some(view),
                                error: None,
                            };
                        });
                    }
                    Err(message) => {
                        let has_view = self.state.borrow().snapshot.view.is_some();
                        self.publish(|snapshot| {
                            snapshot.status = if has_view {
                                SettingsMirrorStatus::Ready
                            } else {
                                SettingsMirrorStatus::Idle
                            };
                            snapshot.error = Some(message);
                        });
                    }
                }
            }
            if !self.state.borrow().rerun {
                break;
            }
        }
    }
}

async fn wait_for_mirror_completion(state: Rc<RefCell<MirrorState>>, completion: u64) {
    poll_fn(move |cx: &mut Context<'_>| {
        let mut state = state.borrow_mut();
        if state.completion != completion && !state.in_flight {
            Poll::Ready(())
        } else {
            if !state.wakers.iter().any(|waker| waker.will_wake(cx.waker())) {
                state.wakers.push(cx.waker().clone());
            }
            Poll::Pending
        }
    })
    .await;
}

fn json_size(value: &Value) -> usize {
    serde_json::to_string(value).map_or(usize::MAX, |text| text.len())
}

fn bounded_failure(kind: &str, limit: usize, actual: usize) -> SettingsPanelError {
    SettingsPanelError::new(
        "browser/settings-memory-budget",
        format!("{kind} uses {actual} bytes/items, exceeding the browser budget of {limit}"),
    )
}

fn validate_write_ops(ops: &[SettingsPathOp]) -> Result<(), SettingsPanelError> {
    if ops.is_empty() || ops.len() > 32 {
        return Err(SettingsPanelError::new(
            "browser/settings-mutation-invalid",
            "settings mutation requires between 1 and 32 path operations",
        ));
    }
    for op in ops {
        let (path, value) = match op {
            SettingsPathOp::Set { path, value } => (path, Some(value)),
            SettingsPathOp::Unset { path } => (path, None),
        };
        if path.is_empty() || path.len() > 32 || path.iter().any(|part| part.is_empty()) {
            return Err(SettingsPanelError::new(
                "browser/settings-mutation-invalid",
                "settings mutation path must contain 1 to 32 non-empty segments",
            ));
        }
        if let Some(value) = value {
            let bytes = json_size(value);
            if bytes > MAX_SETTINGS_MUTATION_VALUE_BYTES {
                return Err(bounded_failure(
                    "settings mutation value",
                    MAX_SETTINGS_MUTATION_VALUE_BYTES,
                    bytes,
                ));
            }
        }
    }
    Ok(())
}

type ConfigWriteResult = Result<bool, SettingsPanelError>;
type SharedWriteTail = Shared<LocalBoxFuture<'static, ()>>;

#[derive(Default)]
struct ConfigFormState {
    disposed: bool,
    write_generation: u64,
    pending_revision: Option<u64>,
    queued_writes: usize,
    tail: Option<SharedWriteTail>,
}

/// One namespace's oracle-exact ordered settings writes. The form owns no
/// optimistic feature value itself: feature policies publish the user's choice
/// immediately, while this controller guarantees durable ordering and the shared
/// mirror publication that reconciles accepted Host state.
pub struct ConfigFormWriteOracle {
    namespace: String,
    mirror: SettingsDescribeMirror,
    transport: Rc<dyn OracleSettingsWire>,
    state: Rc<RefCell<ConfigFormState>>,
}

impl Clone for ConfigFormWriteOracle {
    fn clone(&self) -> Self {
        Self {
            namespace: self.namespace.clone(),
            mirror: self.mirror.clone(),
            transport: self.transport.clone(),
            state: self.state.clone(),
        }
    }
}

impl ConfigFormWriteOracle {
    pub fn new(namespace: impl Into<String>, mirror: SettingsDescribeMirror) -> Self {
        let transport = mirror.transport.clone();
        Self {
            namespace: namespace.into(),
            mirror,
            transport,
            state: Rc::new(RefCell::new(ConfigFormState::default())),
        }
    }

    pub async fn set(&self, field: &str, value: Value) -> ConfigWriteResult {
        self.mutate(
            vec![SettingsPathOp::Set {
                path: vec![field.to_owned()],
                value,
            }],
            None,
        )
        .await
    }

    pub async fn unset(&self, field: &str) -> ConfigWriteResult {
        self.mutate(
            vec![SettingsPathOp::Unset {
                path: vec![field.to_owned()],
            }],
            None,
        )
        .await
    }

    /// Queue one atomic namespace mutation. The operation list is owned at this
    /// boundary; its revision fence is computed only when the FIFO operation
    /// reaches the wire, after any accepted predecessor revision is known. The
    /// shared tail mirrors the oracle promise chain: each caller settles after
    /// its own write instead of waiting for unrelated queued successors.
    pub async fn mutate(
        &self,
        ops: Vec<SettingsPathOp>,
        expected_revision: Option<u64>,
    ) -> ConfigWriteResult {
        validate_write_ops(&ops)?;
        let generation = {
            let mut state = self.state.borrow_mut();
            if state.disposed {
                return Ok(false);
            }
            if state.queued_writes >= MAX_PENDING_SETTINGS_WRITES {
                return Err(bounded_failure(
                    "pending settings writes",
                    MAX_PENDING_SETTINGS_WRITES,
                    state.queued_writes + 1,
                ));
            }
            state.queued_writes += 1;
            state.write_generation = state.write_generation.wrapping_add(1);
            state.write_generation
        };
        let (respond, receive) = oneshot::channel();
        let this = self.clone();
        let operation = async move {
            let result = if this.state.borrow().disposed {
                Ok(false)
            } else {
                this.execute_write(generation, &ops, expected_revision)
                    .await
            };
            {
                let mut state = this.state.borrow_mut();
                state.queued_writes = state.queued_writes.saturating_sub(1);
                if state.queued_writes == 0 {
                    state.tail = None;
                }
            }
            let _ = respond.send(result);
        }
        .boxed_local();
        let task = {
            let mut state = self.state.borrow_mut();
            let task = if let Some(tail) = state.tail.clone() {
                async move {
                    tail.await;
                    operation.await;
                }
                .boxed_local()
                .shared()
            } else {
                operation.shared()
            };
            state.tail = Some(task.clone());
            task
        };
        task.await;
        receive.await.map_err(|_| {
            SettingsPanelError::new(
                "gateway/internal",
                "settings write queue stopped before answering the caller",
            )
        })?
    }

    /// Stop queued operations and wait for the write already crossing the wire
    /// to settle. Disposal never cancels a Host mutation whose outcome is
    /// unknown, matching the oracle's quiescence contract.
    pub async fn dispose(&self) {
        let tail = {
            let mut state = self.state.borrow_mut();
            state.disposed = true;
            state.write_generation = state.write_generation.wrapping_add(1);
            state.tail.clone()
        };
        if let Some(tail) = tail {
            tail.await;
        }
    }

    async fn execute_write(
        &self,
        generation: u64,
        ops: &[SettingsPathOp],
        expected_revision: Option<u64>,
    ) -> ConfigWriteResult {
        let pending_revision = self.state.borrow().pending_revision;
        let revision = expected_revision
            .or(pending_revision)
            .or_else(|| self.mirror.namespace_revision(&self.namespace));
        let response = self.transport.mutate(&self.namespace, ops, revision).await;
        match response {
            Err(error) => Err(error),
            Ok(SettingsMutationAnswer::Refused(_error)) => {
                let latest = {
                    let state = self.state.borrow();
                    !state.disposed && generation == state.write_generation
                };
                if latest {
                    self.state.borrow_mut().pending_revision = None;
                    self.mirror.load().await;
                }
                Ok(false)
            }
            Ok(SettingsMutationAnswer::Accepted(view)) => {
                let (latest, disposed) = {
                    let state = self.state.borrow();
                    (generation == state.write_generation, state.disposed)
                };
                if disposed {
                    return Ok(true);
                }
                if latest {
                    self.state.borrow_mut().pending_revision = None;
                    self.mirror.accept_view(view)?;
                } else {
                    self.state.borrow_mut().pending_revision = Some(view.revision);
                }
                Ok(true)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::channel::oneshot;
    use futures::executor::LocalPool;
    use futures::task::LocalSpawnExt;
    use serde_json::json;
    use std::collections::VecDeque;

    #[test]
    fn projection_requires_exact_version_and_namespace() {
        assert_eq!(
            welcome_projection(&json!({"namespaces": []})),
            (false, false, None)
        );
        assert_eq!(
            welcome_projection(
                &json!({"namespaces": [{"ns": WELCOME_NOTICE_SETTINGS_NAMESPACE, "revision": 7, "value": {"welcomeNoticeVersion": "old"}}]})
            ),
            (true, false, Some(7))
        );
        assert_eq!(
            welcome_projection(
                &json!({"namespaces": [{"ns": WELCOME_NOTICE_SETTINGS_NAMESPACE, "revision": 7, "value": {"welcomeNoticeVersion": WELCOME_NOTICE_VERSION}}]})
            ),
            (true, true, Some(7))
        );
    }

    #[test]
    fn mutation_args_match_settings_wire_contract() {
        assert_eq!(
            welcome_acknowledge_args(Some(7)),
            json!({
                "ns": "ui-settings-general",
                "ops": [{"op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1"}],
                "expectedRevision": 7,
            })
        );
        assert_eq!(
            welcome_acknowledge_args(None),
            json!({
                "ns": "ui-settings-general",
                "ops": [{"op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1"}],
            })
        );
    }

    #[test]
    fn http_success_is_not_acknowledgement_without_exact_readback() {
        assert!(!welcome_acknowledgement_persisted(&json!({"value": {}})));
        assert!(welcome_acknowledgement_persisted(
            &json!({"value": {"welcomeNoticeVersion": WELCOME_NOTICE_VERSION}})
        ));
    }

    type MutationResult = Result<SettingsMutationAnswer, SettingsPanelError>;
    type DescribeResult = Result<SettingsDescribeAnswer, SettingsPanelError>;

    struct ScriptedWire {
        describe_results: RefCell<VecDeque<DescribeResult>>,
        describe_receivers: RefCell<VecDeque<oneshot::Receiver<DescribeResult>>>,
        mutation_receivers: RefCell<VecDeque<oneshot::Receiver<MutationResult>>>,
        describe_calls: RefCell<usize>,
        mutation_calls: RefCell<Vec<(String, Vec<SettingsPathOp>, Option<u64>)>>,
    }

    impl ScriptedWire {
        fn new() -> Self {
            Self {
                describe_results: RefCell::new(VecDeque::new()),
                describe_receivers: RefCell::new(VecDeque::new()),
                mutation_receivers: RefCell::new(VecDeque::new()),
                describe_calls: RefCell::new(0),
                mutation_calls: RefCell::new(Vec::new()),
            }
        }

        fn push_describe(&self, value: SettingsDescribeValue) {
            self.describe_results
                .borrow_mut()
                .push_back(Ok(SettingsDescribeAnswer::Ready(value)));
        }

        fn push_describe_receiver(&self, receiver: oneshot::Receiver<DescribeResult>) {
            self.describe_receivers.borrow_mut().push_back(receiver);
        }

        fn push_mutation_receiver(&self, receiver: oneshot::Receiver<MutationResult>) {
            self.mutation_receivers.borrow_mut().push_back(receiver);
        }
    }

    #[async_trait::async_trait(?Send)]
    impl OracleSettingsWire for ScriptedWire {
        async fn describe(&self) -> DescribeResult {
            *self.describe_calls.borrow_mut() += 1;
            if let Some(receiver) = self.describe_receivers.borrow_mut().pop_front() {
                return receiver.await.unwrap_or_else(|_| {
                    Err(SettingsPanelError::new(
                        "test/cancelled",
                        "describe cancelled",
                    ))
                });
            }
            self.describe_results
                .borrow_mut()
                .pop_front()
                .unwrap_or_else(|| {
                    Err(SettingsPanelError::new(
                        "test/empty",
                        "no scripted describe",
                    ))
                })
        }

        async fn mutate(
            &self,
            ns: &str,
            ops: &[SettingsPathOp],
            expected_revision: Option<u64>,
        ) -> MutationResult {
            self.mutation_calls
                .borrow_mut()
                .push((ns.to_owned(), ops.to_vec(), expected_revision));
            let receiver = self
                .mutation_receivers
                .borrow_mut()
                .pop_front()
                .expect("scripted mutation receiver");
            receiver.await.unwrap_or_else(|_| {
                Err(SettingsPanelError::new(
                    "test/cancelled",
                    "mutation cancelled",
                ))
            })
        }
    }

    fn describe_with(ns: &str, value: Value, revision: u64) -> SettingsDescribeValue {
        SettingsDescribeValue {
            writable: true,
            has_document: true,
            namespaces: vec![SettingsNamespaceView {
                ns: ns.to_owned(),
                value,
                revision,
                ..SettingsNamespaceView::default()
            }],
        }
    }

    fn accepted(ns: &str, value: Value, revision: u64) -> MutationResult {
        Ok(SettingsMutationAnswer::Accepted(SettingsNamespaceView {
            ns: ns.to_owned(),
            value,
            revision,
            ..SettingsNamespaceView::default()
        }))
    }

    fn refused() -> MutationResult {
        Ok(SettingsMutationAnswer::Refused(SettingsPanelError::new(
            "settings/conflict",
            "settings changed while the write was pending",
        )))
    }

    #[test]
    fn superseded_success_is_not_folded_but_fences_the_next_write() {
        let wire = Rc::new(ScriptedWire::new());
        wire.push_describe(describe_with("ui-test", json!({"preference":"system"}), 4));
        let mirror = SettingsDescribeMirror::new(wire.clone());
        futures::executor::block_on(mirror.load());
        let form = ConfigFormWriteOracle::new("ui-test", mirror.clone());
        let (first_tx, first_rx) = oneshot::channel();
        let (second_tx, second_rx) = oneshot::channel();
        wire.push_mutation_receiver(first_rx);
        wire.push_mutation_receiver(second_rx);

        let mut pool = LocalPool::new();
        let spawner = pool.spawner();
        let results = Rc::new(RefCell::new(Vec::new()));
        spawner
            .spawn_local({
                let form = form.clone();
                let results = results.clone();
                async move {
                    let result = form.set("preference", json!("dark")).await;
                    results.borrow_mut().push(("first", result));
                }
            })
            .unwrap();
        pool.run_until_stalled();
        spawner
            .spawn_local({
                let form = form.clone();
                let results = results.clone();
                async move {
                    let result = form.set("preference", json!("light")).await;
                    results.borrow_mut().push(("second", result));
                }
            })
            .unwrap();
        pool.run_until_stalled();
        assert_eq!(wire.mutation_calls.borrow().len(), 1);
        assert_eq!(wire.mutation_calls.borrow()[0].2, Some(4));

        first_tx
            .send(accepted("ui-test", json!({"preference":"dark"}), 5))
            .unwrap();
        pool.run_until_stalled();
        assert_eq!(wire.mutation_calls.borrow().len(), 2);
        assert_eq!(wire.mutation_calls.borrow()[1].2, Some(5));
        assert_eq!(
            mirror.snapshot().view.as_ref().unwrap().namespaces[0].value,
            json!({"preference":"system"})
        );

        second_tx
            .send(accepted("ui-test", json!({"preference":"light"}), 6))
            .unwrap();
        pool.run_until_stalled();
        assert_eq!(
            mirror.snapshot().view.as_ref().unwrap().namespaces[0].value,
            json!({"preference":"light"})
        );
        assert_eq!(
            mirror.snapshot().view.as_ref().unwrap().namespaces[0].revision,
            6
        );
        assert_eq!(results.borrow().len(), 2);
        assert_eq!(results.borrow()[0].0, "first");
        assert_eq!(results.borrow()[1].0, "second");
        assert!(
            results
                .borrow()
                .iter()
                .all(|(_, result)| matches!(result, Ok(true)))
        );
    }

    #[test]
    fn only_latest_refusal_recovers_describe() {
        let wire = Rc::new(ScriptedWire::new());
        let mirror = SettingsDescribeMirror::new(wire.clone());
        mirror.state.borrow_mut().snapshot = SettingsMirrorSnapshot {
            status: SettingsMirrorStatus::Ready,
            view: Some(describe_with("ui-test", json!({"preference":"system"}), 2)),
            error: None,
        };
        wire.push_describe(describe_with("ui-test", json!({"preference":"light"}), 3));
        let form = ConfigFormWriteOracle::new("ui-test", mirror.clone());
        let (first_tx, first_rx) = oneshot::channel();
        let (second_tx, second_rx) = oneshot::channel();
        wire.push_mutation_receiver(first_rx);
        wire.push_mutation_receiver(second_rx);

        let mut pool = LocalPool::new();
        let spawner = pool.spawner();
        spawner
            .spawn_local({
                let form = form.clone();
                async move {
                    let _ = form.set("preference", json!("dark")).await;
                }
            })
            .unwrap();
        pool.run_until_stalled();
        spawner
            .spawn_local({
                let form = form.clone();
                async move {
                    let _ = form.set("preference", json!("light")).await;
                }
            })
            .unwrap();
        pool.run_until_stalled();
        first_tx.send(refused()).unwrap();
        pool.run_until_stalled();
        assert_eq!(*wire.describe_calls.borrow(), 0);
        second_tx.send(refused()).unwrap();
        pool.run_until_stalled();
        assert_eq!(*wire.describe_calls.borrow(), 1);
        assert_eq!(
            mirror.snapshot().view.as_ref().unwrap().namespaces[0].value,
            json!({"preference":"light"})
        );
    }

    #[test]
    fn write_answer_invalidates_stale_initial_describe_and_reruns() {
        let wire = Rc::new(ScriptedWire::new());
        let mirror = SettingsDescribeMirror::new(wire.clone());
        let form = ConfigFormWriteOracle::new("ui-test", mirror.clone());
        let (initial_describe_tx, initial_describe_rx) = oneshot::channel();
        wire.push_describe_receiver(initial_describe_rx);
        wire.push_describe(describe_with("ui-test", json!({"preference":"dark"}), 2));
        let (write_tx, write_rx) = oneshot::channel();
        wire.push_mutation_receiver(write_rx);

        let mut pool = LocalPool::new();
        let spawner = pool.spawner();
        spawner
            .spawn_local({
                let mirror = mirror.clone();
                async move {
                    mirror.load().await;
                }
            })
            .unwrap();
        pool.run_until_stalled();
        spawner
            .spawn_local({
                let form = form.clone();
                async move {
                    let _ = form.set("preference", json!("dark")).await;
                }
            })
            .unwrap();
        pool.run_until_stalled();
        assert_eq!(wire.mutation_calls.borrow()[0].2, None);
        write_tx
            .send(accepted("ui-test", json!({"preference":"dark"}), 2))
            .unwrap();
        pool.run_until_stalled();
        initial_describe_tx
            .send(Ok(SettingsDescribeAnswer::Ready(describe_with(
                "ui-test",
                json!({"preference":"system"}),
                1,
            ))))
            .unwrap();
        pool.run_until_stalled();
        assert_eq!(*wire.describe_calls.borrow(), 2);
        assert_eq!(
            mirror.snapshot().view.as_ref().unwrap().namespaces[0].value,
            json!({"preference":"dark"})
        );
        assert_eq!(
            mirror.snapshot().view.as_ref().unwrap().namespaces[0].revision,
            2
        );
    }

    #[test]
    fn accepted_write_notifies_live_subscribers_and_disposal_stops_it() {
        let wire = Rc::new(ScriptedWire::new());
        let mirror = SettingsDescribeMirror::new(wire);
        mirror.state.borrow_mut().snapshot = SettingsMirrorSnapshot {
            status: SettingsMirrorStatus::Ready,
            view: Some(describe_with("ui-test", json!({"preference":"system"}), 2)),
            error: None,
        };
        let notifications = Rc::new(RefCell::new(0usize));
        let panic_notifications = Rc::new(RefCell::new(0usize));
        let subscription = mirror
            .subscribe({
                let notifications = notifications.clone();
                Rc::new(move || *notifications.borrow_mut() += 1)
            })
            .unwrap();
        let panic_subscription = mirror
            .subscribe({
                let panic_notifications = panic_notifications.clone();
                Rc::new(move || {
                    *panic_notifications.borrow_mut() += 1;
                    panic!("subscriber failed");
                })
            })
            .unwrap();
        mirror
            .accept_view(SettingsNamespaceView {
                ns: "ui-test".to_owned(),
                value: json!({"preference":"dark"}),
                revision: 3,
                ..SettingsNamespaceView::default()
            })
            .unwrap();
        assert_eq!(*notifications.borrow(), 1);
        assert_eq!(*panic_notifications.borrow(), 1);
        drop(subscription);
        drop(panic_subscription);
        mirror
            .accept_view(SettingsNamespaceView {
                ns: "ui-test".to_owned(),
                value: json!({"preference":"light"}),
                revision: 4,
                ..SettingsNamespaceView::default()
            })
            .unwrap();
        assert_eq!(*notifications.borrow(), 1);
        assert_eq!(*panic_notifications.borrow(), 1);
        assert_eq!(
            mirror.snapshot().view.as_ref().unwrap().namespaces[0].value,
            json!({"preference":"light"})
        );
    }

    #[test]
    fn mutation_validation_bounds_values_and_paths() {
        let wire = Rc::new(ScriptedWire::new());
        let mirror = SettingsDescribeMirror::new(wire);
        let form = ConfigFormWriteOracle::new("ui-test", mirror);
        futures::executor::block_on(async {
            assert!(
                form.mutate(Vec::new(), None).await.unwrap_err().code
                    == "browser/settings-mutation-invalid"
            );
            let oversized = "x".repeat(MAX_SETTINGS_MUTATION_VALUE_BYTES);
            assert!(
                form.set("preference", json!(oversized))
                    .await
                    .unwrap_err()
                    .code
                    == "browser/settings-memory-budget"
            );
        });
    }
}
