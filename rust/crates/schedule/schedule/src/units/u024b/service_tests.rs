//! Oracle cases for the Host management service and delivery runtime.
//!
//! Each case names the TypeScript spec it ports. The stub host supplies the
//! deterministic clock, live Agents, Session headers, and archive state that
//! the oracle obtains from Cordis services, so admission, ordering, durability,
//! and delivery decisions run exactly as they do in a Host.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use super::runtime::{
    BoxVoidFuture, ScheduleAgent, ScheduleCancellation, ScheduleHostFacade, ScheduleMessage,
    ScheduleRuntimeError,
};
use super::service::{ScheduleService, ScheduleServiceError};
use super::storage::{MemoryScheduleStore, ScheduleStore, ScheduleTask};
use crate::units::u024c::cron::{format_four_digit_year_instant, parse_instant_ms};
use crate::units::u024c::types::{
    DeliveryRetentionBounds, ExpectedUpdatedAt, ScheduleConfig, ScheduleCreateRequest,
    ScheduleEditRequest, ScheduleEditResult, ScheduleInputErrorCode, ScheduleListRequest,
    SchedulePatch, ScheduleRecord, ScheduleSessionCreateSpec, ScheduleStatus,
    ScheduleTarget, ScheduleTargetRequest, ScheduleTiming, ScheduleViewResult, SessionId,
};

const START: &str = "2026-01-01T00:00:00.000Z";

fn ms(value: &str) -> i64 {
    parse_instant_ms(value).expect("test instants are canonical")
}

fn iso(value: i64) -> String {
    format_four_digit_year_instant(value).expect("test instants stay in range")
}

fn at(id: &str, scheduled_at: &str) -> ScheduleRecord {
    ScheduleRecord::At {
        id: id.to_owned(),
        title: format!("Task {id}"),
        prompt: format!("Prompt {id}"),
        scheduled_at: scheduled_at.to_owned(),
    }
}

fn every(id: &str, every_seconds: u64, scheduled_at: &str) -> ScheduleRecord {
    ScheduleRecord::Every {
        id: id.to_owned(),
        title: format!("Task {id}"),
        prompt: format!("Prompt {id}"),
        every_seconds,
        scheduled_at: scheduled_at.to_owned(),
    }
}

fn session_task(record: ScheduleRecord, session_id: &str) -> ScheduleTask {
    ScheduleTask {
        record,
        target: ScheduleTarget::Session {
            session_id: session_id.to_owned(),
        },
        involved_session_ids: vec![session_id.to_owned()],
        status: ScheduleStatus::Active,
        created_at: Some(START.to_owned()),
        updated_at: Some(START.to_owned()),
        last_delivery: None,
        delivery_history: crate::units::u024c::types::ScheduleDeliveryHistory {
            records: Vec::new(),
            earlier_records_unavailable: false,
            earlier_records_pruned: false,
        },
        pending_delivery: None,
    }
}

struct StubAgent {
    session_id: SessionId,
    idle: AtomicBool,
    inbox: Mutex<Vec<ScheduleMessage>>,
    delivered: Arc<Mutex<Vec<(String, String)>>>,
}

impl ScheduleAgent for StubAgent {
    fn session_id(&self) -> SessionId {
        self.session_id.clone()
    }

    fn is_idle(&self) -> bool {
        self.idle.load(Ordering::SeqCst)
    }

    fn inbox_contains(&self, message_id: &str) -> bool {
        self.inbox
            .lock()
            .expect("inbox")
            .iter()
            .any(|message| message.id == message_id)
    }

    fn inbox_message(&self, message_id: &str) -> Option<ScheduleMessage> {
        self.inbox
            .lock()
            .expect("inbox")
            .iter()
            .find(|message| message.id == message_id)
            .cloned()
    }

    fn inbox_remove(&self, message_id: &str) {
        self.inbox
            .lock()
            .expect("inbox")
            .retain(|message| message.id != message_id);
    }

    fn followup(&self, message: ScheduleMessage) {
        self.inbox
            .lock()
            .expect("inbox")
            .push(message.clone());
        self.delivered
            .lock()
            .expect("delivered")
            .push((self.session_id.clone(), message.text));
    }

    fn inject(&self, message: ScheduleMessage) {
        self.inbox.lock().expect("inbox").push(message);
    }

    fn when_idle(&self) -> BoxVoidFuture {
        Box::pin(async {})
    }
}

#[derive(Default)]
struct StubHost {
    now: AtomicI64,
    live: Mutex<HashMap<String, Arc<StubAgent>>>,
    depths: Mutex<HashMap<String, u32>>,
    archived: Mutex<HashSet<String>>,
    can_create: AtomicBool,
    /// Whether another scheduler has the tasks.
    elsewhere: AtomicBool,
    flush_ok: AtomicBool,
    changes: AtomicUsize,
    delivered: Arc<Mutex<Vec<(String, String)>>>,
    created: Mutex<Vec<String>>,
    renamed: Mutex<Vec<(String, String)>>,
    warnings: Mutex<Vec<String>>,
}

impl StubHost {
    fn new(now: &str, can_create: bool) -> Arc<Self> {
        let host = Self::default();
        host.now.store(ms(now), Ordering::SeqCst);
        host.can_create.store(can_create, Ordering::SeqCst);
        host.flush_ok.store(true, Ordering::SeqCst);
        Arc::new(host)
    }

