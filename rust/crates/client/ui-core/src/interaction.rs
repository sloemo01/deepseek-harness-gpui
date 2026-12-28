//! Browser-safe interactive transcript control contracts.
//!
//! The state machines and wire projections in this module are mechanically
//! derived from the TypeScript oracle in `packages/client/ui-approval`,
//! `packages/client/ui-user-questions`, and `packages/api/gateway`. They carry
//! no DOM or transport dependency; the wasm adapter owns timers, events, and
//! RPC delivery.

use serde_json::{Map, Value, json};

use crate::markdown::{MarkdownBlock, MarkdownInline, parse_markdown};

/// Maximum simultaneous pending controls retained by a browser client. The
/// product normally exposes one composer takeover per Session; this bound only
/// prevents a hostile or broken event stream from growing memory without end.
pub const MAX_PENDING_INTERACTIONS: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct RemoteEventInvocation {
    pub event: String,
    pub event_id: String,
    pub agent_id: String,
    pub request: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RemoteEventDownlink {
    Ready { client_id: String },
    Emit { event: String, args: Vec<Value> },
    Waterfall(RemoteEventInvocation),
    Cancel { event_id: String },
}

fn object(value: &Value) -> Option<&Map<String, Value>> {
    value.as_object()
}

fn exact_keys(value: &Map<String, Value>, keys: &[&str]) -> bool {
    value.len() == keys.len() && keys.iter().all(|key| value.contains_key(*key))
}

fn non_empty_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Validate one frame of the gateway-internal `$events` stream exactly as the
/// TypeScript `parseRemoteEventFrame` does. Malformed frames are rejected, not
/// interpreted partially.
pub fn parse_remote_event_downlink(value: &Value) -> Result<RemoteEventDownlink, String> {
    let record = object(value).ok_or_else(|| "invalid remote event frame".to_owned())?;
    match record.get("type").and_then(Value::as_str) {
        Some("ready")
            if exact_keys(record, &["type", "clientId", "host"])
                && non_empty_string(record.get("clientId")).is_some()
                && object(record.get("host").unwrap_or(&Value::Null)).is_some_and(|host| {
                    exact_keys(host, &["home"])
                        && host.get("home").and_then(Value::as_str).is_some()
                }) =>
        {
            Ok(RemoteEventDownlink::Ready {
                client_id: non_empty_string(record.get("clientId")).expect("checked"),
            })
        }
        Some("cancel")
            if exact_keys(record, &["type", "eventId"])
                && non_empty_string(record.get("eventId")).is_some() =>
        {
            Ok(RemoteEventDownlink::Cancel {
                event_id: non_empty_string(record.get("eventId")).expect("checked"),
            })
        }
        Some("emit")
            if exact_keys(record, &["type", "event", "args"])
                && non_empty_string(record.get("event")).is_some()
                && record.get("args").is_some_and(Value::is_array) =>
        {
            Ok(RemoteEventDownlink::Emit {
                event: non_empty_string(record.get("event")).expect("checked"),
                args: record
                    .get("args")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            })
        }
        Some("waterfall")
            if exact_keys(record, &["type", "event", "eventId", "agentId", "request"])
                && non_empty_string(record.get("event")).is_some()
                && non_empty_string(record.get("eventId")).is_some()
                && non_empty_string(record.get("agentId")).is_some()
                && object(record.get("request").unwrap_or(&Value::Null)).is_some_and(
                    |request| !request.contains_key("agent") && !request.contains_key("signal"),
                ) =>
        {
            Ok(RemoteEventDownlink::Waterfall(RemoteEventInvocation {
                event: non_empty_string(record.get("event")).expect("checked"),
                event_id: non_empty_string(record.get("eventId")).expect("checked"),
                agent_id: non_empty_string(record.get("agentId")).expect("checked"),
                request: record.get("request").cloned().unwrap_or(Value::Null),
            }))
        }
        _ => Err("invalid remote event frame".to_owned()),
    }
}

/// Build the unary `$events/result` args object. `value` is absent exactly
/// when a listener returned `undefined`; interaction answers always carry one.
pub fn remote_event_result_args(client_id: &str, event_id: &str, value: Value) -> Value {
    json!({
        "clientId": client_id,
        "eventId": event_id,
        "outcome": {"kind":"result","value":value},
    })
}

/// Build a wire-preserved listener rejection used by question cancellation
/// and local foreground timeout.
pub fn remote_event_rejection_args(
    client_id: &str,
    event_id: &str,
    code: &str,
    message: &str,
) -> Value {
    json!({
        "clientId": client_id,
        "eventId": event_id,
        "outcome": {"kind":"rejected","error":{"name":"UserQuestionError","message":message,"code":code}},
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalDecision {
    AllowedOnce,
    /// Only for a request that offers it.
    AllowedSession,
    Rejected,
}

impl ApprovalDecision {
    pub fn wire_value(self) -> &'static str {
        match self {
            Self::AllowedOnce => "allowed-once",
            Self::AllowedSession => "allowed-session",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ApprovalRequest {
    pub tool_name: String,
    pub call_id: Option<String>,
    pub reason: Option<String>,
    pub display_reason: Option<Value>,
    /// The person can also allow the session's further calls of this kind.
    pub offers_session: bool,
    pub subagent: Option<AskingSubagent>,
}

/// The subagent that asks, for the chat that started it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskingSubagent {
    pub parent: String,
    pub title: String,
    pub command: Option<String>,
}

pub fn parse_approval_request(request: &Value) -> Option<ApprovalRequest> {
    let tool_name = request.get("toolName").and_then(Value::as_str)?.to_owned();
    (!tool_name.is_empty()).then(|| ApprovalRequest {
        tool_name,
        call_id: request
            .get("callId")
            .and_then(Value::as_str)
            .map(str::to_owned),
        reason: request
            .get("reason")
            .and_then(Value::as_str)
            .map(str::to_owned),
        display_reason: request
            .get("displayReason")
            .filter(|value| value.is_object())
            .cloned(),
        offers_session: request.get("offersSession") == Some(&Value::Bool(true)),
        subagent: request.get("subagent").and_then(|subagent| {
            let text = |field: &str| Some(subagent.get(field)?.as_str()?.to_owned());
            Some(AskingSubagent {
                parent: text("parent")?,
                title: text("title")?,
                command: text("command"),
            })
        }),
    })
}

/// Resolve `{en, [locale]}` requester copy through the same active-locale then
/// English rule as `ctx.locale.resolveText`.
pub fn localized_text(value: &Value, locale: &str) -> Option<String> {
    let object = object(value)?;
    object
        .get(locale)
        .and_then(Value::as_str)
        .or_else(|| object.get("en").and_then(Value::as_str))
        .map(str::to_owned)
}

/// Toolkit-neutral facts of the browser approval keydown filter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApprovalKeyboardEvent {
    pub key: String,
    pub default_prevented: bool,
    pub focus_within: bool,
    pub target_editable: bool,
    pub target_activation: bool,
    pub control: bool,
    pub meta: bool,
    pub alt: bool,
    pub shift: bool,
    pub repeat: bool,
    pub composing: bool,
    pub composition_ended: bool,
    pub native_composing: bool,
    pub key_code: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalKeyboardEffect {
    Ignore,
    Consume,
    Answer(ApprovalDecision),
}

/// Exact `ApprovalCard.tsx` keyboard ordering. Enter answers allow and Escape
/// answers reject only for an unmodified non-repeated non-composing key inside
/// the card that did not originate in editable or activation content.
pub fn approval_keyboard_effect(event: &ApprovalKeyboardEvent) -> ApprovalKeyboardEffect {
    if event.default_prevented || !event.focus_within || event.target_editable {
        return ApprovalKeyboardEffect::Ignore;
    }
    let enter = event.key == "Enter";
    let escape = event.key == "Escape";
    if !enter && !escape {
        return ApprovalKeyboardEffect::Ignore;
    }
    if enter && event.target_activation {
        return ApprovalKeyboardEffect::Ignore;
    }
    if event.control || event.meta || event.alt || event.shift {
        return ApprovalKeyboardEffect::Ignore;
    }
    if event.repeat
        || event.composing
        || event.composition_ended
        || event.native_composing
        || event.key_code == 229
    {
        return ApprovalKeyboardEffect::Consume;
    }
    ApprovalKeyboardEffect::Answer(if enter {
        ApprovalDecision::AllowedOnce
    } else {
        ApprovalDecision::Rejected
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuestionOption {
    pub label: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuestionItem {
    pub id: String,
    pub question: String,
    pub detail: Option<String>,
    pub header: Option<String>,
    pub options: Vec<QuestionOption>,
    pub multi_select: bool,
    pub intent: Option<Value>,
}

pub fn parse_question_items(value: &Value) -> Option<Vec<QuestionItem>> {
    let items = value.as_array()?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let record = object(item)?;
        let id = record.get("id").and_then(Value::as_str)?.to_owned();
        let question = record.get("question").and_then(Value::as_str)?.to_owned();
        if id.is_empty() || question.is_empty() {
            return None;
        }
        let options = record
            .get("options")
            .and_then(Value::as_array)
            .map(|options| {
                options
                    .iter()
                    .filter_map(|option| {
                        let record = object(option)?;
                        Some(QuestionOption {
                            label: record.get("label").and_then(Value::as_str)?.to_owned(),
                            description: record
                                .get("description")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        out.push(QuestionItem {
            id,
            question,
            detail: record
                .get("detail")
                .and_then(Value::as_str)
                .map(str::to_owned),
            header: record
                .get("header")
                .and_then(Value::as_str)
                .map(str::to_owned),
            options,
            multi_select: record
                .get("multiSelect")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            intent: record
                .get("intent")
                .filter(|value| value.is_object())
                .cloned(),
        });
    }
    Some(out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanReview {
    pub id: String,
    pub question: String,
    pub plan: String,
    pub call_id: Option<String>,
    pub approve: QuestionOption,
    pub decline: Option<QuestionOption>,
}

/// Exact `planReviewOf` narrowing: one single-select question, plan detail,
/// the named approve option, and at most one alternative.
pub fn plan_review_of(questions: &[QuestionItem]) -> Option<PlanReview> {
    if questions.len() != 1 {
        return None;
    }
    let question = questions.first()?;
    let intent = object(question.intent.as_ref()?)?;
    if intent.get("kind").and_then(Value::as_str) != Some("plan-review")
        || question.detail.is_none()
        || question.multi_select
    {
        return None;
    }
    if question.options.len() > 2 {
        return None;
    }
    let approve_label = intent.get("approve").and_then(Value::as_str)?;
    let approve = question
        .options
        .iter()
        .find(|option| option.label == approve_label)?
        .clone();
    let decline = question
        .options
        .iter()
        .find(|option| option.label != approve_label)
        .cloned();
    Some(PlanReview {
        id: question.id.clone(),
        question: question.question.clone(),
        plan: question.detail.clone().expect("checked"),
        call_id: intent
            .get("callId")
            .and_then(Value::as_str)
            .map(str::to_owned),
        approve,
        decline,
    })
}

/// The approval intent carried by user-questions. Unlike plan review the oracle
/// leaves unrecognized or unhandled intents in the generic flow; this narrow
/// projection is used only to expose actions the provider actually offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RememberChoice {
    pub approve: String,
    pub reject: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuestionApprovalIntent {
    pub remember: Option<RememberChoice>,
    pub approve: String,
    pub reject: String,
    pub always: Option<String>,
    pub subject_name: Option<String>,
    pub subject_icon: Option<String>,
    pub display: Option<Value>,
}

pub fn question_approval_intent(question: &QuestionItem) -> Option<QuestionApprovalIntent> {
    let intent = object(question.intent.as_ref()?)?;
    if intent.get("kind").and_then(Value::as_str) != Some("approval") {
        return None;
    }
    let subject = object(intent.get("subject").unwrap_or(&Value::Null));
    let approve = intent.get("approve")?.as_str()?;
    let reject = intent.get("reject")?.as_str()?;
    // Never turn a partial, duplicated or unoffered action into a persistent choice.
    let remember = intent.get("remember").and_then(|pair| {
        let yes = pair.get("approve")?.as_str()?;
        let no = pair.get("reject")?.as_str()?;
        let labels = [approve, reject, yes, no];
        if question.multi_select || question.options.len() != labels.len()
            || labels.iter().enumerate().any(|(index, label)| {
                label.is_empty() || labels[..index].contains(label)
                    || !question.options.iter().any(|option| option.label == *label)
            })
        {
            return None;
        }
        Some(RememberChoice { approve: yes.to_owned(), reject: no.to_owned() })
    });
    Some(QuestionApprovalIntent {
        remember,
        approve: approve.to_owned(),
        reject: reject.to_owned(),
        always: intent
            .get("always")
            .and_then(Value::as_str)
            .map(str::to_owned),
        subject_name: subject
            .and_then(|subject| subject.get("name").and_then(Value::as_str))
            .map(str::to_owned),
        subject_icon: subject
            .and_then(|subject| subject.get("icon").and_then(Value::as_str))
            .map(str::to_owned),
        display: intent
            .get("display")
            .filter(|value| value.is_object())
            .cloned(),
    })
}

/// Split the conventional recommendation suffix exactly as the composer oracle.
pub fn parse_recommended_label(label: &str) -> (String, bool) {
    let trimmed = label.trim_end();
    for suffix in [
        "(recommended)",
        "(Recommended)",
        "（recommended）",
        "（Recommended）",
        "(推荐)",
        "（推荐）",
    ] {
        if let Some(prefix) = trimmed.strip_suffix(suffix) {
            return (prefix.trim_end().to_owned(), true);
        }
    }
    (label.to_owned(), false)
}

pub fn recommended_options(question: &QuestionItem) -> Vec<String> {
    let labels = question
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect::<Vec<_>>();
    let candidates: &[&str] = if question.multi_select {
        &labels
    } else {
        &labels[..labels.len().min(1)]
    };
    candidates
        .iter()
        .filter(|label| parse_recommended_label(label).1)
        .map(|label| (*label).to_owned())
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuestionDraftAnswer {
    pub selected: Vec<String>,
    pub custom: String,
    pub skipped: bool,
}

impl QuestionDraftAnswer {
    pub fn answered(&self) -> bool {
        !self.selected.is_empty() || !self.custom.trim().is_empty()
    }

    pub fn completed(&self) -> bool {
        self.answered() || self.skipped
    }
}

pub fn initial_question_drafts(questions: &[QuestionItem]) -> Vec<QuestionDraftAnswer> {
    questions
        .iter()
        .map(|question| QuestionDraftAnswer {
            selected: recommended_options(question),
            custom: String::new(),
            skipped: false,
        })
        .collect()
}

/// Apply the exact selection transition. Single-select moves to the next
/// question; multi-select remains on the current one.
pub fn choose_option(question: &QuestionItem, draft: &mut QuestionDraftAnswer, label: &str) {
    if question.multi_select {
        if let Some(index) = draft.selected.iter().position(|item| item == label) {
            draft.selected.remove(index);
        } else {
            draft.selected.push(label.to_owned());
        }
    } else {
        draft.selected.clear();
        draft.selected.push(label.to_owned());
        draft.custom.clear();
    }
    draft.skipped = false;
}

pub fn edit_custom(question: &QuestionItem, draft: &mut QuestionDraftAnswer, value: String) {
    if !question.multi_select {
        draft.selected.clear();
    }
    draft.custom = value;
    draft.skipped = false;
}

pub fn skip_draft(draft: &mut QuestionDraftAnswer) {
    draft.selected.clear();
    draft.custom.clear();
    draft.skipped = true;
}

/// Build the complete structured batch after the oracle's completion gate.
pub fn question_answer_value(
    questions: &[QuestionItem],
    drafts: &[QuestionDraftAnswer],
) -> Result<Value, usize> {
    if let Some((missing, _)) = drafts
        .iter()
        .enumerate()
        .find(|(_, draft)| !draft.completed())
    {
        return Err(missing);
    }
    Ok(json!({
        "answers": questions.iter().zip(drafts.iter()).map(|(question, draft)| {
            if draft.skipped {
                json!({"id":question.id,"selected":[]})
            } else {
                let custom = draft.custom.trim();
                let mut answer = Map::new();
                answer.insert("id".to_owned(), json!(question.id));
                answer.insert(
                    "selected".to_owned(),
                    json!(if custom.is_empty() || question.multi_select { draft.selected.clone() } else { Vec::<String>::new() }),
                );
                if !custom.is_empty() {
                    answer.insert("custom".to_owned(), json!(custom));
                }
                Value::Object(answer)
            }
        }).collect::<Vec<_>>()
    }))
}

/// Enter in the custom answer field continues the flow; Shift+Enter and IME
/// composition never do. keyCode 229 is the legacy IME composition sentinel.
pub fn question_custom_enter_continues(
    key: &str,
    shift: bool,
    native_composing: bool,
    key_code: u32,
) -> bool {
    key == "Enter" && !shift && !native_composing && key_code != 229
}

fn block_plain_text(block: &MarkdownBlock) -> String {
    match block {
        MarkdownBlock::Paragraph(children) | MarkdownBlock::Heading { children, .. } => {
            MarkdownInline::plain_text(children)
        }
        MarkdownBlock::BlockQuote(children)
        | MarkdownBlock::FootnoteDefinition { children, .. } => children
            .iter()
            .map(block_plain_text)
            .collect::<Vec<_>>()
            .join("\n"),
        MarkdownBlock::CodeBlock { code, .. } => code.clone(),
        MarkdownBlock::List { items, .. } => items
            .iter()
            .map(|item| {
                item.iter()
                    .map(block_plain_text)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect::<Vec<_>>()
            .join("\n"),
        MarkdownBlock::Table { header, rows, .. } => header
            .iter()
            .chain(rows.iter().flatten())
            .map(|cells| MarkdownInline::plain_text(cells))
            .collect::<Vec<_>>()
            .join(" "),
        MarkdownBlock::ThematicBreak => String::new(),
    }
}

fn first_markdown_paragraph(block: &MarkdownBlock) -> Option<String> {
    match block {
        MarkdownBlock::Paragraph(children) => {
            let text = MarkdownInline::plain_text(children);
            let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
            (!compact.is_empty()).then_some(compact)
        }
        MarkdownBlock::BlockQuote(children)
        | MarkdownBlock::FootnoteDefinition { children, .. } => {
            children.iter().find_map(first_markdown_paragraph)
        }
        MarkdownBlock::List { items, .. } => items.iter().flatten().find_map(first_markdown_paragraph),
        _ => None,
    }
}

/// Plain text extraction used for plan-review summary.
pub fn markdown_plain_text(markdown: &str, mode: &str) -> String {
    let blocks = parse_markdown(markdown);
    let plain = blocks
        .iter()
        .map(block_plain_text)
        .collect::<Vec<_>>()
        .join("\n");
    let first_line = || {
        plain
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    match mode {
        "first-line" => first_line(),
        "first-paragraph" => blocks
            .iter()
            .find_map(first_markdown_paragraph)
            .unwrap_or_else(first_line),
        _ => plain,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionCountdownAction {
    None,
    Timeout,
}

/// Pure countdown transition copied from `PendingQuestion.#tick`.
pub fn question_countdown_action(
    deadline_ms: Option<i64>,
    held: bool,
    engaged: bool,
    focused: bool,
    now_ms: i64,
) -> QuestionCountdownAction {
    match deadline_ms {
        Some(deadline) if !held && !engaged && !focused && now_ms >= deadline => {
            QuestionCountdownAction::Timeout
        }
        _ => QuestionCountdownAction::None,
    }
}

pub const ASK_CANCELLED_MESSAGE: &str = "the user cancelled ask_user_question";
pub const ASK_TIMED_OUT_MESSAGE: &str = "ask_user_question timed out before the user answered";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuestionReplyPairs {
    pub questions: Vec<QuestionItem>,
    pub answers: Vec<(String, Vec<String>, Option<String>)>,
}

/// Parse the model-facing JSON payload of a question reply exactly as
/// `replyPairsOf`: unreadable payloads produce empty structured lists and the
/// caller falls back to raw text.
pub fn question_reply_pairs(text: &str) -> QuestionReplyPairs {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return QuestionReplyPairs::default();
    };
    let Some(questions_value) = value.get("questions").and_then(Value::as_array) else {
        return QuestionReplyPairs::default();
    };
    let mut questions = Vec::new();
    for question in questions_value {
        let Some(record) = question.as_object() else {
            continue;
        };
        let (Some(id), Some(text)) = (
            record.get("id").and_then(Value::as_str),
            record.get("question").and_then(Value::as_str),
        ) else {
            continue;
        };
        questions.push(QuestionItem {
            id: id.to_owned(),
            question: text.to_owned(),
            header: record
                .get("header")
                .and_then(Value::as_str)
                .map(str::to_owned),
            ..Default::default()
        });
    }
    let answers = value
        .get("answers")
        .and_then(Value::as_array)
        .map(|answers| {
            answers
                .iter()
                .filter_map(|answer| {
                    let record = answer.as_object()?;
                    let id = record.get("id").and_then(Value::as_str)?.to_owned();
                    let selected = record
                        .get("selected")
                        .and_then(Value::as_array)?
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect::<Vec<_>>();
                    let custom = record
                        .get("custom")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    Some((id, selected, custom))
                })
                .collect()
        })
        .unwrap_or_default();
    QuestionReplyPairs { questions, answers }
}

/// Display values of one answer: selected labels followed by a nonblank custom answer.
pub fn question_reply_values(pairs: &QuestionReplyPairs, id: &str) -> Vec<String> {
    let Some((_, selected, custom)) = pairs
        .answers
        .iter()
        .find(|(answer_id, _, _)| answer_id == id)
    else {
        return Vec::new();
    };
    let mut values = selected.clone();
    if let Some(custom) = custom
        .as_ref()
        .map(|custom| custom.trim())
        .filter(|custom| !custom.is_empty())
    {
        values.push(custom.to_owned());
    }
    values
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UserQuestionState {
    #[default]
    Open,
    Continued,
}

impl UserQuestionState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Continued => "continued",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PendingUserQuestion {
    pub call_id: String,
    pub questions: Vec<QuestionItem>,
    pub state: UserQuestionState,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettledUserQuestion {
    pub call_id: String,
    pub answers: Vec<(String, Vec<String>, Option<String>)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserQuestionProjectionView {
    pub active: Vec<PendingUserQuestion>,
    pub settled: Vec<SettledUserQuestion>,
}

/// Pure projection fold state. `timed` is the schema generation recorded by
/// the latest request header; calls made under the legacy blocking schema are
/// intentionally invisible to this view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserQuestionFold {
    pub timed: bool,
    pub questions: UserQuestionProjectionView,
}

pub const ASK_USER_QUESTION_TOOL: &str = "ask_user_question";
pub const TIMED_WAIT_PARAMETER: &str = "timeout";
pub const TOOL_OUTCOME_UNKNOWN: &str = "TOOL_OUTCOME_UNKNOWN";

/// Whether one logged tool schema is the timed ask_user_question schema.
pub fn is_timed_ask_user_question_schema(tool: &Value) -> bool {
    tool.get("name").and_then(Value::as_str) == Some(ASK_USER_QUESTION_TOOL)
        && tool
            .get("parameters")
            .and_then(|parameters| parameters.get("properties"))
            .and_then(Value::as_object)
            .is_some_and(|properties| properties.contains_key(TIMED_WAIT_PARAMETER))
}

fn parse_tool_question_items(value: &Value) -> Option<Vec<QuestionItem>> {
    let items = value.as_array()?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let record = object(item)?;
        let id = record.get("id").and_then(Value::as_str)?.to_owned();
        let question = record.get("question").and_then(Value::as_str)?.to_owned();
        if id.is_empty() || question.is_empty() {
            return None;
        }
        let options = record
            .get("options")
            .and_then(Value::as_array)
            .map(|options| {
                options
                    .iter()
                    .filter_map(|option| {
                        let record = object(option)?;
                        Some(QuestionOption {
                            label: record.get("label").and_then(Value::as_str)?.to_owned(),
                            description: record
                                .get("description")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        out.push(QuestionItem {
            id,
            question,
            detail: None,
            header: record
                .get("header")
                .and_then(Value::as_str)
                .map(str::to_owned),
            options,
            multi_select: record
                .get("multi_select")
                .or_else(|| record.get("multiSelect"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
            intent: None,
        });
    }
    (!out.is_empty()).then_some(out)
}

/// Read the question batch out of logged `ask_user_question` arguments.
/// Malformed model arguments never reached the tool and produce no card.
pub fn user_questions_of_arguments(arguments_text: &str) -> Option<Vec<QuestionItem>> {
    let parsed = serde_json::from_str::<Value>(arguments_text).ok()?;
    parse_tool_question_items(parsed.get("questions").unwrap_or(&Value::Null))
}

fn first_text(content: &Value) -> Option<&str> {
    content.as_array()?.iter().find_map(|block| {
        (block.get("type").and_then(Value::as_str) == Some("text"))
            .then(|| block.get("text").and_then(Value::as_str))
            .flatten()
    })
}

fn parsed_text_json(content: &Value) -> Option<Value> {
    serde_json::from_str::<Value>(first_text(content)?).ok()
}

fn is_pending_question_result(content: &Value) -> bool {
    parsed_text_json(content).and_then(|value| value.get("pending").and_then(Value::as_bool))
        == Some(true)
}

fn answer_batch_of_content(content: &Value) -> Option<Vec<(String, Vec<String>, Option<String>)>> {
    let parsed = parsed_text_json(content)?;
    let answers = parsed.get("answers")?.as_array()?;
    let mut out = Vec::with_capacity(answers.len());
    for answer in answers {
        let record = object(answer)?;
        let id = record.get("id").and_then(Value::as_str)?.to_owned();
        let selected = record
            .get("selected")?
            .as_array()?
            .iter()
            .map(Value::as_str)
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .map(str::to_owned)
            .collect();
        let custom = record
            .get("custom")
            .and_then(Value::as_str)
            .map(str::to_owned);
        out.push((id, selected, custom));
    }
    Some(out)
}

fn settle_user_question(
    view: &UserQuestionProjectionView,
    call_id: &str,
    answers: Vec<(String, Vec<String>, Option<String>)>,
) -> UserQuestionProjectionView {
    if !view.active.iter().any(|row| row.call_id == call_id) {
        return view.clone();
    }
    UserQuestionProjectionView {
        active: view
            .active
            .iter()
            .filter(|row| row.call_id != call_id)
            .cloned()
            .collect(),
        settled: view
            .settled
            .iter()
            .cloned()
            .chain(std::iter::once(SettledUserQuestion {
                call_id: call_id.to_owned(),
                answers,
            }))
            .collect(),
    }
}

fn result_call_id(data: &Value) -> Option<&str> {
    let message = data.get("message").unwrap_or(data);
    message
        .get("toolCallId")
        .and_then(Value::as_str)
        .or_else(|| {
            message
                .get("source")
                .and_then(|source| source.get("callId"))
                .and_then(Value::as_str)
        })
        .or_else(|| data.get("callId").and_then(Value::as_str))
}

/// Apply one Session event exactly as the Host `userQuestions` projection.
/// Answer batches settle, failures drop, pending results and crash-repair
/// unknown outcomes move a call to `continued`, and a late user reply settles
/// only when admitted into the durable log.
pub fn apply_user_question_event(
    fold: &UserQuestionFold,
    event_type: &str,
    data: &Value,
) -> UserQuestionFold {
    let view = &fold.questions;
    match event_type {
        "request/header" => {
            let timed = data
                .get("header")
                .and_then(|header| header.get("tools"))
                .and_then(Value::as_array)
                .is_some_and(|tools| tools.iter().any(is_timed_ask_user_question_schema));
            if timed == fold.timed {
                fold.clone()
            } else {
                UserQuestionFold {
                    timed,
                    questions: view.clone(),
                }
            }
        }
        "tool/call" => {
            if !fold.timed
                || data.get("name").and_then(Value::as_str) != Some(ASK_USER_QUESTION_TOOL)
            {
                return fold.clone();
            }
            let Some(call_id) = data.get("callId").and_then(Value::as_str) else {
                return fold.clone();
            };
            let Some(questions) = data
                .get("arguments")
                .and_then(Value::as_str)
                .and_then(user_questions_of_arguments)
            else {
                return fold.clone();
            };
            let mut active = view
                .active
                .iter()
                .filter(|row| row.call_id != call_id)
                .cloned()
                .collect::<Vec<_>>();
            active.push(PendingUserQuestion {
                call_id: call_id.to_owned(),
                questions,
                state: UserQuestionState::Open,
            });
            UserQuestionFold {
                timed: fold.timed,
                questions: UserQuestionProjectionView {
                    active,
                    settled: view.settled.clone(),
                },
            }
        }
        "tool/result" => {
            let Some(call_id) = result_call_id(data) else {
                return fold.clone();
            };
            if !view.active.iter().any(|row| row.call_id == call_id) {
                return fold.clone();
            }
            let message = data.get("message").unwrap_or(data);
            let content = message.get("content").unwrap_or(&Value::Null);
            let error_code = data
                .get("error")
                .and_then(|error| error.get("code"))
                .and_then(Value::as_str);
            if is_pending_question_result(content) || error_code == Some(TOOL_OUTCOME_UNKNOWN) {
                return UserQuestionFold {
                    timed: fold.timed,
                    questions: UserQuestionProjectionView {
                        active: view
                            .active
                            .iter()
                            .map(|row| {
                                if row.call_id == call_id {
                                    PendingUserQuestion {
                                        state: UserQuestionState::Continued,
                                        ..row.clone()
                                    }
                                } else {
                                    row.clone()
                                }
                            })
                            .collect(),
                        settled: view.settled.clone(),
                    },
                };
            }
            let answers = if data.get("error").is_none()
                && message.get("isError").and_then(Value::as_bool) != Some(true)
            {
                answer_batch_of_content(content)
            } else {
                None
            };
            let questions = match answers {
                Some(answers) => settle_user_question(view, call_id, answers),
                None => UserQuestionProjectionView {
                    active: view
                        .active
                        .iter()
                        .filter(|row| row.call_id != call_id)
                        .cloned()
                        .collect(),
                    settled: view.settled.clone(),
                },
            };
            UserQuestionFold {
                timed: fold.timed,
                questions,
            }
        }
        "tool/ptc-dispatch" => {
            if data.get("name").and_then(Value::as_str) != Some(ASK_USER_QUESTION_TOOL)
                || data.get("isError").and_then(Value::as_bool) == Some(true)
                || !is_pending_question_result(data.get("content").unwrap_or(&Value::Null))
            {
                return fold.clone();
            }
            let Some(call_id) = data.get("subCallId").and_then(Value::as_str) else {
                return fold.clone();
            };
            let arguments = data.get("arguments").cloned().unwrap_or(Value::Null);
            let arguments_text = if arguments.is_string() {
                arguments.as_str().unwrap_or_default().to_owned()
            } else {
                arguments.to_string()
            };
            let Some(questions) = user_questions_of_arguments(&arguments_text) else {
                return fold.clone();
            };
            let mut active = view
                .active
                .iter()
                .filter(|row| row.call_id != call_id)
                .cloned()
                .collect::<Vec<_>>();
            active.push(PendingUserQuestion {
                call_id: call_id.to_owned(),
                questions,
                state: UserQuestionState::Continued,
            });
            UserQuestionFold {
                timed: fold.timed,
                questions: UserQuestionProjectionView {
                    active,
                    settled: view.settled.clone(),
                },
            }
        }
        "user/message" => {
            let Some(source) = data.get("source") else {
                return fold.clone();
            };
            if source.get("kind").and_then(Value::as_str) != Some("user-question-reply") {
                return fold.clone();
            }
            let Some(call_id) = source.get("callId").and_then(Value::as_str) else {
                return fold.clone();
            };
            let answers = answer_batch_of_content(data.get("content").unwrap_or(&Value::Null))
                .unwrap_or_default();
            let questions = settle_user_question(view, call_id, answers);
            if questions == *view {
                fold.clone()
            } else {
                UserQuestionFold {
                    timed: fold.timed,
                    questions,
                }
            }
        }
        _ => fold.clone(),
    }
}

/// Fold durable Session wire events into answerable and settled timed questions.
pub fn fold_user_question_events(events: &[(String, Value)]) -> UserQuestionProjectionView {
    events
        .iter()
        .fold(UserQuestionFold::default(), |fold, (kind, data)| {
            apply_user_question_event(&fold, kind, data)
        })
        .questions
}

/// Parse the wire view published by the Host `userQuestions` projection.
/// Invalid or incomplete entries are dropped rather than partially trusted.
pub fn parse_user_questions_view(value: &Value) -> Option<UserQuestionProjectionView> {
    let record = object(value)?;
    let mut active = Vec::new();
    for row in record.get("active")?.as_array()? {
        let row_record = object(row)?;
        let call_id = row_record.get("callId").and_then(Value::as_str)?.to_owned();
        if call_id.is_empty()
            || active
                .iter()
                .any(|existing: &PendingUserQuestion| existing.call_id == call_id)
        {
            continue;
        }
        let questions = parse_question_items(row_record.get("questions").unwrap_or(&Value::Null))?;
        if questions.is_empty() {
            continue;
        }
        let state = match row_record.get("state").and_then(Value::as_str) {
            Some("continued") => UserQuestionState::Continued,
            Some("open") => UserQuestionState::Open,
            _ => continue,
        };
        active.push(PendingUserQuestion {
            call_id,
            questions,
            state,
        });
    }
    let mut settled = Vec::new();
    if let Some(rows) = record.get("settled").and_then(Value::as_array) {
        for row in rows {
            let Some(row_record) = object(row) else {
                continue;
            };
            let Some(call_id) = row_record.get("callId").and_then(Value::as_str) else {
                continue;
            };
            let answers = row_record
                .get("answers")
                .and_then(Value::as_array)
                .map(|answers| {
                    answers
                        .iter()
                        .filter_map(|answer| {
                            let record = object(answer)?;
                            let id = record.get("id").and_then(Value::as_str)?.to_owned();
                            let selected = record
                                .get("selected")
                                .and_then(Value::as_array)?
                                .iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect();
                            let custom = record
                                .get("custom")
                                .and_then(Value::as_str)
                                .map(str::to_owned);
                            Some((id, selected, custom))
                        })
                        .collect()
                })
                .unwrap_or_default();
            settled.push(SettledUserQuestion {
                call_id: call_id.to_owned(),
                answers,
            });
        }
    }
    Some(UserQuestionProjectionView { active, settled })
}

/// Fold wire events on top of a projection snapshot baseline. Reapplying
/// events already represented by the baseline is idempotent for this fold.
pub fn fold_user_question_events_with_baseline(
    baseline: &UserQuestionProjectionView,
    events: &[(String, Value)],
) -> UserQuestionProjectionView {
    let initial = UserQuestionFold {
        timed: !baseline.active.is_empty() || !baseline.settled.is_empty(),
        questions: baseline.clone(),
    };
    events
        .iter()
        .fold(initial, |fold, (kind, data)| {
            apply_user_question_event(&fold, kind, data)
        })
        .questions
}

/// Pure `PendingQuestion.attachWaterfall` countdown transition. The first
/// remaining-duration frame becomes a Client-clock deadline; a pristine focus
/// freeze preserves that duration instead of starting the clock.
pub fn question_attach_deadline(
    deadline_ms: i64,
    focused: bool,
    now_ms: i64,
) -> (Option<i64>, Option<i64>) {
    if focused {
        (None, Some((deadline_ms - now_ms).max(0)))
    } else {
        (Some(deadline_ms), None)
    }
}

/// Pure focus transition: a pristine countdown freezes and retains its remaining duration.
pub fn question_hold_focus_countdown(
    deadline_ms: Option<i64>,
    now_ms: i64,
) -> (Option<i64>, Option<i64>) {
    (None, deadline_ms.map(|deadline| (deadline - now_ms).max(0)))
}

/// Pure blur transition: only a timed request that had a frozen duration resumes.
pub fn question_release_focus_countdown(
    timed: bool,
    remaining_ms: Option<i64>,
    now_ms: i64,
) -> (Option<i64>, Option<i64>) {
    if timed {
        (
            remaining_ms.map(|remaining| now_ms.saturating_add(remaining)),
            None,
        )
    } else {
        (None, None)
    }
}

/// Pure first-edit transition: preserve the remaining duration once, then keep
/// the request answerable without a foreground deadline.
pub fn question_engage_countdown(
    deadline_ms: Option<i64>,
    remaining_ms: Option<i64>,
    now_ms: i64,
) -> (Option<i64>, Option<i64>) {
    let remaining = remaining_ms.or_else(|| deadline_ms.map(|deadline| (deadline - now_ms).max(0)));
    (None, remaining)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn remote_event_frames_validate_exact_shape() {
        let ready = parse_remote_event_downlink(
            &json!({"type":"ready","clientId":"c","host":{"home":"/h"}}),
        )
        .unwrap();
        assert_eq!(
            ready,
            RemoteEventDownlink::Ready {
                client_id: "c".into()
            }
        );
        let invocation = parse_remote_event_downlink(&json!({"type":"waterfall","event":"approval/request","eventId":"e","agentId":"a","request":{"toolName":"shell"}})).unwrap();
        assert_eq!(
            invocation,
            RemoteEventDownlink::Waterfall(RemoteEventInvocation {
                event: "approval/request".into(),
                event_id: "e".into(),
                agent_id: "a".into(),
                request: json!({"toolName":"shell"})
            })
        );
        assert!(parse_remote_event_downlink(&json!({"type":"waterfall","event":"x","eventId":"e","agentId":"a","request":{"agent":{}}})).is_err());
    }

    #[test]
    fn approval_keyboard_matches_oracle_rejection_order() {
        let key = |key: &str| ApprovalKeyboardEvent {
            key: key.into(),
            focus_within: true,
            ..Default::default()
        };
        assert_eq!(
            approval_keyboard_effect(&key("x")),
            ApprovalKeyboardEffect::Ignore
        );
        assert_eq!(
            approval_keyboard_effect(&key("Enter")),
            ApprovalKeyboardEffect::Answer(ApprovalDecision::AllowedOnce)
        );
        assert_eq!(
            approval_keyboard_effect(&key("Escape")),
            ApprovalKeyboardEffect::Answer(ApprovalDecision::Rejected)
        );
        assert_eq!(
            approval_keyboard_effect(&ApprovalKeyboardEvent {
                repeat: true,
                ..key("Enter")
            }),
            ApprovalKeyboardEffect::Consume
        );
        assert_eq!(
            approval_keyboard_effect(&ApprovalKeyboardEvent {
                key_code: 229,
                ..key("Enter")
            }),
            ApprovalKeyboardEffect::Consume
        );
        assert_eq!(
            approval_keyboard_effect(&ApprovalKeyboardEvent {
                target_activation: true,
                ..key("Enter")
            }),
            ApprovalKeyboardEffect::Ignore
        );
        assert_eq!(
            approval_keyboard_effect(&ApprovalKeyboardEvent {
                target_editable: true,
                ..key("Escape")
            }),
            ApprovalKeyboardEffect::Ignore
        );
    }

    fn question(intent: Value) -> QuestionItem {
        QuestionItem {
            id: "q".into(),
            question: "Review?".into(),
            detail: Some("# Title\n\nBody".into()),
            options: vec![
                QuestionOption {
                    label: "Approve".into(),
                    description: None,
                },
                QuestionOption {
                    label: "Revise".into(),
                    description: None,
                },
            ],
            intent: Some(intent),
            ..Default::default()
        }
    }

    #[test]
    fn plan_review_narrowing_matches_oracle() {
        let review =
            plan_review_of(&[question(json!({"kind":"plan-review","approve":"Approve"}))]).unwrap();
        assert_eq!(review.approve.label, "Approve");
        assert_eq!(review.decline.unwrap().label, "Revise");
        assert!(
            plan_review_of(&[question(json!({"kind":"plan-review","approve":"Missing"}))])
                .is_none()
        );
        let mut multi = question(json!({"kind":"plan-review","approve":"Approve"}));
        multi.multi_select = true;
        assert!(plan_review_of(&[multi]).is_none());
    }

    #[test]
    fn plan_review_summary_uses_first_paragraph_after_heading() {
        let plan = "# Improve the workspace\n\nRead the **documentation**\nand add a test.\n\nDo not show this.";
        assert_eq!(
            markdown_plain_text(plan, "first-line"),
            "Improve the workspace"
        );
        assert_eq!(
            markdown_plain_text(plan, "first-paragraph"),
            "Read the documentation and add a test."
        );
        assert_eq!(
            markdown_plain_text("# Heading only", "first-paragraph"),
            "Heading only"
        );
    }

    #[test]
    fn drafts_build_exact_answer_encoding() {
        let questions = vec![QuestionItem {
            id: "one".into(),
            multi_select: false,
            ..Default::default()
        }];
        let mut drafts = vec![QuestionDraftAnswer::default()];
        assert_eq!(question_answer_value(&questions, &drafts), Err(0));
        edit_custom(&questions[0], &mut drafts[0], "  answer  ".into());
        assert_eq!(
            question_answer_value(&questions, &drafts).unwrap(),
            json!({"answers":[{"id":"one","selected":[],"custom":"answer"}]})
        );
        skip_draft(&mut drafts[0]);
        assert_eq!(
            question_answer_value(&questions, &drafts).unwrap(),
            json!({"answers":[{"id":"one","selected":[]}]})
        );
    }

    #[test]
    fn question_enter_uses_ime_sentinel() {
        assert!(question_custom_enter_continues("Enter", false, false, 13));
        assert!(!question_custom_enter_continues("Enter", true, false, 13));
        assert!(!question_custom_enter_continues("Enter", false, true, 13));
        assert!(!question_custom_enter_continues("Enter", false, false, 229));
    }
    #[test]
    fn user_question_projection_matches_host_fold() {
        let mut events = vec![
            (
                "request/header".to_owned(),
                json!({"header":{"tools":[{"name":"ask_user_question","parameters":{"properties":{"timeout":{}}}}]}}),
            ),
            (
                "tool/call".to_owned(),
                json!({"name":"ask_user_question","callId":"call-1","arguments":"{\"questions\":[{\"id\":\"q\",\"question\":\"Pick\",\"multi_select\":true,\"options\":[{\"label\":\"A\"}]}]}"}),
            ),
        ];
        let open = fold_user_question_events(&events);
        assert_eq!(open.active.len(), 1);
        assert_eq!(open.active[0].state, UserQuestionState::Open);
        assert!(open.active[0].questions[0].multi_select);
        events.push((
            "tool/result".to_owned(),
            json!({"message":{"toolCallId":"call-1","isError":false,"content":[{"type":"text","text":"{\"pending\":true,\"callId\":\"call-1\"}"}]}}),
        ));
        let continued = fold_user_question_events(&events);
        assert_eq!(continued.active[0].state, UserQuestionState::Continued);
        events.push((
            "user/message".to_owned(),
            json!({"source":{"kind":"user-question-reply","callId":"call-1"},"content":[{"type":"text","text":"{\"answers\":[{\"id\":\"q\",\"selected\":[\"A\"]}]}"}]}),
        ));
        let settled = fold_user_question_events(&events);
        assert!(settled.active.is_empty());
        assert_eq!(settled.settled.len(), 1);
        assert_eq!(settled.settled[0].answers[0].1, vec!["A".to_owned()]);
    }

    #[test]
    fn legacy_question_schema_is_not_projected() {
        let events = vec![
            (
                "request/header".to_owned(),
                json!({"header":{"tools":[{"name":"ask_user_question","parameters":{"properties":{"questions":{}}}}]}}),
            ),
            (
                "tool/call".to_owned(),
                json!({"name":"ask_user_question","callId":"legacy","arguments":"{\"questions\":[{\"id\":\"q\",\"question\":\"Pick\"}]}"}),
            ),
        ];
        assert!(fold_user_question_events(&events).active.is_empty());
    }

    #[test]
    fn countdown_attach_focus_and_edit_transitions_match_pending_question() {
        assert_eq!(
            question_attach_deadline(10_000, false, 1_000),
            (Some(10_000), None)
        );
        assert_eq!(
            question_attach_deadline(10_000, true, 1_000),
            (None, Some(9_000))
        );
        assert_eq!(
            question_hold_focus_countdown(Some(10_000), 2_000),
            (None, Some(8_000))
        );
        assert_eq!(
            question_release_focus_countdown(true, Some(8_000), 3_000),
            (Some(11_000), None)
        );
        assert_eq!(
            question_release_focus_countdown(false, Some(8_000), 3_000),
            (None, None)
        );
        assert_eq!(
            question_engage_countdown(Some(10_000), None, 4_000),
            (None, Some(6_000))
        );
        assert_eq!(
            question_engage_countdown(Some(10_000), Some(5_000), 4_000),
            (None, Some(5_000))
        );
    }
}
