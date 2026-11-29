//! Native model catalog and per-session model-selection state.
//!
//! The composer seat and `/model` popup deliberately share one directory model.
//! This unit owns the catalog lifecycle, retained reasoning metadata, durable
//! selection projection merge, latest-selection-wins settlement, provider order,
//! and the searchable two-pane menu projection used by the GPUI view.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use dsh_client_ui_commands::units::u144b::{
    PopupSearchLabels, PopupSelectBehavior, SelectOption, SelectOptionGroup,
};
use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_ui_prelude::async_trait;
use dsh_util_text_search::units::u078a::{SearchKeys, TextSearchIndex};

/// Complete model selection for one Session.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct ModelSelection {
    /// Provider route id.
    pub provider: String,
    /// Provider-owned model id.
    pub model: String,
    /// Optional adapter-owned reasoning effort.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
}

/// One adapter-owned reasoning effort for an exact model route.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct ModelReasoningEffort {
    /// Effort id sent to the provider.
    pub id: String,
    /// Localized/display name supplied by the provider.
    pub name: String,
    /// Optional explanation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Selectable reasoning metadata for one exact model route.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct ModelReasoning {
    /// Selectable effort levels.
    pub efforts: Vec<ModelReasoningEffort>,
    /// Provider default effort id; absent means no explicit default is sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
}

/// Emphasis of one provider-authored model badge.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "lowercase")]
pub enum LlmModelBadgeTone {
    /// Plain fact.
    Neutral,
    /// Highlighted model information.
    Info,
    /// Benefit/positive state.
    Success,
    /// Attention warning.
    Warning,
}

/// Localized provider text: either one literal or a lowercase-language map
/// whose `en` entry is required by the upstream catalog validator.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", untagged)]
pub enum LocalizedText {
    /// One locale-independent literal.
    Literal(String),
    /// Locale-to-text variants.
    Map(BTreeMap<String, String>),
}

impl LocalizedText {
    /// Resolve through the shell locale order, always ending at the required
    /// English entry for map values. This mirrors `resolveText` without owning
    /// the shell's locale fallback chain.
    pub fn resolve<'a>(&'a self, locale_chain: &[&str]) -> &'a str {
        match self {
            Self::Literal(text) => text,
            Self::Map(map) => locale_chain
                .iter()
                .find_map(|locale| map.get(*locale))
                .or_else(|| map.get("en"))
                .map_or("", String::as_str),
        }
    }
}

/// Provider-authored label shown beside a model name; display data only.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct LlmModelBadge {
    /// Literal or per-locale text map.
    pub text: LocalizedText,
    /// Emphasis tone.
    pub tone: LlmModelBadgeTone,
}

/// One model displayed inside its provider group.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct ModelCatalogModel {
    /// Provider-owned model id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Reasoning metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<ModelReasoning>,
    /// Optional provider-authored badge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<LlmModelBadge>,
}

/// One provider and its successfully loaded model catalog.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct ModelProviderGroup {
    /// Provider route id.
    pub id: String,
    /// Provider display name.
    pub name: String,
    /// Catalog models in provider order.
    pub models: Vec<ModelCatalogModel>,
}

/// One provider whose catalog lookup failed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct ModelCatalogFailure {
    /// Provider route id.
    pub id: String,
    /// Provider display name.
    pub name: String,
    /// Failure text.
    pub message: String,
}

/// Host-generation model catalog and default for unconfigured sessions.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct ModelCatalog {
    /// Default selection.
    pub default: ModelSelection,
    /// Provider routes with at least one available catalog model.
    pub routable_providers: Vec<String>,
    /// Successfully loaded groups.
    pub groups: Vec<ModelProviderGroup>,
    /// Provider-local failures.
    pub failures: Vec<ModelCatalogFailure>,
}

/// Catalog load status.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoadStatus {
    /// No load requested or invalidated.
    Idle,
    /// Load in flight.
    Loading,
    /// Catalog ready.
    Ready,
    /// Load failed.
    Error,
}

/// Observable lifecycle of the shared model catalog.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelCatalogState {
    /// Last good catalog value.
    pub value: Option<ModelCatalog>,
    /// Lifecycle.
    pub status: LoadStatus,
    /// Failure text.
    pub error: Option<String>,
}

impl Default for ModelCatalogState {
    fn default() -> Self {
        Self {
            value: None,
            status: LoadStatus::Idle,
            error: None,
        }
    }
}

/// Host catalog transport facade.
#[async_trait(?Send)]
pub trait ModelCatalogProvider {
    /// Fetch the current Host generation's catalog.
    async fn model_catalog(&self) -> Result<ModelCatalog, String>;
}

/// Loads and caches one Host-generation model catalog. Rust cancellation of a
/// dropped load future replaces the TypeScript AbortSignal path.
pub struct ModelCatalogDirectory {
    state: ModelCatalogState,
    reasoning: HashMap<(String, String), ModelReasoning>,
    generation: u64,
    provider: Rc<dyn ModelCatalogProvider>,
}

impl ModelCatalogDirectory {
    /// Construct a directory over the provider facade.
    pub fn new(provider: Rc<dyn ModelCatalogProvider>) -> Self {
        Self {
            state: ModelCatalogState::default(),
            reasoning: HashMap::new(),
            generation: 0,
            provider,
        }
    }

    /// Current catalog state.
    pub fn state(&self) -> &ModelCatalogState {
        &self.state
    }

    /// Last advertised reasoning metadata, including unavailable models.
    pub fn reasoning_for(&self, selection: &ModelSelection) -> Option<&ModelReasoning> {
        self.reasoning
            .get(&(selection.provider.clone(), selection.model.clone()))
    }

    /// Return the current generation's catalog. A ready value is reused;
    /// callers in GPUI ordinarily share the one spawned load for a generation.
    pub async fn load(&mut self) -> Result<ModelCatalog, String> {
        if self.state.status == LoadStatus::Ready
            && let Some(value) = &self.state.value
        {
            return Ok(value.clone());
        }
        let generation = self.generation;
        self.state.status = LoadStatus::Loading;
        self.state.error = None;
        match self.provider.model_catalog().await {
            Ok(catalog) => {
                if generation == self.generation {
                    for group in &catalog.groups {
                        for model in &group.models {
                            let key = (group.id.clone(), model.id.clone());
                            if let Some(reasoning) = &model.reasoning {
                                self.reasoning.insert(key, reasoning.clone());
                            } else {
                                self.reasoning.remove(&key);
                            }
                        }
                    }
                    self.state = ModelCatalogState {
                        value: Some(catalog.clone()),
                        status: LoadStatus::Ready,
                        error: None,
                    };
                }
                Ok(catalog)
            }
            Err(error) => {
                if generation == self.generation {
                    self.state.status = LoadStatus::Error;
                    self.state.error = Some(error.clone());
                }
                Err(error)
            }
        }
    }

    /// Invalidate the loaded catalog; the next explicit menu read reloads it.
    pub fn invalidate(&mut self, clear: bool) {
        self.generation += 1;
        self.state = ModelCatalogState {
            value: if clear { None } else { self.state.value.take() },
            status: LoadStatus::Idle,
            error: None,
        };
    }

    /// Invalidate and reload after Host-side model input changes.
    pub async fn refresh(&mut self) -> Result<ModelCatalog, String> {
        self.invalidate(false);
        self.load().await
    }

    /// Clear Host-specific values and load the replacement Host generation.
    pub async fn reset_generation(&mut self) -> Result<ModelCatalog, String> {
        self.reasoning.clear();
        self.invalidate(true);
        self.load().await
    }
}

/// Directory lifecycle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectoryStatus {
    /// No operation yet.
    Idle,
    /// Catalog loading.
    Loading,
    /// Ready.
    Ready,
    /// Selection in flight.
    Selecting,
    /// Catalog or selection error.
    Error,
}

/// Directory snapshot both selection entries render.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelDirectoryState {
    /// Saved selection, retained even when its provider/model leaves the catalog.
    pub current: Option<ModelSelection>,
    /// Saved effort caption retained when the selected model is unavailable.
    pub retained_effort: Option<String>,
    /// Whether current is present in the available catalog; None while unresolved.
    pub routable: Option<bool>,
    /// Successfully loaded provider groups.
    pub groups: Vec<ModelProviderGroup>,
    /// Provider-local failures.
    pub failures: Vec<ModelCatalogFailure>,
    /// Operation lifecycle.
    pub status: DirectoryStatus,
    /// Selection submitted by the latest select until it settles.
    pub pending: Option<ModelSelection>,
    /// Whole-request or selection failure text.
    pub error: Option<String>,
}

impl Default for ModelDirectoryState {
    fn default() -> Self {
        Self {
            current: None,
            retained_effort: None,
            routable: None,
            groups: Vec::new(),
            failures: Vec::new(),
            status: DirectoryStatus::Idle,
            pending: None,
            error: None,
        }
    }
}

/// The projection key registered on the canonical session-projection seam.
pub const MODEL_SELECTION_PROJECTION_KEY: &str = "modelSelection";

/// Persisted fold-state version of the oracle `modelSelection` registration.
pub const MODEL_SELECTION_STATE_VERSION: u32 = 3;

/// The oracle omits `wire.summary`, whose registration contract defaults to
/// inclusion in Session summary payloads.
pub const MODEL_SELECTION_PROJECTION_SUMMARY: bool = true;

/// Durable fold state of the canonical `modelSelection` projection. Both
/// members are required nullable fields in the oracle schema, so they serialize
/// as explicit nulls rather than omitted keys.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct ModelSelectionProjectionState {
    /// Selection used by the latest recorded model request.
    pub last_used: Option<ModelSelection>,
    /// Later recorded selection not yet used by a matching model request.
    pub pending: Option<ModelSelection>,
}

/// Client view of the durable model-selection fold (`wire.view`):
/// `next` is the pending choice when present, otherwise the last used one.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct ModelSelectionProjection {
    /// Selection used by the latest recorded model request.
    pub last_used: Option<ModelSelection>,
    /// Selection the next model step uses, absent while initial Agent options supply the route.
    pub next: Option<ModelSelection>,
}

fn nonempty_string(value: Option<&dsh_prelude::serde_json::Value>) -> bool {
    value
        .and_then(dsh_prelude::serde_json::Value::as_str)
        .is_some_and(|text| !text.is_empty())
}

fn valid_selection_wire(value: &dsh_prelude::serde_json::Value) -> bool {
    if value.is_null() {
        return true;
    }
    let Some(object) = value.as_object() else {
        return false;
    };
    nonempty_string(object.get("provider"))
        && nonempty_string(object.get("model"))
        && object
            .get("reasoningEffort")
            .is_none_or(|effort| effort.as_str().is_some_and(|text| !text.is_empty()))
}

/// Validate the oracle persisted-state schema
/// `{ lastUsed: selection|null, pending: selection|null }`. As with zod object
/// semantics, undeclared members are accepted; the declared nullable members
/// are required.
pub fn model_selection_state_wire_valid(value: &dsh_prelude::serde_json::Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    object.get("lastUsed").is_some_and(valid_selection_wire)
        && object.get("pending").is_some_and(valid_selection_wire)
}

/// Validate the oracle client-view schema `{ lastUsed, next }`. As with zod
/// object semantics, undeclared members are accepted; the declared nullable
/// members are required.
pub fn model_selection_projection_wire_valid(value: &dsh_prelude::serde_json::Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    object.get("lastUsed").is_some_and(valid_selection_wire)
        && object.get("next").is_some_and(valid_selection_wire)
}

fn decode_valid_selection(value: &dsh_prelude::serde_json::Value) -> Option<ModelSelection> {
    if !valid_selection_wire(value) || value.is_null() {
        return None;
    }
    model_selection_from_json(value)
}

fn same_selection(left: Option<&ModelSelection>, right: Option<&ModelSelection>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => {
            left.provider == right.provider
                && left.model == right.model
                && left.reasoning_effort == right.reasoning_effort
        }
        _ => false,
    }
}

/// Selection a recorded request used, omitting an effort the adapter defaulted.
/// This is the oracle `selectionOfHeader(event.data.header)` boundary exactly:
/// the canonical header must be nested at `data.header` and its route at
/// `header.config`.
pub fn model_selection_of_request_header(
    data: &dsh_prelude::serde_json::Value,
) -> Option<ModelSelection> {
    let header = data.get("header")?;
    let config = header.get("config")?;
    let provider = config.get("provider")?.as_str()?;
    let model = config.get("model")?.as_str()?;
    if provider.is_empty() || model.is_empty() {
        return None;
    }
    let adapter_defaulted_effort = header
        .get("adapterDefaults")
        .and_then(|defaults| defaults.get("reasoningEffort"))
        .and_then(dsh_prelude::serde_json::Value::as_bool)
        == Some(true);
    let reasoning_effort = if adapter_defaulted_effort {
        None
    } else {
        config
            .get("reasoningEffort")
            .and_then(dsh_prelude::serde_json::Value::as_str)
            .filter(|effort| !effort.is_empty())
            .map(str::to_string)
    };
    Some(ModelSelection {
        provider: provider.to_string(),
        model: model.to_string(),
        reasoning_effort,
    })
}

/// Fold one committed event into the canonical selection state. Recorded
/// selections become pending; each request header retires a matching pending
/// selection and becomes the latest used route. Foreign or malformed events
/// leave the state unchanged so the total registry fold never partially applies
/// a durable-boundary payload.
pub fn apply_model_selection_projection(
    state: &ModelSelectionProjectionState,
    event_type: &str,
    data: &dsh_prelude::serde_json::Value,
) -> ModelSelectionProjectionState {
    match event_type {
        "model/selection" => {
            let Some(selection) = decode_valid_selection(data) else {
                return state.clone();
            };
            if same_selection(state.pending.as_ref(), Some(&selection)) {
                state.clone()
            } else {
                ModelSelectionProjectionState {
                    last_used: state.last_used.clone(),
                    pending: Some(selection),
                }
            }
        }
        "request/header" => {
            let Some(last_used) = model_selection_of_request_header(data) else {
                return state.clone();
            };
            let pending = if same_selection(state.pending.as_ref(), Some(&last_used)) {
                None
            } else {
                state.pending.clone()
            };
            if same_selection(state.last_used.as_ref(), Some(&last_used))
                && pending == state.pending
            {
                state.clone()
            } else {
                ModelSelectionProjectionState {
                    last_used: Some(last_used),
                    pending,
                }
            }
        }
        _ => state.clone(),
    }
}

/// State → canonical wire payload: `{ lastUsed, next }`, with
/// `next = pending ?? lastUsed` already folded by the Host.
pub fn model_selection_projection_wire_view(
    state: &ModelSelectionProjectionState,
) -> ModelSelectionProjection {
    ModelSelectionProjection {
        last_used: state.last_used.clone(),
        next: state.pending.clone().or_else(|| state.last_used.clone()),
    }
}

/// Decode a validated persisted fold state at the checkpoint boundary.
pub fn model_selection_projection_state_from_json(
    value: &dsh_prelude::serde_json::Value,
) -> Option<ModelSelectionProjectionState> {
    if !model_selection_state_wire_valid(value) {
        return None;
    }
    dsh_prelude::serde_json::from_value(value.clone()).ok()
}

/// Plain-JSON initial state used by the host registration adapter.
pub fn model_selection_projection_initial_json() -> dsh_prelude::serde_json::Value {
    dsh_prelude::serde_json::to_value(ModelSelectionProjectionDefinition::init())
        .unwrap_or(dsh_prelude::serde_json::Value::Null)
}

