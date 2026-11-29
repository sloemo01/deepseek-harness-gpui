use serde::{Deserialize, Serialize};

pub type SessionId = String;
pub type MessageId = String;
pub type MessageFeedbackVersion = String;

/// Fixed durable feedback category taxonomy, in presentation order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FeedbackCategory {
    TaskResult,
    InstructionFollowing,
    ProductInteraction,
    ServiceStability,
    ResourceCost,
    SecurityPrivacyPermission,
    Other,
}

impl FeedbackCategory {
    pub const ALL: [Self; 7] = [
        Self::TaskResult,
        Self::InstructionFollowing,
        Self::ProductInteraction,
        Self::ServiceStability,
        Self::ResourceCost,
        Self::SecurityPrivacyPermission,
        Self::Other,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::TaskResult => "task-result",
            Self::InstructionFollowing => "instruction-following",
            Self::ProductInteraction => "product-interaction",
            Self::ServiceStability => "service-stability",
            Self::ResourceCost => "resource-cost",
            Self::SecurityPrivacyPermission => "security-privacy-permission",
            Self::Other => "other",
        }
    }
}

/// One recorded human remark. Both members may be absent: the submission still
/// records that the human asked for the session to be reviewed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<FeedbackCategory>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MessageFeedbackRating {
    Positive,
    Negative,
}

/// Current feedback value and its opaque compare-and-set token.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageFeedbackItem {
    pub message_id: MessageId,
    pub rating: MessageFeedbackRating,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<FeedbackCategory>,
    pub version: MessageFeedbackVersion,
    pub created_at: u64,
    pub updated_at: u64,
}

/// Stable failure shape rendered by controls and routed by reconciliation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageFeedbackError {
    pub code: String,
    pub message: String,
    /// Authoritative item carried by `version-conflict` replies.
    pub current: Option<MessageFeedbackItem>,
}

pub type MessageFeedbackActionResult = Result<(), MessageFeedbackError>;

/// Human-readable text for one business failure code, verbatim from the
/// browser controller's developer-facing failure branch.
pub fn describe(code: &str) -> String {
    match code {
        "session-not-found" => "this session is no longer persisted",
        "target-not-found" => "this message is not a persisted assistant message",
        "version-conflict" => "feedback changed elsewhere",
        "note-blank" => "a note must contain a non-whitespace character",
        "note-too-large" => "the note is too long",
        other => other,
    }
    .to_owned()
}

/// The generated Remote's two failure planes. A carrier failure keeps the
/// transport-supplied message verbatim; a business failure is reduced to its
/// stable code plus the browser controller's human description. The planes
/// must stay distinct because only a business `version-conflict` carries an
/// authoritative item for reconciliation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedbackRemoteError {
    Carrier { code: String, message: String },
    Business(MessageFeedbackError),
}

impl FeedbackRemoteError {
    pub fn carrier(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Carrier {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn business(code: impl Into<String>) -> Self {
        let code = code.into();
        Self::Business(MessageFeedbackError {
            message: describe(&code),
            code,
            current: None,
        })
    }

    pub fn business_conflict(current: Option<MessageFeedbackItem>) -> Self {
        Self::Business(MessageFeedbackError::conflict(current))
    }

    /// Authoritative item carried only by a business version conflict. The
    /// nested item is optional because the conflict can report that feedback
    /// is now absent; non-conflict failures carry no reconciliation at all.
    pub fn conflict_current(&self) -> Option<Option<MessageFeedbackItem>> {
        match self {
            Self::Business(error) if error.code == "version-conflict" => {
                Some(error.current.clone())
            }
            _ => None,
        }
    }

    /// Settled action failure exposed to controls. The authoritative conflict
    /// item is deliberately stripped after reconciliation, matching the
    /// browser result object, which contains only `code` and `message`.
    pub fn into_action_error(self) -> MessageFeedbackError {
        match self {
            Self::Carrier { code, message } => MessageFeedbackError::new(code, message),
            Self::Business(error) => {
                let message = describe(&error.code);
                MessageFeedbackError::new(error.code, message)
            }
        }
    }

    /// Snapshot error text for the seeding read: carrier text verbatim,
    /// business text through the browser `describe` mapping.
    pub fn load_message(&self) -> String {
        match self {
            Self::Carrier { message, .. } => message.clone(),
            Self::Business(error) => describe(&error.code),
        }
    }
}

impl MessageFeedbackError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            current: None,
        }
    }

    pub fn conflict(current: Option<MessageFeedbackItem>) -> Self {
        Self {
            code: "version-conflict".to_owned(),
            message: describe_conflict(),
            current,
        }
    }
}

fn describe_conflict() -> String {
    "feedback changed elsewhere".to_owned()
}

/// Click arbitration for one rating button after the lazy seed settles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RatingChoice {
    /// No matching committed rating exists (or the seed failed), so the dialog
    /// collects category/details before anything is recorded.
    OpenDialog,
    /// The clicked rating is already committed; the click retracts it.
    Retract,
}

/// Exact MessageFeedbackActions decision: a failed seed or a mismatched/absent
/// committed rating opens the dialog; only a matching committed rating retracts.
pub fn decide_rating_choice(
    seed_ok: bool,
    committed: Option<MessageFeedbackRating>,
    requested: MessageFeedbackRating,
) -> RatingChoice {
    if !seed_ok || committed != Some(requested) {
        RatingChoice::OpenDialog
    } else {
        RatingChoice::Retract
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rating_click_opens_dialog_unless_the_committed_rating_matches() {
        assert_eq!(
            decide_rating_choice(true, None, MessageFeedbackRating::Positive),
            RatingChoice::OpenDialog
        );
        assert_eq!(
            decide_rating_choice(
                true,
                Some(MessageFeedbackRating::Negative),
                MessageFeedbackRating::Positive,
            ),
            RatingChoice::OpenDialog
        );
        assert_eq!(
            decide_rating_choice(
                false,
                Some(MessageFeedbackRating::Positive),
                MessageFeedbackRating::Positive,
            ),
            RatingChoice::OpenDialog
        );
        assert_eq!(
            decide_rating_choice(
                true,
                Some(MessageFeedbackRating::Positive),
                MessageFeedbackRating::Positive,
            ),
            RatingChoice::Retract
        );
    }

    #[test]
    fn item_wire_shape_uses_exact_message_feedback_camel_case_and_omits_absent_fields() {
        let item = MessageFeedbackItem {
            message_id: "m-1".to_owned(),
            rating: MessageFeedbackRating::Positive,
            note: None,
            category: Some(FeedbackCategory::SecurityPrivacyPermission),
            version: "v1".to_owned(),
            created_at: 10,
            updated_at: 20,
        };
        let json = dsh_prelude::serde_json::to_value(&item).expect("serialize item");
        assert_eq!(json["messageId"], "m-1");
        assert_eq!(json["createdAt"], 10);
        assert_eq!(json["updatedAt"], 20);
        assert_eq!(json["category"], "security-privacy-permission");
        assert!(json.get("message_id").is_none());
        assert!(json.get("note").is_none());
        let round_trip: MessageFeedbackItem =
            dsh_prelude::serde_json::from_value(json).expect("deserialize exact item");
        assert_eq!(round_trip, item);
    }
}