    fn set_now(&self, now: i64) {
        self.now.store(now, Ordering::SeqCst);
    }

    fn add_session(self: &Arc<Self>, session_id: &str) -> Arc<StubAgent> {
        let agent = Arc::new(StubAgent {
            session_id: session_id.to_owned(),
            idle: AtomicBool::new(true),
            inbox: Mutex::new(Vec::new()),
            delivered: Arc::clone(&self.delivered),
        });
        self.live
            .lock()
            .expect("live")
            .insert(session_id.to_owned(), Arc::clone(&agent));
        agent
    }

    fn archive(&self, session_id: &str) {
        self.archived
            .lock()
            .expect("archived")
            .insert(session_id.to_owned());
    }

    fn delivered(&self) -> Vec<(String, String)> {
        self.delivered.lock().expect("delivered").clone()
    }

    fn changes(&self) -> usize {
        self.changes.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ScheduleHostFacade for StubHost {
    async fn activate(
        &self,
        session_id: &str,
    ) -> Result<Arc<dyn ScheduleAgent>, ScheduleRuntimeError> {
        self.live
            .lock()
            .expect("live")
            .get(session_id)
            .map(|agent| Arc::clone(agent) as Arc<dyn ScheduleAgent>)
            .ok_or_else(|| ScheduleRuntimeError::SessionNotFound {
                session_id: session_id.to_owned(),
            })
    }

    async fn create_session(
        &self,
        session_id: &str,
        _create: &ScheduleSessionCreateSpec,
    ) -> Result<(), ScheduleRuntimeError> {
        if !self.can_create.load(Ordering::SeqCst) {
            return Err(ScheduleRuntimeError::NoSessionCreationProvider);
        }
        self.created
            .lock()
            .expect("created")
            .push(session_id.to_owned());
        let agent = Arc::new(StubAgent {
            session_id: session_id.to_owned(),
            idle: AtomicBool::new(true),
            inbox: Mutex::new(Vec::new()),
            delivered: Arc::clone(&self.delivered),
        });
        self.live
            .lock()
            .expect("live")
            .insert(session_id.to_owned(), agent);
        Ok(())
    }

    fn live_agent(&self, session_id: &str) -> Option<Arc<dyn ScheduleAgent>> {
        self.live
            .lock()
            .expect("live")
            .get(session_id)
            .map(|agent| Arc::clone(agent) as Arc<dyn ScheduleAgent>)
    }

    fn live_delegation_depth(&self, session_id: &str) -> u32 {
        self.depths
            .lock()
            .expect("depths")
            .get(session_id)
            .copied()
            .unwrap_or(0)
    }

    fn stored_delegation_depth(&self, session_id: &str) -> Result<Option<u32>, String> {
        Ok(self
            .depths
            .lock()
            .expect("depths")
            .get(session_id)
            .copied())
    }

    fn can_create_sessions(&self) -> bool {
        self.can_create.load(Ordering::SeqCst)
    }

    fn archived(&self, session_id: &str) -> bool {
        self.archived
            .lock()
            .expect("archived")
            .contains(session_id)
    }

    async fn flush(&self, _agent: &Arc<dyn ScheduleAgent>) -> bool {
        self.flush_ok.load(Ordering::SeqCst)
    }

    fn session_title(&self, _agent: &Arc<dyn ScheduleAgent>) -> Option<String> {
        None
    }

    fn rename_session(
        &self,
        agent: &Arc<dyn ScheduleAgent>,
        title: &str,
    ) -> Result<(), String> {
        self.renamed
            .lock()
            .expect("renamed")
            .push((agent.session_id(), title.to_owned()));
        Ok(())
    }

    fn emit_changed(&self) {
        self.changes.fetch_add(1, Ordering::SeqCst);
    }

    fn owns_tasks(&self) -> bool {
        !self.elsewhere.load(Ordering::SeqCst)
    }

    fn warn(&self, message: &str) {
        self.warnings
            .lock()
            .expect("warnings")
            .push(message.to_owned());
    }

    fn now_ms(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }
}

struct Harness {
    host: Arc<StubHost>,
    store: Arc<MemoryScheduleStore>,
    service: Arc<ScheduleService>,
}

async fn harness(host: Arc<StubHost>, rows: Vec<ScheduleTask>) -> Harness {
    let store = Arc::new(MemoryScheduleStore::default());
    for row in rows {
        store.put(&row).await.expect("seed row");
    }
    let service = ScheduleService::open(
        Arc::clone(&store) as Arc<dyn ScheduleStore>,
        Arc::clone(&host) as Arc<dyn ScheduleHostFacade>,
        ScheduleConfig {
            delivery_history_days: None,
            delivery_history_records: None,
            new_session_interval_seconds: None,
        },
    )
    .await
    .expect("service opens");
    Harness {
        host,
        store,
        service,
    }
}

/// Let the runtime's spawned drive settle without depending on wall time.
async fn settle(store: &Arc<MemoryScheduleStore>, id: &str) -> Option<ScheduleTask> {
    for _ in 0..4_000 {
        if let Some(task) = store.get(id).await.expect("row read") {
            if task.last_delivery.is_some() {
                return Some(task);
            }
        }
        tokio::task::yield_now().await;
    }
    store.get(id).await.expect("row read")
}

fn create_request(timing: ScheduleTiming, target: Option<ScheduleTargetRequest>) -> ScheduleCreateRequest {
    ScheduleCreateRequest {
        title: "Task".into(),
        prompt: "Prompt".into(),
        timing,
        target,
    }
}

fn input_code(error: ScheduleServiceError) -> (ScheduleInputErrorCode, String) {
    match error {
        ScheduleServiceError::Input(error) => (error.code, error.message),
        other => panic!("expected an input failure, got {other:?}"),
    }
}

#[tokio::test]
async fn create_defaults_to_reserved_new_once_target() {
    // targets.spec.ts: an omitted target reserves one create-once Session.
    let host = StubHost::new(START, true);
    let h = harness(host, Vec::new()).await;
    let now = iso(ms(START) + 3_600_000);
    let entry = h
        .service
        .create(
            create_request(ScheduleTiming::At { at: crate::units::u024c::types::AtInput::Instant(now.clone()) }, None),
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect("creates");
    assert_eq!(entry.record.scheduled_at(), now);
    let ScheduleTarget::NewOnce { session_id, create } = &entry.target else {
        panic!("new_once target expected, got {:?}", entry.target)
    };
    assert!(session_id.starts_with("session-"));
    assert_eq!(create, &ScheduleSessionCreateSpec::default());
    assert_eq!(entry.status, ScheduleStatus::Active);
    assert_eq!(entry.created_at.as_deref(), Some(START));
    assert_eq!(entry.updated_at.as_deref(), Some(START));
    let stored = h
        .store
        .get(entry.record.id())
        .await
        .expect("read")
        .expect("row");
    assert!(stored.delivery_history.records.is_empty());
    assert!(!stored.delivery_history.earlier_records_unavailable);
}

#[tokio::test]
async fn create_rejects_archived_session_target() {
    // targets.spec.ts: an archived Session cannot be a delivery destination.
    let host = StubHost::new(START, true);
    host.archive("session-a");
    let h = harness(host, Vec::new()).await;
    let error = h
        .service
        .create(
            create_request(
                ScheduleTiming::After { after_seconds: 60 },
                Some(ScheduleTargetRequest::Session {
                    session_id: "session-a".into(),
                }),
            ),
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect_err("archived target rejects");
    let (code, message) = input_code(error);
    assert_eq!(code, ScheduleInputErrorCode::InvalidRule);
    assert_eq!(message, "target Session \"session-a\" is archived.");
}

#[tokio::test]
async fn create_rejects_missing_session_target() {
    // targets.spec.ts: a `session` destination must already exist.
    let host = StubHost::new(START, true);
    let h = harness(host, Vec::new()).await;
    let error = h
        .service
        .create(
            create_request(
                ScheduleTiming::After { after_seconds: 60 },
                Some(ScheduleTargetRequest::Session {
                    session_id: "session-missing".into(),
                }),
            ),
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect_err("missing target rejects");
    let (code, message) = input_code(error);
    assert_eq!(code, ScheduleInputErrorCode::InvalidRule);
    assert_eq!(message, "target Session \"session-missing\" does not exist.");
}

#[tokio::test]
async fn create_rejects_delegated_live_target() {
    // targets.spec.ts: subagent routing never receives reminder delivery.
    let host = StubHost::new(START, true);
    host.add_session("session-child");
    host.depths
        .lock()
        .expect("depths")
        .insert("session-child".into(), 1);
    let h = harness(host, Vec::new()).await;
    let error = h
        .service
        .create(
            create_request(
                ScheduleTiming::After { after_seconds: 60 },
                Some(ScheduleTargetRequest::Session {
                    session_id: "session-child".into(),
                }),
            ),
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect_err("delegated target rejects");
    let (code, message) = input_code(error);
    assert_eq!(code, ScheduleInputErrorCode::SubagentSession);
    assert_eq!(
        message,
        "This Session belongs to subagent routing, which never receives reminder delivery."
    );
}

#[tokio::test]
async fn create_rejects_delegated_stored_header_target() {
    // targets.spec.ts: a stored header's delegation depth refuses the target too.
    let host = StubHost::new(START, true);
    host.depths
        .lock()
        .expect("depths")
        .insert("session-stored".into(), 2);
    let h = harness(host, Vec::new()).await;
    let error = h
        .service
        .create(
            create_request(
                ScheduleTiming::After { after_seconds: 60 },
                Some(ScheduleTargetRequest::Session {
                    session_id: "session-stored".into(),
                }),
            ),
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect_err("delegated stored target rejects");
    assert_eq!(input_code(error).0, ScheduleInputErrorCode::SubagentSession);
}

#[tokio::test]
async fn create_requires_a_session_creation_provider_for_new_targets() {
    // targets.spec.ts: a Host without a creation provider refuses new Sessions.
    let host = StubHost::new(START, false);
    let h = harness(host, Vec::new()).await;
    let error = h
        .service
        .create(
            create_request(
                ScheduleTiming::After { after_seconds: 60 },
                Some(ScheduleTargetRequest::New { create: None }),
            ),
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect_err("new target rejects");
    let (code, message) = input_code(error);
    assert_eq!(code, ScheduleInputErrorCode::InvalidRule);
    assert_eq!(
        message,
        "This Host cannot create Sessions; choose an existing Session target."
    );
}

#[tokio::test]
async fn create_rejects_empty_create_spec_members() {
    // targets.spec.ts: an explicitly empty cwd or preset is invalid.
    let host = StubHost::new(START, true);
    let h = harness(host, Vec::new()).await;
    let error = h
        .service
        .create(
            create_request(
                ScheduleTiming::After { after_seconds: 60 },
                Some(ScheduleTargetRequest::NewOnce {
                    create: Some(ScheduleSessionCreateSpec {
                        cwd: Some(String::new()),
                        agent_preset: None,
                    }),
                }),
            ),
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect_err("empty create spec rejects");
    let (code, message) = input_code(error);
    assert_eq!(code, ScheduleInputErrorCode::InvalidRule);
    assert_eq!(
        message,
        "target create cwd and agentPreset must be non-empty when present."
    );
}

#[tokio::test]
async fn list_rejects_out_of_range_page_bounds() {
    // management.spec.ts: limit/offset validation reports one stable message.
    let host = StubHost::new(START, true);
    let h = harness(host, Vec::new()).await;
    for request in [
        ScheduleListRequest {
            active: None,
            limit: Some(0),
            offset: None,
        },
        ScheduleListRequest {
            active: None,
            limit: Some(501),
            offset: None,
        },
        ScheduleListRequest {
            active: None,
            limit: None,
            offset: Some(-1),
        },
    ] {
        let (code, message) = input_code(h.service.list(request).await.expect_err("rejects"));
        assert_eq!(code, ScheduleInputErrorCode::InvalidRule);
        assert_eq!(
            message,
            "limit must be 1-500 and offset must be a non-negative integer."
        );
    }
    let page = h
        .service
        .list(ScheduleListRequest::default())
        .await
        .expect("lists");
    assert_eq!((page.limit, page.offset), (100, 0));
}

#[tokio::test]
async fn list_orders_active_tasks_first_then_inactive_recency() {
    // management.spec.ts: active tasks come first by occurrence, then inactive by recency.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let later = iso(ms(START) + 7_200_000);
    let sooner = iso(ms(START) + 3_600_000);
    let mut paused = session_task(at("schedule-paused", &later), "session-a");
    paused.status = ScheduleStatus::Paused;
    paused.updated_at = Some(iso(ms(START) + 1_000));
    let mut ended = session_task(at("schedule-ended", &later), "session-a");
    ended.status = ScheduleStatus::Ended;
    ended.updated_at = Some(iso(ms(START) + 2_000));
    let rows = vec![
        session_task(at("schedule-later", &later), "session-a"),
        session_task(at("schedule-sooner", &sooner), "session-a"),
        paused,
        ended,
    ];
    let h = harness(host, rows).await;
    let page = h
        .service
        .list(ScheduleListRequest::default())
        .await
        .expect("lists");
    let ids: Vec<&str> = page.items.iter().map(|entry| entry.record.id()).collect();
    assert_eq!(
        ids,
        vec![
            "schedule-sooner",
            "schedule-later",
            "schedule-ended",
            "schedule-paused"
        ]
    );
    let active = h
        .service
        .list(ScheduleListRequest {
            active: Some(true),
            limit: None,
            offset: None,
        })
        .await
        .expect("lists");
    assert_eq!(active.total, 2);
    assert_eq!(active.shown, 2);
}

#[tokio::test]
async fn edit_conflicts_on_a_stale_expected_updated_at() {
    // management.spec.ts: a mismatched revision is a non-mutating conflict.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let future = iso(ms(START) + 3_600_000);
    let h = harness(
        Arc::clone(&host),
        vec![session_task(at("schedule-a", &future), "session-a")],
    )
    .await;
    let conflict = h
        .service
        .edit(
            ScheduleEditRequest::Update {
                id: "schedule-a".into(),
                patch: SchedulePatch {
                    title: Some("Renamed".into()),
                    ..SchedulePatch::default()
                },
                expected_updated_at: ExpectedUpdatedAt::Value("2025-12-31T00:00:00.000Z".into()),
            },
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect("edits");
    assert!(matches!(conflict, ScheduleEditResult::Conflict(_)));
    let entry = h
        .service
        .edit(
            ScheduleEditRequest::Update {
                id: "schedule-a".into(),
                patch: SchedulePatch {
                    title: Some("Renamed".into()),
                    ..SchedulePatch::default()
                },
                expected_updated_at: ExpectedUpdatedAt::Value(START.into()),
            },
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect("edits");
    let ScheduleEditResult::Entry(entry) = entry else {
        panic!("expected an entry")
    };
    assert_eq!(entry.record.title(), "Renamed");
    assert_eq!(entry.updated_at.as_deref(), Some("2026-01-01T00:00:00.001Z"));
}

#[tokio::test]
async fn edit_rejects_an_empty_patch() {
    // management.spec.ts: an update requires at least one field.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let h = harness(host, Vec::new()).await;
    let (code, message) = input_code(
        h.service
            .edit(
                ScheduleEditRequest::Update {
                    id: "schedule-a".into(),
                    patch: SchedulePatch::default(),
                    expected_updated_at: ExpectedUpdatedAt::Unspecified,
                },
                None,
                ScheduleCancellation::default(),
            )
            .await
            .expect_err("empty patch rejects"),
    );
    assert_eq!(code, ScheduleInputErrorCode::InvalidRule);
    assert_eq!(message, "An update patch requires at least one field.");
}

#[tokio::test]
async fn edit_pause_and_resume_rearm_or_hold_the_stored_occurrence() {
    // update-service.spec.ts: pause holds the row; resume re-arms a future occurrence.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let soon = iso(ms(START) + 1_000);
    let h = harness(
        Arc::clone(&host),
        vec![session_task(every("schedule-a", 3_600, &soon), "session-a")],
    )
    .await;
    let paused = h
        .service
        .edit(
            ScheduleEditRequest::Update {
                id: "schedule-a".into(),
                patch: SchedulePatch {
                    active: Some(false),
                    ..SchedulePatch::default()
                },
                expected_updated_at: ExpectedUpdatedAt::Unspecified,
            },
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect("pauses");
    let ScheduleEditResult::Entry(paused) = paused else {
        panic!("expected an entry")
    };
    assert_eq!(paused.status, ScheduleStatus::Paused);
    assert_eq!(paused.record.scheduled_at(), soon);

    host.set_now(ms(START) + 10_000);
    let resumed = h
        .service
        .edit(
            ScheduleEditRequest::Update {
                id: "schedule-a".into(),
                patch: SchedulePatch {
                    active: Some(true),
                    ..SchedulePatch::default()
                },
                expected_updated_at: ExpectedUpdatedAt::Unspecified,
            },
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect("resumes");
    let ScheduleEditResult::Entry(resumed) = resumed else {
        panic!("expected an entry")
    };
    assert_eq!(resumed.status, ScheduleStatus::Active);
    assert_eq!(resumed.record.scheduled_at(), iso(ms(START) + 10_000 + 3_600_000));
}

#[tokio::test]
async fn edit_update_drops_a_pending_delivery_when_the_target_changes() {
    // management.spec.ts: a retargeted row never reuses the previous reservation.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    host.add_session("session-b");
    let future = iso(ms(START) + 3_600_000);
    let mut row = session_task(at("schedule-a", &future), "session-a");
    row.pending_delivery = Some(super::storage::PendingDelivery {
        target_session_id: "session-reserved".into(),
    });
    let h = harness(Arc::clone(&host), vec![row]).await;
    let retargeted = h
        .service
        .edit(
            ScheduleEditRequest::Update {
                id: "schedule-a".into(),
                patch: SchedulePatch {
                    target: Some(ScheduleTargetRequest::Session {
                        session_id: "session-b".into(),
                    }),
                    ..SchedulePatch::default()
                },
                expected_updated_at: ExpectedUpdatedAt::Unspecified,
            },
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect("edits");
    let ScheduleEditResult::Entry(retargeted) = retargeted else {
        panic!("expected an entry")
    };
    assert!(retargeted.target == ScheduleTarget::Session { session_id: "session-b".into() });
    assert_eq!(retargeted.record.scheduled_at(), future);
    assert_eq!(
        h.store
            .get("schedule-a")
            .await
            .expect("read")
            .expect("row")
            .pending_delivery,
        None
    );
}

#[tokio::test]
async fn delete_reports_the_row_and_removes_it() {
    // management.spec.ts: deletion is a durable removal with a non-mutating miss afterwards.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let future = iso(ms(START) + 3_600_000);
    let h = harness(host, vec![session_task(at("schedule-a", &future), "session-a")]).await;
    let deleted = h
        .service
        .edit(
            ScheduleEditRequest::Delete {
                id: "schedule-a".into(),
                expected_updated_at: ExpectedUpdatedAt::Unspecified,
            },
            None,
            ScheduleCancellation::default(),
        )
        .await
        .expect("deletes");
    let ScheduleEditResult::Deleted(deleted) = deleted else {
        panic!("expected a deletion")
    };
    assert!(deleted.deleted);
    assert_eq!(h.store.get("schedule-a").await.expect("read"), None);
    let missing = h
        .service
        .view(crate::units::u024c::types::ScheduleViewRequest {
            id: "schedule-a".into(),
        });
    assert!(matches!(missing, ScheduleViewResult::NotFound(_)));
}

#[tokio::test]
async fn delete_inactive_removes_only_ended_rows() {
    // delete-inactive.spec.ts: paused tasks stay armed for a later resume.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let future = iso(ms(START) + 3_600_000);
    let mut paused = session_task(at("schedule-paused", &future), "session-a");
    paused.status = ScheduleStatus::Paused;
    let mut ended = session_task(at("schedule-ended", &future), "session-a");
    ended.status = ScheduleStatus::Ended;
    let h = harness(
        host,
        vec![
            session_task(at("schedule-active", &future), "session-a"),
            paused,
            ended,
        ],
    )
    .await;
    let result = h.service.delete_inactive().await.expect("deletes");
    assert_eq!(result.deleted, 1);
    assert!(h.store.get("schedule-ended").await.expect("read").is_none());
    assert!(h.store.get("schedule-paused").await.expect("read").is_some());
    assert!(h.store.get("schedule-active").await.expect("read").is_some());
}

#[tokio::test]
async fn history_rejects_out_of_range_limits() {
    // delivery-history.spec.ts: the history page size is 1 through 100.
    let host = StubHost::new(START, true);
    let h = harness(host, Vec::new()).await;
    for limit in [0, 101, -1] {
        let (code, message) = input_code(
            h.service
                .history(crate::units::u024c::types::ScheduleDeliveryHistoryRequest {
                    id: "schedule-a".into(),
                    limit,
                    before: None,
                })
                .expect_err("rejects"),
        );
        assert_eq!(code, ScheduleInputErrorCode::InvalidRule);
        assert_eq!(
            message,
            "Delivery history limit must be a safe integer from 1 through 100."
        );
    }
}

#[tokio::test]
async fn history_pages_newest_first_with_an_exclusive_cursor() {
    // delivery-history.spec.ts: append order, newest first, one cursor per page.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let future = iso(ms(START) + 3_600_000);
    let mut row = session_task(at("schedule-a", &future), "session-a");
    row.delivery_history = crate::units::u024c::types::ScheduleDeliveryHistory {
        records: vec![
            history_record("message-1"),
            history_record("message-2"),
            history_record("message-3"),
        ],
        earlier_records_unavailable: false,
        earlier_records_pruned: false,
    };
    row.last_delivery = Some(record("message-3"));
    let h = harness(host, vec![row]).await;
    let first = h
        .service
        .history(crate::units::u024c::types::ScheduleDeliveryHistoryRequest {
            id: "schedule-a".into(),
            limit: 2,
            before: None,
        })
        .expect("page");
    let crate::units::u024c::types::ScheduleDeliveryHistoryResult::Page(first) = first else {
        panic!("expected a page")
    };
    let ids: Vec<&str> = first.records.iter().map(|record| record.message_id.as_str()).collect();
    assert_eq!(ids, vec!["message-3", "message-2"]);
    assert_eq!(first.next_before.as_deref(), Some("message-2"));
    assert_eq!(first.retention, DeliveryRetentionBounds { days: 30, records: 200 });

    let second = h
        .service
        .history(crate::units::u024c::types::ScheduleDeliveryHistoryRequest {
            id: "schedule-a".into(),
            limit: 2,
            before: Some("message-2".into()),
        })
        .expect("page");
    let crate::units::u024c::types::ScheduleDeliveryHistoryResult::Page(second) = second else {
        panic!("expected a page")
    };
    assert_eq!(second.records.len(), 1);
    assert_eq!(second.next_before, None);

    let miss = h
        .service
        .history(crate::units::u024c::types::ScheduleDeliveryHistoryRequest {
            id: "schedule-a".into(),
            limit: 2,
            before: Some("message-missing".into()),
        })
        .expect("miss");
    assert!(matches!(
        miss,
        crate::units::u024c::types::ScheduleDeliveryHistoryResult::Miss(
            crate::units::u024c::types::ScheduleDeliveryHistoryMiss {
                code: crate::units::u024c::types::ScheduleDeliveryHistoryMissCode::DeliveryCursorNotFound,
                ..
            }
        )
    ));
}

fn record(message_id: &str) -> crate::units::u024c::types::ScheduleDeliveryReceipt {
    crate::units::u024c::types::ScheduleDeliveryReceipt {
        scheduled_at: START.into(),
        delivered_at: START.into(),
        message_id: message_id.into(),
        target_session_id: "session-a".into(),
    }
}

fn history_record(message_id: &str) -> crate::units::u024c::types::ScheduleDeliveryRecord {
    crate::units::u024c::types::ScheduleDeliveryRecord {
        scheduled_at: START.into(),
        delivered_at: START.into(),
        message_id: message_id.into(),
        target_session_id: "session-a".into(),
        prompt: Some("Prompt schedule-a".into()),
    }
}

#[tokio::test]
async fn drive_delivers_a_due_one_shot_and_ends_it() {
    // delivery.spec.ts: a due one-shot is delivered once and ends.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let due = iso(ms(START) - 60_000);
    let h = harness(
        Arc::clone(&host),
        vec![session_task(at("schedule-a", &due), "session-a")],
    )
    .await;
    let settled = settle(&h.store, "schedule-a").await.expect("row");
    assert_eq!(settled.status, ScheduleStatus::Ended);
    assert_eq!(settled.record.scheduled_at(), due);
    let last = settled.last_delivery.expect("receipt");
    assert_eq!(last.scheduled_at, due);
    assert_eq!(last.target_session_id, "session-a");
    assert_eq!(settled.delivery_history.records.len(), 1);
    assert_eq!(
        settled.delivery_history.records[0].prompt.as_deref(),
        Some("Prompt schedule-a")
    );
    let deliveries = h.host.delivered();
    assert_eq!(deliveries.len(), 1);
    assert!(deliveries[0].1.starts_with("[SCHEDULE REMINDER]\nThis is a scheduled message from the user\n"));
    assert!(deliveries[0].1.contains("schedule_id_json: \"schedule-a\""));
    assert!(deliveries[0].1.contains(&format!("occurrence_at: {due}")));
    assert!(h.host.changes() > 0);
}

#[tokio::test]
async fn drive_batches_due_recurring_tasks_of_one_session() {
    // runtime.spec.ts: due recurring tasks of one target Session share one message.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let due = iso(ms(START) - 7_200_000);
    let h = harness(
        Arc::clone(&host),
        vec![
            session_task(every("schedule-a", 3_600, &due), "session-a"),
            session_task(every("schedule-b", 3_600, &due), "session-a"),
        ],
    )
    .await;
    let first = settle(&h.store, "schedule-a").await.expect("row");
    let second = settle(&h.store, "schedule-b").await.expect("row");
    for row in [first, second] {
        assert_eq!(row.status, ScheduleStatus::Active);
        assert_eq!(
            row.record.scheduled_at(),
            iso(ms(START) + 3_600_000),
            "the rule advances to its first future occurrence"
        );
        assert_eq!(row.last_delivery.as_ref().expect("receipt").message_id, row.last_delivery.as_ref().expect("receipt").message_id);
    }
    let deliveries = h.host.delivered();
    assert_eq!(deliveries.len(), 1, "one batched message");
    assert!(deliveries[0].1.starts_with("[SCHEDULE REMINDER BATCH]"));
    assert!(deliveries[0].1.contains("\"schedule_id\":\"schedule-a\""));
    assert!(deliveries[0].1.contains("\"schedule_id\":\"schedule-b\""));
}

#[tokio::test]
async fn drive_holds_a_task_inside_its_minimum_delivery_interval() {
    // runtime.spec.ts: the delivery floor defers the next admission.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let due = iso(ms(START) - 120_000);
    let mut row = session_task(every("schedule-a", 3_600, &due), "session-a");
    row.last_delivery = Some(crate::units::u024c::types::ScheduleDeliveryReceipt {
        scheduled_at: due.clone(),
        ..record("message-1")
    });
    row.delivery_history = crate::units::u024c::types::ScheduleDeliveryHistory {
        records: vec![crate::units::u024c::types::ScheduleDeliveryRecord {
            scheduled_at: due.clone(),
            ..history_record("message-1")
        }],
        earlier_records_unavailable: false,
        earlier_records_pruned: false,
    };
    let h = harness(Arc::clone(&host), vec![row]).await;
    for _ in 0..1_000 {
        tokio::task::yield_now().await;
    }
    assert!(h.host.delivered().is_empty(), "the floor holds delivery");
    let entry = match h.service.view(crate::units::u024c::types::ScheduleViewRequest {
        id: "schedule-a".into(),
    }) {
        ScheduleViewResult::Entry(entry) => entry,
        ScheduleViewResult::NotFound(_) => panic!("row exists"),
    };
    assert_eq!(
        entry.delivery_floor_ends_at.as_deref(),
        Some(iso(ms(START) + 60_000).as_str())
    );
}

#[tokio::test]
async fn run_now_records_a_receipt_without_moving_the_occurrence() {
    // execution.spec.ts: a manual run neither consumes nor moves the occurrence.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let future = iso(ms(START) + 3_600_000);
    let h = harness(
        Arc::clone(&host),
        vec![session_task(at("schedule-a", &future), "session-a")],
    )
    .await;
    let result = h
        .service
        .run(
            crate::units::u024c::types::ScheduleRunRequest {
                id: "schedule-a".into(),
            },
            ScheduleCancellation::default(),
        )
        .await
        .expect("runs");
    let crate::units::u024c::types::ScheduleRunResult::Entry(entry) = result else {
        panic!("expected an entry")
    };
    assert_eq!(entry.record.scheduled_at(), future);
    let last = entry.last_delivery.expect("receipt");
    assert_eq!(last.scheduled_at, START);
    assert_eq!(h.host.delivered().len(), 1);
}

#[tokio::test]
async fn run_now_reports_a_pending_execution_inside_the_floor() {
    // execution.spec.ts: one execution of a task owns its admission slot.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let future = iso(ms(START) + 3_600_000);
    let mut row = session_task(at("schedule-a", &future), "session-a");
    row.last_delivery = Some(record("message-1"));
    row.delivery_history = crate::units::u024c::types::ScheduleDeliveryHistory {
        records: vec![history_record("message-1")],
        earlier_records_unavailable: false,
        earlier_records_pruned: false,
    };
    let h = harness(host, vec![row]).await;
    let result = h
        .service
        .run(
            crate::units::u024c::types::ScheduleRunRequest {
                id: "schedule-a".into(),
            },
            ScheduleCancellation::default(),
        )
        .await
        .expect("runs");
    assert!(matches!(
        result,
        crate::units::u024c::types::ScheduleRunResult::ExecutionPending(_)
    ));
}

#[tokio::test]
async fn run_now_rejects_an_archived_target() {
    // targets.spec.ts: an archived destination rejects with schedule/target-archived.
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    host.archive("session-a");
    let future = iso(ms(START) + 3_600_000);
    let h = harness(
        host,
        vec![session_task(at("schedule-a", &future), "session-a")],
    )
    .await;
    let error = h
        .service
        .run(
            crate::units::u024c::types::ScheduleRunRequest {
                id: "schedule-a".into(),
            },
            ScheduleCancellation::default(),
        )
        .await
        .expect_err("archived target rejects");
    assert!(matches!(
        error,
        ScheduleServiceError::Runtime(ScheduleRuntimeError::TargetArchived { .. })
    ));
}

#[tokio::test]
async fn new_target_creates_one_session_per_delivery_and_holds_no_execution() {
    // targets.spec.ts: each delivery of a `new` target opens a Session.
    let host = StubHost::new(START, true);
    let due = iso(ms(START) - 60_000);
    let mut row = session_task(at("schedule-a", &due), "session-a");
    row.target = ScheduleTarget::New {
        create: ScheduleSessionCreateSpec::default(),
    };
    row.involved_session_ids.clear();
    let h = harness(Arc::clone(&host), vec![row]).await;
    let settled = settle(&h.store, "schedule-a").await.expect("row");
    let ScheduleTarget::New { .. } = &settled.target else {
        panic!("a `new` target keeps its kind, got {:?}", settled.target)
    };
    let created = host.created.lock().expect("created").clone();
    assert_eq!(created.len(), 1);
    assert!(created[0].starts_with("session-"));
    assert_eq!(
        settled.last_delivery.as_ref().expect("receipt").target_session_id,
        created[0]
    );
    assert!(settled.involved_session_ids.is_empty());
    assert_eq!(settled.status, ScheduleStatus::Ended);
    let entry = match h.service.view(crate::units::u024c::types::ScheduleViewRequest {
        id: "schedule-a".into(),
    }) {
        ScheduleViewResult::Entry(entry) => entry,
        ScheduleViewResult::NotFound(_) => panic!("row exists"),
    };
    assert_eq!(entry.execution_active, None);
}

#[tokio::test]
async fn stored_rows_reject_explicit_null_optional_members() {
    // storage-evolution.spec.ts: optional members are absent or valid, never null.
    for (key, value) in [
        ("createdAt", serde_json::Value::Null),
        ("updatedAt", serde_json::Value::Null),
        ("lastDelivery", serde_json::Value::Null),
        ("deliveryHistory", serde_json::Value::Null),
        ("involvedSessionIds", serde_json::Value::Null),
        ("pendingDelivery", serde_json::Value::Null),
    ] {
        let mut row = serde_json::json!({
            "record": {
                "id": "schedule-a", "kind": "at", "title": "Title", "prompt": "Prompt",
                "scheduledAt": "2026-01-01T00:00:00.000Z"
            },
            "target": {"kind": "session", "sessionId": "session-a"},
        });
        row[key] = value;
        assert!(
            super::storage::decode_schedule_task(&row).is_err(),
            "{key}: null must violate the durable schema"
        );
    }
}

#[tokio::test]
async fn stored_history_prompt_must_be_a_string_when_present() {
    // storage-evolution.spec.ts: an explicit null prompt is not an absent prompt.
    let row = serde_json::json!({
        "record": {
            "id": "schedule-a", "kind": "at", "title": "Title", "prompt": "Prompt",
            "scheduledAt": "2026-01-01T00:00:00.000Z"
        },
        "target": {"kind": "session", "sessionId": "session-a"},
        "deliveryHistory": {
            "records": [{
                "scheduledAt": "2026-01-01T00:00:00.000Z",
                "deliveredAt": "2026-01-01T00:00:01.000Z",
                "messageId": "message-a",
                "targetSessionId": "session-a",
                "prompt": null
            }],
            "earlierRecordsUnavailable": false
        }
    });
    assert!(super::storage::decode_schedule_task(&row).is_err());
}

/// Let the timer of a task due in some milliseconds fire, and its drive end.
async fn past_due() {
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
}

#[tokio::test]
async fn a_due_task_of_another_scheduler_is_left_to_it() {
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    host.elsewhere.store(true, Ordering::SeqCst);
    let due = session_task(every("due", 3_600, START), "session-a");
    let h = harness(host, vec![due.clone()]).await;
    past_due().await;
    assert!(h.host.delivered().is_empty());
    assert_eq!(h.store.get("due").await.unwrap(), Some(due));
}

/// The other scheduler starts while this one waits for the due time, and its
/// page then deletes, pauses and edits the tasks. All of that has to stand once
/// the time is reached: this scheduler still has the tasks as they were.
#[tokio::test]
async fn tasks_changed_by_a_later_scheduler_stay_as_it_left_them() {
    let host = StubHost::new(START, true);
    host.add_session("session-a");
    let soon = iso(ms(START) + 50);
    let task = |id: &str| session_task(every(id, 3_600, &soon), "session-a");
    let h = harness(host, vec![task("deleted"), task("paused"), task("edited")]).await;
    h.host.elsewhere.store(true, Ordering::SeqCst);
    h.store.delete("deleted").await.unwrap();
    let paused = ScheduleTask { status: ScheduleStatus::Paused, ..task("paused") };
    let edited = session_task(every("edited", 7_200, "2026-01-01T09:00:00.000Z"), "session-a");
    for row in [&paused, &edited] {
        h.store.put(row).await.unwrap();
    }
    h.host.set_now(ms(START) + 60);
    past_due().await;
    assert!(h.host.delivered().is_empty());
    assert_eq!(h.store.get("deleted").await.unwrap(), None);
    assert_eq!(h.store.get("paused").await.unwrap(), Some(paused));
    assert_eq!(h.store.get("edited").await.unwrap(), Some(edited));

    // Nor does a call that still reaches it bring its copy back.
    let refused = h.service.stop_session_tasks("session-a").await;
    assert!(matches!(refused, Err(ScheduleServiceError::Store(_))));
    assert_eq!(h.store.list().await.unwrap().len(), 2);
}

#[test]
fn an_ended_or_paused_task_has_no_next_delivery() {
    use super::runtime::next_delivery_at;
    let mut task = session_task(at("one", START), "session-a");
    assert_eq!(next_delivery_at(&task, 60_000), Some(ms(START)));
    for status in [ScheduleStatus::Paused, ScheduleStatus::Ended] {
        task.status = status;
        assert_eq!(next_delivery_at(&task, 60_000), None);
    }
}
