//! Controller-level integration coverage for `session/fork`.
//!
//! The oracle behavior under test is `packages/api/session-controller/src/
//! commands.ts` (`SessionCommandController.fork`) composed over the exact core
//! seed builder (`packages/core/session/src/fork.ts`). These tests wire the
//! production [`CoreForkSeed`] through the real controller and exercise the
//! full admission path: boundary resolution, synthetic open-tail closing,
//! lineage facts handed to Agent activation, workspace inheritance, usage
//! payload carry, and the exact Remote rejection vocabulary.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

use dsh_api_session_controller::units::u002::agent::{
    AgentCompositionRequest, AgentFacade, AgentHostFacade, AgentServiceFailure,
    ApiSessionAgentController, ObserveFailure, SessionObservation,
};
use dsh_api_session_controller::units::u002::catalog::{
    LlmModelListEntry, LlmProviderInfo, LlmRegistryFacade, LlmResolvedModel,
};
use dsh_api_session_controller::units::u002::commands::{
    AgentDefaultModelFacade, AttachmentFacade, AttachmentFailure, CommandAgentFacade,
    CommandAgentResolver, CommandInboxSnapshot, CommandLogger, CommandProjectionFacade,
    FileUploadFacade, ForkSeedFacade, ForkSessionQueryFacade, LlmCommandFacade,
    PromptUploadBinding, SessionCommandController, SessionTitleFacade, StoredImage,
    WorkspaceFacade, WorkspaceRegistryFacade,
};
use dsh_api_session_controller::units::u002::error::RemoteResult;
use dsh_api_session_controller::units::u002::fork::CoreForkSeed;
use dsh_api_session_controller::units::u002::wire::{
    ModelSelection, SessionForkRequest, SessionProjectionBaseline, SessionWireEvent,
    SessionWireHeader,
};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};

// ---------------------------------------------------------------------------
// Event construction helpers. The shapes mirror the oracle agent-loop's
// durable lifecycle events closely enough for the seed builder's exact fold:
// turn boundaries, step boundaries with usage accounting, and append-surface
// messages.
// ---------------------------------------------------------------------------

fn event(seq: i64, event_type: &str, data: Value) -> SessionWireEvent {
    SessionWireEvent {
        event_type: event_type.to_owned(),
        seq,
        time: 1_700_000_000_000 + seq,
        data: data.into(),
        ignorable: None,
        source_event_seqs: None,
        surface_op: None,
    }
}

fn surface_event(seq: i64, event_type: &str, data: Value) -> SessionWireEvent {
    SessionWireEvent {
        surface_op: Some(Value::String("append".into())),
        ..event(seq, event_type, data)
    }
}

/// One completed turn: system prompt, turn lifecycle, user prompt, assistant
/// reply, and a step boundary carrying provider token accounting.
fn completed_turn_events() -> Vec<SessionWireEvent> {
    vec![
        surface_event(
            0,
            "system/message",
            json!({"message": {"role": "system", "content": []}}),
        ),
        event(1, "turn/start", json!({"turn": 1})),
        surface_event(
            2,
            "user/message",
            json!({"message": {"role": "user", "content": []}}),
        ),
        surface_event(
            3,
            "assistant/message",
            json!({"turn": 1, "step": 1, "message": {"role": "assistant", "content": []}}),
        ),
        event(
            4,
            "step/end",
            json!({
                "turn": 1,
                "step": 1,
                "usage": {"inputTokens": 11, "outputTokens": 42, "totalTokens": 53}
            }),
        ),
        event(5, "turn/end", json!({"turn": 1})),
    ]
}

/// Append the opening of a second, still-running turn after `events`.
fn append_open_turn(events: &mut Vec<SessionWireEvent>) {
    let base = events.len() as i64;
    events.push(event(base, "turn/start", json!({"turn": 2})));
    events.push(surface_event(
        base + 1,
        "user/message",
        json!({"message": {"role": "user", "content": []}}),
    ));
    events.push(surface_event(
        base + 2,
        "assistant/message",
        json!({
            "turn": 2,
            "step": 1,
            "message": {"role": "assistant", "content": [
                {"type": "tool-call", "id": "call-1", "name": "shell", "arguments": {}}
            ]}
        }),
    ));
}