/// Plain-JSON transition used by the host registration adapter. A malformed
/// persisted cell or event payload preserves the prior cell unchanged.
pub fn apply_model_selection_projection_json(
    state: &dsh_prelude::serde_json::Value,
    event_type: &str,
    data: &dsh_prelude::serde_json::Value,
) -> dsh_prelude::serde_json::Value {
    let Ok(decoded) =
        dsh_prelude::serde_json::from_value::<ModelSelectionProjectionState>(state.clone())
    else {
        return state.clone();
    };
    dsh_prelude::serde_json::to_value(ModelSelectionProjectionDefinition::apply(
        &decoded, event_type, data,
    ))
    .unwrap_or_else(|_| state.clone())
}

/// Plain-JSON wire view used by the host registration adapter.
pub fn model_selection_projection_wire_view_json(
    state: &dsh_prelude::serde_json::Value,
) -> dsh_prelude::serde_json::Value {
    let Ok(decoded) =
        dsh_prelude::serde_json::from_value::<ModelSelectionProjectionState>(state.clone())
    else {
        return dsh_prelude::serde_json::Value::Null;
    };
    dsh_prelude::serde_json::to_value(ModelSelectionProjectionDefinition::view(&decoded))
        .unwrap_or(dsh_prelude::serde_json::Value::Null)
}

/// Canonical oracle-owned projection unit. Host composition registers this
/// unit under [`MODEL_SELECTION_PROJECTION_KEY`] on the session-projection
/// seam; clients consume only its wire view and must not re-fold history.
pub struct ModelSelectionProjectionDefinition;

impl ModelSelectionProjectionDefinition {
    /// The projection key.
    pub const KEY: &'static str = MODEL_SELECTION_PROJECTION_KEY;
    /// The persisted fold-state version.
    pub const STATE_VERSION: u32 = MODEL_SELECTION_STATE_VERSION;
    /// Whether the value ships in Session summary payloads.
    pub const SUMMARY: bool = MODEL_SELECTION_PROJECTION_SUMMARY;

    /// State for the empty log.
    pub fn init() -> ModelSelectionProjectionState {
        ModelSelectionProjectionState::default()
    }

    /// Pure transition for one committed event.
    pub fn apply(
        state: &ModelSelectionProjectionState,
        event_type: &str,
        data: &dsh_prelude::serde_json::Value,
    ) -> ModelSelectionProjectionState {
        apply_model_selection_projection(state, event_type, data)
    }

    /// Client wire view of one state.
    pub fn view(state: &ModelSelectionProjectionState) -> ModelSelectionProjection {
        model_selection_projection_wire_view(state)
    }

    /// Persisted-state schema boundary.
    pub fn validate_state(value: &dsh_prelude::serde_json::Value) -> bool {
        model_selection_state_wire_valid(value)
    }

    /// Wire-view schema boundary.
    pub fn validate_view(value: &dsh_prelude::serde_json::Value) -> bool {
        model_selection_projection_wire_valid(value)
    }
}

/// Effective durable selection in the canonical wire view. The Host projection
/// has already folded `pending ?? lastUsed` into `next`; clients must not
/// reimplement a different projection fallback.
pub fn projection_selection(projection: &ModelSelectionProjection) -> Option<&ModelSelection> {
    projection.next.as_ref()
}

/// Resolve the selection a session picker uses before catalog-route lookup:
/// the durable projection first, then the Host deployment default for a new or
/// unconfigured session. This is the oracle `projected?.next ?? catalog.value?.default`
/// rule; catalog data itself is never a historical-selection substitute.
pub fn intended_model_selection(
    catalog: Option<&ModelCatalog>,
    projection: Option<&ModelSelectionProjection>,
) -> Option<ModelSelection> {
    projection
        .and_then(projection_selection)
        .cloned()
        .or_else(|| catalog.map(|catalog| catalog.default.clone()))
}

/// Decode one wire-facing selection object. `reasoningEffort` is optional and
/// absent when the provider default must remain dynamic.
pub fn model_selection_from_json(value: &dsh_prelude::serde_json::Value) -> Option<ModelSelection> {
    Some(ModelSelection {
        provider: value.get("provider")?.as_str()?.to_string(),
        model: value.get("model")?.as_str()?.to_string(),
        reasoning_effort: value
            .get("reasoningEffort")
            .and_then(dsh_prelude::serde_json::Value::as_str)
            .map(str::to_string),
    })
}

/// Decode the canonical wire view `{ lastUsed, next }`. Missing/null members
/// stay absent; unlike the TypeScript unchecked cast this rejects non-objects
/// at the wire boundary while preserving the exact member semantics.
pub fn model_selection_projection_from_json(
    value: &dsh_prelude::serde_json::Value,
) -> Option<ModelSelectionProjection> {
    if !value.is_object() {
        return None;
    }
    Some(ModelSelectionProjection {
        last_used: value.get("lastUsed").and_then(model_selection_from_json),
        next: value.get("next").and_then(model_selection_from_json),
    })
}

/// Exact flattened `session/selectModel` request body. Integrators must send
/// these top-level fields rather than nesting the selection object.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct SelectModelRequest {
    /// Owning Session id.
    pub session_id: String,
    /// Provider route id.
    pub provider: String,
    /// Provider-owned model id.
    pub model: String,
    /// Optional adapter-owned reasoning effort.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
}

impl SelectModelRequest {
    /// Construct the exact wire body for one session and selection.
    pub fn new(session_id: impl Into<String>, selection: &ModelSelection) -> Self {
        Self {
            session_id: session_id.into(),
            provider: selection.provider.clone(),
            model: selection.model.clone(),
            reasoning_effort: selection.reasoning_effort.clone(),
        }
    }
}

/// Structured Host rejection of one model selection. The wire-facing code is
/// preserved because `session/writer-held` receives ownership-guidance copy.
/// Structured Host rejection of one model selection. The wire-facing code is
/// preserved because `session/writer-held` receives ownership-guidance copy.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelSelectionError {
    /// Stable remote error code.
    pub code: String,
    /// Host detail message.
    pub message: String,
}

impl ModelSelectionError {
    /// Construct one structured failure.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    /// Oracle store/toast fallback text: `<code>: <message>`.
    pub fn wire_text(&self) -> String {
        format!("{}: {}", self.code, self.message)
    }
}

impl std::fmt::Display for ModelSelectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.wire_text())
    }
}

impl std::error::Error for ModelSelectionError {}

/// Selection transport facade.
#[async_trait(?Send)]
pub trait ModelSelectionTransport {
    /// Submit a complete provider/model/reasoning selection.
    async fn select_model(
        &self,
        session_id: &str,
        selection: &ModelSelection,
    ) -> Result<(), ModelSelectionError>;
}

/// Product analytics sink.
pub type TrackProductEvent = Rc<dyn Fn(&str, BTreeMap<String, String>)>;

/// One session's shared directory controller. Latest selection operation wins;
/// an older response never overwrites newer state.
pub struct ModelDirectory {
    state: ModelDirectoryState,
    generation: u64,
    disposed: bool,
    session_id: String,
    transport: Rc<dyn ModelSelectionTransport>,
    available: Rc<dyn Fn() -> bool>,
    is_blank: Rc<dyn Fn() -> bool>,
    track: Option<TrackProductEvent>,
}

impl ModelDirectory {
    /// Construct a directory.
    pub fn new(
        session_id: impl Into<String>,
        transport: Rc<dyn ModelSelectionTransport>,
        available: impl Fn() -> bool + 'static,
        is_blank: impl Fn() -> bool + 'static,
        track: Option<TrackProductEvent>,
    ) -> Self {
        Self {
            state: ModelDirectoryState::default(),
            generation: 0,
            disposed: false,
            session_id: session_id.into(),
            transport,
            available: Rc::new(available),
            is_blank: Rc::new(is_blank),
            track,
        }
    }

    /// Current shared snapshot.
    pub fn state(&self) -> &ModelDirectoryState {
        &self.state
    }

    /// Merge the shared catalog and durable projection into the directory snapshot.
    pub fn sync_inputs(
        &mut self,
        catalog: &ModelCatalogDirectory,
        projection: Option<&ModelSelectionProjection>,
    ) {
        if self.disposed {
            return;
        }
        let catalog_state = catalog.state();
        let intended = projection
            .and_then(projection_selection)
            .cloned()
            .or_else(|| {
                catalog_state
                    .value
                    .as_ref()
                    .map(|value| value.default.clone())
            });
        let reasoning = intended
            .as_ref()
            .and_then(|selection| catalog.reasoning_for(selection));
        let effort = intended
            .as_ref()
            .and_then(|selection| selection.reasoning_effort.clone())
            .or_else(|| reasoning.and_then(|reasoning| reasoning.default_effort.clone()));
        let retained_effort = effort.as_ref().map(|effort| {
            reasoning
                .and_then(|reasoning| reasoning.efforts.iter().find(|level| &level.id == effort))
                .map_or_else(|| effort.clone(), |level| level.name.clone())
        });
        if catalog_state.status != LoadStatus::Ready
            || catalog_state.value.is_none()
            || projection.is_none()
        {
            self.state = ModelDirectoryState {
                current: if catalog_state.value.is_none() {
                    None
                } else {
                    self.state.current.clone()
                },
                retained_effort,
                routable: None,
                groups: catalog_state
                    .value
                    .as_ref()
                    .map_or_else(Vec::new, |value| value.groups.clone()),
                failures: catalog_state
                    .value
                    .as_ref()
                    .map_or_else(Vec::new, |value| value.failures.clone()),
                status: if catalog_state.status == LoadStatus::Error {
                    DirectoryStatus::Error
                } else {
                    DirectoryStatus::Loading
                },
                pending: self.state.pending.clone(),
                error: catalog_state.error.clone(),
            };
            return;
        }
        let catalog_value = catalog_state.value.as_ref().expect("checked above");
        let selection = intended.expect("catalog default exists when ready");
        let routable = catalog_value.groups.iter().any(|group| {
            group.id == selection.provider
                && group.models.iter().any(|model| model.id == selection.model)
        });
        self.state = ModelDirectoryState {
            current: Some(selection),
            retained_effort,
            routable: Some(routable),
            groups: catalog_value.groups.clone(),
            failures: catalog_value.failures.clone(),
            status: if self.state.status == DirectoryStatus::Selecting {
                DirectoryStatus::Selecting
            } else {
                DirectoryStatus::Ready
            },
            pending: self.state.pending.clone(),
            error: None,
        };
    }

    /// Ensure the Host generation's shared available catalog is loaded, then
    /// merge it with the durable projection. This mirrors the oracle
    /// `ModelDirectory.load()` entry used by the `/model` popup before it builds rows.
    pub async fn load(
        &mut self,
        catalog: &mut ModelCatalogDirectory,
        projection: Option<&ModelSelectionProjection>,
    ) -> Result<ModelDirectoryState, String> {
        if !(self.available)() {
            return Err(
                "model selection is unavailable for addressed subagent sessions".to_string(),
            );
        }
        catalog.load().await?;
        self.sync_inputs(catalog, projection);
        Ok(self.state.clone())
    }

    /// Select a complete provider/model/reasoning selection.
    pub async fn select(
        &mut self,
        selection: ModelSelection,
        catalog: &ModelCatalogDirectory,
        projection: Option<&ModelSelectionProjection>,
    ) -> Result<(), ModelSelectionError> {
        if !(self.available)() {
            return Err(ModelSelectionError::new(
                "session/model-selection-unavailable",
                "model selection is unavailable for addressed subagent sessions",
            ));
        }
        let previous = self.state.current.clone();
        let previous_effort = previous
            .as_ref()
            .and_then(|selection| selection.reasoning_effort.clone())
            .or_else(|| {
                previous
                    .as_ref()
                    .and_then(|selection| catalog.reasoning_for(selection))
                    .and_then(|reasoning| reasoning.default_effort.clone())
            });
        let next_effort = selection.reasoning_effort.clone().or_else(|| {
            catalog
                .reasoning_for(&selection)
                .and_then(|reasoning| reasoning.default_effort.clone())
        });
        self.generation += 1;
        let generation = self.generation;
        self.state.status = DirectoryStatus::Selecting;
        self.state.pending = Some(selection.clone());
        self.state.error = None;
        let result = self
            .transport
            .select_model(&self.session_id, &selection)
            .await;
        if self.disposed || generation != self.generation {
            return result;
        }
        if let Err(error) = result {
            self.state.status = DirectoryStatus::Error;
            self.state.pending = None;
            self.state.error = Some(error.wire_text());
            return Err(error);
        }
        if let Some(previous) = &previous {
            let from = format!("{}/{}", previous.provider, previous.model);
            let to = format!("{}/{}", selection.provider, selection.model);
            if let Some(track) = &self.track {
                let mut attributes = BTreeMap::new();
                if !(self.is_blank)() {
                    attributes.insert("session_id".into(), self.session_id.clone());
                }
                if from != to {
                    attributes.insert("switch_from".into(), from);
                    attributes.insert("switch_to".into(), to);
                    track("model_switch", attributes);
                } else if previous_effort != next_effort {
                    attributes.insert("model_name".into(), to);
                    attributes.insert(
                        "switch_from".into(),
                        previous_effort.unwrap_or_else(|| "default".into()),
                    );
                    attributes.insert(
                        "switch_to".into(),
                        next_effort.unwrap_or_else(|| "default".into()),
                    );
                    track("thinking_level_switch", attributes);
                }
            }
        }
        self.state.status = DirectoryStatus::Ready;
        self.state.pending = None;
        self.state.error = None;
        self.sync_inputs(catalog, projection);
        Ok(())
    }

    /// Invalidate an in-flight selection response from a previous Host generation.
    pub fn reset_connected(
        &mut self,
        catalog: &ModelCatalogDirectory,
        projection: Option<&ModelSelectionProjection>,
    ) {
        if self.disposed {
            return;
        }
        self.generation += 1;
        if self.state.status == DirectoryStatus::Selecting {
            self.state.status = DirectoryStatus::Idle;
        }
        self.state.pending = None;
        self.state.error = None;
        self.sync_inputs(catalog, projection);
    }

    /// Scope teardown: late settlements lose write access.
    pub fn dispose(&mut self) {
        self.disposed = true;
    }
}

/// Root owner of per-session directories. Entries are weak exactly like the
/// oracle's binding-keyed `WeakMapWithValues`: a dropped session scope releases
/// its directory, and dead entries are pruned on resolution so the map cannot
/// grow without live sessions.
pub struct ModelDirectoryResolver {
    directories: HashMap<String, std::rc::Weak<RefCell<ModelDirectory>>>,
    transport: Rc<dyn ModelSelectionTransport>,
    available: Rc<dyn Fn(&str) -> bool>,
    is_blank: Rc<dyn Fn(&str) -> bool>,
    track: Option<TrackProductEvent>,
}

impl ModelDirectoryResolver {
    /// Construct the resolver over the shared session remote face and session fact callbacks.
    pub fn new(
        transport: Rc<dyn ModelSelectionTransport>,
        available: impl Fn(&str) -> bool + 'static,
        is_blank: impl Fn(&str) -> bool + 'static,
        track: Option<TrackProductEvent>,
    ) -> Self {
        Self {
            directories: HashMap::new(),
            transport,
            available: Rc::new(available),
            is_blank: Rc::new(is_blank),
            track,
        }
    }

    /// Resolve the one shared directory for a Session. Repeated `/model` popup
    /// and composer-seat resolution returns the same allocation.
    pub fn directory_for(&mut self, session_id: &str) -> Rc<RefCell<ModelDirectory>> {
        self.directories.retain(|_, weak| weak.strong_count() > 0);
        if let Some(existing) = self
            .directories
            .get(session_id)
            .and_then(std::rc::Weak::upgrade)
        {
            return existing;
        }
        let id = session_id.to_string();
        let available_id = id.clone();
        let blank_id = id.clone();
        let available = self.available.clone();
        let is_blank = self.is_blank.clone();
        let directory = Rc::new(RefCell::new(ModelDirectory::new(
            id,
            self.transport.clone(),
            move || available(&available_id),
            move || is_blank(&blank_id),
            self.track.clone(),
        )));
        self.directories
            .insert(session_id.to_string(), Rc::downgrade(&directory));
        directory
    }

