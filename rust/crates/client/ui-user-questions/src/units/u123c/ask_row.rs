//! Exact `ask_user_question` conversation-row projection.
//!
//! This is the platform-neutral half of `toolviews/ask-question-row.tsx`: it
//! validates the durable call/result JSON, pairs answers by stable question id,
//! maps timed-question lifecycle states, and chooses the row's panel action.
//! Projection subscriptions, panel presentation, and rendering stay outside.

use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use dsh_prelude::serde_json::{self, Value};

use super::cards::UserQuestionRecord;
use super::contract::{QuestionAnswerItem, QuestionItem, QuestionOption};

/// Conversation translator facade. Keys and interpolation arguments are the
/// exact TypeScript locale keys; locale resolution belongs to the host.
pub type AskRowTranslate = Rc<dyn Fn(&str, &BTreeMap<String, String>) -> String>;

/// Invoke the translator without interpolation arguments.
pub fn translate(t: &AskRowTranslate, key: &str) -> String {
    t(key, &BTreeMap::new())
}

fn translate_count(t: &AskRowTranslate, key: &str, answered: usize, total: usize) -> String {
    let mut args = BTreeMap::new();
    args.insert("answered".into(), answered.to_string());
    args.insert("total".into(), total.to_string());
    t(key, &args)
}

/// Row lifecycle state used by summary styling and accessible status text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AskToolLifecycle {
    Preparing,
    Running,
    #[default]
    Ok,
    Error,
    Stopped,
}

/// Frozen facts the generic tool-row model had already derived when the
/// question projection ran. Keeping them as inputs preserves the exact order of
/// the oracle without duplicating unrelated generic tool summaries here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AskToolCallFacts {
    pub args_raw: String,
    pub base_summary: String,
    pub base_state: AskToolLifecycle,
    pub result_text: Option<String>,
    pub error_code: Option<String>,
}

impl AskToolCallFacts {
    pub fn running(args_raw: impl Into<String>, base_summary: impl Into<String>) -> Self {
        Self {
            args_raw: args_raw.into(),
            base_summary: base_summary.into(),
            base_state: AskToolLifecycle::Running,
            result_text: None,
            error_code: None,
        }
    }

    pub fn result(
        args_raw: impl Into<String>,
        base_summary: impl Into<String>,
        result_text: Option<String>,
    ) -> Self {
        Self {
            args_raw: args_raw.into(),
            base_summary: base_summary.into(),
            base_state: AskToolLifecycle::Ok,
            result_text,
            error_code: None,
        }
    }
}

/// One paired question and its visible answer lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnsweredQuestionRow {
    pub id: String,
    pub question: String,
    pub answers: Vec<String>,
}

/// Validated, localized data rendered by the ask-user transcript card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskQuestionCardModel {
    Unanswered {
        questions: Vec<QuestionItem>,
        verdict: String,
    },
    Answered {
        questions: Vec<AnsweredQuestionRow>,
        skipped_label: String,
    },
}

/// Everything a recorded answer batch puts on its row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskAnswerPresentation {
    pub summary: String,
    pub transcript: Option<AskQuestionCardModel>,
    pub record: Option<UserQuestionRecord>,
}

fn parse_json(text: &str) -> Option<Value> {
    serde_json::from_str(text).ok()
}

/// Answer records from result JSON; `None` when the result is malformed.
pub fn answer_entries(text: &str) -> Option<Vec<QuestionAnswerItem>> {
    let parsed = parse_json(text)?;
    let answers = parsed.get("answers")?.as_array()?;
    let mut entries = Vec::new();
    for answer in answers {
        let object = answer.as_object()?;
        let id = object.get("id")?.as_str()?.to_owned();
        let selected = object
            .get("selected")?
            .as_array()?
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()?;
        let custom = match object.get("custom") {
            None => None,
            Some(value) => Some(value.as_str()?.to_owned()),
        };
        entries.push(QuestionAnswerItem {
            id,
            selected,
            custom,
        });
    }
    Some(entries)
}