fn header(id: &str) -> SessionWireHeader {
    SessionWireHeader {
        version: 4,
        id: id.to_owned(),
        created_at: 1_700_000_000_000,
        cwd: Some("/tmp/project".into()),
        parent_session: None,
        is_seeded: false,
        origin: None,
        delegation_depth: None,
        agent_preset: None,
    }
}

fn observation(
    id: &str,
    events: Vec<SessionWireEvent>,
    persisted_event_count: Option<usize>,
) -> SessionObservation {
    SessionObservation {
        header: header(id),
        cursor: events.last().map(|event| event.seq).unwrap_or(-1),
        inherited_event_count: 0,
        persisted_event_count,
        projections: Some(SessionProjectionBaseline {
            as_of_seq: events.last().map(|event| event.seq).unwrap_or(-1),
            values: BTreeMap::new(),
        }),
        events,
        source: dsh_api_session_controller::units::u002::agent::ObservationSource::Cold,
    }
}

// ---------------------------------------------------------------------------
// Fake facades. Each one is the narrowest test double honoring the seam
// contract; fork behavior itself is always the production implementation.
// ---------------------------------------------------------------------------

struct FakeAgent {
    id: String,
}

#[async_trait]
impl AgentFacade for FakeAgent {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn header(&self) -> SessionWireHeader {
        header(&self.id)
    }
    fn events(&self) -> Vec<SessionWireEvent> {
        Vec::new()
    }
    fn inherited_event_count(&self) -> usize {
        0
    }
    fn status(&self) -> String {
        "idle".into()
    }
    async fn append_event(&self, _event_type: &str, _data: Value) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Default)]
struct HostState {
    created: Vec<AgentCompositionRequest>,
}

struct FakeHost {
    state: Mutex<HostState>,
}

impl FakeHost {
    fn new() -> Self {
        Self {
            state: Mutex::new(HostState::default()),
        }
    }
}

#[async_trait]
impl AgentHostFacade for FakeHost {
    fn live_agent(&self, _session_id: &str) -> Option<Arc<dyn AgentFacade>> {
        None
    }
    fn attached_header(&self, _session_id: &str) -> Option<SessionWireHeader> {
        None
    }
    async fn observe_session(
        &self,
        session_id: &str,
    ) -> Result<SessionObservation, ObserveFailure> {
        Err(ObserveFailure::NotFound(format!(
            "session \"{session_id}\" not found"
        )))
    }
    async fn create_agent(
        &self,
        request: AgentCompositionRequest,
    ) -> Result<Arc<dyn AgentFacade>, AgentServiceFailure> {
        let id = request.session_id.clone();
        self.state
            .lock()
            .expect("host state lock poisoned")
            .created
            .push(request);
        Ok(Arc::new(FakeAgent { id }))
    }
    async fn resume_agent(
        &self,
        _request: AgentCompositionRequest,
    ) -> Result<Arc<dyn AgentFacade>, AgentServiceFailure> {
        Err(AgentServiceFailure::NotFound("no resume in fixture".into()))
    }
    fn current_default_model(&self) -> ModelSelection {
        ModelSelection {
            provider: "fixture".into(),
            model: "fixture-model".into(),
            reasoning_effort: None,
        }
    }
    fn is_blank(&self, _agent: &Arc<dyn AgentFacade>) -> bool {
        true
    }
    async fn canonical_path(&self, path: &str) -> Result<String, String> {
        Ok(path.to_owned())
    }
}

struct FakeResolver;

#[async_trait]
impl CommandAgentResolver for FakeResolver {
    fn live_agent(&self, _session_id: &str) -> Option<Arc<dyn CommandAgentFacade>> {
        None
    }
    async fn resolve_agent(
        &self,
        session_id: &str,
    ) -> Result<
        Arc<dyn CommandAgentFacade>,
        dsh_api_session_controller::units::u002::error::RemoteError,
    > {
        Err(
            dsh_api_session_controller::units::u002::error::RemoteError::session_not_found(
                session_id,
            ),
        )
    }
}

