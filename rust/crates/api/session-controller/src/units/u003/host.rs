//! Host Session Remote owner facade.
//!
//! This module ports the externally visible endpoint behavior of `src/index.ts`
//! that belongs directly to the Session Controller shell: authorization
//! filtering, prompt admission validation, desktop-path verification/error
//! mapping, migration preflight, and control-stream access filtering.  The
//! business controllers themselves are narrow ports because their owning
//! migration units (commands, history, state, web/follow, model catalog,
//! native commands, filesystem, and remote access) are implemented separately.

use super::remote::CancelToken;
use super::wire::*;
use async_trait::async_trait;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

/// Normalized caller source produced by the prompt endpoint before command admission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptSource {
    pub kind: PromptSourceKind,
    pub rpc_id: SessionRequestId,
    pub client_time_zone: Option<String>,
    pub principal: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptSourceKind {
    Retry,
    User,
}

/// Port implemented by the Session command-controller migration unit.
#[async_trait]
pub trait SessionCommandPort: Send + Sync {
    async fn create(&self, request: SessionCreateRequest) -> RemoteResult<SessionCreateValue>;
    async fn select_model(
        &self,
        request: SessionSelectModelRequest,
    ) -> RemoteResult<SessionSelectModelValue>;
    async fn rename(&self, request: SessionRenameRequest) -> RemoteResult<SessionRenameValue>;
    async fn fork(&self, request: SessionForkRequest) -> RemoteResult<SessionForkValue>;
    async fn prompt(
        &self,
        request: SessionPromptRequest,
        source: PromptSource,
    ) -> RemoteResult<SessionPromptValue>;
    async fn attachment(
        &self,
        request: SessionAttachmentRequest,
    ) -> RemoteResult<SessionAttachmentValue>;
    async fn update_queue(
        &self,
        request: SessionUpdateQueueRequest,
    ) -> RemoteResult<SessionUpdateQueueValue>;
    fn cancel(&self, request: SessionCancelRequest) -> RemoteResult<SessionCancelValue>;
}

/// Cold history read port owned by the history-controller migration unit.
#[async_trait]
pub trait SessionHistoryPort: Send + Sync {
    async fn events(
        &self,
        request: SessionPageRequest,
        signal: CancelToken,
    ) -> RemoteResult<SessionEventsPage>;
    async fn projections(
        &self,
        request: SessionProjectionsRequest,
        signal: CancelToken,
    ) -> RemoteResult<Option<SessionProjectionsValue>>;
}

/// Passive-state read port owned by the state-controller migration unit.
#[async_trait]
pub trait SessionStatePort: Send + Sync {
    async fn state(
        &self,
        request: SessionStateRequest,
        signal: CancelToken,
    ) -> RemoteResult<SessionState>;
    async fn wait(
        &self,
        request: SessionWaitRequest,
        signal: CancelToken,
    ) -> RemoteResult<SessionWaitValue>;
}

/// Session-list read port owned by the Host list unit.
#[async_trait]
pub trait SessionListPort: Send + Sync {
    async fn list(&self, signal: CancelToken) -> RemoteResult<Vec<SessionSummary>>;
    async fn search(&self, query: String, signal: CancelToken) -> RemoteResult<SessionSearchValue>;
}

/// Gateway authorization seam.
pub trait RemoteAccessPort: Send + Sync {
    fn allows_session(&self, session_id: &SessionId) -> bool;
}

/// Host filesystem path verification seam. Implementations must prove that the
/// caller-visible Host path round-trips through the composed filesystem exactly
/// as `verifyDesktopPath` does in the TypeScript oracle.
#[async_trait]
pub trait SessionFilesystemPort: Send + Sync {
    async fn verify_desktop_path(
        &self,
        host_path: String,
        signal: CancelToken,
    ) -> RemoteResult<String>;
}

