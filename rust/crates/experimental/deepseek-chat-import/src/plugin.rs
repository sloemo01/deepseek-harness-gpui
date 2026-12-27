//! Cordis plugin half of `packages/experimental/deepseek-chat-import`.
//!
//! The row owns one import slot and the owner-only upload route that carries a
//! `deepseek_data-*.zip` export. The archive is buffered in memory, imported into
//! the caller's Workspace, and released; nothing from the upload reaches disk
//! except the Sessions the importer writes.
//!
//! The route and the importer are the crate's transport-neutral port
//! (`units::u071b`): this module owns the deployment limits, the Cordis service,
//! and the host seams the native host still has to supply.

use std::sync::{Arc, Mutex};

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow, bail},
    async_trait,
    serde_json::Value,
};

use crate::units::u071b::{
    DeepseekChatImportConfig, DeepseekChatImportDependencies, DeepseekChatImportDeploymentLimits,
    DeepseekChatImportLimits, DeepseekChatImportRequest, DeepseekChatImportResult,
    DeepseekChatImportWorkspace, ImportCancellation, ImportClaim, ImportFailure, SingleImportSlot,
    UploadRequest, UploadResponse, UploadRouteHandler, create_upload_route,
    import_deepseek_chat_export, owner_limits,
};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "deepseek-chat-import";

/// Services the row injects. The native host has no `typert` or `connection`
/// request-route surface yet, so only the services the implementation uses are
/// named here.
pub const INJECT: [&str; 2] = ["sessionPersistence", "workspaceRegistry"];

/// Service key the oracle's `super(ctx, 'deepseekChatImport')` publishes.
pub const SERVICE_KEY: &str = "deepseekChatImport";

/// Absolute route that receives one export archive.
pub use crate::units::u071b::{UPLOAD_PATH, UPLOAD_ROUTE};

/// Host seams the row needs. The native host supplies them; without them the
/// service still holds its slot and answers the route's refusals, and every
/// import reports that the Workspace does not exist.
pub trait ChatImportHost: Send + Sync {
    /// Durable store, attachment store, id minting, and diagnostics.
    fn dependencies(&self) -> Arc<dyn DeepseekChatImportDependencies>;
    /// Resolve the target Workspace by the id the request's query names.
    fn workspace(&self, workspace_id: &str) -> Option<Arc<dyn DeepseekChatImportWorkspace>>;
    /// Report an import failure that is neither an archive failure nor a cancellation.
    fn failed(&self, error: &ImportFailure);
}

/// Parse one row's `config` object with the schemastery defaults and bounds.
///
/// # Errors
/// `$.<field> <schemastery message>` for a wrong type or a bound violation.
pub fn config_from_value(value: &Value) -> Result<DeepseekChatImportConfig> {
    let default = DeepseekChatImportConfig::default();
    Ok(DeepseekChatImportConfig {
        max_sessions: natural(value, "maxSessions", default.max_sessions as u64, 1)? as usize,
        max_upload_bytes: natural(value, "maxUploadBytes", default.max_upload_bytes, 1)?,
        max_entry_bytes: natural(value, "maxEntryBytes", default.max_entry_bytes, 1)?,
        max_title_bytes: natural(value, "maxTitleBytes", default.max_title_bytes as u64, 1)?
            as usize,
    })
}

fn natural(value: &Value, field: &str, default: u64, min: u64) -> Result<u64> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(number)) => {
            let Some(number) = number.as_f64() else {
                bail!("$.{field} expected natural but got {number}");
            };
            if number.fract() != 0.0 {
                bail!("$.{field} expected natural multiple of 1 but got {number}");
            }
            let number = number as u64;
            if number < min {
                bail!("$.{field} expected natural >= {min} but got {number}");
            }
            Ok(number)
        }
        Some(other) => bail!("$.{field} expected natural but got {}", display_json(other)),
    }
}