struct FakeWorkspace {
    id: String,
    session_ids: Vec<String>,
    attached: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl WorkspaceFacade for FakeWorkspace {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn path(&self) -> String {
        "/tmp/project".into()
    }
    fn session_ids(&self) -> Vec<String> {
        self.session_ids.clone()
    }
    async fn attach_session(&self, session_id: &str) -> Result<(), String> {
        self.attached
            .lock()
            .expect("workspace attach lock poisoned")
            .push(session_id.to_owned());
        Ok(())
    }
}

struct FakeWorkspaces {
    workspaces: Vec<Arc<dyn WorkspaceFacade>>,
}

impl WorkspaceRegistryFacade for FakeWorkspaces {
    fn get(&self, workspace_id: &str) -> Option<Arc<dyn WorkspaceFacade>> {
        self.workspaces
            .iter()
            .find(|workspace| workspace.id() == workspace_id)
            .cloned()
    }
    fn list(&self) -> Vec<Arc<dyn WorkspaceFacade>> {
        self.workspaces.clone()
    }
    fn archived_session_ids(&self) -> Vec<String> {
        Vec::new()
    }
}

struct FakeLlm;

#[async_trait]
impl LlmRegistryFacade for FakeLlm {
    fn list_providers(&self) -> Vec<LlmProviderInfo> {
        Vec::new()
    }
    async fn list_models(&self, _provider: &str) -> Result<Vec<LlmModelListEntry>, String> {
        Ok(Vec::new())
    }
    async fn resolve_model_info(
        &self,
        _provider: &str,
        _model: &str,
    ) -> Result<LlmResolvedModel, String> {
        Err("fixture catalog carries no models".into())
    }
}

struct FakeLlmCommands;

#[async_trait]
impl LlmCommandFacade for FakeLlmCommands {
    async fn resolve_call_config(&self, _selection: &ModelSelection) -> Result<(), String> {
        Ok(())
    }
}

struct FakeDefaultModel;

#[async_trait]
impl AgentDefaultModelFacade for FakeDefaultModel {
    async fn save_selection(&self, _selection: ModelSelection) -> Result<(), String> {
        Ok(())
    }
}

struct FakeLogger;

impl CommandLogger for FakeLogger {
    fn warn(&self, _message: &str) {}
}

struct FakeAttachments;

#[async_trait]
impl AttachmentFacade for FakeAttachments {
    async fn admit_prompt_content(
        &self,
        content: Vec<Value>,
    ) -> Result<Vec<Value>, AttachmentFailure> {
        Ok(content)
    }
    async fn read_image(&self, _reference: Value) -> Result<StoredImage, AttachmentFailure> {
        Err(AttachmentFailure {
            code: "attachment/not-found".into(),
            message: "fixture stores no images".into(),
        })
    }
}

struct FakeUploads;
struct FakeBinding;
impl PromptUploadBinding for FakeBinding {
    fn commit(self: Box<Self>) {}
}

impl FileUploadFacade for FakeUploads {
    fn resolve(&self, _agent_id: &str, _receipt_id: &str) -> Option<Value> {
        None
    }
    fn bind_prompt(
        &self,
        _agent_id: &str,
        _receipt_ids: Vec<String>,
        _request_id: &str,
    ) -> RemoteResult<Box<dyn PromptUploadBinding>> {
        Ok(Box::new(FakeBinding))
    }
    fn retire_prompt(&self, _agent_id: &str, _request_id: &str) {}
}

struct FakeProjections;

impl CommandProjectionFacade for FakeProjections {
    fn continuation_ending(&self, _session_id: &str) -> Option<Option<i64>> {
        None
    }
    fn projection_value(&self, _session_id: &str, _key: &str) -> Option<Value> {
        None
    }
}

struct FakeForkQuery {
    observations: BTreeMap<String, SessionObservation>,
    ancestors: Vec<SessionWireHeader>,
}

#[async_trait]
impl ForkSessionQueryFacade for FakeForkQuery {
    async fn observe_session(
        &self,
        session_id: &str,
    ) -> Result<SessionObservation, ObserveFailure> {
        self.observations
            .get(session_id)
            .cloned()
            .ok_or_else(|| ObserveFailure::NotFound(format!("session \"{session_id}\" not found")))
    }
    async fn trace_ancestors(&self, _session_id: &str) -> Result<Vec<SessionWireHeader>, String> {
        Ok(self.ancestors.clone())
    }
}

struct Fixture {
    controller: Arc<SessionCommandController>,
    host: Arc<FakeHost>,
    workspace_attached: Arc<Mutex<Vec<String>>>,
}

fn fixture(
    observations: BTreeMap<String, SessionObservation>,
    source_in_workspace: bool,
) -> Fixture {
    let host = Arc::new(FakeHost::new());
    let agents = Arc::new(ApiSessionAgentController::new(host.clone(), None));
    let workspace_attached = Arc::new(Mutex::new(Vec::new()));
    let session_ids = if source_in_workspace {
        observations.keys().cloned().collect()
    } else {
        Vec::new()
    };
    let workspaces: Vec<Arc<dyn WorkspaceFacade>> = vec![Arc::new(FakeWorkspace {
        id: "workspace-1".into(),
        session_ids,
        attached: workspace_attached.clone(),
    })];
    let controller = Arc::new(SessionCommandController::new(
        agents,
        Arc::new(FakeResolver),
        Arc::new(FakeWorkspaces { workspaces }),
        Arc::new(FakeLlm),
        Arc::new(FakeLlmCommands),
        Arc::new(FakeDefaultModel),
        Arc::new(FakeLogger),
        None::<Arc<dyn SessionTitleFacade>>,
        Arc::new(FakeAttachments),
        Arc::new(FakeUploads),
        Arc::new(FakeProjections),
        Arc::new(FakeForkQuery {
            observations,
            ancestors: Vec::new(),
        }),
        Arc::new(CoreForkSeed),
        "/tmp".into(),
    ));
    Fixture {
        controller,
        host,
        workspace_attached,
    }
}

fn created_requests(host: &FakeHost) -> Vec<AgentCompositionRequest> {
    host.state
        .lock()
        .expect("host state lock poisoned")
        .created
        .clone()
}

fn fork_request(session_id: &str, at_seq: Option<i64>) -> SessionForkRequest {
    SessionForkRequest {
        session_id: session_id.to_owned(),
        at_seq,
        allow_migration: None,
    }
}

// ---------------------------------------------------------------------------
// Fork at an exact boundary.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_at_explicit_boundary_inherits_exact_prefix_and_lineage() {
    let events = completed_turn_events();
    let source_len = events.len();
    let mut observations = BTreeMap::new();
    observations.insert(
        "source".to_owned(),
        observation("source", events.clone(), None),
    );
    let fixture = fixture(observations, true);