/// Answers from a submitted steer that still awaits admission to a step.
pub fn queued_answer_entries(message: &Value, call_id: &str) -> Option<Vec<QuestionAnswerItem>> {
    let content = message.get("content")?.as_array()?;
    let content = content.first()?;
    if content.get("type").and_then(Value::as_str) != Some("text") {
        return None;
    }
    let text = content.get("text")?.as_str()?;
    let parsed = parse_json(text)?;
    if parsed.get("kind").and_then(Value::as_str) != Some("answer_to_pending_question")
        || parsed.get("callId").and_then(Value::as_str) != Some(call_id)
    {
        return None;
    }
    answer_entries(text)
}

/// One question's choices; absent when any entry is malformed.
pub fn option_entries(value: &Value) -> Option<Vec<QuestionOption>> {
    let array = value.as_array()?;
    let mut options = Vec::new();
    for option in array {
        let object = option.as_object()?;
        let label = object.get("label")?.as_str()?.to_owned();
        let description = match object.get("description") {
            None => None,
            Some(value) => value.as_str().map(str::to_owned),
        };
        options.push(QuestionOption { label, description });
    }
    Some(options)
}

/// Questions from call JSON; `None` when pairing with answers would be
/// ambiguous. Optional presentation fields are dropped individually when
/// malformed, matching the TypeScript validator.
pub fn question_entries(args_raw: &str) -> Option<Vec<QuestionItem>> {
    let parsed = parse_json(args_raw)?;
    let questions = parsed.get("questions")?.as_array()?;
    if questions.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    let mut ids = HashSet::new();
    for question in questions {
        let object = question.as_object()?;
        let id = object.get("id")?.as_str()?.to_owned();
        let text = object.get("question")?.as_str()?.to_owned();
        if !ids.insert(id.clone()) {
            return None;
        }
        let options = object
            .get("options")
            .and_then(option_entries)
            .unwrap_or_default();
        out.push(QuestionItem {
            id,
            question: text,
            detail: object
                .get("detail")
                .and_then(Value::as_str)
                .map(str::to_owned),
            header: object
                .get("header")
                .and_then(Value::as_str)
                .map(str::to_owned),
            options,
            multi_select: object
                .get("multi_select")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            intent: None,
        });
    }
    Some(out)
}

/// Pair questions with result entries by their echoed stable ids.
pub fn pair_answers(
    questions: &[QuestionItem],
    answers: &[QuestionAnswerItem],
) -> Option<Vec<AnsweredQuestionRow>> {
    if questions.len() != answers.len() {
        return None;
    }
    let mut ids = HashSet::new();
    for answer in answers {
        if !ids.insert(answer.id.as_str()) {
            return None;
        }
    }
    let mut paired = Vec::new();
    for question in questions {
        let answer = answers.iter().find(|answer| answer.id == question.id)?;
        let mut lines = answer.selected.clone();
        if answer
            .custom
            .as_deref()
            .is_some_and(|custom| !custom.is_empty())
        {
            lines.push(answer.custom.clone().unwrap_or_default());
        }
        paired.push(AnsweredQuestionRow {
            id: question.id.clone(),
            question: question.question.clone(),
            answers: lines,
        });
    }
    Some(paired)
}

/// Answer summary, transcript content, and read-only panel material from one
/// recorded answer batch.
pub fn answered_presentation(
    questions: Option<&[QuestionItem]>,
    answers: &[QuestionAnswerItem],
    t: &AskRowTranslate,
) -> AskAnswerPresentation {
    let answered = answers
        .iter()
        .filter(|answer| {
            !answer.selected.is_empty()
                || answer
                    .custom
                    .as_deref()
                    .is_some_and(|custom| !custom.is_empty())
        })
        .count();
    let paired = questions.and_then(|questions| pair_answers(questions, answers));
    AskAnswerPresentation {
        summary: translate_count(t, "ask.answered", answered, answers.len()),
        transcript: paired
            .clone()
            .map(|questions| AskQuestionCardModel::Answered {
                questions,
                skipped_label: translate(t, "ask.skipped"),
            }),
        record: match (paired, questions) {
            (Some(_), Some(questions)) => Some(UserQuestionRecord {
                questions: questions.to_vec(),
                answers: answers.to_vec(),
            }),
            _ => None,
        },
    }
}

