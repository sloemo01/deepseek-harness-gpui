// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Cua AI, Inc.

//! Steps that decide while a batch runs, added for DSH: `if` skips a step,
//! `until` and `times` repeat one, `each` runs it on every element like its
//! target, and `read` brings rows back from the middle. The `expect` of a step
//! that runs more than once is checked when all its runs are done.
//! A model can then plan a path once whose course the window decides, instead
//! of one call for each look.

use serde_json::{json, Map, Value};
use std::time::Duration;

use super::locate::{Check, Locator, Window, WindowSpec};
use super::{failure, hold, run_step, Phase, Step, StepOutcome};
use crate::protocol::Content;
use crate::tool::ToolRegistry;

/// Fields of a step this module reads.
pub(super) const KEYS: &[&str] = &["if", "until", "times", "each", "read"];
/// Most times one step may run.
pub(super) const MAX_TIMES: u64 = 50;
/// How often an `until` step runs at most when it does not say.
const DEFAULT_TIMES: u32 = 20;
/// How long `if` waits for what it asks for. Short, because what it asks for
/// is often not there.
const IF_TIMEOUT_MS: u64 = 300;
/// How long `until` waits after each time before the step runs again.
const UNTIL_TIMEOUT_MS: u64 = 250;
/// Most text one `read` brings back.
const READ_CHARS: usize = 6_000;

#[derive(Clone, Debug, Default)]
pub(super) struct Control {
    when: Option<Check>,
    until: Option<Check>,
    times: Option<u32>,
    each: Option<Each>,
    /// Rows to bring back after the step; an empty text means all of them.
    read: Option<String>,
}

/// Every element like the step's target, not one.
#[derive(Clone, Debug)]
struct Each {
    /// Only those that are like this when the step starts.
    state: Option<Check>,
}

impl Control {
    pub fn parse(step: &Map<String, Value>, acts: bool) -> Result<Self, String> {
        let check = |key: &str, timeout| match step.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(raw) => Check::parse(raw, timeout).map(Some).map_err(|message| format!("{key}: {message}")),
        };
        let control = Self {
            when: check("if", IF_TIMEOUT_MS)?,
            until: check("until", UNTIL_TIMEOUT_MS)?,
            times: match step.get("times") {
                None | Some(Value::Null) => None,
                Some(value) => Some(
                    value
                        .as_u64()
                        .filter(|times| (1..=MAX_TIMES).contains(times))
                        .ok_or_else(|| format!("`times` must be an integer 1 to {MAX_TIMES}"))? as u32,
                ),
            },
            each: match step.get("each") {
                None | Some(Value::Null | Value::Bool(false)) => None,
                Some(Value::Bool(true)) => Some(Each { state: None }),
                Some(Value::Object(state)) => {
                    Some(Each { state: Some(Check::state(state).map_err(|message| format!("each: {message}"))?) })
                }
                Some(_) => return Err("`each` must be true or the state to look for".to_owned()),
            },
            read: match step.get("read") {
                None | Some(Value::Null | Value::Bool(false)) => None,
                Some(Value::Bool(true)) => Some(String::new()),
                Some(Value::String(query)) => Some(query.clone()),
                Some(_) => return Err("`read` must be true or the text the rows contain".to_owned()),
            },
        };
        if !acts && (control.until.is_some() || control.times.is_some()) {
            return Err("`until` and `times` repeat an action: give the step a tool".to_owned());
        }
        if control.each.is_some() && (!acts || control.until.is_some() || control.times.is_some()) {
            return Err("`each` needs a tool, and takes neither `until` nor `times`".to_owned());
        }
        Ok(control)
    }

    /// The step needs a target by role or name.
    pub fn needs_a_target(&self) -> bool {
        self.each.is_some()
    }

    pub fn reads(&self) -> bool {
        self.read.is_some()
    }

    /// The step runs as it stands, once.
    pub fn is_plain(&self) -> bool {
        self.when.is_none() && self.until.is_none() && self.times.is_none() && self.each.is_none() && self.read.is_none()
    }

    /// Whether the action may run more than once.
    fn repeats(&self) -> bool {
        self.until.is_some() || self.times.is_some() || self.each.is_some()
    }

    pub fn checks(&self) -> impl Iterator<Item = &Check> {
        self.when.iter().chain(self.until.iter())
    }
}

