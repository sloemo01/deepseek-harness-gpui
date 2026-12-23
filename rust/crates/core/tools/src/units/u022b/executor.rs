//! Plugin-owned model tool description and complete batch execution seam.
//!
//! Ported from `packages/core/tools/src/executor.ts`: a plugin owns argument
//! parsing, dispatch, scheduling, cancellation, and logging through the
//! [`ToolExecutor`] trait. The registry selection seam itself lives in
//! `u022a`; this module carries the shared executor vocabulary.

use std::fmt;
use std::sync::Arc;

use super::batch::{ToolBatchError, ToolBatchInput, ToolBatchResult};
use super::contracts::{BoxFuture, HarnessError, ToolDefinition, ToolSchema};

/// Canonical error code published when no usable executor is selected.
pub const TOOL_EXECUTOR_UNAVAILABLE: &str = "TOOL_EXECUTOR_UNAVAILABLE";

/// Executor-owned guidance section registered through the system-prompt
/// section API by host composition. The oracle registers these inside
/// `tools.setExecutor()` through the cordis effect system; Rust has no cordis
/// effect runtime inside the registry, so the sections travel with the
/// executor as data and the mounting host registers them, preserving the same
/// ownership and disposal lifetime.
#[derive(Clone)]
pub struct ToolPromptSection {
    pub name: String,
    pub order: f64,
    pub interpolate: Option<bool>,
    pub text: ToolPromptSectionText,
}

impl fmt::Debug for ToolPromptSection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToolPromptSection")
            .field("name", &self.name)
            .field("order", &self.order)
            .finish_non_exhaustive()
    }
}

/// Static guidance or text generated from the step's visible definitions.
#[derive(Clone)]
pub enum ToolPromptSectionText {
    Static(String),
    Dynamic(Arc<dyn Fn(&[Arc<ToolDefinition>]) -> String + Send + Sync>),
}

impl ToolPromptSectionText {
    /// Render the section text for the visible capability definitions.
    pub fn render(&self, tools: &[Arc<ToolDefinition>]) -> String {
        match self {
            Self::Static(text) => text.clone(),
            Self::Dynamic(provider) => provider(tools),
        }
    }
}

/// Model-call schemas produced by an executor (`ToolModelInput` in the
/// oracle: the `schemas` and optional `knownNames` of a tool provider result).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolModelInput {
    pub schemas: Vec<ToolSchema>,
    pub known_names: Option<Vec<String>>,
}

/// A plugin owns argument parsing, dispatch, scheduling, cancellation, and
/// logging of complete model tool batches.
///
/// Ported from the oracle `ToolExecutor` interface. `execute` must return one
/// outcome per input call in input order, including skipped calls on abort,
/// and must never settle while started work is still running; internal
/// failures surface as [`ToolBatchError::Execution`] after draining with the
/// committed partial settlement preserved.
pub trait ToolExecutor: Send + Sync {
    /// Guidance registered and disposed with this executor; empty means no
    /// executor-owned sections.
    fn sections(&self) -> &[ToolPromptSection] {
        &[]
    }

    /// Describe the model's callable tools: schemas and names used to
    /// validate tool ordering.
    fn describe(&self, tools: &[Arc<ToolDefinition>]) -> ToolModelInput;

    /// Execute a complete batch. An explicit `max_parallel_tool_calls` on the
    /// input takes precedence over executor configuration.
    fn execute<'a>(
        &'a self,
        input: ToolBatchInput,
    ) -> BoxFuture<'a, Result<ToolBatchResult, ToolBatchError>>;
}

/// The selected provider is missing or unloaded; another provider must not
/// take its calls (`ToolExecutorUnavailableError` in the oracle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolExecutorUnavailableError;

impl ToolExecutorUnavailableError {
    pub fn error_name(&self) -> &'static str {
        "ToolExecutorUnavailableError"
    }

    pub fn code(&self) -> &'static str {
        TOOL_EXECUTOR_UNAVAILABLE
    }

    pub fn into_harness_error(self) -> HarnessError {
        HarnessError::named(self.error_name(), self.to_string(), self.code())
    }
}

impl fmt::Display for ToolExecutorUnavailableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "The selected tool executor is unavailable. Load an executor in this composition before running the agent.",
        )
    }
}

impl std::error::Error for ToolExecutorUnavailableError {}

impl From<ToolExecutorUnavailableError> for HarnessError {
    fn from(error: ToolExecutorUnavailableError) -> Self {
        error.into_harness_error()
    }
}