/// Native desktop integration seam.
#[async_trait]
pub trait NativeDesktopPort: Send + Sync {
    fn can_open_path(&self) -> bool;
    fn file_manager(&self) -> Option<HostFileManager>;
    async fn open_path(&self, path: String, signal: CancelToken) -> Result<(), String>;
    async fn reveal_path(&self, path: String, signal: CancelToken) -> Result<(), String>;
    async fn open_file_application(
        &self,
        path: String,
        application: String,
        signal: CancelToken,
    ) -> Result<(), String>;
    async fn file_applications(
        &self,
        path: String,
        signal: CancelToken,
    ) -> Result<Vec<SessionWorkspacePathApplication>, String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HostFileManager {
    Finder,
    Explorer,
    Directory,
}

use serde::{Deserialize, Serialize};

/// Migration-status preflight seam owned by session persistence/agent runtime.
#[async_trait]
pub trait SessionMigrationPort: Send + Sync {
    /// Whether a live Agent already makes migration irrelevant.
    fn is_live(&self, session_id: &SessionId) -> bool;
    /// Whether cold storage requires migration before a fork may proceed.
    async fn cold_requires_migration(&self, session_id: &SessionId) -> RemoteResult<bool>;
}

/// Model catalog/default ports owned by the catalog and agent-default-model units.
///
/// The shell owns the oracle's `initializeDefaultModel` decision flow; this
/// port supplies exactly the host facts and durable default mutation it needs.
#[async_trait]
pub trait SessionModelPort: Send + Sync {
    async fn has_provider_api_key(&self) -> RemoteResult<bool>;
    async fn model_catalog(&self) -> RemoteResult<ModelCatalog>;
    async fn save_default_selection(&self, selection: ModelSelection) -> RemoteResult<()>;
}

/// Host integration bundle for the Session Controller shell.
#[derive(Clone)]
pub struct HostSessionPorts {
    pub commands: Arc<dyn SessionCommandPort>,
    pub history: Arc<dyn SessionHistoryPort>,
    pub state: Arc<dyn SessionStatePort>,
    pub list: Arc<dyn SessionListPort>,
    pub remote_access: Arc<dyn RemoteAccessPort>,
    pub filesystem: Arc<dyn SessionFilesystemPort>,
    pub desktop: Arc<dyn NativeDesktopPort>,
    pub migration: Arc<dyn SessionMigrationPort>,
    pub models: Arc<dyn SessionModelPort>,
}

/// Host service backing the generated `session` Remote namespace.
pub struct HostSessionController {
    ports: HostSessionPorts,
    host_name: String,
}

impl HostSessionController {
    pub fn new(ports: HostSessionPorts, host_name: impl Into<String>) -> Self {
        Self {
            ports,
            host_name: host_name.into(),
        }
    }

    /// Read all visible Session rows without resuming an Agent, filtered by remote access.
    pub async fn list(&self, signal: CancelToken) -> RemoteResult<SessionListValue> {
        let items = self
            .ports
            .list
            .list(signal)
            .await?
            .into_iter()
            .filter(|item| self.ports.remote_access.allows_session(&item.session_id))
            .collect();
        Ok(SessionListValue { items })
    }

    /// Search visible Session content without resuming an Agent. `has_more`
    /// deliberately describes the bounded pre-filter Host result.
    pub async fn search(
        &self,
        request: SessionSearchRequest,
        signal: CancelToken,
    ) -> RemoteResult<SessionSearchValue> {
        let result = self.ports.list.search(request.query, signal).await?;
        Ok(SessionSearchValue {
            items: result
                .items
                .into_iter()
                .filter(|item| self.ports.remote_access.allows_session(&item.session_id))
                .collect(),
            has_more: result.has_more,
        })
    }

    pub async fn create(&self, request: SessionCreateRequest) -> RemoteResult<SessionCreateValue> {
        self.ports.commands.create(request).await
    }