    /// Dispose and remove one Session's directory at scope teardown.
    pub fn dispose_session(&mut self, session_id: &str) {
        if let Some(directory) = self
            .directories
            .remove(session_id)
            .and_then(|weak| weak.upgrade())
        {
            directory.borrow_mut().dispose();
        }
    }

    /// Number of live resident directories, exposed for memory-boundedness tests.
    pub fn live_directory_count(&mut self) -> usize {
        self.directories.retain(|_, weak| weak.strong_count() > 0);
        self.directories.len()
    }
}

/// Put account and official providers first while preserving every other relative order.
pub fn order_model_providers(groups: &[ModelProviderGroup]) -> Vec<ModelProviderGroup> {
    let rank = |id: &str| match id {
        "deepseek-account" => 0,
        "deepseek-official" => 1,
        _ => 2,
    };
    let mut copy = groups.to_vec();
    copy.sort_by_key(|group| rank(&group.id));
    copy
}

/// Exact `model` namespace key set. Simplified Chinese is the oracle key-set source of truth.
pub const MODEL_LOCALE_KEYS: &[&str] = &[
    "provider.account",
    "command.label",
    "command.description",
    "option.loadError",
    "trigger.fallback",
    "trigger.loading",
    "trigger.selectAria",
    "trigger.aria",
    "trigger.ariaEffort",
    "menu.aria",
    "menu.model",
    "menu.effort",
    "effort.providerDefault",
    "status.loading",
    "error.action",
    "error.sessionInUse",
    "action.reload",
    "warning.groupLoad",
    "search.placeholder",
    "search.clear",
    "search.empty",
    "empty.models",
    "empty.efforts",
];

/// Oracle zh dictionary for the `model` namespace.
pub static MODEL_LOCALE_ZH: &[(&str, &str)] = &[
    ("provider.account", "DeepSeek 账号"),
    ("command.label", "模型"),
    ("command.description", "选择本会话使用的模型"),
    ("option.loadError", "目录加载失败：{message}"),
    ("trigger.fallback", "请选择模型"),
    ("trigger.loading", "正在加载模型…"),
    ("trigger.selectAria", "请选择模型"),
    ("trigger.aria", "选择模型，当前 {model}"),
    (
        "trigger.ariaEffort",
        "选择模型，当前 {model}，推理等级 {effort}",
    ),
    ("menu.aria", "模型与推理等级"),
    ("menu.model", "模型"),
    ("menu.effort", "推理等级"),
    ("effort.providerDefault", "Default"),
    ("status.loading", "正在刷新模型列表…"),
    ("error.action", "模型操作失败：{message}"),
    (
        "error.sessionInUse",
        "当前会话已被占用，可能是其他正在运行的 DSH 导致的（如其他 dsh web、桌面端），请退出其他正在运行的 DSH 后重试。",
    ),
    ("action.reload", "重新加载"),
    ("warning.groupLoad", "{name} 加载失败：{message}"),
    ("search.placeholder", "搜索模型…"),
    ("search.clear", "清除搜索"),
    ("search.empty", "没有匹配的模型。"),
    ("empty.models", "暂无可用模型"),
    ("empty.efforts", "当前模型未提供推理等级。"),
];

/// Oracle en dictionary for the `model` namespace.
pub static MODEL_LOCALE_EN: &[(&str, &str)] = &[
    ("provider.account", "DeepSeek Account"),
    ("command.label", "Model"),
    (
        "command.description",
        "Select the model for this conversation",
    ),
    ("option.loadError", "Catalog failed to load: {message}"),
    ("trigger.fallback", "Select model"),
    ("trigger.loading", "Loading models…"),
    ("trigger.selectAria", "Select model"),
    ("trigger.aria", "Select model, current {model}"),
    (
        "trigger.ariaEffort",
        "Select model, current {model}, reasoning effort {effort}",
    ),
    ("menu.aria", "Model and reasoning effort"),
    ("menu.model", "Model"),
    ("menu.effort", "Effort"),
    ("effort.providerDefault", "Default"),
    ("status.loading", "Refreshing model list…"),
    ("error.action", "Model operation failed: {message}"),
    (
        "error.sessionInUse",
        "This session is already in use, possibly by another running DSH instance (such as dsh web or the desktop app). Quit other running DSH instances and try again.",
    ),
    ("action.reload", "Reload"),
    ("warning.groupLoad", "{name} failed to load: {message}"),
    ("search.placeholder", "Search models…"),
    ("search.clear", "Clear search"),
    ("search.empty", "No matching models."),
    ("empty.models", "No models available."),
    (
        "empty.efforts",
        "This model provides no reasoning effort levels.",
    ),
];

/// Oracle ja dictionary for the `model` namespace.
pub static MODEL_LOCALE_JA: &[(&str, &str)] = &[
    ("provider.account", "DeepSeek アカウント"),
    ("command.label", "モデル"),
    ("command.description", "この会話で使用するモデルを選択"),
    (
        "option.loadError",
        "カタログの読み込みに失敗しました: {message}",
    ),
    ("trigger.fallback", "モデルを選択"),
    ("trigger.loading", "モデルを読み込み中…"),
    ("trigger.selectAria", "モデルを選択"),
    ("trigger.aria", "モデルを選択、現在 {model}"),
    (
        "trigger.ariaEffort",
        "モデルを選択、現在 {model}、推論強度 {effort}",
    ),
    ("menu.aria", "モデルと推論強度"),
    ("menu.model", "モデル"),
    ("menu.effort", "強度"),
    ("effort.providerDefault", "デフォルト"),
    ("status.loading", "モデル一覧を更新中…"),
    ("error.action", "モデル操作に失敗しました: {message}"),
    (
        "error.sessionInUse",
        "このセッションは既に使用中です。別の DSH インスタンス（dsh web やデスクトップアプリなど）が実行中の可能性があります。他の DSH インスタンスを終了してから再試行してください。",
    ),
    ("action.reload", "再読み込み"),
    (
        "warning.groupLoad",
        "{name} の読み込みに失敗しました: {message}",
    ),
    ("search.placeholder", "モデルを検索…"),
    ("search.clear", "検索をクリア"),
    ("search.empty", "一致するモデルがありません。"),
    ("empty.models", "利用可能なモデルがありません。"),
    (
        "empty.efforts",
        "このモデルには推論強度の設定がありません。",
    ),
];

/// Oracle es dictionary for the `model` namespace.
pub static MODEL_LOCALE_ES: &[(&str, &str)] = &[
    ("provider.account", "Cuenta DeepSeek"),
    ("command.label", "modelo"),
    (
        "command.description",
        "Selecciona el modelo para esta conversación",
    ),
    (
        "option.loadError",
        "No se pudo cargar el catálogo: {message}",
    ),
    ("trigger.fallback", "Seleccionar modelo"),
    ("trigger.loading", "Cargando modelos…"),
    ("trigger.selectAria", "Seleccionar modelo"),
    ("trigger.aria", "Seleccionar modelo, actual {model}"),
    (
        "trigger.ariaEffort",
        "Seleccionar modelo, {model} actual, esfuerzo de razonamiento {effort}",
    ),
    ("menu.aria", "Esfuerzo de modelo y razonamiento."),
    ("menu.model", "modelo"),
    ("menu.effort", "Esfuerzo"),
    ("effort.providerDefault", "Predeterminado"),
    ("status.loading", "Lista de modelos refrescante..."),
    (
        "error.action",
        "Error en la operación del modelo: {message}",
    ),
    (
        "error.sessionInUse",
        "Esta sesión ya está en uso, posiblemente por otra instancia de DSH en ejecución (como la web dsh o la aplicación de escritorio). Salga de otras instancias de DSH en ejecución y vuelva a intentarlo.",
    ),
    ("action.reload", "recargar"),
    ("warning.groupLoad", "{name} no pudo cargar: {message}"),
    ("search.placeholder", "Buscar modelos…"),
    ("search.clear", "Borrar búsqueda"),
    ("search.empty", "No hay modelos coincidentes."),
    ("empty.models", "No hay modelos disponibles."),
    (
        "empty.efforts",
        "Este modelo no proporciona niveles de esfuerzo de razonamiento.",
    ),
];

/// Oracle fr dictionary for the `model` namespace.
pub static MODEL_LOCALE_FR: &[(&str, &str)] = &[
    ("provider.account", "Compte DeepSeek"),
    ("command.label", "Modèle"),
    (
        "command.description",
        "Sélectionnez le modèle pour cette conversation",
    ),
    (
        "option.loadError",
        "Échec du chargement du catalogue : {message}",
    ),
    ("trigger.fallback", "Sélectionnez le modèle"),
    ("trigger.loading", "Chargement des modèles…"),
    ("trigger.selectAria", "Sélectionnez le modèle"),
    ("trigger.aria", "Sélectionnez le modèle, {model} actuel"),
    (
        "trigger.ariaEffort",
        "Sélectionnez le modèle, {model} actuel, effort de raisonnement {effort}",
    ),
    ("menu.aria", "Effort de modélisation et de raisonnement"),
    ("menu.model", "Modèle"),
    ("menu.effort", "Effort"),
    ("effort.providerDefault", "Par défaut"),
    ("status.loading", "Liste des modèles actualisée…"),
    ("error.action", "Échec de l'opération du modèle : {message}"),
    (
        "error.sessionInUse",
        "Cette session est déjà utilisée, éventuellement par une autre instance DSH en cours d'exécution (telle que le Web dsh ou l'application de bureau). Quittez les autres instances DSH en cours d'exécution et réessayez.",
    ),
    ("action.reload", "Recharger"),
    (
        "warning.groupLoad",
        "Échec du chargement de {name} : {message}",
    ),
    ("search.placeholder", "Rechercher des modèles…"),
    ("search.clear", "Effacer la recherche"),
    ("search.empty", "Aucun modèle correspondant."),
    ("empty.models", "Aucun modèle disponible."),
    (
        "empty.efforts",
        "Ce modèle ne fournit aucun niveau d’effort de raisonnement.",
    ),
];

/// Oracle de dictionary for the `model` namespace.
pub static MODEL_LOCALE_DE: &[(&str, &str)] = &[
    ("provider.account", "DeepSeek-Konto"),
    ("command.label", "Modell"),
    (
        "command.description",
        "Wählen Sie das Modell für dieses Gespräch aus",
    ),
    (
        "option.loadError",
        "Katalog konnte nicht geladen werden: {message}",
    ),
    ("trigger.fallback", "Modell auswählen"),
    ("trigger.loading", "Modelle werden geladen…"),
    ("trigger.selectAria", "Modell auswählen"),
    ("trigger.aria", "Modell auswählen, aktuell {model}"),
    (
        "trigger.ariaEffort",
        "Modell auswählen, aktuell {model}, Argumentationsaufwand {effort}",
    ),
    ("menu.aria", "Modell- und Argumentationsaufwand"),
    ("menu.model", "Modell"),
    ("menu.effort", "Aufwand"),
    ("effort.providerDefault", "Standard"),
    ("status.loading", "Erfrischende Modellliste…"),
    ("error.action", "Modellvorgang fehlgeschlagen: {message}"),
    (
        "error.sessionInUse",
        "Diese Sitzung wird bereits verwendet, möglicherweise von einer anderen laufenden DSH-Instanz (z. B. dsh Web oder der Desktop-App). Beenden Sie andere laufende DSH-Instanzen und versuchen Sie es erneut.",
    ),
    ("action.reload", "Neu laden"),
    (
        "warning.groupLoad",
        "{name} konnte nicht geladen werden: {message}",
    ),
    ("search.placeholder", "Modelle suchen…"),
    ("search.clear", "Suche löschen"),
    ("search.empty", "Keine passenden Modelle."),
    ("empty.models", "Keine Modelle verfügbar."),
    (
        "empty.efforts",
        "Dieses Modell liefert keine Argumentationsaufwandsstufen.",
    ),
];

/// Oracle ru dictionary for the `model` namespace.
pub static MODEL_LOCALE_RU: &[(&str, &str)] = &[
    ("provider.account", "DeepSeek Аккаунт"),
    ("command.label", "Модель"),
    ("command.description", "Выберите модель для этого разговора"),
    (
        "option.loadError",
        "Не удалось загрузить каталог: {message}.",
    ),
    ("trigger.fallback", "Выберите модель"),
    ("trigger.loading", "Загрузка моделей…"),
    ("trigger.selectAria", "Выберите модель"),
    ("trigger.aria", "Выберите модель, текущую {model}"),
    (
        "trigger.ariaEffort",
        "Выберите модель, текущую версию {model}, аргументацию {effort}",
    ),
    ("menu.aria", "Модель и рассуждения"),
    ("menu.model", "Модель"),
    ("menu.effort", "Усилие"),
    ("effort.providerDefault", "По умолчанию"),
    ("status.loading", "Обновление списка моделей…"),
    (
        "error.action",
        "Не удалось выполнить операцию модели: {message}.",
    ),
    (
        "error.sessionInUse",
        "Этот сеанс уже используется, возможно, другим работающим экземпляром DSH (например, веб-сайтом dsh или настольным приложением). Закройте другие работающие экземпляры DSH и повторите попытку.",
    ),
    ("action.reload", "Перезагрузить"),
    (
        "warning.groupLoad",
        "{name} не удалось загрузить: {message}",
    ),
    ("search.placeholder", "Поиск моделей…"),
    ("search.clear", "Очистить поиск"),
    ("search.empty", "Нет подходящих моделей."),
    ("empty.models", "Нет доступных моделей."),
    (
        "empty.efforts",
        "Эта модель не обеспечивает обоснования уровней усилий.",
    ),
];

/// Oracle pt dictionary for the `model` namespace.
pub static MODEL_LOCALE_PT: &[(&str, &str)] = &[
    ("provider.account", "DeepSeek Conta"),
    ("command.label", "Modelo"),
    (
        "command.description",
        "Selecione o modelo para esta conversa",
    ),
    (
        "option.loadError",
        "Falha ao carregar o catálogo: {message}",
    ),
    ("trigger.fallback", "Selecione o modelo"),
    ("trigger.loading", "Carregando modelos…"),
    ("trigger.selectAria", "Selecione o modelo"),
    ("trigger.aria", "Selecione o modelo, atual {model}"),
    (
        "trigger.ariaEffort",
        "Selecione modelo, atual {model}, esforço de raciocínio {effort}",
    ),
    ("menu.aria", "Modelo e esforço de raciocínio"),
    ("menu.model", "Modelo"),
    ("menu.effort", "Esforço"),
    ("effort.providerDefault", "Padrão"),
    ("status.loading", "Atualizando lista de modelos…"),
    ("error.action", "Falha na operação do modelo: {message}"),
    (
        "error.sessionInUse",
        "Esta sessão já está em uso, possivelmente por outra instância DSH em execução (como dsh web ou aplicativo de desktop). Saia de outras instâncias DSH em execução e tente novamente.",
    ),
    ("action.reload", "Recarregar"),
    ("warning.groupLoad", "{name} falhou ao carregar: {message}"),
    ("search.placeholder", "Pesquisar modelos…"),
    ("search.clear", "Limpar pesquisa"),
    ("search.empty", "Não há modelos correspondentes."),
    ("empty.models", "Nenhum modelo disponível."),
    (
        "empty.efforts",
        "Este modelo não fornece níveis de esforço de raciocínio.",
    ),
];