/// Best-effort answered-count summary when strict transcript pairing fails.
pub fn answered_summary(text: &str, t: &AskRowTranslate) -> Option<String> {
    let parsed = parse_json(text)?;
    let answers = parsed.get("answers")?.as_array()?;
    if !answers.iter().all(Value::is_object) {
        return None;
    }
    let answered = answers
        .iter()
        .filter(|answer| {
            answer
                .get("selected")
                .and_then(Value::as_array)
                .is_some_and(|selected| !selected.is_empty())
                || answer
                    .get("custom")
                    .and_then(Value::as_str)
                    .is_some_and(|custom| !custom.is_empty())
        })
        .count();
    Some(translate_count(t, "ask.answered", answered, answers.len()))
}

/// Whether a successful result records a still-answerable timed question.
pub fn is_pending_result(text: &str) -> bool {
    parse_json(text).is_some_and(|parsed| {
        parsed.get("pending") == Some(&Value::Bool(true))
            && parsed.get("callId").and_then(Value::as_str).is_some()
    })
}

/// Whether one durable inbox message is this call's submitted user-question reply.
pub fn queued_reply_matches(message: &Value, call_id: &str) -> bool {
    message.get("source").is_some_and(|source| {
        source.get("kind").and_then(Value::as_str) == Some("user-question-reply")
            && source.get("callId").and_then(Value::as_str) == Some(call_id)
    })
}

/// Select the durable queued reply exactly as the row's inbox projection does:
/// `next-step` wins because it is earlier in admission order, then `next-turn`.
pub fn select_queued_reply<'a>(
    next_step: &'a [Value],
    next_turn: &'a [Value],
    call_id: &str,
) -> Option<&'a Value> {
    next_step
        .iter()
        .find(|message| queued_reply_matches(message, call_id))
        .or_else(|| {
            next_turn
                .iter()
                .find(|message| queued_reply_matches(message, call_id))
        })
}

/// Settled projection row for a timed user question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettledAskQuestion {
    pub call_id: String,
    pub answers: Vec<QuestionAnswerItem>,
}

/// Projected facts consumed by the row. `answerable` is the exact result of
/// `userQuestions.active.some(row => row.callId === callId)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AskQuestionProjection {
    pub answerable: bool,
    pub settled: Option<SettledAskQuestion>,
    pub queued_reply: Option<Value>,
}

/// Row panel action selected by the state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskRowAction {
    Reopen,
    Review,
    /// Show this row's queued read-only transcript; the panel is intentionally absent.
    QueuedReview,
}

/// Platform-neutral ask row presentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskQuestionRowModel {
    pub summary: String,
    pub state: AskToolLifecycle,
    pub transcript: Option<AskQuestionCardModel>,
    pub action: Option<AskRowAction>,
    pub action_label: Option<String>,
    pub record: Option<UserQuestionRecord>,
    /// Whether the oracle renders the specialized question row; without a row
    /// action it falls back to the generic tool-row implementation.
    pub uses_question_row: bool,
    /// Whether generic input/output stays visible (no transcript).
    pub generic_body: bool,
}