fn display_json(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => format!("{text:?}"),
        Value::Array(_) => "[object Array]".into(),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// The upload route's hosting service: deployment limits, the single import
/// slot, and the host seams one import uses.
pub struct DeepseekChatImportService {
    config: DeepseekChatImportConfig,
    slot: SingleImportSlot,
    host: Mutex<Option<Arc<dyn ChatImportHost>>>,
}

impl DeepseekChatImportService {
    pub fn new(config: DeepseekChatImportConfig) -> Self {
        Self {
            config,
            slot: SingleImportSlot::default(),
            host: Mutex::new(None),
        }
    }

    /// The deployment limits this service was configured with.
    pub fn config(&self) -> DeepseekChatImportConfig {
        self.config
    }

    /// Install the host seams. A second installation replaces the first.
    pub fn attach_host(&self, host: Arc<dyn ChatImportHost>) {
        *self.host.lock().expect("chat import host poisoned") = Some(host);
    }

    fn host(&self) -> Option<Arc<dyn ChatImportHost>> {
        self.host.lock().expect("chat import host poisoned").clone()
    }

    fn deployment_limits(&self) -> DeepseekChatImportDeploymentLimits {
        DeepseekChatImportDeploymentLimits {
            max_sessions: self.config.max_sessions,
            max_entry_bytes: self.config.max_entry_bytes,
            max_title_bytes: self.config.max_title_bytes,
        }
    }

    /// Owner-only limits the browser checks before uploading.
    ///
    /// # Errors
    /// [`owner_limits`]'s refusal for a non-owner caller, and cancellation.
    pub fn limits(
        &self,
        owner: bool,
        signal: &ImportCancellation,
    ) -> Result<DeepseekChatImportLimits, ImportFailure> {
        owner_limits(&self.config, owner, signal)
    }

    /// Take the single import slot, or `None` while another import holds it.
    pub fn claim(&self) -> Option<Arc<dyn ImportClaim>> {
        self.slot.claim()
    }

    /// Cancel the running import and wait until it stops writing.
    pub async fn unload(&self) {
        self.slot.unload().await;
    }

    /// Serve one buffered upload exactly as the oracle route does.
    ///
    /// # Errors
    /// The importer's non-archive, non-cancellation failure; the route answers
    /// archive failures and cancellation inside the NDJSON body.
    pub async fn handle_upload(
        self: &Arc<Self>,
        request: UploadRequest,
        signal: ImportCancellation,
    ) -> Result<UploadResponse, ImportFailure> {
        create_upload_route(Arc::clone(self), request, signal).await
    }
}

#[async_trait]
impl UploadRouteHandler for DeepseekChatImportService {
    fn max_upload_bytes(&self) -> u64 {
        self.config.max_upload_bytes
    }

    fn claim(&self) -> Option<Arc<dyn ImportClaim>> {
        self.slot.claim()
    }

    fn workspace(&self, workspace_id: &str) -> Option<Arc<dyn DeepseekChatImportWorkspace>> {
        self.host()?.workspace(workspace_id)
    }

    async fn import(
        &self,
        archive: Vec<u8>,
        workspace: Arc<dyn DeepseekChatImportWorkspace>,
        on_progress: Box<dyn FnMut(usize, usize) + Send>,
        signal: ImportCancellation,
    ) -> Result<DeepseekChatImportResult, ImportFailure> {
        let host = self
            .host()
            .ok_or_else(|| ImportFailure::Other("the chat import host is not attached".into()))?;
        let mut on_progress = on_progress;
        import_deepseek_chat_export(
            host.dependencies(),
            DeepseekChatImportRequest {
                archive: &archive,
                workspace: &*workspace,
                limits: self.deployment_limits(),
                on_progress: &mut *on_progress,
            },
            signal,
        )
        .await
    }

    fn failed(&self, error: &ImportFailure) {
        if let Some(host) = self.host() {
            host.failed(error);
        }
    }
}

/// The DeepSeek chat export importer row.
pub struct DeepseekChatImportPlugin {
    config: DeepseekChatImportConfig,
}

impl DeepseekChatImportPlugin {
    pub fn new(config: DeepseekChatImportConfig) -> Self {
        Self { config }
    }
}

#[async_trait]
impl Plugin for DeepseekChatImportPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let service = Arc::new(DeepseekChatImportService::new(self.config));
        ctx.provide(SERVICE_KEY, Arc::clone(&service))
            .map_err(|error| anyhow!("{error}"))?;
        // Unloading cancels the running import and completes only after it stops writing.
        ctx.effect(move || {
            let service = Arc::clone(&service);
            async move {
                service.unload().await;
            }
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u071b::{
        DeepseekChatImportLine, DeepseekChatImportResponse, ImportSessionHandle,
        ImportSessionHeader, ImportSessionPersistence,
    };
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::{self, json};

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    #[derive(Clone, Debug)]
    struct RecordedSession {
        header: ImportSessionHeader,
        events: Vec<Value>,
    }

    #[derive(Clone, Default)]
    struct FakePersistence {
        sessions: Arc<Mutex<Vec<RecordedSession>>>,
        attached: Arc<Mutex<Vec<String>>>,
    }

    struct FakeHandle {
        session: RecordedSession,
        persistence: FakePersistence,
    }

    #[async_trait]
    impl ImportSessionHandle for FakeHandle {
        async fn append(&mut self, events: &[Value]) -> Result<(), String> {
            self.session.events.extend(events.iter().cloned());
            Ok(())
        }
        async fn flush(&mut self) -> Result<(), String> {
            Ok(())
        }
        async fn close(&mut self) -> Result<(), String> {
            self.persistence
                .sessions
                .lock()
                .expect("sessions")
                .push(self.session.clone());
            Ok(())
        }
    }

    #[async_trait]
    impl ImportSessionPersistence for FakePersistence {
        async fn create(
            &self,
            header: &ImportSessionHeader,
            _signal: &ImportCancellation,
        ) -> Result<Box<dyn ImportSessionHandle>, String> {
            Ok(Box::new(FakeHandle {
                session: RecordedSession {
                    header: header.clone(),
                    events: Vec::new(),
                },
                persistence: self.clone(),
            }))
        }
    }

    struct FakeWorkspace {
        persistence: FakePersistence,
        path: String,
    }

    #[async_trait]
    impl DeepseekChatImportWorkspace for FakeWorkspace {
        fn id(&self) -> &str {
            "w1"
        }
        fn path(&self) -> &str {
            &self.path
        }
        async fn attach_session(&self, session_id: &str) -> Result<(), String> {
            self.persistence
                .attached
                .lock()
                .expect("attached")
                .push(session_id.to_owned());
            Ok(())
        }
    }

    struct FakeDependencies {
        persistence: FakePersistence,
    }

    impl DeepseekChatImportDependencies for FakeDependencies {
        fn persistence(&self) -> &dyn ImportSessionPersistence {
            &self.persistence
        }
        fn workspace_registered(&self, workspace_id: &str) -> bool {
            workspace_id == "w1"
        }
        fn create_id(&self) -> String {
            "session-1".into()
        }
        fn warn(&self, _message: &str) {}
    }

    struct FakeHost {
        dependencies: Arc<dyn DeepseekChatImportDependencies>,
        workspace: Arc<dyn DeepseekChatImportWorkspace>,
        failures: Arc<Mutex<Vec<String>>>,
    }

    impl ChatImportHost for FakeHost {
        fn dependencies(&self) -> Arc<dyn DeepseekChatImportDependencies> {
            Arc::clone(&self.dependencies)
        }
        fn workspace(&self, workspace_id: &str) -> Option<Arc<dyn DeepseekChatImportWorkspace>> {
            (workspace_id == "w1").then(|| Arc::clone(&self.workspace))
        }
        fn failed(&self, error: &ImportFailure) {
            self.failures
                .lock()
                .expect("failures")
                .push(error.to_string());
        }
    }

    fn workspace_directory() -> String {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "dsh-chat-import-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&path).expect("workspace dir");
        path.display().to_string()
    }

    fn fake_host() -> (Arc<FakeHost>, FakePersistence) {
        fake_host_at(&workspace_directory())
    }

    fn fake_host_at(path: &str) -> (Arc<FakeHost>, FakePersistence) {
        let persistence = FakePersistence::default();
        let host = Arc::new(FakeHost {
            dependencies: Arc::new(FakeDependencies {
                persistence: persistence.clone(),
            }),
            workspace: Arc::new(FakeWorkspace {
                persistence: persistence.clone(),
                path: path.to_owned(),
            }),
            failures: Arc::new(Mutex::new(Vec::new())),
        });
        (host, persistence)
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffff_u32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// Minimal stored-entry ZIP writer for fixtures.
    fn stored_zip(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut output = Vec::new();
        let mut directory = Vec::new();
        for (name, data) in entries {
            let offset = output.len() as u32;
            let crc = crc32(data);
            output.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
            output.extend_from_slice(&20_u16.to_le_bytes());
            output.extend_from_slice(&0_u16.to_le_bytes());
            output.extend_from_slice(&0_u16.to_le_bytes());
            output.extend_from_slice(&0_u16.to_le_bytes());
            output.extend_from_slice(&0_u16.to_le_bytes());
            output.extend_from_slice(&crc.to_le_bytes());
            output.extend_from_slice(&(data.len() as u32).to_le_bytes());
            output.extend_from_slice(&(data.len() as u32).to_le_bytes());
            output.extend_from_slice(&(name.len() as u16).to_le_bytes());
            output.extend_from_slice(&0_u16.to_le_bytes());
            output.extend_from_slice(name.as_bytes());
            output.extend_from_slice(data);
            directory.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
            directory.extend_from_slice(&20_u16.to_le_bytes());
            directory.extend_from_slice(&20_u16.to_le_bytes());
            directory.extend_from_slice(&0_u16.to_le_bytes());
            directory.extend_from_slice(&0_u16.to_le_bytes());
            directory.extend_from_slice(&0_u16.to_le_bytes());
            directory.extend_from_slice(&0_u16.to_le_bytes());
            directory.extend_from_slice(&crc.to_le_bytes());
            directory.extend_from_slice(&(data.len() as u32).to_le_bytes());
            directory.extend_from_slice(&(data.len() as u32).to_le_bytes());
            directory.extend_from_slice(&(name.len() as u16).to_le_bytes());
            directory.extend_from_slice(&0_u16.to_le_bytes());
            directory.extend_from_slice(&0_u16.to_le_bytes());
            directory.extend_from_slice(&0_u16.to_le_bytes());
            directory.extend_from_slice(&0_u16.to_le_bytes());
            directory.extend_from_slice(&0_u32.to_le_bytes());
            directory.extend_from_slice(&offset.to_le_bytes());
            directory.extend_from_slice(name.as_bytes());
        }
        let directory_offset = output.len() as u32;
        let directory_size = directory.len() as u32;
        output.extend_from_slice(&directory);
        output.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        output.extend_from_slice(&0_u16.to_le_bytes());
        output.extend_from_slice(&0_u16.to_le_bytes());
        output.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        output.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        output.extend_from_slice(&directory_size.to_le_bytes());
        output.extend_from_slice(&directory_offset.to_le_bytes());
        output.extend_from_slice(&0_u16.to_le_bytes());
        output
    }

    fn archive() -> Vec<u8> {
        let index = json!([
            {"id": "c1", "inserted_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-02T00:00:00Z"},
        ]);
        let conversation = json!({
            "id": "c1",
            "title": "Hello there",
            "inserted_at": "2026-01-01T00:00:00Z",
            "current_message_id": 2,
            "messages": [
                {"id": 1, "parent_id": null, "role": "USER", "status": "FINISHED",
                 "inserted_at": "2026-01-01T00:00:00Z",
                 "fragments": [{"type": "REQUEST", "content": "hello"}]},
                {"id": 2, "parent_id": 1, "role": "ASSISTANT", "status": "FINISHED",
                 "inserted_at": "2026-01-01T00:00:01Z",
                 "fragments": [{"type": "RESPONSE", "content": "hi"}]},
            ],
        });
        stored_zip(&[
            ("manifest.json", br#"{"export_format_version":3}"#.to_vec()),
            (
                "chat_session_index.json",
                serde_json::to_vec(&index).expect("index"),
            ),
            (
                "chat_sessions/c1.json",
                serde_json::to_vec(&conversation).expect("conversation"),
            ),
        ])
    }

    fn upload(url: &str, content_type: &str, body: Vec<u8>) -> UploadRequest {
        UploadRequest {
            content_type: Some(content_type.into()),
            url: url.into(),
            content_length: Some(body.len() as u64),
            body: vec![body],
        }
    }

    fn body_text(response: &UploadResponse) -> String {
        String::from_utf8(response.body.concat()).expect("utf8")
    }

    fn body_lines(response: &UploadResponse) -> Vec<DeepseekChatImportLine> {
        body_text(response)
            .lines()
            .map(|line| serde_json::from_str(line).expect("ndjson line"))
            .collect()
    }

    #[test]
    fn config_fills_the_oracle_defaults() {
        let config = config_from_value(&json!({})).expect("defaults");
        assert_eq!(config, DeepseekChatImportConfig::default());
        assert_eq!(config.max_sessions, 1_000);
        assert_eq!(config.max_upload_bytes, 512 * 1024 * 1024);
        assert_eq!(config.max_entry_bytes, 256 * 1024 * 1024);
        assert_eq!(config.max_title_bytes, 80);
        assert_eq!(
            config_from_value(&json!({"maxSessions": 3, "maxUploadBytes": 10})).expect("values"),
            DeepseekChatImportConfig {
                max_sessions: 3,
                max_upload_bytes: 10,
                max_entry_bytes: 256 * 1024 * 1024,
                max_title_bytes: 80,
            }
        );
    }

    #[test]
    fn config_reports_the_schemastery_messages() {
        assert_eq!(
            config_from_value(&json!({"maxSessions": 0}))
                .unwrap_err()
                .to_string(),
            "$.maxSessions expected natural >= 1 but got 0"
        );
        assert_eq!(
            config_from_value(&json!({"maxUploadBytes": "big"}))
                .unwrap_err()
                .to_string(),
            "$.maxUploadBytes expected natural but got \"big\""
        );
        assert_eq!(
            config_from_value(&json!({"maxTitleBytes": 1.5}))
                .unwrap_err()
                .to_string(),
            "$.maxTitleBytes expected natural multiple of 1 but got 1.5"
        );
    }

    #[test]
    fn only_the_owner_reads_the_limits() {
        let service = DeepseekChatImportService::new(DeepseekChatImportConfig::default());
        let signal = ImportCancellation::default();
        assert_eq!(
            service.limits(true, &signal).expect("owner"),
            DeepseekChatImportLimits {
                max_upload_bytes: 512 * 1024 * 1024
            }
        );
        assert_eq!(
            service.limits(false, &signal).unwrap_err().to_string(),
            "only the owner may import DeepSeek chat exports"
        );
    }

    #[test]
    fn route_answers_the_oracle_refusals() {
        block_on(async {
            let service = Arc::new(DeepseekChatImportService::new(DeepseekChatImportConfig {
                max_upload_bytes: 16,
                ..DeepseekChatImportConfig::default()
            }));
            let (host, _) = fake_host();
            service.attach_host(host.clone());
            let signal = ImportCancellation::default();

            let wrong_type = service
                .handle_upload(
                    upload(
                        &format!("http://host{UPLOAD_PATH}?workspaceId=w1"),
                        "text/plain",
                        vec![],
                    ),
                    signal.clone(),
                )
                .await
                .expect("route");
            assert_eq!(wrong_type.status, 415);
            assert_eq!(
                body_text(&wrong_type),
                "content type must be application/octet-stream"
            );

            let missing_workspace = service
                .handle_upload(
                    upload(
                        &format!("http://host{UPLOAD_PATH}"),
                        "application/octet-stream",
                        vec![],
                    ),
                    signal.clone(),
                )
                .await
                .expect("route");
            assert_eq!(missing_workspace.status, 400);
            assert_eq!(body_text(&missing_workspace), "workspaceId is required");

            let too_large = service
                .handle_upload(
                    upload(
                        &format!("http://host{UPLOAD_PATH}?workspaceId=w1"),
                        "application/octet-stream",
                        vec![0; 32],
                    ),
                    signal.clone(),
                )
                .await
                .expect("route");
            assert_eq!(too_large.status, 200);
            let lines = body_lines(&too_large);
            assert_eq!(lines.len(), 1);
            match &lines[0] {
                DeepseekChatImportLine::Outcome {
                    outcome: DeepseekChatImportResponse::Err { error },
                } => {
                    assert_eq!(
                        error.reason,
                        crate::units::u071b::DeepseekChatImportFailureReason::TooLarge
                    );
                    assert_eq!(error.message, "the archive exceeds 16 bytes");
                }
                other => panic!("unexpected line {other:?}"),
            }

            let unknown = service
                .handle_upload(
                    upload(
                        &format!("http://host{UPLOAD_PATH}?workspaceId=w2"),
                        "application/octet-stream",
                        vec![0; 4],
                    ),
                    signal.clone(),
                )
                .await
                .expect("route");
            let text = body_text(&unknown);
            assert!(text.contains("workspace w2 does not exist"), "{text}");
        });
    }

    #[test]
    fn busy_refuses_a_second_concurrent_import() {
        block_on(async {
            let service = Arc::new(DeepseekChatImportService::new(
                DeepseekChatImportConfig::default(),
            ));
            let (host, _) = fake_host();
            service.attach_host(host);
            let claim = service.claim().expect("first claim");
            let response = service
                .handle_upload(
                    upload(
                        &format!("http://host{UPLOAD_PATH}?workspaceId=w1"),
                        "application/octet-stream",
                        vec![],
                    ),
                    ImportCancellation::default(),
                )
                .await
                .expect("route");
            let text = body_text(&response);
            assert!(text.contains("\"reason\":\"busy\""), "{text}");
            assert!(text.contains("another import is running"), "{text}");
            claim.release();
            assert!(service.claim().is_some());
        });
    }

    #[test]
    fn import_streams_progress_and_one_outcome_line() {
        block_on(async {
            let service = Arc::new(DeepseekChatImportService::new(
                DeepseekChatImportConfig::default(),
            ));
            let workspace_path = workspace_directory();
            let (host, persistence) = fake_host_at(&workspace_path);
            service.attach_host(host);
            let response = service
                .handle_upload(
                    upload(
                        &format!("http://host{UPLOAD_PATH}?workspaceId=w1"),
                        "application/octet-stream",
                        archive(),
                    ),
                    ImportCancellation::default(),
                )
                .await
                .expect("import");
            assert_eq!(response.status, 200);
            let lines = body_lines(&response);
            assert_eq!(lines.len(), 3, "{lines:?}");
            // The importer reports the accepted total before the first write, exactly
            // like `importDeepseekChatExport`.
            assert_eq!(
                lines[0],
                DeepseekChatImportLine::Progress { done: 0, total: 1 }
            );
            assert_eq!(
                lines[1],
                DeepseekChatImportLine::Progress { done: 1, total: 1 }
            );
            match &lines[2] {
                DeepseekChatImportLine::Outcome {
                    outcome: DeepseekChatImportResponse::Ok { value },
                } => {
                    assert_eq!(value.workspace_id, "w1");
                    assert_eq!(value.workspace_path, workspace_path);
                    assert_eq!(value.session_ids, vec!["session-1"]);
                    assert_eq!(value.conversation_count, 1);
                    assert_eq!(value.omitted_by_limit, 0);
                    assert!(value.skipped.is_empty());
                }
                other => panic!("unexpected line {other:?}"),
            }
            let sessions = persistence.sessions.lock().expect("sessions");
            assert_eq!(sessions.len(), 1);
            assert_eq!(sessions[0].header.cwd, workspace_path);
            assert_eq!(sessions[0].header.version, 4);
            assert_eq!(
                persistence.attached.lock().expect("attached").clone(),
                vec!["session-1"]
            );
            let events = &sessions[0].events;
            assert!(events.iter().any(|event| event["type"] == "session/title"));
            assert!(events.iter().any(|event| event["type"] == "user/message"));
            assert!(events.iter().any(|event| event["type"] == "turn/start"));
        });
    }

    #[test]
    fn plugin_publishes_the_service_and_disposes_the_slot() {
        block_on(async {
            let mut runtime = Runtime::new();
            let plugin = DeepseekChatImportPlugin::new(DeepseekChatImportConfig::default());
            runtime.mount(&plugin).await.expect("mount");
            let service = runtime
                .get::<DeepseekChatImportService>(SERVICE_KEY)
                .expect("service");
            assert_eq!(service.config().max_sessions, 1_000);
            let claim = service.claim().expect("claim");
            let signal = claim.signal();
            // The slot is released by the import's owner; shutdown cancels and joins it.
            let releaser = dsh_prelude::tokio::spawn(async move {
                dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                claim.release();
            });
            runtime.shutdown().await;
            assert!(signal.is_cancelled());
            releaser.await.expect("release task");
        });
    }
}