/// Resolve one oracle dictionary by locale name. Unknown locales intentionally
/// have no implicit fallback here; the shell locale owner performs fallback.
pub fn model_locale_dictionary(locale: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match locale {
        "zh" | "zh-CN" | "zh-Hans" => Some(MODEL_LOCALE_ZH),
        "en" | "en-US" => Some(MODEL_LOCALE_EN),
        "ja" | "ja-JP" => Some(MODEL_LOCALE_JA),
        "es" | "es-ES" => Some(MODEL_LOCALE_ES),
        "fr" | "fr-FR" => Some(MODEL_LOCALE_FR),
        "de" | "de-DE" => Some(MODEL_LOCALE_DE),
        "ru" | "ru-RU" => Some(MODEL_LOCALE_RU),
        "pt" | "pt-BR" | "pt-PT" => Some(MODEL_LOCALE_PT),
        _ => None,
    }
}

/// Read one copy entry from an exact oracle dictionary.
pub fn model_locale_copy<'a>(dictionary: &'a [(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    dictionary
        .iter()
        .find_map(|(candidate, value)| (*candidate == key).then_some(*value))
}

/// Apply the locale engine's named `{placeholder}` substitution shape used by
/// every model-copy template. Unknown placeholders remain verbatim, matching
/// the diagnostic value of the source dictionary rather than hiding a copy bug.
pub fn interpolate_model_copy(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in values {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// Exact geometry and material constants of `ModelSelect.module.css`, exposed
/// so the GPUI renderer cannot drift into hand-tuned approximations.
pub mod model_select_css {
    /// Trigger height in px.
    pub const TRIGGER_HEIGHT_PX: f32 = 28.0;
    /// Trigger maximum width in px.
    pub const TRIGGER_MAX_WIDTH_PX: f32 = 360.0;
    /// Trigger horizontal gap in px.
    pub const TRIGGER_GAP_PX: f32 = 4.0;
    /// Trigger left padding in px.
    pub const TRIGGER_PADDING_LEFT_PX: f32 = 8.0;
    /// Trigger right padding in px.
    pub const TRIGGER_PADDING_RIGHT_PX: f32 = 4.0;
    /// Trigger font size in px.
    pub const TRIGGER_FONT_SIZE_PX: f32 = 13.0;
    /// Trigger line height in px.
    pub const TRIGGER_LINE_HEIGHT_PX: f32 = 20.0;
    /// Trigger artwork edge in px.
    pub const TRIGGER_ICON_SIZE_PX: f32 = 16.0;
    /// Trigger chevron transition duration in ms.
    pub const CHEVRON_TRANSITION_MS: u32 = 120;

    /// Menu minimum width formula, exact CSS.
    pub const MENU_MIN_WIDTH_CSS: &str = "min(240px, calc(100vw - 24px))";
    /// Menu maximum width formula, exact CSS.
    pub const MENU_MAX_WIDTH_CSS: &str = "min(420px, calc(100vw - 24px))";
    /// Menu maximum height formula, exact CSS.
    pub const MENU_MAX_HEIGHT_CSS: &str = "min(360px, calc(100dvh - 96px))";
    /// Root/detail menu width formula, exact CSS.
    pub const SETTINGS_MENU_WIDTH_CSS: &str = "min(240px, calc(100vw - 24px))";
    /// Numeric menu minimum width in px.
    pub const MENU_MIN_WIDTH_PX: f32 = 240.0;
    /// Numeric menu maximum width in px.
    pub const MENU_MAX_WIDTH_PX: f32 = 420.0;
    /// Numeric menu maximum height in px.
    pub const MENU_MAX_HEIGHT_PX: f32 = 360.0;
    /// Menu viewport horizontal gutter in px.
    pub const MENU_VIEWPORT_GUTTER_PX: f32 = 24.0;
    /// Menu viewport bottom reserve in px.
    pub const MENU_VIEWPORT_BOTTOM_RESERVE_PX: f32 = 96.0;
    /// Menu padding in px.
    pub const MENU_PADDING_PX: f32 = 4.0;
    /// Menu z-index.
    pub const MENU_Z_INDEX: u32 = 1100;
    /// Menu gap below the trigger in px.
    pub const MENU_ANCHOR_GAP_PX: f32 = 8.0;
    /// Top viewport safety inset in px.
    pub const MENU_TOP_INSET_PX: f32 = 12.0;

    /// Status/empty padding in px.
    pub const STATUS_PADDING_PX: f32 = 8.0;
    /// Status/empty font size in px.
    pub const STATUS_FONT_SIZE_PX: f32 = 12.0;
    /// Status/empty line height in px.
    pub const STATUS_LINE_HEIGHT_PX: f32 = 18.0;

    /// Error/warning horizontal padding in px.
    pub const ALERT_PADDING_X_PX: f32 = 7.0;
    /// Error/warning vertical padding in px.
    pub const ALERT_PADDING_Y_PX: f32 = 6.0;
    /// Error/warning bottom margin in px.
    pub const ALERT_MARGIN_BOTTOM_PX: f32 = 3.0;
    /// Error/warning internal gap in px.
    pub const ALERT_GAP_PX: f32 = 6.0;
    /// Error/warning font size in px.
    pub const ALERT_FONT_SIZE_PX: f32 = 11.0;
    /// Error/warning line height in px.
    pub const ALERT_LINE_HEIGHT_PX: f32 = 16.0;

    /// Search row top margin in px.
    pub const SEARCH_ROW_MARGIN_TOP_PX: f32 = 2.0;
    /// Search row bottom margin in px.
    pub const SEARCH_ROW_MARGIN_BOTTOM_PX: f32 = 3.0;
    /// Search input horizontal padding in px.
    pub const SEARCH_PADDING_X_PX: f32 = 7.0;
    /// Search input vertical padding in px.
    pub const SEARCH_PADDING_Y_PX: f32 = 5.0;
    /// Search input right padding while the clear button is visible.
    pub const SEARCH_WITH_QUERY_PADDING_RIGHT_PX: f32 = 34.0;
    /// Search input font size in px.
    pub const SEARCH_FONT_SIZE_PX: f32 = 12.0;
    /// Coarse-pointer search input font size in px.
    pub const SEARCH_FONT_SIZE_COARSE_PX: f32 = 16.0;
    /// Clear-search button edge in px.
    pub const SEARCH_CLEAR_SIZE_PX: f32 = 24.0;
    /// Clear-search right offset in px.
    pub const SEARCH_CLEAR_RIGHT_PX: f32 = 4.0;

    /// Model/effort option minimum height in px.
    pub const OPTION_MIN_HEIGHT_PX: f32 = 34.0;
    /// Option horizontal padding in px.
    pub const OPTION_PADDING_X_PX: f32 = 7.0;
    /// Option vertical padding in px.
    pub const OPTION_PADDING_Y_PX: f32 = 5.0;
    /// Option internal gap in px.
    pub const OPTION_GAP_PX: f32 = 6.0;
    /// Option label font size in px.
    pub const OPTION_FONT_SIZE_PX: f32 = 13.0;
    /// Option label line height in px.
    pub const OPTION_LINE_HEIGHT_PX: f32 = 18.0;
    /// Trailing check/spinner column width in px.
    pub const CHECK_WIDTH_PX: f32 = 14.0;
    /// Trailing check artwork edge in px.
    pub const CHECK_ICON_SIZE_PX: f32 = 14.0;
    /// Inline model badge gap in px.
    pub const BADGE_GAP_PX: f32 = 4.0;

    /// Root cell height in px.
    pub const CELL_HEIGHT_PX: f32 = 34.0;
    /// Root cell horizontal padding in px.
    pub const CELL_PADDING_X_PX: f32 = 8.0;
    /// Root cell internal gap in px.
    pub const CELL_GAP_PX: f32 = 6.0;
    /// Root cell font size in px.
    pub const CELL_FONT_SIZE_PX: f32 = 13.0;
    /// Root cell line height in px.
    pub const CELL_LINE_HEIGHT_PX: f32 = 20.0;
    /// Root-cell right chevron edge in px.
    pub const CELL_CHEVRON_SIZE_PX: f32 = 12.0;

    /// Effort caption shrink factor; it disappears before the model name loses a pixel.
    pub const TRIGGER_EFFORT_FLEX_SHRINK: u32 = 1000;

    /// Theme token for secondary trigger text.
    pub const TOKEN_LABEL_SECONDARY: &str = "--dsw-alias-label-secondary";
    /// Theme token for caption text.
    pub const TOKEN_LABEL_CAPTION: &str = "--dsw-alias-label-caption";
    /// Theme token for tertiary/menu-value text.
    pub const TOKEN_LABEL_TERTIARY: &str = "--dsw-alias-label-tertiary";
    /// Theme token for dimmed disabled text.
    pub const TOKEN_LABEL_DIMMED: &str = "--dsw-alias-label-dimmed";
    /// Theme token for primary row text/check marks.
    pub const TOKEN_LABEL_PRIMARY: &str = "--dsw-alias-label-primary";
    /// Theme token for row hover/focus fill.
    pub const TOKEN_INTERACTIVE_HOVER: &str = "--dsw-alias-interactive-bg-hover";
    /// Theme token for destructive alert fill.
    pub const TOKEN_DANGER_HOVER: &str = "--dsw-alias-interactive-bg-hover-danger";
    /// Theme token for error text.
    pub const TOKEN_ERROR_PRIMARY: &str = "--dsw-alias-state-error-primary";
    /// Theme token for warning fill.
    pub const TOKEN_WARNING_BG: &str = "--dsw-alias-bg-module-platform";
    /// Theme token for warning text.
    pub const TOKEN_WARNING_LABEL: &str = "--dsw-alias-state-warn-label";
    /// Theme token for medium radius.
    pub const TOKEN_RADIUS_MD: &str = "--dsw-radius-md";
    /// Theme token for small trigger radius.
    pub const TOKEN_RADIUS_SM: &str = "--dsw-radius-sm";
    /// Theme token for prominent menu elevation.
    pub const TOKEN_ELEVATION_PROMINENT: &str = "--dsw-elevation-prominent";
}

/// Icon artwork keys used by this surface (`ui-primitives` product-icon keys).
pub mod model_select_icons {
    /// Trigger and `/model` command glyph (`IconDataOutlineRegular`).
    pub const DATA_OUTLINE: &str = "data-outline/regular";
    /// Collapsed trigger chevron (`IconChevronDownOutlineRegular`).
    pub const CHEVRON_DOWN_OUTLINE: &str = "chevron-down-outline/regular";
    /// Root-cell drill chevron (`IconChevronRightOutlineRegular`).
    pub const CHEVRON_RIGHT_OUTLINE: &str = "chevron-right-outline/regular";
    /// Selected row check (`IconCheckOutlineRegular`).
    pub const CHECK_OUTLINE: &str = "check-outline/regular";
    /// Clear-search glyph (`IconCloseFillRegular`).
    pub const CLOSE_FILL: &str = "close-fill/regular";
    /// Selection-failure toast glyph (`IconWarningOutlineRegular`).
    pub const WARNING_OUTLINE: &str = "warning-outline/regular";
}

/// `/model` command name in the oracle command registry.
pub const MODEL_COMMAND_NAME: &str = "model";
/// `/model` command and composer trigger glyph (`IconDataOutlineRegular`).
pub const MODEL_COMMAND_ICON_GLYPH: &str = "data-outline";
/// Composer model locale namespace.
pub const MODEL_LOCALE_NAMESPACE: &str = "model";

/// One selectable `/model` popup row id. Row ids are opaque to every caller:
/// resolution is a lookup over the same catalog snapshot that produced them.
pub fn popup_row_id(provider_id: &str, model_id: &str) -> String {
    format!("{provider_id}/{model_id}")
}

fn display_provider_name<'a>(id: &str, name: &'a str, account_provider_name: &'a str) -> &'a str {
    if id == "deepseek-account" {
        account_provider_name
    } else {
        name
    }
}

/// Flatten the shared directory into `/model` popup rows exactly as the oracle
/// contribution does. Provider-local failure rows remain visible but carry no
/// group and are never resolvable through [`popup_selection_of`].
///
/// `account_provider_name` is `t('provider.account')`; `load_error` receives
/// the provider failure message and returns `t('option.loadError', { message })`.
pub fn popup_options(
    directory: &ModelDirectoryState,
    account_provider_name: &str,
    load_error: impl Fn(&str) -> String,
) -> Vec<SelectOption> {
    let mut rows = Vec::new();
    for group in order_model_providers(&directory.groups) {
        let provider_name = display_provider_name(&group.id, &group.name, account_provider_name);
        for model in &group.models {
            let mut row = SelectOption::new(popup_row_id(&group.id, &model.id), model.name.clone());
            row.group = Some(SelectOptionGroup {
                name: group.id.clone(),
                label: provider_name.to_string(),
            });
            row.active = directory
                .current
                .as_ref()
                .is_some_and(|current| current.provider == group.id && current.model == model.id);
            rows.push(row);
        }
    }
    for failure in &directory.failures {
        let mut row = SelectOption::new(
            format!("failure/{}", failure.id),
            display_provider_name(&failure.id, &failure.name, account_provider_name),
        );
        row.detail = Some(load_error(&failure.message));
        rows.push(row);
    }
    rows
}

/// Resolve a picked `/model` row back to its complete selection by lookup in
/// the same loaded directory snapshot. Unlike the composer's drilled model
/// rows, popup selection preserves the current effort on the same route and
/// otherwise applies the newly picked model's adapter default effort.
pub fn popup_selection_of(state: &ModelDirectoryState, id: &str) -> Option<ModelSelection> {
    for group in &state.groups {
        for model in &group.models {
            if popup_row_id(&group.id, &model.id) != id {
                continue;
            }
            let same_route = state
                .current
                .as_ref()
                .is_some_and(|current| current.provider == group.id && current.model == model.id);
            let reasoning_effort = if same_route {
                state
                    .current
                    .as_ref()
                    .and_then(|current| current.reasoning_effort.clone())
                    .or_else(|| {
                        model
                            .reasoning
                            .as_ref()
                            .and_then(|reasoning| reasoning.default_effort.clone())
                    })
            } else {
                model
                    .reasoning
                    .as_ref()
                    .and_then(|reasoning| reasoning.default_effort.clone())
            };
            return Some(ModelSelection {
                provider: group.id.clone(),
                model: model.id.clone(),
                reasoning_effort,
            });
        }
    }
    None
}

/// Oracle error thrown when a `/model` popup failure row or stale row id is picked.
pub const POPUP_UNRESOLVABLE_SELECTION_ERROR: &str =
    "this provider's catalog failed to load — pick a model from a loaded group";

/// Filter one provider group with the oracle `TextSearchIndex` semantics:
/// name/id are fuzzy keys, description is substring-only, every whitespace
/// term must match, and equal scores keep provider catalog order.
pub fn filter_model_group(group: &ModelProviderGroup, query: &str) -> Vec<ModelCatalogModel> {
    let index = TextSearchIndex::new(group.models.clone(), |model| SearchKeys {
        fuzzy: vec![Some(model.name.clone()), Some(model.id.clone())],
        substring: vec![model.description.clone()],
    });
    index.search(query).into_iter().cloned().collect()
}

/// Remote code whose only correct popup/copy surface is ownership guidance.
pub const MODEL_SELECTION_WRITER_HELD_CODE: &str = "session/writer-held";

/// `/model` popup business adapter. The generic popup shell owns loading,
/// applying, focus restoration, key handling, and footer chrome; this adapter
/// owns exact model rows and submits selections through the per-session directory.
pub struct ModelPopupBehavior {
    directory: Rc<RefCell<ModelDirectory>>,
    catalog: Rc<RefCell<ModelCatalogDirectory>>,
    projection: Rc<dyn Fn() -> Option<ModelSelectionProjection>>,
    labels: PopupSearchLabels,
    account_provider_name: String,
    load_error: Rc<dyn Fn(&str) -> String>,
    session_in_use: String,
}

impl ModelPopupBehavior {
    /// Construct the `/model` behavior. `projection` is evaluated at each open
    /// and selection so a live session never applies a stale picker snapshot.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        directory: Rc<RefCell<ModelDirectory>>,
        catalog: Rc<RefCell<ModelCatalogDirectory>>,
        projection: impl Fn() -> Option<ModelSelectionProjection> + 'static,
        labels: PopupSearchLabels,
        account_provider_name: impl Into<String>,
        load_error: impl Fn(&str) -> String + 'static,
        session_in_use: impl Into<String>,
    ) -> Self {
        Self {
            directory,
            catalog,
            projection: Rc::new(projection),
            labels,
            account_provider_name: account_provider_name.into(),
            load_error: Rc::new(load_error),
            session_in_use: session_in_use.into(),
        }
    }
}

#[async_trait(?Send)]
impl PopupSelectBehavior for ModelPopupBehavior {
    fn search_labels(&self) -> Option<PopupSearchLabels> {
        Some(self.labels.clone())
    }

    async fn options(&self, _context: &Rc<dyn std::any::Any>) -> Result<Vec<SelectOption>, String> {
        let projection = (self.projection)();
        let state = {
            let mut directory = self.directory.borrow_mut();
            let mut catalog = self.catalog.borrow_mut();
            directory.load(&mut catalog, projection.as_ref()).await?
        };
        Ok(popup_options(
            &state,
            &self.account_provider_name,
            |message| (self.load_error)(message),
        ))
    }

    async fn on_select(
        &self,
        option: &SelectOption,
        _context: &Rc<dyn std::any::Any>,
    ) -> Result<(), String> {
        let selection = {
            let directory = self.directory.borrow();
            popup_selection_of(directory.state(), &option.id)
        }
        .ok_or_else(|| POPUP_UNRESOLVABLE_SELECTION_ERROR.to_string())?;
        let projection = (self.projection)();
        let result = {
            let mut directory = self.directory.borrow_mut();
            let catalog = self.catalog.borrow();
            directory
                .select(selection, &catalog, projection.as_ref())
                .await
        };
        result.map_err(|error| {
            if error.code == MODEL_SELECTION_WRITER_HELD_CODE {
                self.session_in_use.clone()
            } else {
                error.wire_text()
            }
        })
    }
}

/// Which pane the model dropdown shows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModelMenuPane {
    /// Root Model/Effort row pair.
    Root,
    /// Drilled model list.
    Model,
    /// Drilled effort list.
    Effort,
    /// Plugin-owned detail pane.
    Detail {
        /// Slot registration key.
        key: String,
        /// Localized accessible title.
        title: String,
    },
}

/// Headless interactive state of the composer model dropdown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelMenuState {
    /// Whether open.
    pub open: bool,
    /// Current pane.
    pub pane: ModelMenuPane,
    /// Model search query.
    pub query: String,
    /// Explicit keyboard highlight; absent derives current selection.
    pub highlighted_index: Option<usize>,
}

