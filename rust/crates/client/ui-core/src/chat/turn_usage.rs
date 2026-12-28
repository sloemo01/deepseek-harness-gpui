use serde_json::Value;

use super::model::{TurnTokenUsage, TurnTokenUsageRoute};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Route {
    provider: String,
    model: String,
}

#[derive(Clone, Debug, PartialEq)]
struct NormalizedAttempt {
    input: u64,
    output: u64,
    total: u64,
    cache_read: Option<u64>,
    cache_write: Option<u64>,
    reasoning: Option<u64>,
    route: Option<Route>,
}

#[derive(Clone, Debug, PartialEq)]
enum AttemptState {
    Idle,
    Open {
        turn: u64,
        step: u64,
        sample: Option<Value>,
    },
    FinishClosed {
        turn: u64,
        step: u64,
    },
    Settled {
        turn: u64,
        step: u64,
        by: &'static str,
    },
}

const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// Token counts cross the TypeScript wire as JavaScript numbers; values beyond
/// the oracle's safe-integer guard invalidate exact accounting rather than
/// gaining precision JavaScript could not have represented.
fn count_u64(value: &Value) -> Option<u64> {
    if let Some(count) = value.as_u64() {
        return (count <= MAX_SAFE_INTEGER).then_some(count);
    }
    // JSON spellings `100` and `100.0` are the same JavaScript number after
    // `JSON.parse`; the oracle's safe-integer predicate accepts both.
    let number = value.as_f64()?;
    (number.is_finite()
        && number.fract() == 0.0
        && number >= 0.0
        && number <= MAX_SAFE_INTEGER as f64)
        .then_some(number as u64)
}

fn safe_add(left: u64, right: u64) -> Option<u64> {
    left.checked_add(right)
        .filter(|total| *total <= MAX_SAFE_INTEGER)
}

fn u64v(value: Option<&Value>) -> Option<u64> {
    value.and_then(count_u64)
}

fn numeric_field(record: &Value, key: &str) -> Option<Option<u64>> {
    if !record.as_object()?.contains_key(key) {
        return Some(None);
    }
    record.get(key).and_then(count_u64).map(Some)
}

/// Extract the final usage sample embedded in one compact assistant stream.
///
/// Durable attempt events store the lossless `AssistantStreamRecord` packing:
/// delta chunks collapse into `text-chunks`/`reasoning-chunks`/`tool-call-chunks`
/// runs, while every non-delta chunk — including `usage` — survives only as a
/// raw `{ type: 'chunk', time, chunk }` record. Packed run members therefore
/// never carry usage, and the reader scans raw records in reverse, mirroring
/// `lastAssistantStreamChunk(stream, 'usage')`.
pub fn last_stream_usage(stream: &Value) -> Option<&Value> {
    let records = stream.as_array()?;
    records.iter().rev().find_map(|record| {
        if record.get("type").and_then(Value::as_str) != Some("chunk") {
            return None;
        }
        let chunk = record.get("chunk")?;
        if chunk.get("type").and_then(Value::as_str) != Some("usage") {
            return None;
        }
        chunk.get("usage")
    })
}

fn normalize_usage(usage: &Value, route: Option<Route>) -> Option<NormalizedAttempt> {
    let input = u64v(usage.get("inputTokens"))?;
    let output = u64v(usage.get("outputTokens"))?;
    let cache_read = numeric_field(usage, "cacheReadTokens")?;
    let cache_write = numeric_field(usage, "cacheWriteTokens")?;
    let reasoning = numeric_field(usage, "reasoningTokens")?;
    if reasoning.is_some_and(|value| value > output) {
        return None;
    }
    let known_prompt = safe_add(
        safe_add(input, cache_read.unwrap_or(0))?,
        cache_write.unwrap_or(0),
    )?;
    let total = if let Some(exact) = u64v(usage.get("totalTokens")) {
        let exact_prompt = exact.checked_sub(output)?;
        if exact_prompt < known_prompt {
            return None;
        }
        if cache_read.is_some() && cache_write.is_some() && exact_prompt != known_prompt {
            return None;
        }
        exact
    } else {
        if cache_read.is_none() || cache_write.is_none() {
            return None;
        }
        safe_add(known_prompt, output)?
    };
    Some(NormalizedAttempt {
        input,
        output,
        total,
        cache_read,
        cache_write,
        reasoning,
        route,
    })
}