    let value = fixture
        .controller
        .fork(fork_request("source", Some(5)))
        .await
        .expect("fork at the closing turn/end boundary succeeds");
    assert!(
        value.session_id.starts_with("session-"),
        "child id is minted as session-<uuid>: {}",
        value.session_id
    );

    let created = created_requests(&fixture.host);
    assert_eq!(created.len(), 1, "exactly one Agent activation");
    let request = &created[0];
    assert_eq!(request.session_id, value.session_id);
    assert!(request.is_seeded, "fork children are seeded sessions");
    assert_eq!(request.cwd.as_deref(), Some("/tmp/project"));
    assert_eq!(
        request.inherited_event_count,
        Some(6),
        "inherited count is boundary + 1, excluding synthetic seed events"
    );
    assert_eq!(
        request.parent_source,
        Some(("source".to_owned(), 6)),
        "lineage records the parent id and persisted cut"
    );

    let seed = request.seed_events.clone().expect("fork carries a seed");
    // Every inherited event is a verbatim copy: transcript, context, and the
    // step/end usage accounting carry into the child unchanged.
    for (index, original) in events.iter().enumerate() {
        assert_eq!(
            &seed[index], original,
            "inherited event {index} is a verbatim copy"
        );
    }
    let usage = seed[4].data.get("usage").cloned().expect("usage carried");
    assert_eq!(usage["outputTokens"], json!(42));
    assert_eq!(usage["inputTokens"], json!(11));
    // The inherited cut marker follows the prefix at the boundary seq + 1.
    assert_eq!(seed[6].event_type, "session/end-seed");
    assert_eq!(seed[6].seq, 6);
    assert_eq!(seed[6].data, json!({"inherited": true}));
    // The boundary is exactly the closed turn/end: no synthetic closers.
    assert_eq!(
        seed.len(),
        7,
        "a closed boundary adds only the inherited marker (source len {source_len})"
    );