impl Default for ModelMenuState {
    fn default() -> Self {
        Self {
            open: false,
            pane: ModelMenuPane::Root,
            query: String::new(),
            highlighted_index: None,
        }
    }
}

impl ModelMenuState {
    /// Open using the TS behavior: no current choice drills directly to models,
    /// otherwise the root pane opens with an empty query.
    pub fn show(&mut self, has_current_choice: bool) {
        self.open = true;
        self.query.clear();
        self.highlighted_index = None;
        self.pane = if has_current_choice {
            ModelMenuPane::Root
        } else {
            ModelMenuPane::Model
        };
    }

    /// Drill into one list pane. The oracle clears any model search and the
    /// explicit highlight whenever the pane changes.
    pub fn drill(&mut self, pane: ModelMenuPane) {
        self.query.clear();
        self.pane = pane;
        self.highlighted_index = None;
    }

    /// Escape/Shift+Tab leaves a drilled pane before closing the menu. A detail
    /// pane always returns to root; a model/effort pane does so only when the
    /// root pane exists (there is a current in-catalog choice). With no current
    /// choice the directly opened model pane closes instead.
    pub fn back_or_close_exact(&mut self, has_current_choice: bool) {
        if self.pane == ModelMenuPane::Root {
            self.open = false;
        } else if matches!(self.pane, ModelMenuPane::Detail { .. }) || has_current_choice {
            self.pane = ModelMenuPane::Root;
        } else {
            self.open = false;
            self.pane = ModelMenuPane::Root;
        }
        self.highlighted_index = None;
    }

    /// Compatibility form for callers that always have a root menu.
    pub fn back_or_close(&mut self) {
        self.back_or_close_exact(true);
    }

    /// Change the query. The oracle highlights the first filtered row (index 0)
    /// immediately rather than leaving no explicit highlight.
    pub fn change_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
        self.highlighted_index = Some(0);
    }

    /// Clear the query when search disappears because the catalog shrinks to
    /// four or fewer models, matching the oracle layout effect.
    pub fn search_mode_changed_to_hidden(&mut self) {
        self.query.clear();
        self.highlighted_index = None;
    }

    /// Close the menu.
    pub fn close(&mut self) {
        self.open = false;
        self.pane = ModelMenuPane::Root;
        self.query.clear();
        self.highlighted_index = None;
    }
}

/// One exact catalog choice after oracle provider ordering and account-name substitution.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelChoice {
    /// Provider route id.
    pub provider_id: String,
    /// Provider display name (`deepseek-account` already localized by the caller).
    pub provider_name: String,
    /// Catalog model row.
    pub model: ModelCatalogModel,
}

/// Flatten catalog choices in the same order the composer seat builds them.
/// `account_provider_name` is `t('provider.account')`.
pub fn model_choices(
    groups: &[ModelProviderGroup],
    account_provider_name: &str,
) -> Vec<ModelChoice> {
    order_model_providers(groups)
        .into_iter()
        .flat_map(|group| {
            let provider_name =
                display_provider_name(&group.id, &group.name, account_provider_name).to_string();
            group.models.into_iter().map(move |model| ModelChoice {
                provider_id: group.id.clone(),
                provider_name: provider_name.clone(),
                model,
            })
        })
        .collect()
}

/// Oracle threshold: model catalogs above four entries show search.
pub fn show_model_search(choice_count: usize) -> bool {
    choice_count > 4
}

/// Find the in-catalog choice for a selection. A saved route absent from the
/// catalog intentionally has no choice: the trigger and menu render the unset
/// fallback even though the durable selection remains stored.
pub fn current_model_choice<'a>(
    choices: &'a [ModelChoice],
    current: Option<&ModelSelection>,
) -> Option<&'a ModelChoice> {
    let current = current?;
    choices
        .iter()
        .find(|choice| choice.provider_id == current.provider && choice.model.id == current.model)
}

/// Effective effort id: an explicit session choice wins, then the adapter default.
pub fn effective_effort<'a>(
    current: Option<&'a ModelSelection>,
    reasoning: Option<&'a ModelReasoning>,
) -> Option<&'a str> {
    current
        .and_then(|selection| selection.reasoning_effort.as_deref())
        .or_else(|| reasoning.and_then(|reasoning| reasoning.default_effort.as_deref()))
}

/// One dynamic effort row; `effort: None` means preserve provider/default behavior.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EffortChoice {
    /// Stable oracle key (`provider-default` or `effort:<id>`).
    pub key: String,
    /// Effort submitted for this row; absent preserves provider default behavior.
    pub effort: Option<String>,
    /// Display label.
    pub label: String,
}

/// Build the effort rows exactly as the composer oracle: the synthetic provider-default
/// row exists only when the adapter did not configure a model default; descriptions
/// are deliberately not rendered.
pub fn effort_choices(
    reasoning: Option<&ModelReasoning>,
    provider_default_label: &str,
) -> Vec<EffortChoice> {
    let Some(reasoning) = reasoning else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    if reasoning.default_effort.is_none() {
        rows.push(EffortChoice {
            key: "provider-default".into(),
            effort: None,
            label: provider_default_label.into(),
        });
    }
    rows.extend(reasoning.efforts.iter().map(|effort| EffortChoice {
        key: format!("effort:{}", effort.id),
        effort: Some(effort.id.clone()),
        label: effort.name.clone(),
    }));
    rows
}

/// Caption for the effective effort exactly as the oracle computes it. The
/// caller passes `provider_default_label` (`t('effort.providerDefault')`).
pub fn effort_label(
    current_choice: Option<&ModelChoice>,
    current: Option<&ModelSelection>,
    retained_effort: Option<&str>,
    provider_default_label: &str,
) -> Option<String> {
    let choice = current_choice?;
    let reasoning = choice.model.reasoning.as_ref();
    if reasoning.is_none() {
        return retained_effort.map(ToOwned::to_owned);
    }
    match effective_effort(current, reasoning) {
        None => Some(provider_default_label.to_string()),
        Some(effective) => Some(
            reasoning
                .and_then(|reasoning| reasoning.efforts.iter().find(|level| level.id == effective))
                .map_or_else(|| effective.to_string(), |level| level.name.clone()),
        ),
    }
}

/// What a composer model-row activation must do.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ComposerSelectionDecision {
    /// Same route: close without submitting.
    CloseOnly,
    /// Submit this complete selection through `session/selectModel`.
    Submit(ModelSelection),
    /// No selection exists, so the effort row cannot apply.
    Ignore,
}

/// Composer model-row semantics: picking the current route only closes. A
/// different route submits provider/model with no effort field; the adapter's
/// default is resolved host-side rather than pinned by the composer row.
pub fn composer_model_decision(
    current: Option<&ModelSelection>,
    provider: &str,
    model: &str,
) -> ComposerSelectionDecision {
    if current.is_some_and(|current| current.provider == provider && current.model == model) {
        return ComposerSelectionDecision::CloseOnly;
    }
    ComposerSelectionDecision::Submit(ModelSelection {
        provider: provider.into(),
        model: model.into(),
        reasoning_effort: None,
    })
}

/// Composer effort-row semantics: the effective effort (explicit or adapter
/// default) is the comparison value; a changed row submits the current route
/// with the row's optional effort. `None` omits `reasoningEffort` on the wire.
pub fn composer_effort_decision(
    current: Option<&ModelSelection>,
    effective: Option<&str>,
    chosen: Option<&str>,
) -> ComposerSelectionDecision {
    let Some(current) = current else {
        return ComposerSelectionDecision::Ignore;
    };
    if effective == chosen {
        return ComposerSelectionDecision::CloseOnly;
    }
    ComposerSelectionDecision::Submit(ModelSelection {
        provider: current.provider.clone(),
        model: current.model.clone(),
        reasoning_effort: chosen.map(ToOwned::to_owned),
    })
}

/// Fully derived trigger presentation. The renderer only paints these values;
/// no label, aria, busy, or chevron decision may be recomputed at the view layer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelTriggerView {
    /// Model/fallback/loading portion of the visible label.
    pub model_label: String,
    /// Optional effort caption in a separate caption-tone span.
    pub effort_label: Option<String>,
    /// Exact combined `title` text (`model · effort` when effort exists).
    pub title: String,
    /// Exact accessible name.
    pub aria_label: String,
    /// Whether a selection settlement replaces the chevron with the ongoing state dot.
    pub busy: bool,
    /// Whether the composer lock disables activation.
    pub disabled: bool,
    /// Open state for `aria-expanded` and the 180° chevron rotation.
    pub open: bool,
    /// Trigger glyph name for the regular-weight icon.
    pub icon: &'static str,
}

fn locale_value(dictionary: &[(&str, &str)], key: &str) -> String {
    model_locale_copy(dictionary, key)
        .unwrap_or(key)
        .to_string()
}

/// Derive the trigger exactly as `ModelSelect` does. `dictionary` is the `model`
/// namespace dictionary selected by the shell locale owner.
pub fn trigger_view(
    state: &ModelDirectoryState,
    current_choice: Option<&ModelChoice>,
    locked: bool,
    open: bool,
    dictionary: &[(&str, &str)],
) -> ModelTriggerView {
    let busy = state.pending.is_some();
    let waiting = current_choice.is_none() && state.status == DirectoryStatus::Loading;
    let model_label = if waiting {
        locale_value(dictionary, "trigger.loading")
    } else {
        current_choice.map_or_else(
            || locale_value(dictionary, "trigger.fallback"),
            |choice| choice.model.name.clone(),
        )
    };
    let provider_default = locale_value(dictionary, "effort.providerDefault");
    let effort_label = effort_label(
        current_choice,
        state.current.as_ref(),
        state.retained_effort.as_deref(),
        &provider_default,
    );
    let title = effort_label.as_ref().map_or_else(
        || model_label.clone(),
        |effort| format!("{model_label} · {effort}"),
    );
    let aria_label = if waiting {
        locale_value(dictionary, "trigger.loading")
    } else if current_choice.is_none() {
        locale_value(dictionary, "trigger.selectAria")
    } else if let Some(effort) = effort_label.as_ref() {
        interpolate_model_copy(
            model_locale_copy(dictionary, "trigger.ariaEffort").unwrap_or(""),
            &[("model", &model_label), ("effort", effort)],
        )
    } else {
        interpolate_model_copy(
            model_locale_copy(dictionary, "trigger.aria").unwrap_or(""),
            &[("model", &model_label)],
        )
    };
    ModelTriggerView {
        model_label,
        effort_label,
        title,
        aria_label,
        busy,
        disabled: locked,
        open,
        icon: MODEL_COMMAND_ICON_GLYPH,
    }
}

/// One rendered model row in the drilled model pane.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelOptionView {
    /// Opaque row key (`provider/model`).
    pub key: String,
    /// Display model name or custom slot fallback source text.
    pub label: String,
    /// Optional badge text after shell locale resolution.
    pub badge: Option<String>,
    /// Optional badge tone (`neutral`, `info`, `success`, `warning`).
    pub badge_tone: Option<LlmModelBadgeTone>,
    /// Whether the durable current selection is this row.
    pub selected: bool,
    /// Whether this row carries the unsettled pending selection.
    pub pending: bool,
    /// Whether any pending selection disables activation.
    pub disabled: bool,
    /// Whether keyboard/search highlight paints the hover fill.
    pub highlighted: bool,
    /// Row title; exactly the model name.
    pub title: String,
}

/// Build exact model row presentation in visible order. `locale_chain` is the
/// shell locale fallback chain used for provider-authored badge text.
pub fn model_option_views(
    groups: &[(ModelProviderGroup, Vec<ModelCatalogModel>)],
    state: &ModelDirectoryState,
    highlighted_index: Option<usize>,
    locale_chain: &[&str],
) -> Vec<ModelOptionView> {
    let busy = state.pending.is_some();
    let mut index = 0usize;
    let mut rows = Vec::new();
    for (group, models) in groups {
        for model in models {
            let selected = state
                .current
                .as_ref()
                .is_some_and(|current| current.provider == group.id && current.model == model.id);
            let pending = state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.provider == group.id && pending.model == model.id);
            rows.push(ModelOptionView {
                key: popup_row_id(&group.id, &model.id),
                label: model.name.clone(),
                badge: model
                    .badge
                    .as_ref()
                    .map(|badge| badge.text.resolve(locale_chain).to_string()),
                badge_tone: model.badge.as_ref().map(|badge| badge.tone),
                selected,
                pending,
                disabled: busy,
                highlighted: highlighted_index == Some(index),
                title: model.name.clone(),
            });
            index += 1;
        }
    }
    rows
}

