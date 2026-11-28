//! Prompt/stop failure surface model (`Session.promptError` in the oracle).
//!
//! The session controller owns failure publication. This module owns only the
//! composer toast decision: writer contention has recovery copy, attachment
//! refusals route through product limit copy, and every other remote failure
//! keeps its diagnostic message plus wire code.

use std::sync::Arc;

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

/// One keyed toast publication. The sequence is part of component identity:
/// identical text published again must restart the toast's hold/fade lifecycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptErrorToast {
    pub seq: u64,
    pub text: String,
}

/// Prompt-error announcement machine mirroring the oracle's object-identity
/// effect. A retained `Arc` is the Rust object identity: observing the same
/// publication again is a no-op, while a new `Arc` with byte-identical failure
/// fields announces again. Dropping and recreating this machine is a composer
/// remount, so the still-unresolved failure intentionally announces once more.
#[derive(Default)]
pub struct PromptErrorToastMachine {
    seen: Option<Arc<PromptErrorSurface>>,
    next_seq: u64,
}

impl PromptErrorToastMachine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Observe the session's current prompt-error object. `None` only clears
    /// future input; banners already published remain owned by the view until
    /// their ordinary dismissal, as in the React effect.
    pub fn observe(
        &mut self,
        error: Option<&Arc<PromptErrorSurface>>,
        language: &str,
        limits: Option<ImageAttachmentLimits>,
    ) -> Option<PromptErrorToast> {
        let error = error?;
        if self
            .seen
            .as_ref()
            .is_some_and(|seen| Arc::ptr_eq(seen, error))
        {
            return None;
        }
        self.seen = Some(error.clone());
        self.next_seq += 1;
        Some(PromptErrorToast {
            seq: self.next_seq,
            text: prompt_error_text(language, error, limits),
        })
    }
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

    #[test]
    fn toast_identity_repeats_only_new_error_objects_and_remounts_once() {
        let first = Arc::new(PromptErrorSurface::send("session/internal", "boom", None));
        let same_text = Arc::new(PromptErrorSurface::send("session/internal", "boom", None));
        let mut machine = PromptErrorToastMachine::new();
        let initial = machine.observe(Some(&first), "en", None).unwrap();
        assert_eq!(initial.seq, 1);
        assert!(machine.observe(Some(&first), "en", None).is_none());
        let repeated = machine.observe(Some(&same_text), "en", None).unwrap();
        assert_eq!(repeated.seq, 2);
        assert_eq!(repeated.text, initial.text);

        // A composer remount over an unresolved error announces it exactly once
        // in the new machine, even when the session retained the same object.
        let mut remounted = PromptErrorToastMachine::new();
        assert_eq!(remounted.observe(Some(&first), "en", None).unwrap().seq, 1);
        assert!(remounted.observe(Some(&first), "en", None).is_none());
        assert!(remounted.observe(None, "en", None).is_none());
    }
}
