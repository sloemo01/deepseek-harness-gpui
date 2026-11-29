//! Rust migration crate for `packages/client/ui-model-selection`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

pub mod units;

pub use units::u142b::{
    DirectoryStatus, LoadStatus, MODEL_SELECTION_PROJECTION_KEY,
    MODEL_SELECTION_PROJECTION_SUMMARY, MODEL_SELECTION_STATE_VERSION, ModelCatalog,
    ModelCatalogDirectory, ModelCatalogFailure, ModelCatalogModel, ModelCatalogProvider,
    ModelCatalogState, ModelChoice, ModelDirectory, ModelDirectoryResolver, ModelDirectoryState,
    ModelProviderGroup, ModelReasoning, ModelReasoningEffort, ModelSelection,
    ModelSelectionProjection, ModelSelectionProjectionDefinition, ModelSelectionProjectionState,
    ModelSelectionTransport, ModelTriggerView, SelectModelRequest, TrackProductEvent,
    apply_model_selection_projection, apply_model_selection_projection_json, current_model_choice,
    effective_effort, effort_label, intended_model_selection, model_choices,
    model_selection_from_json, model_selection_of_request_header,
    model_selection_projection_from_json, model_selection_projection_initial_json,
    model_selection_projection_state_from_json, model_selection_projection_wire_valid,
    model_selection_projection_wire_view, model_selection_projection_wire_view_json,
    model_selection_state_wire_valid, order_model_providers, projection_selection, trigger_view,
};