/// One rendered effort row in the drilled effort pane.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EffortOptionView {
    /// Stable oracle key (`provider-default` or `effort:<id>`).
    pub key: String,
    /// Effort represented by the row; absent is provider-default behavior.
    pub effort: Option<String>,
    /// Display label.
    pub label: String,
    /// Whether this is the effective row.
    pub selected: bool,
    /// Whether this row carries the unsettled pending effort selection.
    pub pending: bool,
    /// Whether any pending selection disables activation.
    pub disabled: bool,
}

/// Build exact effort-row presentation.
pub fn effort_option_views(
    rows: &[EffortChoice],
    state: &ModelDirectoryState,
    effective: Option<&str>,
) -> Vec<EffortOptionView> {
    let busy = state.pending.is_some();
    rows.iter()
        .map(|row| EffortOptionView {
            key: row.key.clone(),
            effort: row.effort.clone(),
            label: row.label.clone(),
            selected: effective == row.effort.as_deref(),
            pending: state.pending.as_ref().is_some_and(|pending| {
                state.current.as_ref().is_some_and(|current| {
                    pending.provider == current.provider
                        && pending.model == current.model
                        && pending.reasoning_effort.as_deref() == row.effort.as_deref()
                })
            }),
            disabled: busy,
        })
        .collect()
}

/// Which operation most recently could have produced `state.error`; oracle
/// selection failures go to the transient toast, so only `Load` keeps the
/// inline retry strip.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelMenuLastAction {
    /// Catalog load/reload.
    Load,
    /// Model/effort selection.
    Select,
}

/// Root two-level cell (`Model` or `Effort`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelRootCellView {
    /// Stable pane key (`model` or `effort`).
    pub key: &'static str,
    /// Localized left label.
    pub label: String,
    /// Current value at right; empty when the oracle renders an absent effort caption.
    pub value: String,
    /// Right chevron artwork key.
    pub chevron_icon: &'static str,
}

/// Alert strip with retry action.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelMenuAlertView {
    /// Fully interpolated alert text.
    pub text: String,
    /// Retry button label.
    pub retry_label: String,
    /// Whether this is warning material rather than error material.
    pub warning: bool,
}

/// Fully derived menu-surface presentation for one open composer menu.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelMenuSurfaceView {
    /// Surface role (`menu` for root/effort, `group` for model/detail).
    pub role: &'static str,
    /// Accessible surface label.
    pub aria_label: String,
    /// Whether root/detail fixed-width treatment applies.
    pub settings_menu: bool,
    /// `aria-busy` while the catalog loads or a selection is unsettled.
    pub busy: bool,
    /// Root cells in order; empty outside the root pane.
    pub root_cells: Vec<ModelRootCellView>,
    /// Whether search chrome exists in the model pane.
    pub search_visible: bool,
    /// Controlled search query.
    pub query: String,
    /// Search placeholder/aria label.
    pub search_label: String,
    /// Clear-search accessible label when query is nonempty.
    pub clear_search_label: Option<String>,
    /// Active descendant row index for search mode.
    pub active_model_index: Option<usize>,
    /// Loading status copy, only in the model pane.
    pub loading_status: Option<String>,
    /// Inline load error strip.
    pub error: Option<ModelMenuAlertView>,
    /// Provider-local warning strips in order.
    pub warnings: Vec<ModelMenuAlertView>,
    /// Exact model rows in the model pane.
    pub model_rows: Vec<ModelOptionView>,
    /// Exact effort rows in the effort pane.
    pub effort_rows: Vec<EffortOptionView>,
    /// Empty-state copy when applicable.
    pub empty_message: Option<String>,
    /// Whether the scrolling groups container is hidden.
    pub groups_hidden: bool,
}

/// Derive the complete non-plugin menu surface. Plugin-owned option/detail
/// slots are intentionally renderer attachments at the positions documented by
/// the oracle slot keys; all built-in rows, alerts, empty states, search state,
/// and accessibility values are finalized here.
#[allow(clippy::too_many_arguments)]
pub fn menu_surface_view(
    state: &ModelDirectoryState,
    menu: &ModelMenuState,
    choices: &[ModelChoice],
    current_choice: Option<&ModelChoice>,
    filtered_groups: &[(ModelProviderGroup, Vec<ModelCatalogModel>)],
    active_index: Option<usize>,
    last_action: ModelMenuLastAction,
    retry_label: &str,
    dictionary: &[(&str, &str)],
    locale_chain: &[&str],
) -> ModelMenuSurfaceView {
    let busy = state.pending.is_some();
    let pane = &menu.pane;
    let detail_title = match pane {
        ModelMenuPane::Detail { title, .. } => Some(title.clone()),
        _ => None,
    };
    let menu_aria = locale_value(dictionary, "menu.aria");
    let provider_default = locale_value(dictionary, "effort.providerDefault");
    let effort_caption = effort_label(
        current_choice,
        state.current.as_ref(),
        state.retained_effort.as_deref(),
        &provider_default,
    );
    let reasoning = current_choice.and_then(|choice| choice.model.reasoning.as_ref());
    let effective = effective_effort(state.current.as_ref(), reasoning);
    let effort_rows = if *pane == ModelMenuPane::Effort {
        effort_option_views(
            &effort_choices(reasoning, &provider_default),
            state,
            effective,
        )
    } else {
        Vec::new()
    };
    let mut root_cells = Vec::new();
    if *pane == ModelMenuPane::Root {
        root_cells.push(ModelRootCellView {
            key: "model",
            label: locale_value(dictionary, "menu.model"),
            value: current_choice.map_or_else(
                || {
                    if state.status == DirectoryStatus::Loading {
                        locale_value(dictionary, "trigger.loading")
                    } else {
                        locale_value(dictionary, "trigger.fallback")
                    }
                },
                |choice| choice.model.name.clone(),
            ),
            chevron_icon: model_select_icons::CHEVRON_RIGHT_OUTLINE,
        });
        if reasoning.is_some() {
            root_cells.push(ModelRootCellView {
                key: "effort",
                label: locale_value(dictionary, "menu.effort"),
                value: effort_caption.clone().unwrap_or_default(),
                chevron_icon: model_select_icons::CHEVRON_RIGHT_OUTLINE,
            });
        }
    }
    let error = if matches!(pane, ModelMenuPane::Model | ModelMenuPane::Effort)
        && last_action == ModelMenuLastAction::Load
        && let Some(error) = state.error.as_ref()
    {
        Some(ModelMenuAlertView {
            text: interpolate_model_copy(
                model_locale_copy(dictionary, "error.action").unwrap_or(""),
                &[("message", error)],
            ),
            retry_label: if *pane == ModelMenuPane::Model {
                retry_label.to_string()
            } else {
                locale_value(dictionary, "action.reload")
            },
            warning: false,
        })
    } else {
        None
    };
    let warnings = if *pane == ModelMenuPane::Model {
        state
            .failures
            .iter()
            .map(|failure| {
                let account = locale_value(dictionary, "provider.account");
                let name = display_provider_name(&failure.id, &failure.name, &account);
                ModelMenuAlertView {
                    text: interpolate_model_copy(
                        model_locale_copy(dictionary, "warning.groupLoad").unwrap_or(""),
                        &[("name", name), ("message", &failure.message)],
                    ),
                    retry_label: retry_label.to_string(),
                    warning: true,
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    let empty_message = if *pane == ModelMenuPane::Model
        && state.status == DirectoryStatus::Ready
        && filtered_groups.is_empty()
    {
        Some(locale_value(
            dictionary,
            if choices.is_empty() {
                "empty.models"
            } else {
                "search.empty"
            },
        ))
    } else if *pane == ModelMenuPane::Effort && effort_rows.is_empty() {
        Some(locale_value(dictionary, "empty.efforts"))
    } else {
        None
    };
    let search_visible = *pane == ModelMenuPane::Model && show_model_search(choices.len());
    ModelMenuSurfaceView {
        role: if matches!(pane, ModelMenuPane::Model | ModelMenuPane::Detail { .. }) {
            "group"
        } else {
            "menu"
        },
        aria_label: detail_title.unwrap_or(menu_aria),
        settings_menu: matches!(pane, ModelMenuPane::Root | ModelMenuPane::Detail { .. }),
        busy: busy || state.status == DirectoryStatus::Loading,
        root_cells,
        search_visible,
        query: menu.query.clone(),
        search_label: locale_value(dictionary, "search.placeholder"),
        clear_search_label: (!menu.query.is_empty())
            .then(|| locale_value(dictionary, "search.clear")),
        active_model_index: active_index,
        loading_status: (*pane == ModelMenuPane::Model && state.status == DirectoryStatus::Loading)
            .then(|| locale_value(dictionary, "status.loading")),
        error,
        warnings,
        model_rows: if *pane == ModelMenuPane::Model {
            model_option_views(filtered_groups, state, active_index, locale_chain)
        } else {
            Vec::new()
        },
        effort_rows,
        empty_message,
        groups_hidden: *pane == ModelMenuPane::Model && filtered_groups.is_empty(),
    }
}

/// Keyboard input relevant to the composer menu root handler.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelMenuKey {
    /// Escape backs out of drilled panes before closing.
    Escape,
    /// Forward Tab settles/enters like the oracle composer menu.
    Tab,
    /// Shift+Tab backs out like Escape.
    ShiftTab,
    /// Move forward.
    ArrowDown,
    /// Move backward.
    ArrowUp,
    /// Enter accepts search highlight in searchable model panes.
    Enter,
}

/// Where browser focus was when the key reached the menu root.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelMenuFocus {
    /// The trigger button.
    Trigger,
    /// The model search input.
    SearchInput,
    /// One enabled menu row/switch button.
    Row,
    /// Another control inside the card.
    OtherControl,
    /// Focus is outside the menu surface.
    Outside,
}

/// DOM/focus/activation effect owned by the GPUI adapter. The decision itself
/// is computed here so the view cannot diverge from the oracle key semantics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelMenuKeyEffect {
    /// Key is not consumed by this surface.
    Ignore,
    /// Key is consumed but intentionally has no row/focus movement.
    Consume,
    /// Back from a drilled pane to root.
    BackToRoot,
    /// Close and restore trigger focus.
    CloseRestoreFocus,
    /// Move row focus cyclically by this signed offset.
    MoveRowFocus(i32),
    /// Move the search highlight cyclically while keeping focus in search.
    MoveSearchHighlight(i32),
    /// Activate the highlighted visible model.
    ActivateHighlighted,
    /// Click/activate the focused row.
    ActivateFocusedRow,
    /// Move focus into the search field and clear the numeric highlight override.
    FocusSearch,
    /// Focus the checked row when present, otherwise the first enabled row.
    FocusCheckedOrFirst,
}

/// Compute the oracle root `onKeyDown` effect. Row hit-testing and actual DOM
/// focus remain adapter responsibilities; every branching rule is represented here.
#[allow(clippy::too_many_arguments)]
pub fn model_menu_key_effect(
    key: ModelMenuKey,
    composing: bool,
    open: bool,
    pane: &ModelMenuPane,
    has_current_choice: bool,
    show_search: bool,
    visible_model_count: usize,
    busy: bool,
    highlighted_visible: bool,
    focus: ModelMenuFocus,
) -> ModelMenuKeyEffect {
    if composing {
        return ModelMenuKeyEffect::Ignore;
    }
    if key == ModelMenuKey::Escape && open {
        return if matches!(pane, ModelMenuPane::Detail { .. })
            || (*pane != ModelMenuPane::Root && has_current_choice)
        {
            ModelMenuKeyEffect::BackToRoot
        } else {
            ModelMenuKeyEffect::CloseRestoreFocus
        };
    }
    if !open {
        return ModelMenuKeyEffect::Ignore;
    }
    if matches!(pane, ModelMenuPane::Detail { .. })
        && matches!(key, ModelMenuKey::Tab | ModelMenuKey::ShiftTab)
    {
        return ModelMenuKeyEffect::CloseRestoreFocus;
    }
    if *pane == ModelMenuPane::Model
        && show_search
        && matches!(key, ModelMenuKey::ArrowDown | ModelMenuKey::ArrowUp)
    {
        if !busy && visible_model_count > 0 {
            return ModelMenuKeyEffect::MoveSearchHighlight(if key == ModelMenuKey::ArrowDown {
                1
            } else {
                -1
            });
        }
        return ModelMenuKeyEffect::Consume;
    }
    if *pane == ModelMenuPane::Model
        && show_search
        && focus == ModelMenuFocus::SearchInput
        && matches!(key, ModelMenuKey::Enter | ModelMenuKey::Tab)
    {
        if key == ModelMenuKey::Tab && visible_model_count == 0 {
            return ModelMenuKeyEffect::Ignore;
        }
        if !busy && highlighted_visible {
            return ModelMenuKeyEffect::ActivateHighlighted;
        }
        return ModelMenuKeyEffect::Consume;
    }
    if key == ModelMenuKey::ShiftTab {
        return if *pane != ModelMenuPane::Root && has_current_choice {
            ModelMenuKeyEffect::BackToRoot
        } else {
            ModelMenuKeyEffect::CloseRestoreFocus
        };
    }
    if key == ModelMenuKey::Tab {
        if focus == ModelMenuFocus::Row {
            return ModelMenuKeyEffect::ActivateFocusedRow;
        }
        if focus != ModelMenuFocus::Trigger {
            return ModelMenuKeyEffect::Ignore;
        }
        if *pane == ModelMenuPane::Model && show_search {
            return ModelMenuKeyEffect::FocusSearch;
        }
        return ModelMenuKeyEffect::FocusCheckedOrFirst;
    }
    if matches!(key, ModelMenuKey::ArrowDown | ModelMenuKey::ArrowUp) {
        return ModelMenuKeyEffect::MoveRowFocus(if key == ModelMenuKey::ArrowDown {
            1
        } else {
            -1
        });
    }
    ModelMenuKeyEffect::Ignore
}

/// Advance the oracle search highlight cyclically from the already-derived
/// active row index. The caller passes `active_model_index`; an absent value is
/// only possible for an empty list and is guarded by the key effect.
pub fn advance_search_highlight(
    active_index: usize,
    visible_model_count: usize,
    direction: i32,
) -> Option<usize> {
    if visible_model_count == 0 {
        return None;
    }
    let len = visible_model_count as i32;
    Some((active_index as i32 + direction).rem_euclid(len) as usize)
}

/// Flat provider/model pair visible in the drilled model pane.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VisibleModel {
    /// Provider id.
    pub provider: String,
    /// Model id.
    pub model: String,
}

/// Ordered provider groups after filtering empty groups away.
pub fn filtered_model_groups(
    groups: &[ModelProviderGroup],
    query: &str,
    show_search: bool,
) -> Vec<(ModelProviderGroup, Vec<ModelCatalogModel>)> {
    let effective_query = if show_search { query } else { "" };
    order_model_providers(groups)
        .into_iter()
        .map(|group| {
            let models = filter_model_group(&group, effective_query);
            (group, models)
        })
        .filter(|(_, models)| !models.is_empty())
        .collect()
}

/// Flatten visible groups in display order.
pub fn visible_models(
    groups: &[(ModelProviderGroup, Vec<ModelCatalogModel>)],
) -> Vec<VisibleModel> {
    groups
        .iter()
        .flat_map(|(group, models)| {
            models.iter().map(|model| VisibleModel {
                provider: group.id.clone(),
                model: model.id.clone(),
            })
        })
        .collect()
}

