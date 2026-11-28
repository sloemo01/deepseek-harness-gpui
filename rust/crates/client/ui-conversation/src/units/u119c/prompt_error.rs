//! Prompt/stop failure surface model (`Session.promptError` in the oracle).
//!
//! The session controller owns failure publication. This module owns only the
//! composer toast decision: writer contention has recovery copy, attachment
//! refusals route through product limit copy, and every other remote failure
//! keeps its diagnostic message plus wire code.

use super::input_bar::{ImageAttachmentLimits, attachment_error_text};
use crate::units::u117a::l10n;

/// Operation whose failure the Session retained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptOperation {
    Send,
    Stop,
}

/// Neutral shape of the wire failure facts consumed by the composer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptErrorSurface {
    pub operation: PromptOperation,
    pub code: String,
    pub message: String,
    /// `details.reason` for session/subagent attachment-invalid failures.
    pub attachment_reason: Option<String>,
}

impl PromptErrorSurface {
    pub fn send(
        code: impl Into<String>,
        message: impl Into<String>,
        attachment_reason: Option<String>,
    ) -> Self {
        Self {
            operation: PromptOperation::Send,
            code: code.into(),
            message: message.into(),
            attachment_reason,
        }
    }

    pub fn stop(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            operation: PromptOperation::Stop,
            code: code.into(),
            message: message.into(),
            attachment_reason: None,
        }
    }
}

/// Exact InputBar promptError toast text. Operation identity deliberately
/// does not alter copy in the oracle; it remains useful diagnostic ownership
/// for the caller.
pub fn prompt_error_text(
    language: &str,
    error: &PromptErrorSurface,
    limits: Option<ImageAttachmentLimits>,
) -> String {
    if error.code == "session/writer-held" {
        return l10n::t(language, "error.sessionInUse", &[]);
    }
    if matches!(
        error.code.as_str(),
        "session/attachment-invalid" | "subagent/attachment-invalid"
    ) {
        return attachment_error_text(
            language,
            error.attachment_reason.as_deref().unwrap_or(""),
            limits,
        );
    }
    format!("{} ({})", error.message, error.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_held_uses_recovery_copy() {
        let error = PromptErrorSurface::send("session/writer-held", "held", None);
        assert_eq!(
            prompt_error_text("en", &error, None),
            "This session is already in use, possibly by another running DSH instance (such as dsh web or the desktop app). Quit other running DSH instances and try again."
        );
    }

    #[test]
    fn attachment_refusal_uses_product_reason_copy() {
        let error = PromptErrorSurface::send(
            "session/attachment-invalid",
            "bad attachment",
            Some("MODEL_DOES_NOT_SUPPORT_IMAGES".into()),
        );
        assert_eq!(
            prompt_error_text("en", &error, None),
            "The current model does not support images; switch to a model that does"
        );
    }

    #[test]
    fn ordinary_failures_keep_message_and_code() {
        let error = PromptErrorSurface::send("session/internal", "boom", None);
        assert_eq!(
            prompt_error_text("en", &error, None),
            "boom (session/internal)"
        );
        let stop = PromptErrorSurface::stop("session/not-running", "nothing running");
        assert_eq!(
            prompt_error_text("en", &stop, None),
            "nothing running (session/not-running)"
        );
    }
}