    pub async fn select_model(
        &self,
        request: SessionSelectModelRequest,
    ) -> RemoteResult<SessionSelectModelValue> {
        self.ports.commands.select_model(request).await
    }

    /// Select the first available account model after login when no provider
    /// API key is configured, exactly as the oracle's endpoint does.
    pub async fn initialize_default_model(&self) -> RemoteResult<()> {
        initialize_default_model_with_port(self.ports.models.as_ref()).await
    }

    pub async fn model_catalog(&self) -> RemoteResult<ModelCatalog> {
        self.ports.models.model_catalog().await
    }

    /// Report whether this deployment can hand a workspace path to a native desktop.
    pub fn can_open_workspace_path(&self) -> bool {
        self.ports.desktop.can_open_path()
    }

    /// Describe the serving desktop for authenticated file-action routes.
    pub fn workspace_desktop(&self) -> WorkspaceDesktopValue {
        let file_manager = self.ports.desktop.file_manager();
        WorkspaceDesktopValue {
            name: self.host_name.clone(),
            available: file_manager.is_some() && self.ports.desktop.can_open_path(),
            file_manager,
        }
    }

    /// Verify one path through the composed filesystem and open it on the Host desktop.
    pub async fn open_workspace_path(
        &self,
        request: SessionOpenWorkspacePathRequest,
        signal: CancelToken,
    ) -> RemoteResult<SessionOpenWorkspacePathValue> {
        let result = self.open_workspace_path_inner(request, &signal).await;
        match result {
            Ok(value) => Ok(value),
            Err(error) => Err(error),
        }
    }

    async fn open_workspace_path_inner(
        &self,
        request: SessionOpenWorkspacePathRequest,
        signal: &CancelToken,
    ) -> RemoteResult<SessionOpenWorkspacePathValue> {
        if signal.is_cancelled() {
            return Err(RemoteFailure::cancelled("path open was aborted"));
        }
        let path = self
            .verify_desktop_path(request.path, signal.clone())
            .await?;
        let operation = match (request.action, request.application) {
            (Some(OpenWorkspacePathAction::Reveal), _) => {
                self.ports.desktop.reveal_path(path, signal.clone()).await
            }
            (None, Some(application)) => {
                self.ports
                    .desktop
                    .open_file_application(path, application, signal.clone())
                    .await
            }
            (None, None) => self.ports.desktop.open_path(path, signal.clone()).await,
        };
        if signal.is_cancelled() {
            return Err(RemoteFailure::cancelled("path open was aborted"));
        }
        operation.map_err(|_| RemoteFailure::internal("path open failed"))?;
        Ok(SessionOpenWorkspacePathValue { opened: true })
    }

    /// Query current file handlers on the serving desktop without activating an Agent.
    pub async fn workspace_path_applications(
        &self,
        path: String,
        signal: CancelToken,
    ) -> RemoteResult<Vec<SessionWorkspacePathApplication>> {
        if !self.ports.desktop.can_open_path() {
            return Ok(Vec::new());
        }
        if signal.is_cancelled() {
            return Err(RemoteFailure::cancelled("application query was aborted"));
        }
        let verified = self.verify_desktop_path(path, signal.clone()).await?;
        let result = self
            .ports
            .desktop
            .file_applications(verified, signal.clone())
            .await;
        if signal.is_cancelled() {
            return Err(RemoteFailure::cancelled("application query was aborted"));
        }
        result.map_err(|_| RemoteFailure::internal("file application query failed"))
    }

    async fn verify_desktop_path(&self, path: String, signal: CancelToken) -> RemoteResult<String> {
        if path.is_empty() {
            return Err(RemoteFailure::bad_request(
                "A non-empty file path is required",
            ));
        }
        signal.throw_if_cancelled()?;
        // TypeScript path.resolve normalizes before the composed-filesystem proof.
        // Rust keeps relative input lexical here because only the filesystem port
        // knows the Host process cwd and virtual mapping semantics.
        let host_path = normalize_host_path(&path);
        self.ports
            .filesystem
            .verify_desktop_path(host_path, signal)
            .await
    }

