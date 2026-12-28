//! Production Session command-plane composition for the browser/desktop host.
//!
//! This module wires [`NativeSessionComposition`] over the real production
//! subsystems this backend already owns: durable session persistence, the
//! workspace registry, the content-addressed local attachment store, the
//! file-upload staging service, the central projection runtime, and the
//! composed NVIDIA NIM model route. Every facade is a thin faithful adapter
//! over one of those subsystems; nothing here simulates oracle behavior.
//!
//! Oracle anchor: `packages/api/session-controller/src/commands.ts` consumes
//! exactly these seams (`workspaces`, `llm`, `attachments`, `fileUploads`,
//! `sessionProjections`, `sessionQuery`, `agentDefaultModel`), and
//! `packages/boot` composes them from the same owning plugins this backend
//! mirrors natively.

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use serde_json::Value;

use dsh_api_session_controller::units::u002::agent::AgentHostFacade;
use dsh_api_session_controller::units::u002::agent::{ObserveFailure, SessionObservation};
use dsh_api_session_controller::units::u002::catalog::{
    LlmModelListEntry, LlmProviderInfo, LlmRegistryFacade, LlmResolvedModel,
};
use dsh_api_session_controller::units::u002::commands::{
    AgentDefaultModelFacade, AttachmentFailure, CommandLogger, CommandProjectionFacade,
    FileUploadFacade, ForkSessionQueryFacade, LlmCommandFacade, PromptUploadBinding,
    SessionTitleFacade, StoredImage, WorkspaceFacade, WorkspaceRegistryFacade,
};
use dsh_api_session_controller::units::u002::composer::ModelApiKeyResolver;
use dsh_api_session_controller::units::u002::composition::NativeSessionServices;
use dsh_api_session_controller::units::u002::error::{RemoteError, RemoteResult};
use dsh_api_session_controller::units::u002::fork::CoreForkSeed;
use dsh_api_session_controller::units::u002::live::LiveAgentHost;
use dsh_api_session_controller::units::u002::wire::{
    ModelSelection, SessionWireEvent, SessionWireHeader,
};
use dsh_api_session_controller::units::u003::wire::SessionWireEvent as HostWireEvent;
use dsh_api_session_controller::units::u010b::continuation::{
    ContinuationProjection, ContinuationState, continuation_projection,
};
use dsh_attachment_attachment::units::u009a::AttachmentStore;
use dsh_attachment_attachment::units::u009a::types::{
    AdmittedPromptContentPart, AttachmentAdmissionPart, ImageAttachmentRef as CanonicalImageRef,
};
use dsh_client_file_upload::units::u167a::host::{
    AgentFacade as UploadAgentFacade, AgentRegistryFacade as UploadAgentRegistry,
    AttachmentFacade as UploadAttachmentFacade, FileUploads,
};
use dsh_client_file_upload::units::u167a::live_agent::LiveAgentRegistryFacade as UploadLiveAgents;
use dsh_client_file_upload::units::u167a::types::{
    FileUploadReceiptId, SessionId as UploadSessionId, StagedAttachment,
};
use dsh_core::ids::SessionId;
use dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig;
use dsh_session_session_persistence::SessionPersistenceRuntime;
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::{ProjectionEvent, SessionProjection};
use dsh_workspace_workspace::units::u036b::{MemorySessionCatalog, Workspace, WorkspaceRegistry};

use crate::backend::{BackendModelApiKeyResolver, SettingsBackend, workspace_header};

/// Convert a value between two wire-shape serde types through their shared
/// JSON representation. Both sides are field-for-field ports of the same
/// oracle contract, so a mismatch is an integration defect reported as a
/// failure rather than silently dropped.
fn wire_convert<In: serde::Serialize, Out: serde::de::DeserializeOwned>(
    value: &In,
) -> Result<Out, String> {
    let json = serde_json::to_value(value).map_err(|error| error.to_string())?;
    serde_json::from_value(json).map_err(|error| error.to_string())
}

// ---------------------------------------------------------------------------
// Workspace registry
// ---------------------------------------------------------------------------

struct BackendWorkspace {
    workspace: Workspace,
    catalog: Arc<MemorySessionCatalog>,
    runtime: SessionPersistenceRuntime,
}

#[async_trait]
impl WorkspaceFacade for BackendWorkspace {
    fn id(&self) -> String {
        self.workspace.id.as_str().to_owned()
    }

    fn path(&self) -> String {
        self.workspace.path()
    }

    fn session_ids(&self) -> Vec<String> {
        self.workspace
            .session_ids()
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect()
    }

    async fn attach_session(&self, session_id: &str) -> Result<(), String> {
        let id = SessionId::from(session_id);
        if let Some(session) = self.runtime.materialized_session(&id) {
            self.catalog.add_live(workspace_header(&session.header()));
        }
        self.workspace
            .attach_session(session_id.to_owned())
            .await
            .map_err(|error| error.to_string())
    }
}