    // Workspace inheritance: the child attaches to the source's workspace.
    let attached = fixture
        .workspace_attached
        .lock()
        .expect("workspace attach lock poisoned")
        .clone();
    assert_eq!(attached, vec![value.session_id]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_default_boundary_selects_latest_completed_turn_prefix_mid_turn() {
    // Mid-running-turn semantics: the oracle never rejects; an omitted atSeq
    // defers to the latest completed-turn prefix, excluding the open tail.
    let mut events = completed_turn_events();
    append_open_turn(&mut events);
    let mut observations = BTreeMap::new();
    observations.insert("source".to_owned(), observation("source", events, None));
    let fixture = fixture(observations, false);

    let value = fixture
        .controller
        .fork(fork_request("source", None))
        .await
        .expect("fork of a session with a running turn forks the completed prefix");
    let created = created_requests(&fixture.host);
    let request = &created[0];
    assert_eq!(request.inherited_event_count, Some(6));
    let seed = request.seed_events.clone().expect("seed");
    assert_eq!(seed.len(), 7, "open turn events never enter the seed");
    assert!(
        seed.iter()
            .all(|event| !(event.event_type == "turn/start" && event.data["turn"] == json!(2))),
        "the running second turn is excluded entirely"
    );
    assert!(value.session_id.starts_with("session-"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_default_boundary_ends_before_the_next_step() {
    let mut events = completed_turn_events();
    events.push(event(6, "session/title", json!({"title": "named"})));
    events.push(event(7, "step/start", json!({"turn": 2, "step": 1})));
    let mut observations = BTreeMap::new();
    observations.insert("source".to_owned(), observation("source", events, None));
    let fixture = fixture(observations, false);

    fixture
        .controller
        .fork(fork_request("source", None))
        .await
        .expect("fork succeeds");
    assert_eq!(created_requests(&fixture.host)[0].inherited_event_count, Some(7));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_default_boundary_extends_through_standalone_tail_events() {
    // Oracle `latestCompletedPrefixBoundary`: standalone events after the last
    // turn/end extend the boundary until a turn/start, append user/message,
    // or inbox splice.
    let mut events = completed_turn_events();
    events.push(event(6, "session/title", json!({"title": "named"})));
    events.push(event(7, "turn/start", json!({"turn": 2})));
    let mut observations = BTreeMap::new();
    observations.insert("source".to_owned(), observation("source", events, None));
    let fixture = fixture(observations, false);

    fixture
        .controller
        .fork(fork_request("source", None))
        .await
        .expect("fork succeeds");
    let created = created_requests(&fixture.host);
    assert_eq!(
        created[0].inherited_event_count,
        Some(7),
        "the standalone session/title event joins the inherited prefix"
    );
    let seed = created[0].seed_events.clone().expect("seed");
    assert_eq!(seed[6].event_type, "session/title");
    assert_eq!(seed[7].event_type, "session/end-seed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_explicit_seq_inside_open_turn_closes_tail_with_forked_cause() {
    // An exact explicit cut inside an open turn is admitted; the open tail
    // receives synthetic forked-cause results and lifecycle endings.
    let mut events = completed_turn_events();
    append_open_turn(&mut events);
    let last = events.len() as i64 - 1;
    let mut observations = BTreeMap::new();
    observations.insert("source".to_owned(), observation("source", events, None));
    let fixture = fixture(observations, false);

    fixture
        .controller
        .fork(fork_request("source", Some(last)))
        .await
        .expect("an exact open cut is admitted");
    let created = created_requests(&fixture.host);
    assert_eq!(created[0].inherited_event_count, Some((last + 1) as usize));
    let seed = created[0].seed_events.clone().expect("seed");
    let marker_index = (last + 1) as usize;
    assert_eq!(seed[marker_index].event_type, "session/end-seed");
    let closers = &seed[marker_index + 1..];
    assert!(
        !closers.is_empty(),
        "the open tail receives synthetic closers after the inherited marker"
    );
    let tool_result = closers
        .iter()
        .find(|event| event.event_type == "tool/result")
        .expect("the unanswered tool call receives a synthetic result");
    let result_text = tool_result.data.to_string();
    assert!(
        result_text.contains("inherited by this branch"),
        "forked wording marks the synthetic result: {result_text}"
    );
    let turn_end = closers
        .iter()
        .find(|event| event.event_type == "turn/end")
        .expect("the open turn receives a synthetic ending");
    assert_eq!(turn_end.data["reason"]["kind"], json!("forked"));
    // Closers are child-owned: they never count toward the inherited prefix.
    assert!(
        closers.iter().all(|event| event.seq > last + 1),
        "closer seqs follow the inherited cut marker"
    );
}

// ---------------------------------------------------------------------------
// Rejections, exact oracle vocabulary.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_rejects_unknown_source_with_session_not_found() {
    let fixture = fixture(BTreeMap::new(), false);
    let error = fixture
        .controller
        .fork(fork_request("missing", None))
        .await
        .expect_err("unknown sources reject");
    assert_eq!(error.code, "session/not-found");
    assert_eq!(error.message, "session \"missing\" not found");
    assert_eq!(error.details, json!({"sessionId": "missing"}));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_rejects_out_of_range_at_seq_as_bad_request() {
    let mut observations = BTreeMap::new();
    observations.insert(
        "source".to_owned(),
        observation("source", completed_turn_events(), None),
    );
    let fixture = fixture(observations, false);
    let error = fixture
        .controller
        .fork(fork_request("source", Some(-1)))
        .await
        .expect_err("negative atSeq rejects before observation");
    assert_eq!(error.code, "gateway/bad-request");
    assert_eq!(error.message, "atSeq must be a non-negative safe integer");
    let error = fixture
        .controller
        .fork(fork_request("source", Some(9_007_199_254_740_992)))
        .await
        .expect_err("unsafe atSeq rejects before observation");
    assert_eq!(error.code, "gateway/bad-request");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_without_completed_turn_is_unavailable() {
    // A session whose only turn is still open has no completed-turn prefix;
    // the default fork point is unavailable rather than rejected mid-turn.
    let mut events = vec![
        surface_event(
            0,
            "system/message",
            json!({"message": {"role": "system", "content": []}}),
        ),
        event(1, "turn/start", json!({"turn": 1})),
        surface_event(
            2,
            "user/message",
            json!({"message": {"role": "user", "content": []}}),
        ),
    ];
    events.shrink_to_fit();
    let mut observations = BTreeMap::new();
    observations.insert("source".to_owned(), observation("source", events, None));
    let fixture = fixture(observations, false);
    let error = fixture
        .controller
        .fork(fork_request("source", None))
        .await
        .expect_err("no completed turn rejects as fork-unavailable");
    assert_eq!(error.code, "session/fork-unavailable");
    assert_eq!(
        error.message,
        "session \"source\" has no completed turn to fork from"
    );
    assert_eq!(error.details, json!({"sessionId": "source"}));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_rejects_exact_seq_beyond_the_log() {
    let events = completed_turn_events();
    let mut observations = BTreeMap::new();
    observations.insert("source".to_owned(), observation("source", events, None));
    let fixture = fixture(observations, false);
    let error = fixture
        .controller
        .fork(fork_request("source", Some(6)))
        .await
        .expect_err("a missing exact event rejects");
    assert_eq!(error.code, "session/fork-unavailable");
    assert_eq!(
        error.message,
        "event 6 does not exist in session \"source\" (last seq: 5)"
    );
}

// ---------------------------------------------------------------------------
// Lineage end-seq accounting.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_end_seq_tracks_persisted_count_below_the_inherited_cut() {
    // A crash-interrupted cold log is balanced with in-memory closers past its
    // durable prefix. Forking through those closers inherits them, but the
    // lineage end seq records only what the parent actually persisted: the
    // sharing backend stores the not-yet-durable inherited events as the
    // child's own frames.
    let mut events = completed_turn_events();
    append_open_turn(&mut events);
    let last = events.len() as i64 - 1;
    let persisted = 6_usize; // only the completed-turn prefix is durable
    let mut observations = BTreeMap::new();
    observations.insert(
        "source".to_owned(),
        observation("source", events, Some(persisted)),
    );
    let fixture = fixture(observations, false);

    fixture
        .controller
        .fork(fork_request("source", Some(last)))
        .await
        .expect("fork through the balanced tail succeeds");
    let created = created_requests(&fixture.host);
    assert_eq!(
        created[0].inherited_event_count,
        Some((last + 1) as usize),
        "the inherited cut counts every copied prefix event"
    );
    assert_eq!(
        created[0].parent_source,
        Some(("source".to_owned(), persisted)),
        "endSeq is min(boundary + 1, persistedEventCount)"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_end_seq_defaults_to_full_prefix_without_persisted_count() {
    let events = completed_turn_events();
    let mut observations = BTreeMap::new();
    observations.insert("source".to_owned(), observation("source", events, None));
    let fixture = fixture(observations, false);
    fixture
        .controller
        .fork(fork_request("source", Some(5)))
        .await
        .expect("fork succeeds");
    let created = created_requests(&fixture.host);
    assert_eq!(
        created[0].parent_source,
        Some(("source".to_owned(), 6)),
        "live sources without a persisted count share the complete prefix"
    );
}

// ---------------------------------------------------------------------------
// Workspace attachment failure shape.
// ---------------------------------------------------------------------------

struct FailingWorkspace {
    id: String,
    session_ids: Vec<String>,
}

#[async_trait]
impl WorkspaceFacade for FailingWorkspace {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn path(&self) -> String {
        "/tmp/project".into()
    }
    fn session_ids(&self) -> Vec<String> {
        self.session_ids.clone()
    }
    async fn attach_session(&self, _session_id: &str) -> Result<(), String> {
        Err("disk full".into())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_reports_workspace_attach_failure_with_child_identity() {
    let events = completed_turn_events();
    let mut observations = BTreeMap::new();
    observations.insert("source".to_owned(), observation("source", events, None));
    let host = Arc::new(FakeHost::new());
    let agents = Arc::new(ApiSessionAgentController::new(host.clone(), None));
    let workspaces: Vec<Arc<dyn WorkspaceFacade>> = vec![Arc::new(FailingWorkspace {
        id: "workspace-1".into(),
        session_ids: vec!["source".into()],
    })];
    let controller = SessionCommandController::new(
        agents,
        Arc::new(FakeResolver),
        Arc::new(FakeWorkspaces { workspaces }),
        Arc::new(FakeLlm),
        Arc::new(FakeLlmCommands),
        Arc::new(FakeDefaultModel),
        Arc::new(FakeLogger),
        None::<Arc<dyn SessionTitleFacade>>,
        Arc::new(FakeAttachments),
        Arc::new(FakeUploads),
        Arc::new(FakeProjections),
        Arc::new(FakeForkQuery {
            observations,
            ancestors: Vec::new(),
        }),
        Arc::new(CoreForkSeed),
        "/tmp".into(),
    );
    let error = controller
        .fork(fork_request("source", Some(5)))
        .await
        .expect_err("attach failure surfaces after the fork commit");
    assert_eq!(error.code, "session/workspace-attach-failed");
    assert!(
        error
            .message
            .contains("was forked but could not attach to workspace"),
        "oracle message shape: {}",
        error.message
    );
    assert!(error.details["workspaceId"] == json!("workspace-1"));
}

// ---------------------------------------------------------------------------
// Core seed builder production adapter.
// ---------------------------------------------------------------------------

#[test]
fn core_fork_seed_rejects_negative_boundary() {
    let events = completed_turn_events();
    let error = CoreForkSeed
        .build_fork_seed(&events, -1)
        .expect_err("negative boundaries never reach the core builder");
    assert!(error.contains("non-negative"), "{error}");
}

#[test]
fn core_fork_seed_rejects_boundary_beyond_the_log() {
    let events = completed_turn_events();
    let error = CoreForkSeed
        .build_fork_seed(&events, 99)
        .expect_err("out-of-range boundaries reject");
    assert!(error.contains("99"), "{error}");
}

#[test]
fn core_fork_seed_empty_prefix_carries_usage_verbatim() {
    // The adapter round-trips wire events losslessly: usage accounting inside
    // inherited step/end events is byte-identical after conversion.
    let events = completed_turn_events();
    let seed = CoreForkSeed
        .build_fork_seed(&events, 5)
        .expect("seed builds");
    let usage_events: HashSet<i64> = seed
        .iter()
        .filter(|event| event.data.get("usage").is_some())
        .map(|event| event.seq)
        .collect();
    assert_eq!(usage_events, HashSet::from([4]));
    assert_eq!(
        seed[4], events[4],
        "usage event survives the wire round-trip"
    );
}