    pub async fn rename(&self, request: SessionRenameRequest) -> RemoteResult<SessionRenameValue> {
        self.ports.commands.rename(request).await
    }

    /// Fork one cold-readable exact event prefix, refusing cold migration when asked.
    pub async fn fork(&self, request: SessionForkRequest) -> RemoteResult<SessionForkValue> {
        if request.allow_migration == Some(false)
            && !self.ports.migration.is_live(&request.session_id)
        {
            if self
                .ports
                .migration
                .cold_requires_migration(&request.session_id)
                .await?
                && !self.ports.migration.is_live(&request.session_id)
            {
                return Err(RemoteFailure::new(
                    "session/migration-required",
                    "Open the source Session to complete migration before forking",
                    serde_json::json!({ "sessionId": request.session_id }),
                ));
            }
        }
        self.ports.commands.fork(request).await
    }

    /// Admit one prompt after wire validation and source normalization.
    pub async fn prompt(
        &self,
        request: SessionPromptRequest,
        signal: CancelToken,
        principal: Option<String>,
    ) -> RemoteResult<SessionPromptValue> {
        signal.throw_if_cancelled()?;
        if !request.content.is_empty() && !has_prompt_content(&request.content) {
            return Err(RemoteFailure::bad_request(
                "prompt content must include non-whitespace text or an attachment",
            ));
        }
        let client_time_zone = match &request.client_time_zone {
            None => None,
            Some(value) => match canonical_client_time_zone(value) {
                Some(value) => Some(value),
                None => {
                    return Err(RemoteFailure::new(
                        "session/invalid-time-zone",
                        "clientTimeZone must be UTC or a valid IANA Area/Location name",
                        serde_json::json!({ "value": value }),
                    ));
                }
            },
        };
        let source = PromptSource {
            kind: if request.content.is_empty() {
                PromptSourceKind::Retry
            } else {
                PromptSourceKind::User
            },
            rpc_id: request.request_id.clone(),
            client_time_zone,
            principal,
        };
        self.ports.commands.prompt(request, source).await
    }

    pub async fn attachment(
        &self,
        request: SessionAttachmentRequest,
    ) -> RemoteResult<SessionAttachmentValue> {
        self.ports.commands.attachment(request).await
    }

    pub async fn update_queue(
        &self,
        request: SessionUpdateQueueRequest,
    ) -> RemoteResult<SessionUpdateQueueValue> {
        self.ports.commands.update_queue(request).await
    }

    pub fn cancel(&self, request: SessionCancelRequest) -> RemoteResult<SessionCancelValue> {
        self.ports.commands.cancel(request)
    }

    /// Read one cold-safe, message-aligned history page.
    pub async fn events(
        &self,
        request: SessionPageRequest,
        signal: CancelToken,
    ) -> RemoteResult<SessionEventsPage> {
        self.ports.history.events(request, signal).await
    }

    pub async fn state(
        &self,
        request: SessionStateRequest,
        signal: CancelToken,
    ) -> RemoteResult<SessionState> {
        self.ports.state.state(request, signal).await
    }

    pub async fn wait(
        &self,
        request: SessionWaitRequest,
        signal: CancelToken,
    ) -> RemoteResult<SessionWaitValue> {
        self.ports.state.wait(request, signal).await
    }

    /// Read exact projections, returning cached hints only when migration is required.
    pub async fn projections(
        &self,
        request: SessionProjectionsRequest,
        signal: CancelToken,
    ) -> RemoteResult<Option<SessionProjectionsValue>> {
        self.ports.history.projections(request, signal).await
    }

