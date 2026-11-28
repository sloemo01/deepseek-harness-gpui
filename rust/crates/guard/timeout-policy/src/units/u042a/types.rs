//! Tool-result vocabulary needed by the timeout replacement.
//!
//! `ToolErrorInfo` and `ToolFailure` are the canonical `dsh-core-tools`
//! wire types re-exported, not copied. The success/failure envelope remains a
//! narrow serde projection because this policy only ever substitutes a failure
//! and otherwise passes the owning pipeline's result through opaquely.

use dsh_llm_llm::units::u085b::ContentBlock;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use dsh_core_tools::units::u022b::{ToolErrorInfo, ToolFailure};

/// Successful canonical tool execution. `additionalContexts` and `meta` remain
/// lossless JSON because their owning crates are outside this migration unit.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolExecutionSuccess {
    pub is_error: bool,
    pub value: Value,
    pub content: Vec<ContentBlock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_contexts: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concludes_turn: Option<bool>,
}

/// Failed canonical tool execution; failures never carry a successful value.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolExecutionFailure {
    pub is_error: bool,
    pub error: ToolFailure,
    pub content: Vec<ContentBlock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_contexts: Option<Vec<Value>>,
}

/// The discriminated, execution-local outcome of one tool call.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum ToolExecutionResult {
    Success(ToolExecutionSuccess),
    Failure(ToolExecutionFailure),
}

impl ToolExecutionResult {
    pub fn success(content: Vec<ContentBlock>, value: Value) -> Self {
        Self::Success(ToolExecutionSuccess {
            is_error: false,
            value,
            content,
            meta: None,
            additional_contexts: None,
            concludes_turn: None,
        })
    }

    pub fn failure(content: Vec<ContentBlock>, error: ToolFailure) -> Self {
        Self::Failure(ToolExecutionFailure {
            is_error: true,
            error,
            content,
            meta: None,
            additional_contexts: None,
        })
    }

    pub fn is_error(&self) -> bool {
        match self {
            Self::Success(_) => false,
            Self::Failure(_) => true,
        }
    }
}