/// [`run_step`] as often as the step's `if`, `until`, `times` and `each` say,
/// then its `expect` and its `read`.
pub(super) async fn run(
    registry: &ToolRegistry,
    locator: &Locator<'_>,
    index: usize,
    mut step: Step,
    context: &mut WindowSpec,
    last_window: &mut Option<Window>,
    foreground_fallback: bool,
) -> StepOutcome {
    let control = step.control.clone();
    let label = step.label();
    if let Some(check) = &control.when {
        match locator.check(check, &place(context, last_window)).await {
            Ok(_) => {}
            Err(miss) if miss.worth_waiting() => {
                return fine(index, label, format!("skipped, since this does not hold: {}", check.describe()), json!({"skipped": true}));
            }
            Err(miss) => return failure(index, label, Phase::If, miss.code, miss.message, json!({})),
        }
    }
    // A total that holds after the last run does not hold after the first.
    let expect = if control.repeats() { std::mem::take(&mut step.expect) } else { Vec::new() };
    let mut outcome = if let Some(each) = &control.each {
        on_each(registry, locator, index, step, each, context, last_window, foreground_fallback).await
    } else if !control.repeats() {
        if step.does_something() {
            run_step(registry, locator, index, step, context, last_window, foreground_fallback).await
        } else {
            fine(index, label, String::new(), json!({}))
        }
    } else {
        repeat(registry, locator, index, step, &control, context, last_window, foreground_fallback).await
    };
    if outcome.ok && !expect.is_empty() {
        let place = place(context, last_window);
        match hold(locator, &expect, &place, false, context, last_window).await {
            Ok(checked) => {
                outcome.line.push_str(&format!("; {} check(s) held", checked.len()));
                outcome.report["expect"] = Value::Array(checked);
            }
            Err((checked, code, message)) => {
                let mut report = outcome.report;
                let message = format!("after {} time(s): {message}", report["times"]);
                report["expect"] = Value::Array(checked);
                return failure(index, label, Phase::Expect, code, message, report);
            }
        }
    }
    if let (Some(query), true) = (&control.read, outcome.ok) {
        match locator.rows(&place(context, last_window), query).await {
            Ok((window, rows)) => {
                *last_window = Some(window);
                let (rows, cut) = clip(rows);
                outcome.rows = Some(Content::text(format!(
                    "Step {} read{}:\n{rows}{}",
                    index + 1,
                    if query.is_empty() { String::new() } else { format!(" \"{query}\"") },
                    if cut { "\n(cut: read with a text the rows contain)" } else { "" },
                )));
            }
            Err(miss) => {
                return failure(index, label, Phase::Read, miss.code, miss.message, outcome.report);
            }
        }
    }
    outcome
}

/// Run the action until the check holds, at most `times` times; without a
/// check, exactly that often.
#[allow(clippy::too_many_arguments)]
async fn repeat(
    registry: &ToolRegistry,
    locator: &Locator<'_>,
    index: usize,
    step: Step,
    control: &Control,
    context: &mut WindowSpec,
    last_window: &mut Option<Window>,
    foreground_fallback: bool,
) -> StepOutcome {
    let label = step.label();
    let most = control.times.unwrap_or(DEFAULT_TIMES);
    let mut done = 0;
    let mut last: Option<StepOutcome> = None;
    loop {
        if let Some(check) = &control.until {
            let mut check = check.clone();
            if done == 0 {
                check.timeout = Duration::ZERO;
            }
            match locator.check(&check, &place(context, last_window)).await {
                Ok(_) if done == 0 => {
                    return fine(index, label, format!("not needed: {} already", check.describe()), json!({"times": 0}));
                }
                Ok(_) => break,
                Err(miss) if done >= most || !miss.worth_waiting() => {
                    return failure(
                        index,
                        label,
                        Phase::Until,
                        miss.code,
                        format!("after {done} time(s): {}", miss.message),
                        json!({"times": done}),
                    );
                }
                Err(_) => {}
            }
        } else if done >= most {
            break;
        }
        if locator.out_of_time() {
            return failure(
                index,
                label,
                Phase::Budget,
                "time_budget",
                format!("the batch used its time after {done} time(s) of this step"),
                json!({"times": done}),
            );
        }
        let outcome =
            run_step(registry, locator, index, step.clone(), context, last_window, foreground_fallback).await;
        done += 1;
        if !outcome.ok {
            return StepOutcome { line: format!("{} (time {done})", outcome.line), ..outcome };
        }
        last = Some(outcome);
    }
    let mut outcome = last.expect("a step that repeats ran at least once");
    outcome.report["times"] = json!(done);
    outcome.line.push_str(&format!(" ({done} time(s))"));
    outcome
}