    /// Apply remote-access filtering to one control frame. Unauthorized frames
    /// are suppressed; baselines retain exactly their authorized entries.
    pub fn filter_control_frame(&self, frame: SessionControlFrame) -> Option<SessionControlFrame> {
        match frame {
            SessionControlFrame::Baseline { value } => Some(SessionControlFrame::Baseline {
                value: SessionControlBaseline {
                    projections: value
                        .projections
                        .into_iter()
                        .filter(|(session_id, _)| {
                            self.ports.remote_access.allows_session(session_id)
                        })
                        .collect(),
                },
            }),
            SessionControlFrame::Projection {
                session_id,
                seq,
                changes,
            } => self
                .ports
                .remote_access
                .allows_session(&session_id)
                .then_some(SessionControlFrame::Projection {
                    session_id,
                    seq,
                    changes,
                }),
        }
    }
}

/// Oracle-owned account-model initialization flow, factored so endpoint tests
/// exercise the decision logic without needing every unrelated Host port.
async fn initialize_default_model_with_port(models: &dyn SessionModelPort) -> RemoteResult<()> {
    const PROVIDER: &str = "deepseek-account";
    if models.has_provider_api_key().await? {
        return Ok(());
    }
    let catalog = models.model_catalog().await?;
    let model = catalog
        .groups
        .iter()
        .find(|group| group.id == PROVIDER)
        .and_then(|group| group.models.first())
        .ok_or_else(|| {
            RemoteFailure::new(
                "session/provider-models-unavailable",
                format!("provider \"{PROVIDER}\" has no available models"),
                serde_json::json!({ "provider": PROVIDER }),
            )
        })?;
    models
        .save_default_selection(ModelSelection {
            provider: PROVIDER.to_owned(),
            model: model.id.clone(),
            reasoning_effort: model
                .reasoning
                .as_ref()
                .and_then(|reasoning| reasoning.default_effort.clone()),
        })
        .await
}

/// Serving-desktop description returned by `workspaceDesktop`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDesktopValue {
    pub name: String,
    pub available: bool,
    pub file_manager: Option<HostFileManager>,
}

/// Prompt content admits any non-text part or one non-whitespace text part.
pub fn has_prompt_content(content: &[PromptContentPart]) -> bool {
    content.iter().any(|part| match part {
        PromptContentPart::Text { text } => !text.trim().is_empty(),
        PromptContentPart::Image { .. } | PromptContentPart::File { .. } => true,
    })
}

/// Validate the wire shape and canonical spelling of a client time zone.
///
/// Integration note: this validates UTC plus IANA `Area/Location` structure.
/// The final time-util owner must replace the synthetic-name acceptance with
/// the complete ICU/IANA canonicalization table used by the TypeScript oracle.
pub fn canonical_client_time_zone(value: &str) -> Option<String> {
    if value == "UTC" || value == "Etc/UTC" {
        return Some("UTC".to_owned());
    }
    let mut parts = value.split('/');
    let area = parts.next()?;
    let location = parts.next()?;
    if parts.next().is_some() && value.split('/').count() > 3 {
        return None;
    }
    let valid_area = matches!(
        area,
        "Africa"
            | "America"
            | "Antarctica"
            | "Arctic"
            | "Asia"
            | "Atlantic"
            | "Australia"
            | "Europe"
            | "Indian"
            | "Pacific"
            | "Etc"
    );
    let valid_part = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    };
    (valid_area && valid_part(location) && value.split('/').all(valid_part))
        .then(|| value.to_owned())
}

fn normalize_host_path(path: &str) -> String {
    // TypeScript `path.resolve` first anchors relative input at the Host
    // process cwd, then applies lexical `.`/`..` normalization. The filesystem
    // port remains the authority for symlink and sandbox mapping after that.
    let input = Path::new(path);
    let anchored = if input.is_absolute() {
        input.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| std::path::PathBuf::new())
            .join(input)
    };
    let mut out = std::path::PathBuf::new();
    for component in anchored.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    let normalized = out.to_string_lossy().into_owned();
    if normalized.is_empty() {
        path.to_owned()
    } else {
        normalized
    }
}