/// Resolve the active model row exactly as the view does: explicit highlight,
/// otherwise current selection, clamped to the visible list.
pub fn active_model_index(
    visible: &[VisibleModel],
    current: Option<&ModelSelection>,
    highlighted: Option<usize>,
) -> Option<usize> {
    if visible.is_empty() {
        return None;
    }
    let current_index = current.and_then(|current| {
        visible
            .iter()
            .position(|model| model.provider == current.provider && model.model == current.model)
    });
    Some((highlighted.or(current_index).unwrap_or(0)).min(visible.len() - 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn model(id: &str, name: &str) -> ModelCatalogModel {
        ModelCatalogModel {
            id: id.into(),
            name: name.into(),
            description: None,
            reasoning: None,
            badge: None,
        }
    }

    fn group(id: &str, models: Vec<ModelCatalogModel>) -> ModelProviderGroup {
        ModelProviderGroup {
            id: id.into(),
            name: id.into(),
            models,
        }
    }

    #[test]
    fn provider_order_prioritizes_account_then_official_stably() {
        let groups = vec![
            group("z", vec![]),
            group("deepseek-official", vec![]),
            group("a", vec![]),
            group("deepseek-account", vec![]),
        ];
        let ordered = order_model_providers(&groups);
        assert_eq!(
            ordered
                .iter()
                .map(|group| group.id.as_str())
                .collect::<Vec<_>>(),
            ["deepseek-account", "deepseek-official", "z", "a"]
        );
    }

    #[test]
    fn filtering_searches_within_groups_and_ranks_prefix() {
        let provider = group(
            "p",
            vec![
                model("alpha-x", "Alpha X"),
                model("xalpha", "Xalpha"),
                model("beta", "Beta"),
            ],
        );
        let rows = filter_model_group(&provider, "alpha");
        assert_eq!(rows[0].id, "alpha-x");
        assert_eq!(rows.len(), 2);
    }

    struct CatalogStub(ModelCatalog);
    #[async_trait(?Send)]
    impl ModelCatalogProvider for CatalogStub {
        async fn model_catalog(&self) -> Result<ModelCatalog, String> {
            Ok(self.0.clone())
        }
    }

    struct SelectStub(Arc<Mutex<Vec<ModelSelection>>>);
    #[async_trait(?Send)]
    impl ModelSelectionTransport for SelectStub {
        async fn select_model(
            &self,
            _session_id: &str,
            selection: &ModelSelection,
        ) -> Result<(), ModelSelectionError> {
            self.0.lock().unwrap().push(selection.clone());
            Ok(())
        }
    }

    #[test]
    fn catalog_reasoning_is_retained_and_directory_projects_default() {
        let runtime = dsh_ui_prelude::tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut reasoning_model = model("r1", "Reasoner");
            reasoning_model.reasoning = Some(ModelReasoning {
                efforts: vec![ModelReasoningEffort {
                    id: "high".into(),
                    name: "High".into(),
                    description: None,
                }],
                default_effort: Some("high".into()),
            });
            let catalog_value = ModelCatalog {
                default: ModelSelection {
                    provider: "p".into(),
                    model: "r1".into(),
                    reasoning_effort: None,
                },
                routable_providers: vec!["p".into()],
                groups: vec![group("p", vec![reasoning_model])],
                failures: vec![],
            };
            let mut catalog = ModelCatalogDirectory::new(Rc::new(CatalogStub(catalog_value)));
            catalog.load().await.unwrap();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let mut directory =
                ModelDirectory::new("s1", Rc::new(SelectStub(calls)), || true, || false, None);
            let projection = ModelSelectionProjection::default();
            directory.sync_inputs(&catalog, Some(&projection));
            assert_eq!(directory.state().current.as_ref().unwrap().model, "r1");
            assert_eq!(directory.state().retained_effort.as_deref(), Some("High"));
            assert_eq!(directory.state().routable, Some(true));
        });
    }

    #[test]
    fn menu_back_leaves_drilled_pane_before_closing() {
        let mut menu = ModelMenuState::default();
        menu.show(true);
        menu.drill(ModelMenuPane::Model);
        menu.back_or_close();
        assert!(menu.open);
        assert_eq!(menu.pane, ModelMenuPane::Root);
        menu.back_or_close();
        assert!(!menu.open);
    }

    fn selection(provider: &str, model: &str, effort: Option<&str>) -> ModelSelection {
        ModelSelection {
            provider: provider.into(),
            model: model.into(),
            reasoning_effort: effort.map(str::to_owned),
        }
    }

    #[test]
    fn selection_and_projection_use_exact_camel_case_wire_shape() {
        let value = dsh_prelude::serde_json::to_value(selection("p", "m", Some("high"))).unwrap();
        assert_eq!(
            value,
            dsh_prelude::serde_json::json!({
                "provider": "p",
                "model": "m",
                "reasoningEffort": "high",
            })
        );
        let projection: ModelSelectionProjection =
            dsh_prelude::serde_json::from_value(dsh_prelude::serde_json::json!({
                "lastUsed": {"provider":"p","model":"used"},
                "next": {"provider":"p","model":"next"},
            }))
            .unwrap();
        assert_eq!(projection.last_used.as_ref().unwrap().model, "used");
        assert_eq!(projection.next.as_ref().unwrap().model, "next");
    }

    #[test]
    fn canonical_projection_declaration_matches_oracle_registration() {
        assert_eq!(ModelSelectionProjectionDefinition::KEY, "modelSelection");
        assert_eq!(ModelSelectionProjectionDefinition::STATE_VERSION, 3);
        assert!(ModelSelectionProjectionDefinition::SUMMARY);
        assert_eq!(
            dsh_prelude::serde_json::to_value(ModelSelectionProjectionDefinition::init()).unwrap(),
            dsh_prelude::serde_json::json!({ "lastUsed": null, "pending": null })
        );
    }

    #[test]
    fn canonical_projection_fold_publishes_next_from_pending_then_last_used() {
        let mut state = ModelSelectionProjectionDefinition::init();
        let selected = selection("nvidia", "nvidia/nemotron-3.5-bolt-e4b", Some("high"));
        state = ModelSelectionProjectionDefinition::apply(
            &state,
            "model/selection",
            &dsh_prelude::serde_json::json!({
                "provider": "nvidia",
                "model": "nvidia/nemotron-3.5-bolt-e4b",
                "reasoningEffort": "high",
            }),
        );
        assert_eq!(state.pending.as_ref(), Some(&selected));
        assert_eq!(state.last_used, None);
        let view = ModelSelectionProjectionDefinition::view(&state);
        assert_eq!(view.next.as_ref(), Some(&selected));
        assert_eq!(view.last_used, None);

        state = ModelSelectionProjectionDefinition::apply(
            &state,
            "request/header",
            &dsh_prelude::serde_json::json!({
                "header": {
                    "config": {
                        "provider": "nvidia",
                        "model": "nvidia/nemotron-3.5-bolt-e4b",
                        "reasoningEffort": "high"
                    }
                },
                "reason": "initial"
            }),
        );
        assert_eq!(state.pending, None);
        assert_eq!(state.last_used.as_ref(), Some(&selected));
        let view = ModelSelectionProjectionDefinition::view(&state);
        assert_eq!(view.next.as_ref(), Some(&selected));
        assert_eq!(
            dsh_prelude::serde_json::to_value(&view).unwrap(),
            dsh_prelude::serde_json::json!({
                "lastUsed": {
                    "provider": "nvidia",
                    "model": "nvidia/nemotron-3.5-bolt-e4b",
                    "reasoningEffort": "high"
                },
                "next": {
                    "provider": "nvidia",
                    "model": "nvidia/nemotron-3.5-bolt-e4b",
                    "reasoningEffort": "high"
                }
            })
        );
        assert!(ModelSelectionProjectionDefinition::validate_view(
            &dsh_prelude::serde_json::to_value(&view).unwrap()
        ));

        let json_state = apply_model_selection_projection_json(
            &model_selection_projection_initial_json(),
            "model/selection",
            &dsh_prelude::serde_json::json!({
                "provider": "nvidia",
                "model": "nvidia/nemotron-3.5-bolt-e4b",
                "reasoningEffort": "high",
            }),
        );
        assert_eq!(
            json_state
                .get("pending")
                .and_then(|pending| pending.get("model")),
            Some(&dsh_prelude::serde_json::json!(
                "nvidia/nemotron-3.5-bolt-e4b"
            ))
        );
        assert_eq!(
            model_selection_projection_wire_view_json(&json_state)
                .get("next")
                .and_then(|next| next.get("provider")),
            Some(&dsh_prelude::serde_json::json!("nvidia"))
        );
    }

    #[test]
    fn canonical_projection_omits_adapter_defaulted_effort() {
        let mut state = ModelSelectionProjectionDefinition::init();
        state = ModelSelectionProjectionDefinition::apply(
            &state,
            "model/selection",
            &dsh_prelude::serde_json::json!({
                "provider": "nvidia",
                "model": "nvidia/nemotron-3.5-bolt-e4b"
            }),
        );
        state = ModelSelectionProjectionDefinition::apply(
            &state,
            "request/header",
            &dsh_prelude::serde_json::json!({
                "header": {
                    "config": {
                        "provider": "nvidia",
                        "model": "nvidia/nemotron-3.5-bolt-e4b",
                        "reasoningEffort": "high"
                    },
                    "adapterDefaults": { "reasoningEffort": true }
                }
            }),
        );
        assert_eq!(state.pending, None);
        assert_eq!(
            state.last_used.as_ref().unwrap().reasoning_effort,
            None,
            "adapter-defaulted effort must remain dynamic rather than pinned"
        );
    }

    #[test]
    fn canonical_projection_validation_matches_nullable_required_wire_shape() {
        assert!(ModelSelectionProjectionDefinition::validate_state(
            &dsh_prelude::serde_json::json!({"lastUsed": null, "pending": null, "extra": true})
        ));
        assert!(ModelSelectionProjectionDefinition::validate_view(
            &dsh_prelude::serde_json::json!({"lastUsed": null, "next": null})
        ));
        assert!(!ModelSelectionProjectionDefinition::validate_state(
            &dsh_prelude::serde_json::json!({"lastUsed": null})
        ));
        assert!(!ModelSelectionProjectionDefinition::validate_view(
            &dsh_prelude::serde_json::json!({"lastUsed": null, "next": {"provider":"", "model":"m"}})
        ));
        assert!(!ModelSelectionProjectionDefinition::validate_view(
            &dsh_prelude::serde_json::json!({"lastUsed": null, "next": {"provider":"p", "model":"m", "reasoningEffort":null}})
        ));
    }

    #[test]
    fn completed_turn_last_used_selection_beats_catalog_default() {
        let catalog = ModelCatalog {
            default: selection("deepseek-official", "deepseek-chat", None),
            routable_providers: vec![],
            groups: vec![],
            failures: vec![],
        };
        let projection = ModelSelectionProjection {
            last_used: Some(selection("nvidia", "nvidia/nemotron-3.5-bolt-e4b", None)),
            next: Some(selection("nvidia", "nvidia/nemotron-3.5-bolt-e4b", None)),
        };
        assert_eq!(
            intended_model_selection(Some(&catalog), Some(&projection)),
            Some(selection("nvidia", "nvidia/nemotron-3.5-bolt-e4b", None))
        );
        assert_eq!(
            intended_model_selection(Some(&catalog), Some(&ModelSelectionProjection::default())),
            Some(selection("deepseek-official", "deepseek-chat", None))
        );
    }

    #[test]
    fn projection_next_wins_over_last_used_and_default() {
        let catalog = ModelCatalog {
            default: selection("default", "d", None),
            routable_providers: vec![],
            groups: vec![],
            failures: vec![],
        };
        let projection = ModelSelectionProjection {
            last_used: Some(selection("p", "used", None)),
            next: Some(selection("p", "next", None)),
        };
        assert_eq!(
            intended_model_selection(Some(&catalog), Some(&projection)),
            Some(selection("p", "next", None))
        );
    }

    #[test]
    fn popup_rows_group_order_active_rows_and_failures_match_oracle() {
        let mut account = group("deepseek-account", vec![model("a", "Account model")]);
        account.name = "Account raw".into();
        let mut official = group("deepseek-official", vec![model("o", "Official model")]);
        official.name = "Official raw".into();
        let state = ModelDirectoryState {
            current: Some(selection("deepseek-official", "o", None)),
            groups: vec![official, account],
            failures: vec![ModelCatalogFailure {
                id: "broken".into(),
                name: "Broken raw".into(),
                message: "offline".into(),
            }],
            ..ModelDirectoryState::default()
        };
        let rows = popup_options(&state, "DeepSeek Account", |message| {
            format!("Catalog failed to load: {message}")
        });
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            [
                "deepseek-account/a",
                "deepseek-official/o",
                "failure/broken"
            ]
        );
        assert_eq!(rows[0].group.as_ref().unwrap().label, "DeepSeek Account");
        assert!(!rows[0].active);
        assert!(rows[1].active);
        assert_eq!(rows[2].group, None);
        assert_eq!(
            rows[2].detail.as_deref(),
            Some("Catalog failed to load: offline")
        );
    }

    #[test]
    fn popup_selection_preserves_same_route_effort_and_uses_new_model_default() {
        let mut first = model("one", "One");
        first.reasoning = Some(ModelReasoning {
            efforts: vec![],
            default_effort: Some("low".into()),
        });
        let mut second = model("two", "Two");
        second.reasoning = Some(ModelReasoning {
            efforts: vec![],
            default_effort: Some("high".into()),
        });
        let state = ModelDirectoryState {
            current: Some(selection("p", "one", Some("max"))),
            groups: vec![group("p", vec![first, second])],
            ..ModelDirectoryState::default()
        };
        assert_eq!(
            popup_selection_of(&state, "p/one"),
            Some(selection("p", "one", Some("max")))
        );
        assert_eq!(
            popup_selection_of(&state, "p/two"),
            Some(selection("p", "two", Some("high")))
        );
        assert_eq!(popup_selection_of(&state, "failure/p"), None);
    }

    #[test]
    fn effort_rows_and_decisions_match_oracle_apply_semantics() {
        let reasoning = ModelReasoning {
            efforts: vec![
                ModelReasoningEffort {
                    id: "off".into(),
                    name: "Off".into(),
                    description: Some("not rendered".into()),
                },
                ModelReasoningEffort {
                    id: "high".into(),
                    name: "High".into(),
                    description: None,
                },
            ],
            default_effort: None,
        };
        let rows = effort_choices(Some(&reasoning), "Default");
        assert_eq!(
            rows.iter().map(|row| row.key.as_str()).collect::<Vec<_>>(),
            ["provider-default", "effort:off", "effort:high"]
        );
        let current = selection("p", "m", Some("high"));
        assert_eq!(
            composer_effort_decision(Some(&current), Some("high"), Some("high")),
            ComposerSelectionDecision::CloseOnly
        );
        assert_eq!(
            composer_effort_decision(Some(&current), Some("high"), None),
            ComposerSelectionDecision::Submit(selection("p", "m", None))
        );
        assert_eq!(
            composer_effort_decision(None, None, Some("high")),
            ComposerSelectionDecision::Ignore
        );
        assert_eq!(
            composer_model_decision(Some(&current), "p", "m"),
            ComposerSelectionDecision::CloseOnly
        );
        assert_eq!(
            composer_model_decision(Some(&current), "p", "other"),
            ComposerSelectionDecision::Submit(selection("p", "other", None))
        );
    }

    #[test]
    fn effort_label_covers_default_names_and_unavailable_reasoning() {
        let mut catalog_model = model("m", "Model");
        catalog_model.reasoning = Some(ModelReasoning {
            efforts: vec![ModelReasoningEffort {
                id: "high".into(),
                name: "High".into(),
                description: None,
            }],
            default_effort: Some("high".into()),
        });
        let choice = ModelChoice {
            provider_id: "p".into(),
            provider_name: "Provider".into(),
            model: catalog_model.clone(),
        };
        assert_eq!(
            effort_label(
                Some(&choice),
                Some(&selection("p", "m", None)),
                None,
                "Default"
            ),
            Some("High".into())
        );
        let mut without_default = catalog_model.clone();
        without_default.reasoning = Some(ModelReasoning {
            efforts: vec![],
            default_effort: None,
        });
        let choice = ModelChoice {
            model: without_default,
            ..choice
        };
        assert_eq!(
            effort_label(
                Some(&choice),
                Some(&selection("p", "m", None)),
                Some("Retained"),
                "Default"
            ),
            Some("Default".into())
        );
    }

    #[test]
    fn menu_query_drill_and_unselected_escape_match_oracle() {
        let mut menu = ModelMenuState::default();
        menu.show(false);
        assert_eq!(menu.pane, ModelMenuPane::Model);
        menu.change_query("flash");
        assert_eq!(menu.highlighted_index, Some(0));
        menu.back_or_close_exact(false);
        assert!(!menu.open);

        menu.show(true);
        menu.change_query("flash");
        menu.drill(ModelMenuPane::Effort);
        assert!(menu.query.is_empty());
        assert_eq!(menu.highlighted_index, None);
        menu.back_or_close_exact(true);
        assert!(menu.open);
        assert_eq!(menu.pane, ModelMenuPane::Root);

        menu.drill(ModelMenuPane::Detail {
            key: "fixture".into(),
            title: "Fixture".into(),
        });
        menu.back_or_close_exact(true);
        assert_eq!(menu.pane, ModelMenuPane::Root);
    }

    #[test]
    fn search_uses_multiterm_fuzzy_name_and_substring_description_semantics() {
        let mut compact = model("compact", "Compact context");
        compact.description = Some("Summarize earlier turns".into());
        let refactor = model("refactor-build", "Refactor build pipeline");
        let provider = group("p", vec![compact, refactor]);
        assert_eq!(
            filter_model_group(&provider, "cpt summarize")[0].id,
            "compact"
        );
        assert_eq!(filter_model_group(&provider, "rbp")[0].id, "refactor-build");
        assert!(filter_model_group(&provider, "fab").is_empty());
    }
    #[test]
    fn json_projection_and_select_request_match_wire_boundaries() {
        let projection = model_selection_projection_from_json(&dsh_prelude::serde_json::json!({
            "lastUsed": {"provider":"nvidia","model":"nvidia/nemotron-3.5-bolt-e4b"},
            "next": {"provider":"nvidia","model":"nvidia/nemotron-3.5-bolt-e4b"},
        }))
        .unwrap();
        assert_eq!(
            projection_selection(&projection).unwrap().model,
            "nvidia/nemotron-3.5-bolt-e4b"
        );
        assert!(
            model_selection_projection_from_json(&dsh_prelude::serde_json::json!(null)).is_none()
        );
        let request = SelectModelRequest::new("s1", &selection("p", "m", None));
        assert_eq!(
            dsh_prelude::serde_json::to_value(&request).unwrap(),
            dsh_prelude::serde_json::json!({
                "sessionId": "s1",
                "provider": "p",
                "model": "m",
            })
        );
    }

    #[test]
    fn badge_protocol_supports_literal_and_required_tone_and_resolves_locale() {
        let literal: LlmModelBadge = dsh_prelude::serde_json::from_value(
            dsh_prelude::serde_json::json!({"text":"New","tone":"info"}),
        )
        .unwrap();
        assert_eq!(literal.text.resolve(&["zh"]), "New");
        assert_eq!(literal.tone, LlmModelBadgeTone::Info);
        let localized: LlmModelBadge =
            dsh_prelude::serde_json::from_value(dsh_prelude::serde_json::json!({
                "text":{"en":"Fast","zh":"快速"},
                "tone":"success"
            }))
            .unwrap();
        assert_eq!(localized.text.resolve(&["zh", "en"]), "快速");
        assert_eq!(localized.text.resolve(&["fr", "en"]), "Fast");
    }

    #[test]
    fn trigger_and_row_views_carry_exact_labels_busy_and_selection_state() {
        let mut catalog_model = model("nemotron", "Nemotron");
        catalog_model.reasoning = Some(ModelReasoning {
            efforts: vec![ModelReasoningEffort {
                id: "high".into(),
                name: "High".into(),
                description: None,
            }],
            default_effort: Some("high".into()),
        });
        catalog_model.badge = Some(LlmModelBadge {
            text: LocalizedText::Map(BTreeMap::from([
                ("en".to_string(), "Fast".to_string()),
                ("zh".to_string(), "快速".to_string()),
            ])),
            tone: LlmModelBadgeTone::Success,
        });
        let choice = ModelChoice {
            provider_id: "nvidia".into(),
            provider_name: "NVIDIA".into(),
            model: catalog_model.clone(),
        };
        let state = ModelDirectoryState {
            current: Some(selection("nvidia", "nemotron", None)),
            pending: Some(selection("nvidia", "nemotron", Some("high"))),
            status: DirectoryStatus::Selecting,
            ..ModelDirectoryState::default()
        };
        let trigger = trigger_view(&state, Some(&choice), false, true, MODEL_LOCALE_EN);
        assert_eq!(trigger.icon, "data-outline");
        assert_eq!(trigger.model_label, "Nemotron");
        assert_eq!(trigger.effort_label.as_deref(), Some("High"));
        assert_eq!(trigger.title, "Nemotron · High");
        assert_eq!(
            trigger.aria_label,
            "Select model, current Nemotron, reasoning effort High"
        );
        assert!(trigger.busy);
        assert!(trigger.open);

        let filtered = vec![(group("nvidia", vec![]), vec![catalog_model])];
        let rows = model_option_views(&filtered, &state, Some(0), &["zh", "en"]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].key, "nvidia/nemotron");
        assert!(rows[0].selected);
        assert!(rows[0].pending);
        assert!(rows[0].disabled);
        assert!(rows[0].highlighted);
        assert_eq!(rows[0].badge.as_deref(), Some("快速"));
        assert_eq!(rows[0].badge_tone, Some(LlmModelBadgeTone::Success));

        let effort_rows = effort_choices(catalog_model_reasoning_fixture().as_ref(), "Default");
        let efforts = effort_option_views(&effort_rows, &state, Some("high"));
        assert_eq!(efforts[0].key, "effort:high");
        assert!(efforts[0].selected);
        assert!(efforts[0].pending);
        assert!(efforts[0].disabled);
    }

    fn catalog_model_reasoning_fixture() -> Option<ModelReasoning> {
        Some(ModelReasoning {
            efforts: vec![ModelReasoningEffort {
                id: "high".into(),
                name: "High".into(),
                description: None,
            }],
            default_effort: Some("high".into()),
        })
    }

    #[test]
    fn menu_key_effects_follow_oracle_escape_tab_search_and_detail_rules() {
        let root = ModelMenuPane::Root;
        let model = ModelMenuPane::Model;
        let detail = ModelMenuPane::Detail {
            key: "k".into(),
            title: "Detail".into(),
        };
        assert_eq!(
            model_menu_key_effect(
                ModelMenuKey::Escape,
                false,
                true,
                &model,
                true,
                true,
                3,
                false,
                true,
                ModelMenuFocus::Trigger,
            ),
            ModelMenuKeyEffect::BackToRoot
        );
        assert_eq!(
            model_menu_key_effect(
                ModelMenuKey::Escape,
                false,
                true,
                &model,
                false,
                true,
                3,
                false,
                true,
                ModelMenuFocus::Trigger,
            ),
            ModelMenuKeyEffect::CloseRestoreFocus
        );
        assert_eq!(
            model_menu_key_effect(
                ModelMenuKey::ShiftTab,
                false,
                true,
                &detail,
                true,
                false,
                0,
                false,
                false,
                ModelMenuFocus::Row,
            ),
            ModelMenuKeyEffect::CloseRestoreFocus
        );
        assert_eq!(
            model_menu_key_effect(
                ModelMenuKey::ArrowDown,
                false,
                true,
                &model,
                true,
                true,
                2,
                false,
                true,
                ModelMenuFocus::SearchInput,
            ),
            ModelMenuKeyEffect::MoveSearchHighlight(1)
        );
        assert_eq!(
            model_menu_key_effect(
                ModelMenuKey::Enter,
                false,
                true,
                &model,
                true,
                true,
                2,
                false,
                true,
                ModelMenuFocus::SearchInput,
            ),
            ModelMenuKeyEffect::ActivateHighlighted
        );
        assert_eq!(
            model_menu_key_effect(
                ModelMenuKey::Tab,
                false,
                true,
                &root,
                true,
                false,
                2,
                false,
                true,
                ModelMenuFocus::Trigger,
            ),
            ModelMenuKeyEffect::FocusCheckedOrFirst
        );
        assert_eq!(
            model_menu_key_effect(
                ModelMenuKey::Tab,
                false,
                true,
                &root,
                true,
                false,
                2,
                false,
                true,
                ModelMenuFocus::Row,
            ),
            ModelMenuKeyEffect::ActivateFocusedRow
        );
        assert_eq!(
            model_menu_key_effect(
                ModelMenuKey::ArrowUp,
                false,
                true,
                &root,
                true,
                false,
                2,
                false,
                true,
                ModelMenuFocus::Outside,
            ),
            ModelMenuKeyEffect::MoveRowFocus(-1)
        );
        assert_eq!(advance_search_highlight(0, 3, -1), Some(2));
        assert_eq!(advance_search_highlight(2, 3, 1), Some(0));
    }

    #[test]
    fn resolver_shares_live_directories_and_prunes_dropped_sessions() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut resolver =
            ModelDirectoryResolver::new(Rc::new(SelectStub(calls)), |_| true, |_| false, None);
        let first = resolver.directory_for("s1");
        let same = resolver.directory_for("s1");
        assert!(Rc::ptr_eq(&first, &same));
        assert_eq!(resolver.live_directory_count(), 1);
        drop(first);
        drop(same);
        assert_eq!(resolver.live_directory_count(), 0);
        let second = resolver.directory_for("s1");
        resolver.dispose_session("s1");
        assert!(second.borrow().disposed);
        assert_eq!(resolver.live_directory_count(), 0);
    }

    #[test]
    fn popup_behavior_loads_rows_and_submits_the_complete_selection() {
        let runtime = dsh_ui_prelude::tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut reasoning_model = model("r1", "Reasoner");
            reasoning_model.reasoning = Some(ModelReasoning {
                efforts: vec![ModelReasoningEffort {
                    id: "high".into(),
                    name: "High".into(),
                    description: None,
                }],
                default_effort: Some("high".into()),
            });
            let catalog_value = ModelCatalog {
                default: selection("p", "r1", None),
                routable_providers: vec!["p".into()],
                groups: vec![group("p", vec![reasoning_model])],
                failures: vec![],
            };
            let catalog = Rc::new(RefCell::new(ModelCatalogDirectory::new(Rc::new(
                CatalogStub(catalog_value),
            ))));
            let calls = Arc::new(Mutex::new(Vec::new()));
            let directory = Rc::new(RefCell::new(ModelDirectory::new(
                "s1",
                Rc::new(SelectStub(calls.clone())),
                || true,
                || false,
                None,
            )));
            let behavior = ModelPopupBehavior::new(
                directory,
                catalog,
                || Some(ModelSelectionProjection::default()),
                PopupSearchLabels {
                    placeholder: "Search models…".into(),
                    empty: "No models available.".into(),
                    no_results: "No matching models.".into(),
                },
                "DeepSeek Account",
                |message| format!("Catalog failed to load: {message}"),
                "session in use",
            );
            let context: Rc<dyn std::any::Any> = Rc::new(());
            let rows = behavior.options(&context).await.unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].id, "p/r1");
            behavior.on_select(&rows[0], &context).await.unwrap();
            assert_eq!(
                calls.lock().unwrap().as_slice(),
                &[selection("p", "r1", Some("high"))]
            );
        });
    }

    #[test]
    fn menu_surface_view_finalizes_root_alerts_search_and_empty_state() {
        let mut catalog_model = model("m", "Model");
        catalog_model.reasoning = Some(ModelReasoning {
            efforts: vec![],
            default_effort: None,
        });
        let choice = ModelChoice {
            provider_id: "p".into(),
            provider_name: "Provider".into(),
            model: catalog_model.clone(),
        };
        let provider = group("p", vec![catalog_model]);
        let filtered = vec![(provider.clone(), provider.models.clone())];
        let mut state = ModelDirectoryState {
            current: Some(selection("p", "m", None)),
            status: DirectoryStatus::Ready,
            error: Some("offline".into()),
            failures: vec![ModelCatalogFailure {
                id: "deepseek-account".into(),
                name: "raw".into(),
                message: "denied".into(),
            }],
            ..ModelDirectoryState::default()
        };
        let mut menu = ModelMenuState::default();
        menu.drill(ModelMenuPane::Model);
        menu.change_query("mod");
        let surface = menu_surface_view(
            &state,
            &menu,
            &[choice.clone()],
            Some(&choice),
            &filtered,
            Some(0),
            ModelMenuLastAction::Load,
            "Retry",
            MODEL_LOCALE_EN,
            &["en"],
        );
        assert_eq!(surface.role, "group");
        assert_eq!(surface.aria_label, "Model and reasoning effort");
        assert!(!surface.settings_menu);
        assert!(!surface.search_visible);
        assert_eq!(surface.query, "mod");
        assert_eq!(surface.clear_search_label.as_deref(), Some("Clear search"));
        assert_eq!(
            surface.error.as_ref().unwrap().text,
            "Model operation failed: offline"
        );
        assert_eq!(surface.error.as_ref().unwrap().retry_label, "Retry");
        assert_eq!(
            surface.warnings[0].text,
            "DeepSeek Account failed to load: denied"
        );
        assert!(surface.warnings[0].warning);
        assert_eq!(surface.model_rows.len(), 1);
        assert_eq!(surface.empty_message, None);

        menu.drill(ModelMenuPane::Root);
        let root = menu_surface_view(
            &state,
            &menu,
            &[choice.clone()],
            Some(&choice),
            &filtered,
            None,
            ModelMenuLastAction::Select,
            "Retry",
            MODEL_LOCALE_EN,
            &["en"],
        );
        assert_eq!(root.role, "menu");
        assert!(root.settings_menu);
        assert_eq!(root.root_cells.len(), 2);
        assert_eq!(root.root_cells[0].value, "Model");
        assert_eq!(root.root_cells[1].value, "Default");
        assert!(root.error.is_none());
        assert!(root.warnings.is_empty());

        state.error = None;
        state.failures.clear();
        menu.drill(ModelMenuPane::Effort);
        let effort = menu_surface_view(
            &state,
            &menu,
            &[choice.clone()],
            Some(&choice),
            &filtered,
            None,
            ModelMenuLastAction::Load,
            "Retry",
            MODEL_LOCALE_EN,
            &["en"],
        );
        assert_eq!(effort.effort_rows.len(), 1);
        assert_eq!(effort.effort_rows[0].key, "provider-default");
        assert!(!effort.groups_hidden);
    }

    #[test]
    fn locale_dictionaries_cover_the_exact_oracle_key_set() {
        assert_eq!(MODEL_LOCALE_KEYS.len(), 23);
        for locale in ["zh", "en", "ja", "es", "fr", "de", "ru", "pt"] {
            let dictionary = model_locale_dictionary(locale).unwrap();
            assert_eq!(dictionary.len(), MODEL_LOCALE_KEYS.len());
            for key in MODEL_LOCALE_KEYS {
                assert!(
                    model_locale_copy(dictionary, key).is_some(),
                    "{locale} missing {key}"
                );
            }
        }
        assert_eq!(
            model_locale_copy(MODEL_LOCALE_EN, "trigger.fallback"),
            Some("Select model")
        );
        assert_eq!(
            interpolate_model_copy(
                model_locale_copy(MODEL_LOCALE_EN, "trigger.ariaEffort").unwrap(),
                &[("model", "Nemotron"), ("effort", "High")]
            ),
            "Select model, current Nemotron, reasoning effort High"
        );
    }
}
