//! Exact projection of the browser `ApprovalPanel` composer adapter.

use super::locales::ApprovalCopy;
use super::pending::{LocalizedReason, PendingApproval};

/// Resolve requester-owned localized copy through the client locale fallback
/// chain, exactly as `LocaleRuntime.resolveText`: the first key present along
/// the chain wins — an explicitly present empty translation included — and the
/// requester's English text is the terminal default rather than a chain entry.
///
/// `chain` is the active locale's ordered fallback chain as published by the
/// locale runtime (active first, English last); pass `&[locale]` for the
/// built-in two-language composition, which appends English implicitly.
pub fn resolve_localized_reason_with_chain(reason: &LocalizedReason, chain: &[&str]) -> String {
    chain
        .iter()
        .find_map(|locale| reason.localized.get(&locale.to_ascii_lowercase()))
        .cloned()
        .unwrap_or_else(|| reason.fallback.clone())
}

/// Resolve requester-owned localized copy through the built-in client language
/// chain. Built-in languages fall back directly to English, and an explicitly
/// present empty translation is preserved rather than treated as missing.
pub fn resolve_localized_reason(reason: &LocalizedReason, locale: &str) -> String {
    resolve_localized_reason_with_chain(reason, &[locale])
}

/// Fields `ApprovalPanel.tsx` passes to the shared card factory. The adapter
/// never supplies a subject, caller warning, custom allow label, or persistent
/// Always choice; those remain available only to other factory callers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalPanelProjection {
    pub request_key: String,
    pub title: String,
    pub call_id: Option<String>,
    pub can_answer: bool,
}

/// Project one pending waterfall request exactly as the browser composer does:
/// requester display/reason copy becomes the title, with localized escalation
/// copy only when both are absent.
pub fn approval_panel_projection(
    pending: &PendingApproval,
    locale: &str,
    copy: ApprovalCopy,
) -> ApprovalPanelProjection {
    let reason = pending
        .display_reason
        .as_ref()
        .map(|reason| resolve_localized_reason(reason, locale))
        .or_else(|| pending.reason.clone());
    ApprovalPanelProjection {
        request_key: pending.key.clone(),
        title: reason.unwrap_or_else(|| copy.escalation(&pending.tool_name)),
        call_id: pending.call_id.clone(),
        can_answer: pending.answerable(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::units::u124a::locales::{DE, EN, ZH};
    use crate::units::u124a::pending::ApprovalPresentationRequest;

    fn pending(request: ApprovalPresentationRequest) -> PendingApproval {
        let (pending, _) = PendingApproval::new("session", request);
        pending
    }

    #[test]
    fn localized_reason_uses_exact_language_then_english_and_keeps_empty_text() {
        let reason = LocalizedReason {
            fallback: "English".into(),
            localized: HashMap::from([("zh".into(), "中文".into()), ("de".into(), String::new())]),
        };
        assert_eq!(resolve_localized_reason(&reason, "zh"), "中文");
        assert_eq!(resolve_localized_reason(&reason, "DE"), "");
        assert_eq!(resolve_localized_reason(&reason, "fr"), "English");
    }

    #[test]
    fn chain_resolution_walks_intermediate_fallbacks_before_english() {
        let reason = LocalizedReason {
            fallback: "English".into(),
            localized: HashMap::from([("zh".into(), "中文".into()), ("de".into(), String::new())]),
        };
        // A pack-registered chain (active -> intermediate -> en) prefers the
        // first present key, including an empty translation, over English.
        assert_eq!(
            resolve_localized_reason_with_chain(&reason, &["fr", "zh", "en"]),
            "中文"
        );
        assert_eq!(
            resolve_localized_reason_with_chain(&reason, &["fr", "de", "en"]),
            ""
        );
        assert_eq!(
            resolve_localized_reason_with_chain(&reason, &["fr", "en"]),
            "English"
        );
    }

    #[test]
    fn panel_title_prefers_display_reason_then_reason_then_escalation() {
        let display = pending(ApprovalPresentationRequest {
            tool_name: "shell".into(),
            reason: Some("audit reason".into()),
            display_reason: Some(LocalizedReason {
                fallback: "Display".into(),
                localized: HashMap::from([("zh".into(), "展示".into())]),
            }),
            ..Default::default()
        });
        assert_eq!(approval_panel_projection(&display, "zh", ZH).title, "展示");
        assert_eq!(
            approval_panel_projection(&display, "en", EN).title,
            "Display"
        );

        let plain = pending(ApprovalPresentationRequest {
            tool_name: "shell".into(),
            reason: Some("audit reason".into()),
            ..Default::default()
        });
        assert_eq!(
            approval_panel_projection(&plain, "en", EN).title,
            "audit reason"
        );

        let fallback = pending(ApprovalPresentationRequest {
            tool_name: "shell".into(),
            ..Default::default()
        });
        assert_eq!(
            approval_panel_projection(&fallback, "de", DE).title,
            "Tool shell fordert privilegierte Ausführung an"
        );
    }

    #[test]
    fn panel_projection_keeps_identity_answer_state_and_correlated_call() {
        let item = pending(ApprovalPresentationRequest {
            tool_name: "shell".into(),
            call_id: Some("call-1".into()),
            ..Default::default()
        });
        let projection = approval_panel_projection(&item, "en", EN);
        assert_eq!(projection.request_key, item.key);
        assert_eq!(projection.call_id.as_deref(), Some("call-1"));
        assert!(projection.can_answer);
        item.answer(super::super::pending::ApprovalDecision::Rejected)
            .expect("first answer");
        assert!(!approval_panel_projection(&item, "en", EN).can_answer);
    }
}