/// Workspace registry facade over the backend's canonical `WorkspaceRegistry`.
pub struct BackendWorkspaceRegistry {
    registry: WorkspaceRegistry,
    catalog: Arc<MemorySessionCatalog>,
    runtime: SessionPersistenceRuntime,
}

impl BackendWorkspaceRegistry {
    fn new(
        registry: WorkspaceRegistry,
        catalog: Arc<MemorySessionCatalog>,
        runtime: SessionPersistenceRuntime,
    ) -> Self {
        Self {
            registry,
            catalog,
            runtime,
        }
    }

    fn workspace(&self, workspace: Workspace) -> Arc<dyn WorkspaceFacade> {
        Arc::new(BackendWorkspace {
            workspace,
            catalog: self.catalog.clone(),
            runtime: self.runtime.clone(),
        })
    }
}

impl WorkspaceRegistryFacade for BackendWorkspaceRegistry {
    fn get(&self, workspace_id: &str) -> Option<Arc<dyn WorkspaceFacade>> {
        self.registry
            .get(&dsh_workspace_workspace::units::u036b::WorkspaceId::new(
                workspace_id,
            ))
            .map(|workspace| self.workspace(workspace))
    }

    fn list(&self) -> Vec<Arc<dyn WorkspaceFacade>> {
        self.registry
            .list()
            .into_iter()
            .map(|workspace| self.workspace(workspace))
            .collect()
    }

    fn archived_session_ids(&self) -> Vec<String> {
        self.registry
            .archived_session_ids()
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect()
    }
}

// ---------------------------------------------------------------------------
// LLM registry and command facades
// ---------------------------------------------------------------------------

/// Exact executable model route of this composition. The backend composes one
/// OpenAI-completions provider route (NVIDIA NIM by default); this facade
/// reports exactly what the turn pipeline can execute, so availability checks
/// and prompt admission stay truthful instead of advertising routes nothing
/// can serve.
#[derive(Clone)]
pub struct ComposedModelRoute {
    pub provider: String,
    pub model: String,
}

pub struct ComposedLlmRegistry {
    route: ComposedModelRoute,
}

impl ComposedLlmRegistry {
    pub fn new(route: ComposedModelRoute) -> Self {
        Self { route }
    }
}

#[async_trait]
impl LlmRegistryFacade for ComposedLlmRegistry {
    fn list_providers(&self) -> Vec<LlmProviderInfo> {
        vec![LlmProviderInfo {
            id: self.route.provider.clone(),
            name: match self.route.provider.as_str() {
                "nvidia-nim" => "NVIDIA NIM",
                provider => provider,
            }
            .to_owned(),
        }]
    }

    async fn list_models(&self, provider: &str) -> Result<Vec<LlmModelListEntry>, String> {
        if provider != self.route.provider {
            return Err(format!(
                "provider \"{provider}\" is not composed in this deployment"
            ));
        }
        Ok(vec![LlmModelListEntry {
            id: self.route.model.clone(),
            name: match self.route.model.as_str() {
                "nvidia/nemotron-3.5-bolt-e4b" => "Nemotron 3.5 Bolt E4B",
                model => model,
            }
            .to_owned(),
            description: None,
            badge: None,
        }])
    }

    async fn resolve_model_info(
        &self,
        provider: &str,
        model: &str,
    ) -> Result<LlmResolvedModel, String> {
        if provider != self.route.provider || model != self.route.model {
            return Err(format!(
                "model \"{provider}/{model}\" is not composed in this deployment"
            ));
        }
        // The composed OpenAI-completions route carries no reasoning catalog
        // and no modality declaration; absence is reported truthfully rather
        // than guessed, matching the oracle registry's unknown-metadata shape.
        Ok(LlmResolvedModel {
            reasoning: None,
            input_modalities: None,
        })
    }
}

const COMPOSED_PROVIDER: &str = "nvidia-nim";
const COMPOSED_API_KEY_ENV: &str = "NVIDIA_NIM_API_KEY";

/// Exact call-config resolution over the composed route: the selection must be
/// the route this deployment executes and its provider credential must
/// resolve, mirroring the oracle registry's resolve-call-config validation.
pub struct ComposedLlmCommands {
    route: ComposedModelRoute,
    api_keys: Arc<BackendModelApiKeyResolver>,
}

impl ComposedLlmCommands {
    pub fn new(route: ComposedModelRoute, api_keys: Arc<BackendModelApiKeyResolver>) -> Self {
        Self { route, api_keys }
    }
}