/// Helper for stream adapters: filter a batch while preserving order and suppression.
pub fn filter_control_frames(
    controller: &HostSessionController,
    frames: impl IntoIterator<Item = SessionControlFrame>,
) -> Vec<SessionControlFrame> {
    frames
        .into_iter()
        .filter_map(|frame| controller.filter_control_frame(frame))
        .collect()
}

/// Integration-point marker for the observe/follow streams. Their async stream
/// implementations are owned by the history/state/web controller units; this
/// type prevents this shell from inventing a second wire contract.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamEndpointIntegration {
    pub name: &'static str,
    pub owner: &'static str,
    pub wire_shape: Value,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct FakeModels {
        has_provider_api_key: bool,
        catalog: ModelCatalog,
        saved: Mutex<Vec<ModelSelection>>,
    }

    impl FakeModels {
        fn new(has_provider_api_key: bool, catalog: ModelCatalog) -> Self {
            Self {
                has_provider_api_key,
                catalog,
                saved: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl SessionModelPort for FakeModels {
        async fn has_provider_api_key(&self) -> RemoteResult<bool> {
            Ok(self.has_provider_api_key)
        }

        async fn model_catalog(&self) -> RemoteResult<ModelCatalog> {
            Ok(self.catalog.clone())
        }

        async fn save_default_selection(&self, selection: ModelSelection) -> RemoteResult<()> {
            self.saved.lock().unwrap().push(selection);
            Ok(())
        }
    }

    fn catalog_with_account_models(models: Vec<ModelCatalogModel>) -> ModelCatalog {
        ModelCatalog {
            default: ModelSelection {
                provider: "deepseek".to_owned(),
                model: "deepseek-chat".to_owned(),
                reasoning_effort: None,
            },
            routable_providers: vec!["deepseek-account".to_owned()],
            groups: vec![ModelProviderGroup {
                id: "deepseek-account".to_owned(),
                name: "DeepSeek account".to_owned(),
                models,
            }],
            failures: Vec::new(),
        }
    }

    #[tokio::test]
    async fn initialize_default_model_saves_first_account_model_with_default_effort() {
        let models = FakeModels::new(
            false,
            catalog_with_account_models(vec![ModelCatalogModel {
                id: "account-model".to_owned(),
                name: "Account model".to_owned(),
                description: None,
                reasoning: Some(ModelReasoning {
                    efforts: Vec::new(),
                    default_effort: Some("high".to_owned()),
                }),
                badge: None,
            }]),
        );

        initialize_default_model_with_port(&models).await.unwrap();

        assert_eq!(
            models.saved.lock().unwrap().as_slice(),
            &[ModelSelection {
                provider: "deepseek-account".to_owned(),
                model: "account-model".to_owned(),
                reasoning_effort: Some("high".to_owned()),
            }]
        );
    }

    #[tokio::test]
    async fn initialize_default_model_preserves_default_when_provider_key_exists() {
        let models = FakeModels::new(true, catalog_with_account_models(Vec::new()));

        initialize_default_model_with_port(&models).await.unwrap();

        assert!(models.saved.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn initialize_default_model_reports_missing_account_models() {
        let models = FakeModels::new(false, catalog_with_account_models(Vec::new()));

        let error = initialize_default_model_with_port(&models)
            .await
            .unwrap_err();

        assert_eq!(error.code, "session/provider-models-unavailable");
        assert_eq!(
            error.message,
            "provider \"deepseek-account\" has no available models"
        );
        assert_eq!(
            error.details,
            serde_json::json!({ "provider": "deepseek-account" })
        );
        assert!(models.saved.lock().unwrap().is_empty());
    }

    #[test]
    fn normalize_host_path_anchors_relative_paths_like_typescript_resolve() {
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(
            normalize_host_path("child/../file.txt"),
            cwd.join("file.txt").to_string_lossy().into_owned()
        );
    }
}