fn aggregate_attempts(attempts: &[NormalizedAttempt]) -> Option<TurnTokenUsage> {
    if attempts.is_empty() {
        return None;
    }
    let mut input = 0u64;
    let mut output = 0u64;
    let mut total = 0u64;
    for attempt in attempts {
        input = safe_add(input, attempt.input)?;
        output = safe_add(output, attempt.output)?;
        total = safe_add(total, attempt.total)?;
    }
    let optional_sum = |pick: fn(&NormalizedAttempt) -> Option<u64>| -> Option<u64> {
        if attempts.iter().all(|attempt| pick(attempt).is_some()) {
            let mut sum = 0u64;
            for attempt in attempts {
                sum = safe_add(sum, pick(attempt)?)?;
            }
            Some(sum)
        } else {
            None
        }
    };
    let mut routes = Vec::new();
    if attempts.iter().all(|attempt| attempt.route.is_some()) {
        for attempt in attempts {
            let route = attempt.route.clone()?;
            if !routes.iter().any(|seen: &Route| seen == &route) {
                routes.push(route);
            }
        }
    }
    Some(TurnTokenUsage {
        uncached_input_tokens: input,
        output_tokens: output,
        total_tokens: total,
        cache_read_tokens: optional_sum(|a| a.cache_read),
        cache_write_tokens: optional_sum(|a| a.cache_write),
        reasoning_tokens: optional_sum(|a| a.reasoning),
        routes: if attempts.iter().all(|a| a.route.is_some()) {
            Some(
                routes
                    .into_iter()
                    .map(|route| TurnTokenUsageRoute {
                        provider: route.provider,
                        model: route.model,
                    })
                    .collect(),
            )
        } else {
            None
        },
    })
}

fn message_route(message: &Value) -> Option<Route> {
    let source = message.get("source")?;
    let provider = source.get("provider").and_then(Value::as_str)?.to_owned();
    let model = source.get("model").and_then(Value::as_str)?.to_owned();
    (!provider.is_empty() && !model.is_empty()).then_some(Route { provider, model })
}

fn same_attempt(
    turn: u64,
    step: u64,
    candidate_turn: Option<u64>,
    candidate_step: Option<u64>,
) -> bool {
    candidate_turn == Some(turn) && candidate_step == Some(step)
}