#[async_trait]
impl LlmCommandFacade for ComposedLlmCommands {
    async fn resolve_call_config(&self, selection: &ModelSelection) -> Result<(), String> {
        if selection.provider != self.route.provider || selection.model != self.route.model {
            return Err(format!(
                "model \"{}/{}\" is not composed in this deployment",
                selection.provider, selection.model
            ));
        }
        let resolved = self.api_keys.resolve_api_key(COMPOSED_API_KEY_ENV).await?;
        if resolved.is_none() {
            return Err(format!(
                "no API key is configured for provider \"{}\"",
                selection.provider
            ));
        }
        Ok(())
    }
}

/// Profile catalog plus the one executable fallback route the turn composer
/// serves outside the profile runtime, used only when the profile declares no
/// default model. The overlay is dynamic: once the
/// profile registers the same provider id, every operation delegates to that
/// registered route and the fallback withdraws.
struct ProfileWithExecutableRoute {
    profile_registry: Arc<dyn LlmRegistryFacade>,
    profile_commands: Arc<dyn LlmCommandFacade>,
    fallback_registry: ComposedLlmRegistry,
    fallback_commands: ComposedLlmCommands,
}

impl ProfileWithExecutableRoute {
    fn new(
        profile_registry: Arc<dyn LlmRegistryFacade>,
        profile_commands: Arc<dyn LlmCommandFacade>,
        route: ComposedModelRoute,
        api_keys: Arc<BackendModelApiKeyResolver>,
    ) -> Self {
        Self {
            profile_registry,
            profile_commands,
            fallback_registry: ComposedLlmRegistry::new(route.clone()),
            fallback_commands: ComposedLlmCommands::new(route, api_keys),
        }
    }

    fn serves_fallback(&self, provider: &str) -> bool {
        provider == self.fallback_registry.route.provider
            && !self
                .profile_registry
                .list_providers()
                .iter()
                .any(|registered| registered.id == provider)
    }
}

#[async_trait]
impl LlmRegistryFacade for ProfileWithExecutableRoute {
    fn list_providers(&self) -> Vec<LlmProviderInfo> {
        let mut providers = self.profile_registry.list_providers();
        if self.serves_fallback(&self.fallback_registry.route.provider) {
            providers.extend(self.fallback_registry.list_providers());
        }
        providers
    }

    async fn list_models(&self, provider: &str) -> Result<Vec<LlmModelListEntry>, String> {
        if self.serves_fallback(provider) {
            return self.fallback_registry.list_models(provider).await;
        }
        self.profile_registry.list_models(provider).await
    }

    async fn resolve_model_info(
        &self,
        provider: &str,
        model: &str,
    ) -> Result<LlmResolvedModel, String> {
        if self.serves_fallback(provider) {
            return self
                .fallback_registry
                .resolve_model_info(provider, model)
                .await;
        }
        self.profile_registry
            .resolve_model_info(provider, model)
            .await
    }
}

#[async_trait]
impl LlmCommandFacade for ProfileWithExecutableRoute {
    async fn resolve_call_config(&self, selection: &ModelSelection) -> Result<(), String> {
        if self.serves_fallback(&selection.provider) {
            return self.fallback_commands.resolve_call_config(selection).await;
        }
        self.profile_commands.resolve_call_config(selection).await
    }
}

// ---------------------------------------------------------------------------
// Default model
// ---------------------------------------------------------------------------

/// Settings-backed default model selection. `select_model` saves durably into
/// the settings store and new Agents read the same value, mirroring the
/// oracle's config-editor-backed `agentDefaultModel` for a deployment whose
/// plugin configuration surface is the settings document.
pub struct SettingsDefaultModel {
    settings: SettingsBackend,
    fallback: ModelSelection,
    profile: Option<Arc<AgentDefaultModelConfig>>,
    /// Profile patch writer; when present, picks persist in the profile and
    /// the settings document's `llm.defaultModel` is not consulted.
    profile_editor: Option<Arc<crate::profile_settings::ProfileDefaultModelEditor>>,
}

impl SettingsDefaultModel {
    pub fn new(settings: SettingsBackend, fallback: ModelSelection) -> Self {
        Self {
            settings,
            fallback,
            profile: None,
            profile_editor: None,
        }
    }

    pub(crate) fn reset_available(&self) -> bool {
        self.profile_editor.is_some()
    }

    pub(crate) async fn reset_inherited(&self) -> Result<(), String> {
        self.profile_editor.as_ref().ok_or("defaultModelUnavailable")?
            .reset().await.map_err(|_| "defaultModelFailed".to_owned())
    }