/// Derive the pending/answered/cancelled/interrupted row exactly as the React
/// component does, with projection reads already performed by the host.
pub fn ask_question_row_model(
    call_id: &str,
    facts: &AskToolCallFacts,
    projection: &AskQuestionProjection,
    t: &AskRowTranslate,
) -> AskQuestionRowModel {
    let args_raw = facts.args_raw.as_str();
    let mut summary = facts.base_summary.clone();
    let mut state = facts.base_state;
    let mut transcript = None;
    let mut record = None;
    let mut action = None;
    let mut action_label = translate(t, "ask.reopen");
    let code = facts.error_code.as_deref();

    if code == Some("ASK_CANCELLED") {
        summary = translate(t, "ask.cancelled");
        state = AskToolLifecycle::Ok;
        if let Some(questions) = question_entries(args_raw) {
            transcript = Some(AskQuestionCardModel::Unanswered {
                questions,
                verdict: translate(t, "ask.cancelledDetail"),
            });
        }
    } else if code == Some("ASK_ABORTED") {
        summary = translate(t, "ask.interrupted");
        state = AskToolLifecycle::Stopped;
        if let Some(questions) = question_entries(args_raw) {
            transcript = Some(AskQuestionCardModel::Unanswered {
                questions,
                verdict: translate(t, "ask.interruptedDetail"),
            });
        }
    } else if facts.base_state == AskToolLifecycle::Running {
        summary = translate(t, "ask.waiting");
        if projection.answerable {
            action = Some(AskRowAction::Reopen);
        }
    } else if code == Some("TOOL_OUTCOME_UNKNOWN")
        && (projection.answerable || projection.settled.is_some())
    {
        state = AskToolLifecycle::Ok;
        let questions = question_entries(args_raw);
        if projection.answerable {
            summary = translate(t, "ask.pending");
            if let Some(questions) = questions.clone() {
                transcript = Some(AskQuestionCardModel::Unanswered {
                    questions,
                    verdict: translate(t, "ask.pendingDetail"),
                });
            }
            action = Some(AskRowAction::Reopen);
        } else if projection
            .settled
            .as_ref()
            .is_some_and(|settled| settled.answers.is_empty())
        {
            summary = translate(t, "ask.closed");
            if let Some(questions) = questions {
                transcript = Some(AskQuestionCardModel::Unanswered {
                    questions,
                    verdict: translate(t, "ask.closedDetail"),
                });
            }
        } else if let Some(settled) = &projection.settled {
            let presentation = answered_presentation(questions.as_deref(), &settled.answers, t);
            summary = presentation.summary;
            transcript = presentation.transcript;
            record = presentation.record;
            if record.is_some() {
                action = Some(AskRowAction::Review);
                action_label = translate(t, "ask.review");
            }
        }
    } else if facts.base_state == AskToolLifecycle::Ok
        && let Some(text) = facts.result_text.as_deref()
    {
        let questions = question_entries(args_raw);
        let pending = is_pending_result(text);
        if pending && projection.answerable {
            summary = translate(t, "ask.pending");
            if let Some(questions) = questions.clone() {
                transcript = Some(AskQuestionCardModel::Unanswered {
                    questions,
                    verdict: translate(t, "ask.pendingDetail"),
                });
            }
            action = Some(AskRowAction::Reopen);
        } else if pending
            && projection
                .settled
                .as_ref()
                .is_none_or(|settled| settled.answers.is_empty())
        {
            summary = translate(t, "ask.closed");
            if let Some(questions) = questions {
                transcript = Some(AskQuestionCardModel::Unanswered {
                    questions,
                    verdict: translate(t, "ask.closedDetail"),
                });
            }
        } else {
            let answers = projection
                .settled
                .as_ref()
                .map(|settled| settled.answers.clone())
                .or_else(|| answer_entries(text));
            let presentation = answers
                .as_deref()
                .map(|answers| answered_presentation(questions.as_deref(), answers, t));
            summary = presentation
                .as_ref()
                .map(|presentation| presentation.summary.clone())
                .or_else(|| answered_summary(text, t))
                .unwrap_or_else(|| facts.base_summary.clone());
            transcript = presentation
                .as_ref()
                .and_then(|presentation| presentation.transcript.clone());
            record = if projection.settled.is_none() {
                None
            } else {
                presentation
                    .as_ref()
                    .and_then(|presentation| presentation.record.clone())
            };
            if record.is_some() {
                action = Some(AskRowAction::Review);
                action_label = translate(t, "ask.review");
            }
        }
    }

    if projection.answerable
        && projection.queued_reply.is_some()
        && action == Some(AskRowAction::Reopen)
        && let Some(queued) = projection.queued_reply.as_ref()
        && let Some(answers) = queued_answer_entries(queued, call_id)
    {
        let presentation =
            answered_presentation(question_entries(args_raw).as_deref(), &answers, t);
        if presentation.record.is_some() {
            summary = presentation.summary;
            transcript = presentation.transcript;
            record = presentation.record;
            action = Some(AskRowAction::QueuedReview);
            action_label = translate(t, "ask.review");
        }
    }

    let uses_question_row = action.is_some();
    let generic_body = transcript.is_none();
    AskQuestionRowModel {
        summary,
        state,
        transcript,
        action,
        action_label: action.map(|_| action_label),
        record,
        uses_question_row,
        generic_body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    fn translator() -> AskRowTranslate {
        Rc::new(|key, args| match key {
            "ask.answered" => format!(
                "{}/{} answered",
                args.get("answered").map(String::as_str).unwrap_or(""),
                args.get("total").map(String::as_str).unwrap_or("")
            ),
            "ask.skipped" => "Not answered".into(),
            "ask.reopen" => "Answer".into(),
            "ask.review" => "View answers".into(),
            "ask.waiting" => "waiting".into(),
            "ask.pending" => "continued; answer still available".into(),
            "ask.pendingDetail" => {
                "These pending questions remain answerable from the composer.".into()
            }
            "ask.closed" => "closed".into(),
            "ask.closedDetail" => {
                "This question is closed; its outcome is in the conversation below.".into()
            }
            "ask.cancelled" => "cancelled".into(),
            "ask.cancelledDetail" => {
                "This question set was cancelled before answers were submitted.".into()
            }
            "ask.interrupted" => "interrupted".into(),
            "ask.interruptedDetail" => {
                "This question set was interrupted before answers were submitted.".into()
            }
            _ => key.into(),
        })
    }

    const READABLE_ARGS: &str = r#"{"questions":[{"id":"goal","question":"What do you want to accomplish?"},{"id":"scope","question":"Which project should this apply to?"},{"id":"notes","question":"Anything else?"}]}"#;
    const PENDING_RESULT: &str = r#"{"pending":true,"callId":"c1"}"#;

    fn answers_json(entries: Value) -> String {
        json!({ "answers": entries }).to_string()
    }

    fn batch() -> Vec<QuestionAnswerItem> {
        vec![
            QuestionAnswerItem {
                id: "goal".into(),
                selected: vec!["Develop a feature".into()],
                custom: None,
            },
            QuestionAnswerItem {
                id: "scope".into(),
                selected: vec![],
                custom: Some("the web app".into()),
            },
            QuestionAnswerItem {
                id: "notes".into(),
                selected: vec![],
                custom: None,
            },
        ]
    }

    fn projection() -> AskQuestionProjection {
        AskQuestionProjection {
            answerable: false,
            settled: Some(SettledAskQuestion {
                call_id: "c1".into(),
                answers: batch(),
            }),
            queued_reply: None,
        }
    }

    #[test]
    fn answered_row_has_exact_summary_transcript_and_panel_record() {
        let text = answers_json(json!([
            {"id":"scope","selected":["deepseek-harness"]},
            {"id":"goal","selected":["Develop a feature"],"custom":"Keep the API small"},
            {"id":"notes","selected":[]}
        ]));
        let facts = AskToolCallFacts::result(READABLE_ARGS, READABLE_ARGS, Some(text));
        let row = ask_question_row_model(
            "c1",
            &facts,
            &AskQuestionProjection::default(),
            &translator(),
        );
        assert_eq!(row.summary, "2/3 answered");
        assert_eq!(row.action, None);
        assert!(!row.generic_body);
        let Some(AskQuestionCardModel::Answered {
            questions,
            skipped_label,
        }) = row.transcript
        else {
            panic!("answered result must pair into a transcript")
        };
        assert_eq!(skipped_label, "Not answered");
        assert_eq!(questions[0].question, "What do you want to accomplish?");
        assert_eq!(
            questions[0].answers,
            vec!["Develop a feature", "Keep the API small"]
        );
        assert_eq!(questions[2].answers, Vec::<String>::new());
    }

    #[test]
    fn settled_timed_row_offers_review_and_preserves_panel_material() {
        let args = r#"{"questions":[{"id":"goal","question":"What do you want to accomplish?","header":"Goal","detail":"Pick the closest match.","multi_select":false,"options":[{"label":"Develop a feature","description":"New behavior"},{"label":"Fix a bug"}]}]}"#;
        let answers = vec![QuestionAnswerItem {
            id: "goal".into(),
            selected: vec!["Fix a bug".into()],
            custom: None,
        }];
        let text = answers_json(json!([{"id":"goal","selected":["Fix a bug"]}]));
        let facts = AskToolCallFacts::result(args, args, Some(text));
        let projection = AskQuestionProjection {
            answerable: false,
            settled: Some(SettledAskQuestion {
                call_id: "c1".into(),
                answers: answers.clone(),
            }),
            queued_reply: None,
        };
        let row = ask_question_row_model("c1", &facts, &projection, &translator());
        assert_eq!(row.summary, "1/1 answered");
        assert_eq!(row.action, Some(AskRowAction::Review));
        assert_eq!(row.action_label.as_deref(), Some("View answers"));
        let record = row
            .record
            .expect("strictly paired timed row carries a panel record");
        assert_eq!(record.answers, answers);
        assert_eq!(record.questions[0].header.as_deref(), Some("Goal"));
        assert_eq!(
            record.questions[0].detail.as_deref(),
            Some("Pick the closest match.")
        );
        assert_eq!(record.questions[0].options.len(), 2);
        assert_eq!(
            record.questions[0].options[0].description.as_deref(),
            Some("New behavior")
        );
    }

    #[test]
    fn pending_result_uses_projection_not_recorded_timeout() {
        let facts =
            AskToolCallFacts::result(READABLE_ARGS, READABLE_ARGS, Some(PENDING_RESULT.into()));
        let open = AskQuestionProjection {
            answerable: true,
            settled: None,
            queued_reply: None,
        };
        let row = ask_question_row_model("c1", &facts, &open, &translator());
        assert_eq!(row.summary, "continued; answer still available");
        assert_eq!(row.action, Some(AskRowAction::Reopen));
        assert_eq!(row.action_label.as_deref(), Some("Answer"));
        assert!(matches!(
            row.transcript,
            Some(AskQuestionCardModel::Unanswered { .. })
        ));

        let closed = ask_question_row_model(
            "c1",
            &facts,
            &AskQuestionProjection::default(),
            &translator(),
        );
        assert_eq!(closed.summary, "closed");
        assert_eq!(closed.action, None);
    }

    #[test]
    fn late_reply_reads_exactly_like_an_in_time_answer() {
        let facts =
            AskToolCallFacts::result(READABLE_ARGS, READABLE_ARGS, Some(PENDING_RESULT.into()));
        let row = ask_question_row_model("c1", &facts, &projection(), &translator());
        assert_eq!(row.summary, "2/3 answered");
        assert_eq!(row.action, Some(AskRowAction::Review));
        assert!(row.record.is_some());
        assert!(matches!(
            row.transcript,
            Some(AskQuestionCardModel::Answered { .. })
        ));
    }

    #[test]
    fn malformed_or_ambiguous_pairing_keeps_generic_body_and_no_panel() {
        for batch in [
            json!([{"id":"goal","selected":["x"]}]),
            json!([
                {"id":"goal","selected":["x"]},
                {"id":"scope","selected":[]},
                {"id":"other","selected":["y"]}
            ]),
            json!([
                {"id":"goal","selected":["x"]},
                {"id":"goal","selected":["y"]},
                {"id":"notes","selected":[]}
            ]),
        ] {
            let facts = AskToolCallFacts::result(
                READABLE_ARGS,
                READABLE_ARGS,
                Some(answers_json(batch.clone())),
            );
            let settled = AskQuestionProjection {
                answerable: false,
                settled: Some(SettledAskQuestion {
                    call_id: "c1".into(),
                    answers: answer_entries(&answers_json(batch)).unwrap_or_default(),
                }),
                queued_reply: None,
            };
            let row = ask_question_row_model("c1", &facts, &settled, &translator());
            assert_eq!(row.action, None);
            assert_eq!(row.record, None);
            assert!(row.generic_body);
        }
    }
}