/// Exact port of token-meter's complete-turn lifecycle fold.
pub fn derive_turn_token_usage<'a>(
    events: impl IntoIterator<Item = (&'a str, &'a Value)>,
) -> Option<TurnTokenUsage> {
    let mut state = AttemptState::Idle;
    let mut attempts = Vec::new();
    let mut turn = None::<u64>;
    let mut saw_end = false;
    let mut invalid = false;
    fn close_open(
        state: &AttemptState,
        route: Option<Route>,
        attempts: &mut Vec<NormalizedAttempt>,
    ) -> bool {
        let AttemptState::Open {
            sample: Some(sample),
            ..
        } = state
        else {
            return false;
        };
        let Some(normalized) = normalize_usage(sample, route) else {
            return false;
        };
        attempts.push(normalized);
        true
    }
    for (kind, data) in events {
        if invalid {
            break;
        }
        let event_turn = data.get("turn").and_then(Value::as_u64);
        if kind == "turn/start" {
            if turn.is_some() || state != AttemptState::Idle {
                invalid = true
            } else {
                turn = event_turn;
                if turn.is_none() {
                    invalid = true
                }
            }
            continue;
        }
        let Some(current_turn) = turn else {
            invalid = true;
            break;
        };
        if kind == "turn/end" {
            if event_turn != Some(current_turn) || state != AttemptState::Idle || saw_end {
                invalid = true
            } else {
                saw_end = true
            }
            continue;
        }
        if saw_end {
            invalid = true;
            break;
        }
        if kind == "step/start" {
            if event_turn != Some(current_turn) || state != AttemptState::Idle {
                invalid = true
            } else if let Some(step) = data.get("step").and_then(Value::as_u64) {
                state = AttemptState::Open {
                    turn: current_turn,
                    step,
                    sample: None,
                };
            } else {
                invalid = true
            }
            continue;
        }
        if kind == "llm/retry-started" {
            let valid = matches!(state, AttemptState::Settled { turn: t, step: s, by: "retry" }
                if t == current_turn && same_attempt(t, s, event_turn, data.get("step").and_then(Value::as_u64)));
            if valid {
                state = AttemptState::Open {
                    turn: current_turn,
                    step: data.get("step").and_then(Value::as_u64)?,
                    sample: None,
                };
            } else {
                invalid = true
            }
            continue;
        }
        if matches!(kind, "assistant/attempt" | "assistant/message") {
            // A finished attempt without a retry record is followed by the step's next attempt.
            if let AttemptState::FinishClosed { turn, step } = state {
                state = AttemptState::Open { turn, step, sample: None };
            }
            let valid = matches!(state, AttemptState::Open { turn: t, step: s, .. }
                if t == current_turn && same_attempt(t, s, event_turn, data.get("step").and_then(Value::as_u64)));
            if !valid {
                invalid = true;
                continue;
            }
            let stream_usage = data.get("stream").and_then(last_stream_usage).cloned();
            let route = if kind == "assistant/message" {
                data.get("message").and_then(message_route)
            } else {
                None
            };
            if let AttemptState::Open {
                turn: t,
                step: s,
                sample,
            } = &state
            {
                let usage = if kind == "assistant/message" {
                    data
                        .get("usage")
                        .filter(|usage| !usage.is_null())
                        .cloned()
                        .or(stream_usage)
                        .or_else(|| sample.clone())
                } else {
                    stream_usage.or_else(|| sample.clone())
                };
                state = AttemptState::Open {
                    turn: *t,
                    step: *s,
                    sample: usage,
                };
            }
            if close_open(&state, route, &mut attempts) {
                let (t, s) = match state {
                    AttemptState::Open {
                        turn: t, step: s, ..
                    } => (t, s),
                    _ => unreachable!(),
                };
                state = if kind == "assistant/attempt" {
                    AttemptState::FinishClosed { turn: t, step: s }
                } else {
                    AttemptState::Settled {
                        turn: t,
                        step: s,
                        by: "message",
                    }
                };
            } else {
                invalid = true
            }
            continue;
        }
        if kind == "llm/retry" {
            let valid = !matches!(state, AttemptState::Idle)
                && match &state {
                    AttemptState::Open {
                        turn: t, step: s, ..
                    }
                    | AttemptState::FinishClosed { turn: t, step: s }
                    | AttemptState::Settled {
                        turn: t, step: s, ..
                    } => {
                        *t == current_turn
                            && same_attempt(
                                *t,
                                *s,
                                event_turn,
                                data.get("step").and_then(Value::as_u64),
                            )
                    }
                    AttemptState::Idle => false,
                };
            if !valid {
                invalid = true;
                continue;
            }
            if matches!(state, AttemptState::Settled { .. })
                || (matches!(state, AttemptState::Open { .. })
                    && !close_open(&state, None, &mut attempts))
            {
                invalid = true;
                continue;
            }
            let step = data.get("step").and_then(Value::as_u64)?;
            state = AttemptState::Settled {
                turn: current_turn,
                step,
                by: "retry",
            };
            continue;
        }
        if kind == "step/end" {
            let valid = match &state {
                AttemptState::Open {
                    turn: t, step: s, ..
                }
                | AttemptState::FinishClosed { turn: t, step: s }
                | AttemptState::Settled {
                    turn: t, step: s, ..
                } => {
                    *t == current_turn
                        && same_attempt(
                            *t,
                            *s,
                            event_turn,
                            data.get("step").and_then(Value::as_u64),
                        )
                }
                AttemptState::Idle => false,
            };
            if !valid {
                invalid = true;
                continue;
            }
            if matches!(state, AttemptState::Open { .. })
                && !close_open(&state, None, &mut attempts)
            {
                invalid = true;
                continue;
            }
            state = AttemptState::Idle;
        }
    }
    (!invalid && saw_end && state == AttemptState::Idle).then(|| aggregate_attempts(&attempts))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_reply_asked_for_again_counts_with_the_one_it_replaces() {
        let usage = json!({ "inputTokens": 100, "outputTokens": 20, "totalTokens": 120 });
        let step = json!({ "turn": 1, "step": 1 });
        let cut = json!({ "turn": 1, "step": 1, "stream": [
            { "type": "chunk", "chunk": { "type": "usage", "usage": usage } },
            { "type": "chunk", "chunk": { "type": "finish", "reason": { "kind": "max-tokens" } } }
        ] });
        let reply = json!({ "turn": 1, "step": 1, "usage": usage, "message": { "content": [] } });
        let events = [
            ("turn/start", &step),
            ("step/start", &step),
            ("assistant/attempt", &cut),
            ("assistant/message", &reply),
            ("step/end", &step),
            ("turn/end", &step),
        ];
        assert_eq!(derive_turn_token_usage(events).expect("a usage").total_tokens, 240);
    }
}