    pub fn current_model(&self) -> ModelSelection {
        if let Some(editor) = &self.profile_editor {
            let selection = editor.current();
            return ModelSelection {
                provider: selection.provider,
                model: selection.model,
                reasoning_effort: selection.reasoning_effort,
            };
        }
        let rows = self.settings.state.lock().expect("settings state poisoned");
        let stored = rows
            .pointer("/llm/value/defaultModel")
            .and_then(|value| serde_json::from_value::<ModelSelectionWire>(value.clone()).ok());
        match stored {
            Some(selection) => ModelSelection {
                provider: selection.provider,
                model: selection.model,
                reasoning_effort: selection.reasoning_effort,
            },
            None => self.profile.as_ref().map_or_else(
                || self.fallback.clone(),
                |profile| {
                    let selection = profile.current_selection();
                    ModelSelection {
                        provider: selection.provider,
                        model: selection.model,
                        reasoning_effort: selection.reasoning_effort,
                    }
                },
            ),
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelSelectionWire {
    provider: String,
    model: String,
    #[serde(default)]
    reasoning_effort: Option<String>,
}

#[async_trait]
impl AgentDefaultModelFacade for SettingsDefaultModel {
    async fn save_selection(&self, selection: ModelSelection) -> Result<(), String> {
        if let Some(editor) = &self.profile_editor {
            return editor
                .save(&dsh_core_agent_default_model::units::u041a::ModelSelection {
                    provider: selection.provider,
                    model: selection.model,
                    reasoning_effort: selection.reasoning_effort,
                })
                .await
                .map_err(|error| format!("{error:#}"));
        }
        let mut patch = serde_json::json!({
            "provider": selection.provider,
            "model": selection.model,
        });
        if let Some(effort) = &selection.reasoning_effort {
            patch["reasoningEffort"] = Value::String(effort.clone());
        }
        self.settings
            .update(
                "llm".to_owned(),
                serde_json::json!({ "defaultModel": patch }),
                None,
            )
            .await
            .map_err(|error| error.message)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Logging
// ---------------------------------------------------------------------------

/// Host warning sink over the deployment tracing pipeline.
pub struct TracingCommandLogger;

impl CommandLogger for TracingCommandLogger {
    fn warn(&self, message: &str) {
        tracing::warn!("{message}");
    }
}

// ---------------------------------------------------------------------------
// Attachments
// ---------------------------------------------------------------------------

/// Command-plane attachment facade over the canonical content-addressed local
/// attachment store. Prompt parts round-trip through the shared JSON wire
/// shape exactly as the oracle's `ctx.attachments` service contract.
pub struct StoreAttachments {
    store: Arc<dyn AttachmentStore>,
}

impl StoreAttachments {
    pub fn new(store: Arc<dyn AttachmentStore>) -> Self {
        Self { store }
    }
}

fn attachment_failure(
    error: dsh_attachment_attachment::units::u009a::AttachmentError,
) -> AttachmentFailure {
    AttachmentFailure {
        code: error.code.to_owned(),
        message: error.message,
    }
}

#[async_trait]
impl dsh_api_session_controller::units::u002::commands::AttachmentFacade for StoreAttachments {
    async fn admit_prompt_content(
        &self,
        content: Vec<Value>,
    ) -> Result<Vec<Value>, AttachmentFailure> {
        let parts = content
            .iter()
            .map(|part| serde_json::from_value::<AttachmentAdmissionPart>(part.clone()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| AttachmentFailure {
                code: "INVALID_IMAGE".into(),
                message: format!("prompt content is not valid attachment admission input: {error}"),
            })?;
        let admitted = self
            .store
            .admit_prompt_content(parts)
            .await
            .map_err(attachment_failure)?;
        admitted
            .iter()
            .map(|part| {
                serde_json::to_value(part).map_err(|error| AttachmentFailure {
                    code: String::new(),
                    message: format!("admitted content was not serializable: {error}"),
                })
            })
            .collect()
    }

    async fn read_image(&self, reference: Value) -> Result<StoredImage, AttachmentFailure> {
        let reference: CanonicalImageRef =
            serde_json::from_value(reference).map_err(|error| AttachmentFailure {
                code: "INVALID_ATTACHMENT_REF".into(),
                message: format!("image reference is invalid: {error}"),
            })?;
        let stored = self
            .store
            .read_image(&reference)
            .await
            .map_err(attachment_failure)?;
        let reference =
            serde_json::to_value(&stored.reference).map_err(|error| AttachmentFailure {
                code: String::new(),
                message: format!("stored reference was not serializable: {error}"),
            })?;
        Ok(StoredImage {
            reference,
            bytes: stored.data.to_vec(),
        })
    }
}

// ---------------------------------------------------------------------------
// File uploads
// ---------------------------------------------------------------------------

/// Upload-plane attachment facade over the same canonical store, converting at
/// the wire boundary exactly as the oracle's service object is shared between
/// the attachment and file-upload plugins.
struct UploadStoreAttachments {
    store: Arc<dyn AttachmentStore>,
}

#[async_trait]
impl UploadAttachmentFacade for UploadStoreAttachments {
    fn image_limits(&self) -> dsh_client_file_upload::units::u167a::types::ImageAttachmentLimits {
        let limits = self.store.image_limits();
        dsh_client_file_upload::units::u167a::types::ImageAttachmentLimits {
            max_image_bytes: limits.max_image_bytes,
            max_images_per_message: u64::from(limits.max_images_per_message),
            max_message_image_bytes: limits.max_message_image_bytes,
            max_image_pixels: limits.max_image_pixels,
            max_image_dimension: u64::from(limits.max_image_dimension),
            media_types: limits
                .media_types
                .iter()
                .map(|media_type| wire_convert(media_type).expect("media type wire shapes match"))
                .collect(),
        }
    }

    async fn admit_encoded_file(
        &self,
        data: String,
        name: Option<String>,
    ) -> Result<
        dsh_client_file_upload::units::u167a::types::FileAttachmentRef,
        dsh_client_file_upload::units::u167a::error::StoreFailure,
    > {
        let reference = dsh_attachment_attachment::units::u009a::admit_encoded_file(
            self.store.as_ref(),
            dsh_attachment_attachment::units::u009a::types::EncodedFileAttachment { data, name },
        )
        .await
        .map_err(|error| {
            dsh_client_file_upload::units::u167a::error::StoreFailure::attachment(
                error.code,
                error.message,
            )
        })?;
        wire_convert(&reference).map_err(|error| {
            dsh_client_file_upload::units::u167a::error::StoreFailure::internal(error)
        })
    }

    async fn save_file_stream(
        &self,
        request: dsh_client_file_upload::units::u167a::host::SaveFileStreamAttachment,
    ) -> Result<
        dsh_client_file_upload::units::u167a::types::FileAttachmentRef,
        dsh_client_file_upload::units::u167a::error::StoreFailure,
    > {
        use futures::StreamExt;
        let stream = request.data;
        let canonical = stream.map(|chunk| chunk.map_err(std::io::Error::other));
        let reference = self
            .store
            .save_file_stream(
                dsh_attachment_attachment::units::u009a::types::SaveFileStreamAttachment {
                    data: Box::pin(canonical),
                    name: request.name,
                },
            )
            .await
            .map_err(|error| {
                dsh_client_file_upload::units::u167a::error::StoreFailure::attachment(
                    error.code,
                    error.message,
                )
            })?;
        wire_convert(&reference)
            .map_err(dsh_client_file_upload::units::u167a::error::StoreFailure::internal)
    }

    async fn save_images(
        &self,
        inputs: Vec<dsh_client_file_upload::units::u167a::types::SaveImageAttachment>,
    ) -> Result<
        Vec<dsh_client_file_upload::units::u167a::types::ImageAttachmentRef>,
        dsh_client_file_upload::units::u167a::error::StoreFailure,
    > {
        let canonical = inputs
            .into_iter()
            .map(|input| {
                Ok::<_, String>(
                    dsh_attachment_attachment::units::u009a::types::SaveImageAttachment {
                        data: input.data,
                        media_type: wire_convert(&input.media_type)?,
                        name: input.name,
                    },
                )
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(dsh_client_file_upload::units::u167a::error::StoreFailure::internal)?;
        let references = self.store.save_images(canonical).await.map_err(|error| {
            dsh_client_file_upload::units::u167a::error::StoreFailure::attachment(
                error.code,
                error.message,
            )
        })?;
        references
            .iter()
            .map(wire_convert)
            .collect::<Result<Vec<_>, _>>()
            .map_err(dsh_client_file_upload::units::u167a::error::StoreFailure::internal)
    }
}

/// Command-plane file-upload facade over the real `FileUploads` staging
/// service. Agent identity flows through the upload plane's facade cache over
/// the composition's one live registry, exactly as the oracle resolves
/// `ctx.agents.get(id)` for receipt ownership.
pub struct UploadPlaneFileUploads {
    uploads: Arc<FileUploads>,
    agents: UploadLiveAgents,
}

impl UploadPlaneFileUploads {
    fn agent(&self, agent_id: &str) -> Option<Arc<dyn UploadAgentFacade>> {
        self.agents.get(&UploadSessionId::new(agent_id))
    }
}

impl FileUploadFacade for UploadPlaneFileUploads {
    fn resolve(&self, agent_id: &str, receipt_id: &str) -> Option<Value> {
        let agent = self.agent(agent_id)?;
        let staged: StagedAttachment = self
            .uploads
            .resolve(&agent, &FileUploadReceiptId(receipt_id.to_owned()))?;
        serde_json::to_value(&staged).ok()
    }

    fn bind_prompt(
        &self,
        agent_id: &str,
        receipt_ids: Vec<String>,
        request_id: &str,
    ) -> RemoteResult<Box<dyn PromptUploadBinding>> {
        let agent = self
            .agent(agent_id)
            .ok_or_else(|| RemoteError::session_not_found(agent_id))?;
        let receipts: Vec<_> = receipt_ids.into_iter().map(FileUploadReceiptId).collect();
        let binding = self
            .uploads
            .bind_prompt(&agent, &receipts, request_id)
            .map_err(|error| RemoteError::new(error.code, error.message, Value::Object(error.details)))?;
        Ok(Box::new(UploadPromptBinding(binding)))
    }

    fn retire_prompt(&self, agent_id: &str, request_id: &str) {
        if let Some(agent) = self.agent(agent_id) {
            self.uploads.retire_prompt(&agent, request_id);
        }
    }
}

/// RAII bridge over the upload plane's exact binding semantics: dropping
/// without commit rolls back, committing keeps receipts bound for observation.
struct UploadPromptBinding(dsh_client_file_upload::units::u167a::host::PromptFileBinding);

impl PromptUploadBinding for UploadPromptBinding {
    fn commit(self: Box<Self>) {
        self.0.commit();
    }
}

// ---------------------------------------------------------------------------
// Projections
// ---------------------------------------------------------------------------

/// Command-plane projection reads over the central projection runtime. Reads
/// fold through the registry watermark cells of the attached live session,
/// exactly as the oracle's `ctx.sessionProjections` stateOf.
pub struct RuntimeProjections {
    runtime: Arc<SessionProjectionRuntime>,
}

impl RuntimeProjections {
    pub fn new(runtime: Arc<SessionProjectionRuntime>) -> Self {
        Self { runtime }
    }

    fn read(&self, session_id: &str, key: &str) -> Option<Value> {
        let facade = self
            .runtime
            .facade_of(&dsh_core::ids::SessionId::from(session_id))?;
        let mut keys = HashSet::new();
        keys.insert(key.to_owned());
        let snapshot = self
            .runtime
            .registry()
            .snapshot(facade.as_ref(), Some(&keys));
        snapshot.values.get(key).cloned()
    }
}

impl CommandProjectionFacade for RuntimeProjections {
    fn continuation_ending(&self, session_id: &str) -> Option<Option<i64>> {
        let value = self.read(session_id, ContinuationProjection::KEY)?;
        match value {
            Value::Null => Some(None),
            Value::Number(number) => number.as_i64().map(Some),
            _ => None,
        }
    }

    fn projection_value(&self, session_id: &str, key: &str) -> Option<Value> {
        self.read(session_id, key)
    }
}

/// Host registration adapter of the canonical `modelSelection` projection.
/// The fold, wire view, and validation boundaries live in the owner crate
/// `ui-model-selection` (`u142b`); this unit only adapts the registry's JSON
/// contract, exactly as the oracle's agent-loop service registers
/// `modelSelectionProjectionDefinition` at init. Clients consume only the
/// wire view `{lastUsed, next}` and never re-fold history.
pub struct ModelSelectionProjectionUnit;

impl SessionProjection for ModelSelectionProjectionUnit {
    fn id(&self) -> &str {
        dsh_client_ui_model_selection::units::u142b::MODEL_SELECTION_PROJECTION_KEY
    }

    fn version(&self) -> u32 {
        dsh_client_ui_model_selection::units::u142b::MODEL_SELECTION_STATE_VERSION
    }

    fn initial_state(&self) -> Value {
        dsh_client_ui_model_selection::units::u142b::model_selection_projection_initial_json()
    }

    fn apply(&self, state: &Value, event: &ProjectionEvent) -> Value {
        dsh_client_ui_model_selection::units::u142b::apply_model_selection_projection_json(
            state,
            event.kind.as_str(),
            &event.data,
        )
    }

    fn validate_state(&self, state: &Value) -> bool {
        dsh_client_ui_model_selection::units::u142b::model_selection_state_wire_valid(state)
    }

    fn validate_view(&self, view: &Value) -> bool {
        dsh_client_ui_model_selection::units::u142b::model_selection_projection_wire_valid(view)
    }

    fn has_wire_view(&self) -> bool {
        true
    }

    fn wire_view(&self, state: &Value) -> Option<Value> {
        Some(
            dsh_client_ui_model_selection::units::u142b::model_selection_projection_wire_view_json(
                state,
            ),
        )
    }

    fn wire_summary(&self) -> bool {
        dsh_client_ui_model_selection::units::u142b::MODEL_SELECTION_PROJECTION_SUMMARY
    }
}

/// The `imageLimits` projection: the attachment store's image limits, the
/// same for every Session. It folds no events.
pub struct ImageLimitsProjectionUnit(pub Arc<dyn AttachmentStore>);

impl SessionProjection for ImageLimitsProjectionUnit {
    fn id(&self) -> &str {
        "imageLimits"
    }

    fn version(&self) -> u32 {
        1
    }

    fn initial_state(&self) -> Value {
        Value::Null
    }

    fn apply(&self, state: &Value, _: &ProjectionEvent) -> Value {
        state.clone()
    }

    fn validate_state(&self, state: &Value) -> bool {
        state.is_null()
    }

    fn validate_view(&self, view: &Value) -> bool {
        serde_json::from_value::<
            dsh_attachment_attachment::units::u009a::types::ImageAttachmentLimits,
        >(view.clone())
        .is_ok()
    }

    fn has_wire_view(&self) -> bool {
        true
    }

    fn wire_view(&self, _: &Value) -> Option<Value> {
        serde_json::to_value(self.0.image_limits()).ok()
    }

    fn wire_summary(&self) -> bool {
        false
    }
}

/// Central-registry adapter of the oracle's continuation projection. The pure
/// fold lives in `u010b`; this unit only adapts the registry's JSON state and
/// event vocabulary, exactly as the oracle registers
/// `continuationProjectionDefinition` with key `conversationContinuation`.
pub struct ContinuationProjectionUnit;

impl SessionProjection for ContinuationProjectionUnit {
    fn id(&self) -> &str {
        ContinuationProjection::KEY
    }

    fn version(&self) -> u32 {
        ContinuationProjection::STATE_VERSION
    }

    fn initial_state(&self) -> Value {
        serde_json::to_value(ContinuationState::EMPTY).expect("empty continuation state serializes")
    }

    fn apply(&self, state: &Value, event: &ProjectionEvent) -> Value {
        let projection = continuation_projection();
        let current: ContinuationState = match serde_json::from_value(state.clone()) {
            Ok(state) => state,
            Err(_) => return state.clone(),
        };
        // A copy of the payload only for the events whose fields are read.
        let data = match event.kind.as_str() {
            "user/message" | "turn/end" => event.data.clone().into(),
            _ => Value::Null,
        };
        let wire = HostWireEvent {
            event_type: event.kind.clone(),
            seq: event.seq as i64,
            time: event.time,
            data,
            ignorable: None,
            source_event_seqs: None,
            surface_op: event.surface_op.clone(),
        };
        serde_json::to_value(projection.apply(current, &wire))
            .expect("continuation state serializes")
    }

    fn validate_state(&self, state: &Value) -> bool {
        serde_json::from_value::<ContinuationState>(state.clone()).is_ok()
    }

    fn validate_view(&self, view: &Value) -> bool {
        matches!(view, Value::Null) || view.as_i64().is_some_and(|seq| seq >= 0)
    }

    fn has_wire_view(&self) -> bool {
        true
    }

    fn wire_view(&self, state: &Value) -> Option<Value> {
        let state: ContinuationState = serde_json::from_value(state.clone()).ok()?;
        let projection = continuation_projection();
        match projection.view(state) {
            Some(ending) => Some(Value::from(ending)),
            None => Some(Value::Null),
        }
    }

    fn wire_summary(&self) -> bool {
        true
    }
}

// ---------------------------------------------------------------------------
// Fork query and seed
// ---------------------------------------------------------------------------

/// Fork query facade delegating to the composition's live host. The host is
/// late-bound because the composition root constructs it from these very
/// services; every command executes strictly after composition completes, so
/// the binding is always populated before use.
pub struct HostForkQuery {
    host: Arc<OnceLock<LiveAgentHost>>,
}

#[async_trait]
impl ForkSessionQueryFacade for HostForkQuery {
    async fn observe_session(
        &self,
        session_id: &str,
    ) -> Result<SessionObservation, ObserveFailure> {
        match self.host.get() {
            Some(host) => host.observe_session(session_id).await,
            None => Err(ObserveFailure::Internal(
                "session host is not composed yet".into(),
            )),
        }
    }

    async fn trace_ancestors(&self, session_id: &str) -> Result<Vec<SessionWireHeader>, String> {
        let mut ancestors = Vec::new();
        let mut seen = HashSet::new();
        let mut current = session_id.to_owned();
        // Subagent lineage walks the durable parent chain; cycles and missing
        // parents end the walk exactly where the oracle's query stops.
        for _ in 0..64 {
            if !seen.insert(current.clone()) {
                break;
            }
            let observation =
                self.observe_session(&current)
                    .await
                    .map_err(|error| match error {
                        ObserveFailure::NotFound(message) => message,
                        ObserveFailure::Internal(message) => message,
                    })?;
            let Some(parent) = observation.header.parent_session.clone() else {
                break;
            };
            let parent_observation =
                self.observe_session(parent.as_str())
                    .await
                    .map_err(|error| match error {
                        ObserveFailure::NotFound(message) => message,
                        ObserveFailure::Internal(message) => message,
                    })?;
            ancestors.push(parent_observation.header.clone());
            current = parent.as_str().to_owned();
        }
        Ok(ancestors)
    }
}

// ---------------------------------------------------------------------------
// Composition
// ---------------------------------------------------------------------------

/// Open the canonical local attachment store below the harness state root,
/// exactly as the oracle's attachment-local plugin roots at `DSH_HOME`.
pub fn open_attachment_store(state_root: &std::path::Path) -> Arc<dyn AttachmentStore> {
    Arc::new(
        dsh_attachment_attachment_local::units::u009b::canonical_store::LocalAttachmentStore::open(
            state_root,
        ),
    )
}

/// Production services shared between the backend and the command plane: one
/// late-bound host handle plus the composed model route.
pub struct CommandPlaneShared {
    pub host: Arc<OnceLock<LiveAgentHost>>,
    pub uploads: Arc<FileUploads>,
    /// Clones share the exact facade cache used by staging and prompt admission.
    pub upload_agents: UploadLiveAgents,
    /// Stores the images of messages to a subagent.
    pub attachments: Arc<StoreAttachments>,
    /// Settings-backed default-model authority shared with the command plane.
    /// Keeping this one Arc lets catalog reads observe selections saved in the
    /// background without caching a second model value.
    pub default_model: Arc<SettingsDefaultModel>,
}

/// Assemble the production command plane services over the backend's real
/// subsystems. The returned `OnceLock` must be populated with the composed
/// host immediately after [`NativeSessionComposition::compose`] returns; the
/// fork-query facade resolves through it at request time only.
pub fn command_plane_services(
    workspace: WorkspaceRegistry,
    catalog: Arc<MemorySessionCatalog>,
    projections: Arc<SessionProjectionRuntime>,
    settings: SettingsBackend,
    api_keys: Arc<BackendModelApiKeyResolver>,
    attachments: Arc<dyn AttachmentStore>,
    runtime: SessionPersistenceRuntime,
    turn_composition: dsh_api_session_controller::units::u002::composer::TurnCompositionServices,
    fallback_selection: ModelSelection,
    profile_default: Option<Arc<AgentDefaultModelConfig>>,
    profile_editor: Option<Arc<crate::profile_settings::ProfileDefaultModelEditor>>,
    profile_llm: Option<(Arc<dyn LlmRegistryFacade>, Arc<dyn LlmCommandFacade>)>,
    default_cwd: String,
    titles: Option<Arc<dyn SessionTitleFacade>>,
) -> (NativeSessionServices, CommandPlaneShared) {
    let host = Arc::new(OnceLock::new());
    let route = || ComposedModelRoute {
        provider: fallback_selection.provider.clone(),
        model: fallback_selection.model.clone(),
    };
    let (llm, llm_commands) = match profile_llm {
        Some((registry, commands))
            if profile_default.is_none() && fallback_selection.provider == COMPOSED_PROVIDER =>
        {
            let overlay = Arc::new(ProfileWithExecutableRoute::new(
                registry,
                commands,
                route(),
                api_keys,
            ));
            (
                overlay.clone() as Arc<dyn LlmRegistryFacade>,
                overlay as Arc<dyn LlmCommandFacade>,
            )
        }
        Some((registry, commands)) => (registry, commands),
        None => (
            Arc::new(ComposedLlmRegistry::new(route())) as Arc<dyn LlmRegistryFacade>,
            Arc::new(ComposedLlmCommands::new(route(), api_keys)) as Arc<dyn LlmCommandFacade>,
        ),
    };
    let mut default_model = SettingsDefaultModel::new(settings, fallback_selection);
    default_model.profile = profile_default;
    default_model.profile_editor = profile_editor;
    let default_model = Arc::new(default_model);
    let current_model = default_model.clone();
    let upload_agents = UploadLiveAgents::new(runtime.agents());
    let uploads = Arc::new(FileUploads::new(
        Arc::new(UploadStoreAttachments {
            store: attachments.clone(),
        }),
        Arc::new(upload_agents.clone()),
    ));
    let attachments = Arc::new(StoreAttachments::new(attachments));
    let services = NativeSessionServices {
        materialized: Arc::new(runtime.clone()),
        persistence: Some(runtime.clone()),
        default_model_provider: Arc::new(move || current_model.current_model()),
        fs: None,
        turn_composition,
        presets: None,
        workspaces: Arc::new(BackendWorkspaceRegistry::new(workspace, catalog, runtime)),
        llm,
        llm_commands,
        default_model: default_model.clone(),
        logger: Arc::new(TracingCommandLogger),
        titles,
        attachments: attachments.clone(),
        file_uploads: Arc::new(UploadPlaneFileUploads {
            uploads: uploads.clone(),
            agents: upload_agents.clone(),
        }),
        projections: Arc::new(RuntimeProjections::new(projections)),
        fork_query: Arc::new(HostForkQuery { host: host.clone() }),
        fork_seed: Arc::new(CoreForkSeed),
        default_cwd,
    };
    (
        services,
        CommandPlaneShared {
            host,
            default_model,
            uploads,
            upload_agents,
            attachments,
        },
    )
}