/// Run the action once on every element like its target, in the order of the
/// window. They are found once, before the first: an action may move or remove
/// the others, and a list can grow while it is worked through.
#[allow(clippy::too_many_arguments)]
async fn on_each(
    registry: &ToolRegistry,
    locator: &Locator<'_>,
    index: usize,
    step: Step,
    each: &Each,
    context: &mut WindowSpec,
    last_window: &mut Option<Window>,
    foreground_fallback: bool,
) -> StepOutcome {
    let label = step.label();
    let action = step.action.as_ref().expect("checked when the step was read");
    let window = if action.window.is_empty() { place(context, last_window) } else { action.window.clone() };
    let found = match locator.every(&window, &action.element, each.state.as_ref(), action.find_timeout).await {
        Ok(found) => found,
        Err(miss) => return failure(index, label, Phase::Find, miss.code, miss.message, json!({})),
    };
    let all = found.len();
    if all == 0 {
        return fine(index, label, format!("no {} is like that", action.element.describe()), json!({"times": 0}));
    }
    let mut last = None;
    for (done, found) in found.into_iter().take(MAX_TIMES as usize).enumerate() {
        let mut step = step.clone();
        let action = step.action.as_mut().expect("as above");
        action.element = Default::default();
        action.window = Default::default();
        if let Some(args) = action.args.as_object_mut() {
            args.insert("pid".into(), json!(found.window.pid));
            args.insert("window_id".into(), json!(found.window.window_id));
            args.insert("element_token".into(), json!(found.token()));
        }
        *last_window = Some(found.window.clone());
        let outcome = if locator.out_of_time() {
            failure(index, label, Phase::Budget, "time_budget", "the batch used its time".into(), json!({}))
        } else {
            run_step(registry, locator, index, step, context, last_window, foreground_fallback).await
        };
        if !outcome.ok {
            let mut outcome = outcome;
            outcome.report["times"] = json!(done);
            outcome.line.push_str(&format!(" (on {}, after {done} of {all})", found.describe()));
            return outcome;
        }
        last = Some(outcome);
    }
    let mut outcome = last.expect("there was at least one");
    let done = all.min(MAX_TIMES as usize);
    outcome.report["times"] = json!(done);
    outcome.line = format!("{}. {label} ok on {done} of {all}{}", index + 1, if done < all { ": run it again for the rest" } else { "" });
    outcome
}

/// Where a check looks that names no window.
fn place(context: &WindowSpec, last: &Option<Window>) -> WindowSpec {
    match last {
        Some(window) if context.is_empty() => WindowSpec {
            pid: Some(window.pid),
            window_id: Some(window.window_id),
            ..Default::default()
        },
        _ => context.clone(),
    }
}

fn fine(index: usize, label: &str, note: String, mut report: Value) -> StepOutcome {
    report["index"] = json!(index);
    report["tool"] = json!(label);
    report["ok"] = json!(true);
    report["message"] = json!(note);
    let note = if note.is_empty() { String::new() } else { format!(": {note}") };
    StepOutcome { line: format!("{}. {label} ok{note}", index + 1), report, ok: true, rows: None }
}

/// The start of `text`, by whole lines, and whether something was left out.
fn clip(text: String) -> (String, bool) {
    if text.len() <= READ_CHARS {
        return (text, false);
    }
    let end = text.char_indices().map(|(at, _)| at).take_while(|at| *at <= READ_CHARS).last().unwrap_or(0);
    let end = text[..end].rfind('\n').unwrap_or(end);
    (text[..end].to_owned(), true)
}
