//! Browser-consumable transcript detail surfaces.
//!
//! This module is the exact oracle-derived view-model and SSR tree owner for
//! the two browser transcript detail surfaces:
//!
//! 1. Bash/shell tool detail rows (`ui-tool/toolviews/bash-sample.tsx` over
//!    `ui-primitives/TerminalBlock.tsx`): terminal-style card display, Copy
//!    control, Inspect action, oracle expanded/collapsed behavior, and the
//!    bounded IN/OUT fallback exactly where the oracle retains it (execution
//!    errors, persistent shells, spill previews, background launches).
//! 2. Transcript message action chrome
//!    (`ui-chat/chat/MessageIconActions.tsx` with the message-feedback
//!    Like/Dislike pair): copy/branch/like/dislike actions and the exact
//!    date-aware clock positioning for user (`clock="start"`) and assistant
//!    turn-tail (`clock="end"`) rows.
//!
//! Everything here is renderer-independent data plus `BrowserViewNode` trees;
//! the browser mount lane lowers the trees, binds the documented
//! `data-action` gestures, and installs [`BASH_DETAIL_CSS`] /
//! [`MESSAGE_ACTIONS_CSS`] beside the shell stylesheet. GPUI rendering is
//! untouched: the native adapters continue to consume the same pure models in
//! `dsh-client-ui-tool` directly.

use dsh_client_ui_primitives::units::u129b::terminal::{
    TerminalSnapshot, head_tail_cap, prompt_label, run_state, status_text, visible_terminal_lines,
};
use dsh_client_ui_tool::units::u127a::{
    RunningPhase, RunningToolCall, ToolArgs, ToolCallBlock, ToolCallHead, ToolContentBlock,
    ToolResultNode, format_tool_body, is_statusless_shell_call, terminal_card_model,
    terminal_exit_label, terminal_failed,
};
use dsh_client_ui_tool::units::u127d::terminal::{
    is_background_shell_call, is_settled_persistent_shell_call,
};
use serde_json::Value;

use crate::leptos::BrowserViewNode;
use crate::units::u115a::locale::{common_t, t as chat_t};
use crate::units::u116b::chrome::format_message_clock;

/// Oracle `ToolRowState` row lifecycle used by summary styling and status text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BashRowState {
    Preparing,
    Running,
    Ok,
    Error,
    Stopped,
}

impl BashRowState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preparing => "preparing",
            Self::Running => "running",
            Self::Ok => "ok",
            Self::Error => "error",
            Self::Stopped => "stopped",
        }
    }
}

/// Flattened wire facts the browser projection retains for one tool call.
#[derive(Clone, Debug)]
pub struct BashRowInput {
    pub call_id: String,
    pub parent_call_id: Option<String>,
    pub name: String,
    /// Raw JSON arguments exactly as the call event carried them.
    pub arguments: String,
    /// Flattened result text; empty while running or when the call produced none.
    pub result_text: String,
    /// The settled result was an execution error (`isError`).
    pub is_error: bool,
    /// Projection phase: `preparing`, `running`, `completed`, or `failed`.
    pub phase: String,
    /// Result metadata (carries the recorded absolute `cwd` when present).
    pub meta: Option<Value>,
    /// Session workspace root for workdir resolution.
    pub session_cwd: Option<String>,
}

impl BashRowInput {
    /// Rebuild the ui-tool pure block so every oracle derivation applies verbatim.
    pub fn tool_block(&self) -> ToolCallBlock {
        let settled = self.phase == "completed" || self.phase == "failed";
        if settled {
            ToolCallBlock::Result(ToolResultNode {
                kind: "tool-result".to_string(),
                seq: 0,
                time: 0,
                call_id: self.call_id.clone(),
                parent_call_id: self.parent_call_id.clone(),
                name: self.name.clone(),
                args: ToolArgs::from_text(self.arguments.clone()),
                call: Some(ToolCallHead {
                    name: self.name.clone(),
                    args_raw: self.arguments.clone(),
                }),
                call_time: Some(0),
                content: if self.result_text.is_empty() {
                    Vec::new()
                } else {
                    vec![ToolContentBlock::text(self.result_text.clone())]
                },
                is_error: self.is_error,
                error: None,
                meta: self.meta.clone(),
                sub_calls: Vec::new(),
            })
        } else {
            ToolCallBlock::Running(RunningToolCall {
                phase: if self.phase == "preparing" {
                    RunningPhase::Preparing
                } else {
                    RunningPhase::Start
                },
                call_id: self.call_id.clone(),
                parent_call_id: self.parent_call_id.clone(),
                name: self.name.clone(),
                args: ToolArgs::from_text(self.arguments.clone()),
                args_raw: Some(self.arguments.clone()),
                sub_calls: Vec::new(),
            })
        }
    }
}

fn first_line(text: &str) -> String {
    text.split_once('\n')
        .map(|(first, _)| first)
        .unwrap_or(text)
        .to_string()
}

/// Oracle English fallback for `terminal.*` keys, which the oracle sources
/// from the conversation locale rather than the chat dictionary. Values are
/// copied verbatim from ui-conversation locales.ts.
fn oracle_fallback(key: &str) -> Option<&'static str> {
    Some(match key {
        "terminal.signal" => "signal {signal}",
        "terminal.exitCode" => "exit code {code}",
        "terminal.noExitCode" => "no exit code",
        "terminal.commandLine" => "Command line {n}",
        "terminal.running" => "Running",
        "terminal.failed" => "Failed",
        "terminal.done" => "Done",
        "terminal.noOutput" => "No output",
        "terminal.collapseAria" => "Collapse output",
        "terminal.expandAria" => "Expand the remaining {n} output lines",
        "terminal.expandRest" => "\u{2026} {n} more lines",
        "terminal.sendInput" => "(send input)",
        "terminal.session" => "Terminal {sessionId}",
        "tool.title.bash" => "Bash",
        "row.input" => "IN",
        "row.output" => "OUT",
        "row.inspect" => "Inspect",
        "row.preparing" => "Preparing tool call",
        "row.commandArguments" => "Command arguments",
        "bash.running" => "Running",
        "bash.failed" => "Failed",
        "bash.stopped" => "Stopped",
        "copy" => "Copy",
        "copied" => "Copied",
        "action.like" => "Good response",
        "action.likeActive" => "Remove rating",
        "action.dislike" => "Bad response",
        "action.dislikeActive" => "Remove rating",
        "message.branch" => "Branch into a new conversation",
        "message.branchUnavailable" => "Available only on the last message of a completed turn",
        _ => return None,
    })
}

fn tr(key: &str) -> String {
    let resolved = chat_t(dsh_ui_prelude::Locale::En, key);
    if resolved == format!("chat:{key}") {
        if let Some(fallback) = oracle_fallback(key) {
            return fallback.to_string();
        }
    }
    resolved
}

fn trp(key: &str, params: &[(&str, String)]) -> String {
    let resolved = crate::units::u115a::locale::t_with(dsh_ui_prelude::Locale::En, key, params);
    if resolved == format!("chat:{key}") {
        if let Some(fallback) = oracle_fallback(key) {
            let mut out = fallback.to_string();
            for (name, value) in params {
                out = out.replace(&format!("{{{name}}}"), value);
            }
            return out;
        }
    }
    resolved
}

fn translate(key: &str, params: &[(&str, String)]) -> String {
    if params.is_empty() {
        tr(key)
    } else {
        trp(key, params)
    }
}

/// The oracle expanded-body content of one bash row.
#[derive(Clone, Debug, PartialEq)]
pub enum BashRowBody {
    /// Terminal-card material: the shell command surface replaces raw IN/OUT.
    Terminal(TerminalCardView),
    /// Bounded IN/OUT fallback retained for execution errors, persistent
    /// shells, spill previews, and background launches.
    GenericIo {
        input: Option<String>,
        output: Option<String>,
        /// Background launches render the input as a command, not plain text.
        command_input: bool,
        error_tone: bool,
    },
}

/// Localized terminal card ready for browser rendering.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalCardView {
    pub command: String,
    pub cwd: Option<String>,
    pub output: Option<String>,
    /// `Some(None)` is the oracle `exitCode: null` state: settled without one.
    pub exit_code: Option<Option<i64>>,
    pub signal: Option<String>,
    pub running: bool,
    pub background: bool,
    pub description: Option<String>,
}

/// Oracle exit-label derivation over the corrected failure predicate: signal
/// first, then a numeric code, then the settled-without-exit-code state.
fn terminal_exit_label_oracle(
    model: &dsh_client_ui_tool::units::u127a::TerminalCardModel,
    t: &dyn Fn(&str, &[(&str, String)]) -> String,
) -> Option<String> {
    if let Some(signal) = &model.card.signal {
        return Some(translate("terminal.signal", &[("signal", signal.clone())]));
    }
    match model.card.exit_code {
        Some(Some(code)) => Some(translate(
            "terminal.exitCode",
            &[("code", code.to_string())],
        )),
        Some(None) | None => Some(translate("terminal.noExitCode", &[])),
    }
}

/// Complete oracle bash-row view state for one tool call.
#[derive(Clone, Debug, PartialEq)]
pub struct BashRowView {
    pub state: BashRowState,
    pub status_a11y: Option<String>,
    pub title: String,
    pub summary: String,
    pub error_summary: bool,
    pub stopped_summary: bool,
    pub exit_label: Option<String>,
    pub running: bool,
    pub expandable: bool,
    pub body: Option<BashRowBody>,
}

/// Derive the exact oracle BashRow state from flattened browser wire facts.
///
/// This reproduces `bash-sample.tsx`: the terminal card is derived from the
/// raw call/result, an exit failure inside a successful call still flips the
/// row to `error`, the summary prefers the localized terminal description,
/// and the generic IN/OUT body survives exactly where the oracle keeps it.
pub fn bash_row_view(input: &BashRowInput) -> BashRowView {
    let block = input.tool_block();
    let terminal_model = terminal_card_model(&block, input.session_cwd.as_deref());
    let tfn = |key: &str, params: &[(&str, String)]| translate(key, params);
    let exit_label = terminal_model.as_ref().and_then(|model| {
        if model.card.background == Some(true) || model.card.running {
            return None;
        }
        // Oracle: failed when exitCode is present-and-nonzero, null, or a signal
        // exists. u127a terminal_failed misses the null-exit case, so the exact
        // oracle predicate is reproduced here.
        let oracle_failed = match model.card.exit_code {
            Some(Some(code)) => code != 0,
            Some(None) => true,
            None => false,
        } || model.card.signal.is_some();
        if !oracle_failed {
            return None;
        }
        terminal_exit_label_oracle(model, &tfn)
    });
    let base_state = match input.phase.as_str() {
        "preparing" => BashRowState::Preparing,
        "running" => BashRowState::Running,
        "completed" | "failed" if input.is_error => BashRowState::Error,
        "completed" | "failed" => BashRowState::Ok,
        _ => BashRowState::Running,
    };
    // Exit failures are result data even when the tool call itself succeeds.
    let state =
        if base_state == BashRowState::Ok && terminal_model.as_ref().is_some_and(terminal_failed) {
            BashRowState::Error
        } else {
            base_state
        };
    let status_a11y = match state {
        BashRowState::Preparing => Some(tr("row.preparing")),
        BashRowState::Running => Some(tr("bash.running")),
        BashRowState::Error => Some(tr("bash.failed")),
        BashRowState::Stopped => Some(tr("bash.stopped")),
        BashRowState::Ok => None,
    };
    let background = is_background_shell_call(&block);
    let generic_body = terminal_model.is_none()
        && (state == BashRowState::Error
            || is_settled_persistent_shell_call(&block)
            || is_statusless_shell_call(&block)
            || background)
        && (!input.arguments.is_empty() || !input.result_text.is_empty());
    let expandable = terminal_model.is_some() || generic_body;

    // Summary derivation: oracle `toolRowModel` prefers description/command for
    // the bash variant; error rows replace it with the first output line.
    let normal_summary = derive_bash_summary(terminal_model.as_ref(), input, &tfn);
    let settlement_line = if exit_label.is_some() {
        None
    } else if state == BashRowState::Error {
        Some(error_summary(input).unwrap_or_else(|| normal_summary.clone()))
    } else if state == BashRowState::Stopped {
        Some(tr("bash.stopped"))
    } else {
        None
    };
    let summary = settlement_line.clone().unwrap_or(normal_summary);
    let running = state == BashRowState::Running || state == BashRowState::Preparing;

    let body = if terminal_model.is_some() {
        let localized = dsh_client_ui_tool::units::u127a::localize_terminal_card_model(
            terminal_model.as_ref().expect("checked"),
            &tfn,
        );
        Some(BashRowBody::Terminal(TerminalCardView {
            command: localized.command,
            cwd: localized.card.cwd,
            output: localized.card.output,
            exit_code: localized.card.exit_code,
            signal: localized.card.signal,
            running: localized.card.running,
            background: localized.card.background == Some(true),
            description: localized.description,
        }))
    } else if generic_body {
        let variant = dsh_client_ui_tool::units::u127a::classify_tool(&input.name);
        let body_input = if input.arguments.is_empty() {
            None
        } else {
            format_tool_body(variant, &input.arguments)
        };
        let output = if input.result_text.is_empty() {
            None
        } else {
            Some(input.result_text.clone())
        };
        Some(BashRowBody::GenericIo {
            input: body_input,
            output,
            command_input: background,
            error_tone: state == BashRowState::Error,
        })
    } else {
        None
    };

    BashRowView {
        state,
        status_a11y,
        title: tr("tool.title.bash"),
        summary,
        error_summary: exit_label.is_none() && state == BashRowState::Error,
        stopped_summary: exit_label.is_none() && state == BashRowState::Stopped,
        exit_label,
        running,
        expandable,
        body,
    }
}

fn derive_bash_summary(
    terminal_model: Option<&dsh_client_ui_tool::units::u127a::TerminalCardModel>,
    input: &BashRowInput,
    tfn: &dyn Fn(&str, &[(&str, String)]) -> String,
) -> String {
    if let Some(model) = terminal_model {
        let localized = dsh_client_ui_tool::units::u127a::localize_terminal_card_model(model, tfn);
        if let Some(description) = localized.description {
            return description;
        }
    }
    // Oracle deriveSummary for the bash variant: description, then command,
    // then the first non-empty string argument, then the raw first line.
    if let Ok(Value::Object(args)) = serde_json::from_str::<Value>(&input.arguments) {
        for key in ["description", "command"] {
            if let Some(value) = args
                .get(key)
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
            {
                return first_line(value);
            }
        }
        for value in args.values() {
            if let Some(text) = value.as_str().filter(|v| !v.is_empty()) {
                return first_line(text);
            }
        }
    }
    first_line(&input.arguments)
}

fn error_summary(input: &BashRowInput) -> Option<String> {
    if input.result_text.is_empty() {
        return None;
    }
    Some(first_line(&input.result_text))
}

// ---------------------------------------------------------------------------
// SSR tree renderers (oracle DOM structure, geometry classes carry the
// Rust clone's module prefixes: `bsh-` bash-sample, `trm-` TerminalBlock,
// `mia-` MessageIconActions, `fdb-` MessageFeedbackActions).
// ---------------------------------------------------------------------------

fn svg_icon(view_box: &str, stroke_width: &str, paths: &str) -> BrowserViewNode {
    let mut svg = BrowserViewNode::element("svg")
        .attr("viewBox", view_box)
        .attr("fill", "none")
        .attr("aria-hidden", "true");
    if !stroke_width.is_empty() {
        svg = svg.attr("stroke-width", stroke_width);
    }
    for path in paths.split("</path>") {
        let path = path.trim();
        if path.is_empty() {
            continue;
        }
        let d = path
            .split_once("d=\"")
            .and_then(|(_, rest)| rest.split_once('\"').map(|(d, _)| d));
        if let Some(d) = d {
            let fill = if path.contains("fill=\"currentColor\"") {
                "currentColor"
            } else {
                "none"
            };
            let mut node = BrowserViewNode::element("path")
                .attr("vector-effect", "non-scaling-stroke")
                .attr("d", d)
                .attr("stroke", "currentColor");
            if fill == "currentColor" {
                node = node.attr("fill", "currentColor");
            }
            svg = svg.child(node);
        }
    }
    svg
}

/// Exact oracle `api-outline` bash glyph.
pub fn bash_icon() -> BrowserViewNode {
    svg_icon(
        "0 0 16 16",
        "1",
        "<path d=\"M2 3L7 8L2 13\" stroke=\"currentColor\"></path><path d=\"M9 13H14\" stroke=\"currentColor\"></path>",
    )
}

/// Exact oracle `chevron-down-outline` glyph.
pub fn chevron_down_icon() -> BrowserViewNode {
    svg_icon(
        "1 1 14 14",
        "1",
        "<path d=\"M4 6L7.29289 9.29289C7.68342 9.68342 8.31658 9.68342 8.70711 9.29289L12 6\" stroke=\"currentColor\"></path>",
    )
}

/// Exact oracle `chevron-up-outline` glyph.
pub fn chevron_up_icon() -> BrowserViewNode {
    svg_icon(
        "1 1 14 14",
        "1",
        "<path d=\"M12 10L8.70711 6.70711C8.31658 6.31658 7.68342 6.31658 7.29289 6.70711L4 10\" stroke=\"currentColor\"></path>",
    )
}

/// Exact oracle `inspect-outline` glyph.
pub fn inspect_icon() -> BrowserViewNode {
    svg_icon(
        "0 0 16 16",
        "1",
        "<path d=\"M4.67398 4.25061L1.36094 7.86484C1.29085 7.9413 1.29085 8.05866 1.36094 8.13513L4.67398 11.7494\" stroke=\"currentColor\"></path><path d=\"M11.3262 4.25061L14.6392 7.86484C14.7093 7.9413 14.7093 8.05866 14.6392 8.13513L11.3262 11.7494\" stroke=\"currentColor\"></path><path d=\"M9.56222 3.62573L6.43774 12.3743\" stroke=\"currentColor\"></path>",
    )
}

/// Exact oracle `copy-outline` glyph.
pub fn copy_icon() -> BrowserViewNode {
    let mut svg = BrowserViewNode::element("svg")
        .attr("viewBox", "0 0 16 16")
        .attr("fill", "none")
        .attr("aria-hidden", "true");
    svg = svg.child(
        BrowserViewNode::element("rect")
            .attr("vector-effect", "non-scaling-stroke")
            .attr("x", "1.52075")
            .attr("y", "4.07373")
            .attr("width", "10.3932")
            .attr("height", "10.3932")
            .attr("rx", "2")
            .attr("stroke", "currentColor"),
    );
    svg.child(BrowserViewNode::element("path").attr("d", "M11.9792 1.53296C13.36 1.53296 14.4792 2.65225 14.4792 4.03296V9.42847C14.4792 10.3756 13.9521 11.1987 13.1755 11.6228V10.3298C13.3652 10.0787 13.4792 9.7674 13.4792 9.42847V4.03296C13.4792 3.20453 12.8077 2.53296 11.9792 2.53296H6.58374C6.27966 2.53301 5.99684 2.6235 5.7605 2.77905H4.42358C4.85652 2.03463 5.66056 1.53304 6.58374 1.53296H11.9792Z").attr("fill", "currentColor"))
}

/// Exact oracle `check-outline` glyph (copied confirmation).
pub fn check_icon() -> BrowserViewNode {
    svg_icon(
        "0 0 16 16",
        "1",
        "<path d=\"M2.25 8.5L5.49732 11.7473C5.90519 12.1552 6.57263 12.1344 6.95426 11.7018L13.75 4\" stroke=\"currentColor\"></path>",
    )
}

const LIKE_PATH: &str = "M13.537 8.12098L12.3983 12.8455C12.1818 13.7438 11.378 14.3769 10.454 14.3769L9.35595 14.3769H7.43799H5.16577C3.50892 14.3769 2.16577 13.0337 2.16577 11.3769V7.88668C2.16577 7.33439 2.61349 6.88668 3.16577 6.88668H4.02665C5.84943 6.88668 7.38083 3.28711 7.67689 2.54578C7.71259 2.45639 7.73501 2.36373 7.77922 2.27824C7.86506 2.11221 8.08228 1.87578 8.59039 2.07775C10.3291 2.76886 9.23144 6.04071 8.96955 6.75058C8.94502 6.81707 8.99495 6.88668 9.06581 6.88668H12.5648C13.2119 6.88668 13.6886 7.49192 13.537 8.12098Z";
const DISLIKE_PATH: &str = "M2.46302 8.06749L3.60171 3.34299C3.81822 2.44467 4.62196 1.81162 5.546 1.8116L6.64406 1.81158L8.56202 1.81158L10.8342 1.81158C12.4911 1.81158 13.8342 3.15473 13.8342 4.81158L13.8342 8.3018C13.8342 8.85408 13.3865 9.3018 12.8342 9.3018L11.9734 9.3018C10.1506 9.3018 8.61918 12.9014 8.32311 13.6427C8.28741 13.7321 8.26499 13.8247 8.22078 13.9102C8.13494 14.0763 7.91772 14.3127 7.40961 14.1107C5.67089 13.4196 6.76856 10.1478 7.03045 9.43789C7.05498 9.37141 7.00505 9.3018 6.93419 9.3018L3.43519 9.3018C2.78811 9.3018 2.31141 8.69656 2.46302 8.06749Z";

/// Oracle like glyph; filled when the rating is recorded.
pub fn like_icon(filled: bool) -> BrowserViewNode {
    let node = BrowserViewNode::element("path")
        .attr("vector-effect", "non-scaling-stroke")
        .attr("d", LIKE_PATH)
        .attr("stroke", "currentColor");
    let node = if filled {
        node.attr("fill", "currentColor")
    } else {
        node
    };
    BrowserViewNode::element("svg")
        .attr("viewBox", "0 0 16 16")
        .attr("fill", "none")
        .attr("aria-hidden", "true")
        .child(node)
}

/// Oracle dislike glyph; filled when the rating is recorded.
pub fn dislike_icon(filled: bool) -> BrowserViewNode {
    let node = BrowserViewNode::element("path")
        .attr("vector-effect", "non-scaling-stroke")
        .attr("d", DISLIKE_PATH)
        .attr("stroke", "currentColor");
    let node = if filled {
        node.attr("fill", "currentColor")
    } else {
        node
    };
    BrowserViewNode::element("svg")
        .attr("viewBox", "0 0 16 16")
        .attr("fill", "none")
        .attr("aria-hidden", "true")
        .child(node)
}

/// Exact oracle `branch-outline` glyph.
pub fn branch_icon() -> BrowserViewNode {
    let mut svg = BrowserViewNode::element("svg")
        .attr("viewBox", "0 0 16 16")
        .attr("fill", "none")
        .attr("aria-hidden", "true");
    for d in [
        "M1.01503 8.0001L5.6964 8.0001C6.41913 8.0001 6.78049 8.0001 7.12115 7.91951C7.4232 7.84804 7.71233 7.73014 7.97821 7.57C8.27809 7.38939 8.5364 7.13669 9.05303 6.63129L11.3281 4.40564",
        "M1.01221 7.9999L5.6964 7.9999C6.41913 7.9999 6.78049 7.9999 7.12115 8.08049C7.4232 8.15196 7.71233 8.26986 7.97821 8.43C8.27809 8.61061 8.5364 8.86331 9.05303 9.36871L11.3281 11.5944",
    ] {
        svg = svg.child(
            BrowserViewNode::element("path")
                .attr("vector-effect", "non-scaling-stroke")
                .attr("d", d)
                .attr("stroke", "currentColor"),
        );
    }
    svg.child(
        BrowserViewNode::element("circle")
            .attr("vector-effect", "non-scaling-stroke")
            .attr("cx", "12.4502")
            .attr("cy", "3.3079")
            .attr("r", "1.56962")
            .attr("stroke", "currentColor"),
    )
}

fn labels() -> TerminalLabelsView {
    TerminalLabelsView {
        no_exit_code: tr("terminal.noExitCode"),
        running: tr("terminal.running"),
        failed: tr("terminal.failed"),
        done: tr("terminal.done"),
        copy: tr("copy"),
        copied: tr("copied"),
        no_output: tr("terminal.noOutput"),
        collapse: tr("collapse"),
    }
}

/// Copy subset the terminal renderer needs; full label construction lives in
/// ui-tool (`terminal_block_labels`) for the closure-carrying primitive seat.
struct TerminalLabelsView {
    no_exit_code: String,
    running: String,
    failed: String,
    done: String,
    copy: String,
    copied: String,
    no_output: String,
    collapse: String,
}

/// Render the oracle TerminalBlock body lines with the head/tail cap. The bash
/// row passes `max_lines = Infinity`, so `expanded` only matters for hosts that
/// rebind the cap; the derivation stays the oracle arithmetic regardless.
fn terminal_output_lines(
    output: &str,
    max_lines: f64,
    expanded: bool,
) -> (Vec<String>, bool, f64, Vec<String>) {
    let lines = visible_terminal_lines(output);
    let plain: Vec<String> = lines
        .iter()
        .map(|line| {
            line.iter()
                .map(|span| span.text.clone())
                .collect::<String>()
        })
        .collect();
    let cap = head_tail_cap(plain.len(), max_lines, expanded);
    if cap.capped {
        let head = plain[..cap.head_lines as usize].to_vec();
        let tail = plain[plain.len() - cap.tail_lines as usize..].to_vec();
        (head, true, cap.hidden, tail)
    } else {
        (plain, false, cap.hidden, Vec::new())
    }
}

/// Render the oracle TerminalBlock as a browser tree. Interactions bind through
/// `data-action`: `terminal-copy` copies the raw output (or override),
/// `terminal-toggle` flips the capped-line expansion.
pub fn terminal_block_view(card: &TerminalCardView, copy_text: Option<&str>) -> BrowserViewNode {
    let lbl = labels();
    let output = card.output.clone().unwrap_or_default();
    let lines = visible_terminal_lines(&output);
    let empty = lines
        .iter()
        .all(|line| line.iter().all(|span| span.text.trim().is_empty()));
    let status = if card.background {
        None
    } else {
        status_text(
            card.exit_code.map(|code| code.map(|c| c as f64)),
            card.signal.as_deref(),
            &terminal_primitive_labels(&lbl),
        )
    };
    let state = run_state(
        card.running,
        card.exit_code.map(|code| code.map(|c| c as f64)),
        card.signal.as_deref(),
        &terminal_primitive_labels(&lbl),
    );
    let show_state = !card.background || card.running;
    let body = !card.background && (!card.running || !empty);
    let command_body = card.command.strip_suffix('\n').unwrap_or(&card.command);
    let command_lines: Vec<&str> = command_body.split('\n').collect();

    let state_name = match state.state {
        dsh_client_ui_primitives::units::u129b::terminal::TerminalRunState::Ongoing => "ongoing",
        dsh_client_ui_primitives::units::u129b::terminal::TerminalRunState::Error => "error",
        dsh_client_ui_primitives::units::u129b::terminal::TerminalRunState::Done => "done",
    };

    let mut prompt = BrowserViewNode::element("div").attr("class", "trm-prompt");
    if show_state {
        prompt = prompt.child(
            BrowserViewNode::element("span")
                .attr("class", "trm-runStateLabel")
                .attr("data-terminal-state-label", "")
                .child(BrowserViewNode::text(state.label.clone())),
        );
    }
    for (index, line) in command_lines.iter().enumerate() {
        let mut row = BrowserViewNode::element("div").attr("class", "trm-promptLine");
        if index == 0 && show_state {
            row = row.child(
                BrowserViewNode::element("span")
                    .attr("class", "trm-runState")
                    .attr("data-state", state_name)
                    .attr("aria-hidden", "true"),
            );
        }
        let prompt_text = if index > 0 || card.cwd.is_none() {
            "$".to_string()
        } else {
            prompt_label(card.cwd.as_deref().unwrap_or(""), None)
        };
        row = row.child(
            BrowserViewNode::element("span")
                .attr("class", "trm-cwd")
                .attr("data-terminal-prompt", "")
                .child(BrowserViewNode::text(prompt_text)),
        );
        row = row.child(
            BrowserViewNode::element("span")
                .attr("class", "trm-command")
                .attr("role", "button")
                .attr(
                    "aria-label",
                    trp("terminal.commandLine", &[("n", (index + 1).to_string())]),
                )
                .child(BrowserViewNode::text((*line).to_string())),
        );
        prompt = prompt.child(row);
    }

    let mut header = BrowserViewNode::element("div")
        .attr("class", "trm-header")
        .attr("data-terminal-banner", "")
        .child(prompt);
    if let Some(status) = &status {
        header = header.child(
            BrowserViewNode::element("span")
                .attr("class", "trm-status")
                .child(BrowserViewNode::text(status.clone())),
        );
    }
    let copy_visible = copy_text.is_some() || (!card.background && !card.running && !empty);
    if copy_visible {
        header = header.child(
            BrowserViewNode::element("button")
                .attr("type", "button")
                .attr("class", "trm-copyButton")
                .attr("data-action", "terminal-copy")
                .child(BrowserViewNode::text(lbl.copy.clone())),
        );
    }

    let mut block = BrowserViewNode::element("div").attr("class", "trm-block bsh-terminal");
    block = block.attr("data-terminal", "");
    if card.running {
        block = block.attr("data-running", "");
    }
    if body {
        block = block.attr("data-body", "");
    }
    block = block.child(header);

    if body {
        if empty {
            block = block.child(
                BrowserViewNode::element("div")
                    .attr("class", "trm-empty")
                    .child(BrowserViewNode::text(lbl.no_output.clone())),
            );
        } else {
            let (head, capped, hidden, tail) = terminal_output_lines(&output, f64::INFINITY, false);
            let mut out = BrowserViewNode::element("div")
                .attr("class", "trm-output")
                .attr("data-terminal-output", "");
            for line in head {
                out = out.child(
                    BrowserViewNode::element("div")
                        .attr("class", "trm-line")
                        .child(BrowserViewNode::text(line)),
                );
            }
            if capped && hidden > 0.0 {
                out = out.child(
                    BrowserViewNode::element("button")
                        .attr("type", "button")
                        .attr("class", "trm-expand")
                        .attr("data-action", "terminal-toggle")
                        .attr("aria-expanded", "false")
                        .child(BrowserViewNode::text(trp(
                            "terminal.expandRest",
                            &[("n", (hidden as usize).to_string())],
                        ))),
                );
            }
            for line in tail {
                out = out.child(
                    BrowserViewNode::element("div")
                        .attr("class", "trm-line")
                        .child(BrowserViewNode::text(line)),
                );
            }
            block = block.child(out);
        }
    }
    block
}

fn terminal_primitive_labels(
    lbl: &TerminalLabelsView,
) -> dsh_client_ui_primitives::units::u129b::terminal::TerminalBlockLabels {
    use dsh_client_ui_primitives::units::u129b::terminal::TerminalBlockLabels;
    use std::rc::Rc;
    TerminalBlockLabels {
        command_line: Rc::new(|line| trp("terminal.commandLine", &[("n", line.to_string())])),
        signal: Rc::new(|signal| trp("terminal.signal", &[("signal", signal)])),
        exit_code: Rc::new(|code| trp("terminal.exitCode", &[("code", (code as i64).to_string())])),
        no_exit_code: lbl.no_exit_code.clone(),
        running: lbl.running.clone(),
        failed: lbl.failed.clone(),
        done: lbl.done.clone(),
        copy: lbl.copy.clone(),
        copied: lbl.copied.clone(),
        no_output: lbl.no_output.clone(),
        collapse_aria: tr("terminal.collapseAria"),
        collapse: lbl.collapse.clone(),
        expand_aria: Rc::new(|hidden| trp("terminal.expandAria", &[("n", hidden.to_string())])),
        expand: Rc::new(|hidden| trp("terminal.expandRest", &[("n", hidden.to_string())])),
    }
}

/// Render the exact oracle BashRow tree for one derived view. `open` is the
/// disclosure state the host owns (collapsed at rest); all gestures bind
/// through `data-action` (`bash-toggle`, `bash-inspect`, `terminal-copy`).
pub fn bash_row_component(view: &BashRowView, open: bool, inspectable: bool) -> BrowserViewNode {
    let expanded_open = open && view.expandable;
    let mut root = BrowserViewNode::element("div")
        .attr("class", "bsh-root")
        .attr("data-sample", "bash")
        .attr("data-variant", "bash")
        .attr("data-state", view.state.as_str());
    if view.expandable {
        root = root
            .attr("data-expandable", "")
            .attr("role", "button")
            .attr("tabindex", "0")
            .attr(
                "aria-expanded",
                if expanded_open { "true" } else { "false" },
            )
            .attr("data-action", "bash-toggle");
    }

    let leading = if expanded_open {
        BrowserViewNode::element("span")
            .attr("class", "bsh-leading")
            .child(chevron_up_icon())
    } else if view.expandable {
        BrowserViewNode::element("span")
            .attr("class", "bsh-leading")
            .child(
                BrowserViewNode::element("span")
                    .attr("class", "bsh-iconIdle")
                    .child(bash_icon()),
            )
            .child(
                BrowserViewNode::element("span")
                    .attr("class", "bsh-chevronHover")
                    .child(chevron_down_icon()),
            )
    } else {
        BrowserViewNode::element("span")
            .attr("class", "bsh-leading")
            .child(bash_icon())
    };
    root = root.child(leading);

    if let Some(status) = &view.status_a11y {
        root = root.child(
            BrowserViewNode::element("span")
                .attr("class", "bsh-visuallyHidden")
                .child(BrowserViewNode::text(status.clone())),
        );
    }
    root = root.child(
        BrowserViewNode::element("span")
            .attr("class", "bsh-title")
            .child(BrowserViewNode::text(view.title.clone())),
    );
    root = root.child(
        BrowserViewNode::element("span")
            .attr("class", "bsh-sep")
            .attr("data-shimmer-decoration", "")
            .attr("aria-hidden", "true"),
    );
    let summary_class = if view.error_summary {
        "bsh-summary bsh-errorSummary"
    } else if view.stopped_summary {
        "bsh-summary bsh-stoppedSummary"
    } else {
        "bsh-summary"
    };
    root = root.child(
        BrowserViewNode::element("span")
            .attr("class", summary_class)
            .child(BrowserViewNode::text(view.summary.clone())),
    );
    if let Some(exit_label) = &view.exit_label {
        root = root.child(
            BrowserViewNode::element("span")
                .attr("class", "bsh-exitBadge")
                .child(BrowserViewNode::text(exit_label.clone())),
        );
    }

    let mut card = BrowserViewNode::element("div")
        .attr("class", "bsh-card")
        .child(root);

    if expanded_open {
        let mut wrap = BrowserViewNode::element("div").attr("class", "bsh-bodyWrap");
        if let Some(body) = &view.body {
            match body {
                BashRowBody::Terminal(terminal) => {
                    wrap = wrap.child(terminal_block_view(terminal, None));
                }
                BashRowBody::GenericIo {
                    input,
                    output,
                    command_input,
                    error_tone,
                } => {
                    let mut io = BrowserViewNode::element("div").attr("class", "bsh-ioCard");
                    if let Some(input) = input {
                        let text_node = if *command_input {
                            BrowserViewNode::element("span")
                                .attr("class", "bsh-commandInput")
                                .attr("role", "button")
                                .attr("aria-label", tr("row.commandArguments"))
                                .child(BrowserViewNode::text(input.clone()))
                        } else {
                            BrowserViewNode::element("span")
                                .attr("class", "bsh-ioText")
                                .child(BrowserViewNode::text(input.clone()))
                        };
                        io = io.child(
                            BrowserViewNode::element("div")
                                .attr("class", "bsh-ioSection")
                                .child(
                                    BrowserViewNode::element("span")
                                        .attr("class", "bsh-ioLabel")
                                        .child(BrowserViewNode::text(tr("row.input"))),
                                )
                                .child(text_node),
                        );
                    }
                    if input.is_some() && output.is_some() {
                        io = io.child(
                            BrowserViewNode::element("span")
                                .attr("class", "bsh-ioDivider")
                                .attr("aria-hidden", "true"),
                        );
                    }
                    if let Some(output) = output {
                        let mut text = BrowserViewNode::element("span").attr("class", "bsh-ioText");
                        if *error_tone {
                            text = text.attr("data-error", "");
                        }
                        io = io.child(
                            BrowserViewNode::element("div")
                                .attr("class", "bsh-ioSection")
                                .child(
                                    BrowserViewNode::element("span")
                                        .attr("class", "bsh-ioLabel")
                                        .child(BrowserViewNode::text(tr("row.output"))),
                                )
                                .child(text.child(BrowserViewNode::text(output.clone()))),
                        );
                    }
                    wrap = wrap.child(io);
                }
            }
        }
        if inspectable {
            wrap = wrap.child(
                BrowserViewNode::element("button")
                    .attr("type", "button")
                    .attr("class", "bsh-inspectButton")
                    .attr("data-action", "bash-inspect")
                    .child(inspect_icon())
                    .child(BrowserViewNode::text(tr("row.inspect"))),
            );
        }
        card = card.child(wrap);
    }
    card
}

// ---------------------------------------------------------------------------
// Message action chrome (MessageIconActions + MessageFeedbackActions).
// ---------------------------------------------------------------------------

/// Clock placement shared by user (`start`) and assistant turn-tail (`end`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockSide {
    Start,
    End,
}

/// Recorded per-message feedback rating.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackRating {
    None,
    Positive,
    Negative,
}

/// View state for the transcript message action row.
#[derive(Clone, Debug)]
pub struct MessageActionsView {
    /// Plain text the copy action writes.
    pub text: String,
    /// Unix epoch ms for the clock label; absent for transient messages.
    pub time: Option<i64>,
    /// Reference instant for the day/year cut.
    pub now: i64,
    pub clock: ClockSide,
    pub copied: bool,
    /// Branch action visibility: hidden, available, or present-but-unavailable.
    pub branch: MessageBranchState,
    /// Feedback controls mount only for assistant rows with a durable message id.
    pub feedback: Option<FeedbackRating>,
    /// The usage pill node, when detailed performance usage is enabled.
    pub usage_html: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageBranchState {
    Hidden,
    Available,
    Unavailable,
}

/// Render the exact oracle MessageIconActions row, including the feedback
/// Like/Dislike pair seated between copy and branch. Copy/branch/feedback
/// gestures bind through `data-action` (`message-copy`, `message-branch`,
/// `feedback-like`, `feedback-dislike`).
pub fn message_actions_component(view: &MessageActionsView) -> BrowserViewNode {
    let clock_text = view
        .time
        .map(|time| format_message_clock(time, view.now, dsh_ui_prelude::Locale::En));
    let clock_el = |side: ClockSide| -> Option<BrowserViewNode> {
        clock_text.as_ref().map(|text| {
            BrowserViewNode::element("span")
                .attr(
                    "class",
                    match side {
                        ClockSide::Start => "mia-timeStart",
                        ClockSide::End => "mia-timeEnd",
                    },
                )
                .child(BrowserViewNode::text(text.clone()))
        })
    };

    let mut row = BrowserViewNode::element("div")
        .attr("class", "mia-actions")
        .attr(
            "data-clock",
            match view.clock {
                ClockSide::Start => "start",
                ClockSide::End => "end",
            },
        );

    if view.clock == ClockSide::Start {
        if let Some(clock) = clock_el(ClockSide::Start) {
            row = row.child(clock);
        }
    }

    let copy_label = if view.copied {
        common_t(dsh_ui_prelude::Locale::En, "copied")
    } else {
        common_t(dsh_ui_prelude::Locale::En, "copy")
    };
    row = row.child(
        BrowserViewNode::element("button")
            .attr("type", "button")
            .attr("class", "mia-action")
            .attr("aria-label", copy_label.clone())
            .attr("data-action", "message-copy")
            .attr("data-tooltip", copy_label)
            .child(if view.copied {
                check_icon()
            } else {
                copy_icon()
            }),
    );

    if let Some(rating) = view.feedback {
        let positive = rating == FeedbackRating::Positive;
        let negative = rating == FeedbackRating::Negative;
        let like_label = tr(if positive {
            "action.likeActive"
        } else {
            "action.like"
        });
        let dislike_label = tr(if negative {
            "action.dislikeActive"
        } else {
            "action.dislike"
        });
        let mut like = BrowserViewNode::element("button")
            .attr("type", "button")
            .attr("class", "mia-action fdb-action")
            .attr("aria-label", like_label.clone())
            .attr("aria-pressed", positive.to_string())
            .attr("data-action", "feedback-like")
            .attr("data-tooltip", like_label)
            .child(like_icon(positive));
        if positive {
            like = like.attr("data-active", "");
        }
        row = row.child(like);
        let mut dislike = BrowserViewNode::element("button")
            .attr("type", "button")
            .attr("class", "mia-action fdb-action")
            .attr("aria-label", dislike_label.clone())
            .attr("aria-pressed", negative.to_string())
            .attr("data-action", "feedback-dislike")
            .attr("data-tooltip", dislike_label)
            .child(dislike_icon(negative));
        if negative {
            dislike = dislike.attr("data-active", "");
        }
        row = row.child(dislike);
    }

    if view.branch != MessageBranchState::Hidden {
        let unavailable = view.branch == MessageBranchState::Unavailable;
        let label = tr("message.branch");
        let mut branch = BrowserViewNode::element("button")
            .attr("type", "button")
            .attr("class", "mia-action")
            .attr("aria-label", label)
            .attr(
                "data-tooltip",
                if unavailable {
                    tr("message.branchUnavailable")
                } else {
                    tr("message.branch")
                },
            )
            .child(branch_icon());
        if unavailable {
            branch = branch
                .attr("aria-disabled", "true")
                .attr("data-unavailable", "");
        } else {
            branch = branch.attr("data-action", "message-branch");
        }
        row = row.child(branch);
    }

    if view.clock == ClockSide::End {
        let mut end_info = BrowserViewNode::element("span").attr("class", "mia-endInfo");
        if let Some(usage) = &view.usage_html {
            end_info = end_info.child(
                BrowserViewNode::element("span")
                    .attr("class", "mia-usageSeat")
                    .child(BrowserViewNode::text(usage.clone())),
            );
        }
        if let Some(clock) = clock_el(ClockSide::End) {
            end_info = end_info.child(clock);
        }
        row = row.child(end_info);
    }
    row
}

// Re-exported for mount-lane convenience; the snapshot derivation is pure and
// shared with the native renderer.
pub use dsh_client_ui_primitives::units::u129b::terminal::terminal_snapshot as terminal_snapshot_model;
pub type TerminalSnapshotModel = TerminalSnapshot;
/// Exact oracle TerminalBlock.module.css + bash-sample.module.css port with
/// the clone's module prefixes (`trm-`, `bsh-`). Install beside the shell stylesheet.
pub const BASH_DETAIL_CSS: &str = r#"
.trm-block {
  --dsl-terminal-radius: var(--dsw-radius-lg);
  --dsl-terminal-line-height: 22px;
  --dsl-terminal-font: var(--dsw-font-markdown-code-block);
  --dsl-terminal-gutter: 30px;
  position: relative;
  margin: 16px 0;
  padding-left: var(--dsl-terminal-gutter);
  color: var(--dsw-alias-label-primary);
  background: var(--dsw-alias-markdown-code-block);
  border-radius: var(--dsl-terminal-radius);
  overflow: hidden;
}
.trm-header {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  margin-left: calc(-1 * var(--dsl-terminal-gutter));
  padding: 9px 14px 9px var(--dsl-terminal-gutter);
  border-top-left-radius: var(--dsl-terminal-radius);
  border-top-right-radius: var(--dsl-terminal-radius);
  max-height: 150px;
  overflow-y: auto;
}
.trm-header::-webkit-scrollbar-thumb {
  border: 2px solid transparent;
  background-clip: padding-box;
  border-radius: var(--dsw-radius-sm);
}
.trm-header::-webkit-scrollbar-track {
  margin: 6px;
}
.trm-block[data-body] .trm-header {
  border-bottom: 0.5px solid var(--dsw-alias-border-l2);
}
.trm-prompt {
  display: flex;
  flex-direction: column;
  min-width: 0;
  flex: 1;
  font: var(--dsl-terminal-font);
}
.trm-promptLine {
  position: relative;
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
  line-height: var(--dsl-terminal-line-height);
}
.trm-runState {
  position: absolute;
  left: calc(-1 * var(--dsl-terminal-gutter) + 8px);
  top: calc(var(--dsl-terminal-line-height) / 2);
  transform: translateY(-50%);
}
.trm-runStateLabel {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
}
.trm-cwd {
  flex: none;
  color: var(--dsw-alias-label-tertiary);
}
.trm-command {
  --dsl-command-whitespace: var(--dsl-terminal-command-whitespace, pre);
  color: var(--dsw-alias-label-primary);
}
.trm-status {
  flex: none;
  position: sticky;
  top: 0;
  height: var(--dsl-terminal-line-height);
  color: var(--dsw-alias-state-error-primary);
}
.trm-copyButton {
  flex: none;
  position: sticky;
  top: 0;
  background-color: var(--dsw-alias-markdown-code-block);
  border: none;
  padding: 0;
  margin: 0;
  color: var(--dsw-alias-label-secondary);
  cursor: pointer;
  font: var(--dsw-font-xs-13);
  line-height: var(--dsl-terminal-line-height);
}
.trm-output {
  max-height: var(--dsl-terminal-output-max-height, none);
  padding: 12px 14px 12px 0;
  font: var(--dsl-terminal-font);
  overflow-x: auto;
  overflow-y: auto;
}
.trm-output::-webkit-scrollbar-thumb {
  border: 2px solid transparent;
  background-clip: padding-box;
  border-radius: var(--dsw-radius-sm);
}
.trm-output::-webkit-scrollbar-track {
  margin: 6px;
}
.trm-line {
  min-height: var(--dsl-terminal-line-height);
  white-space: var(--dsl-terminal-line-whitespace, pre);
  overflow-wrap: anywhere;
}
.trm-expand {
  display: block;
  width: 100%;
  padding: 0;
  border: none;
  background-color: transparent;
  color: var(--dsw-alias-label-tertiary);
  cursor: pointer;
  font: inherit;
  text-align: left;
}
@media (hover: hover) {
  .trm-expand:hover {
    color: var(--dsw-alias-label-secondary);
  }
}
.trm-empty {
  padding: 12px 14px 12px 0;
  font: var(--dsl-terminal-font);
  color: var(--dsw-alias-label-tertiary);
}

.bsh-card {
  display: flex;
  flex-direction: column;
}
.bsh-terminal {
  --dsl-terminal-font: var(--dsw-font-markdown-code-block-small);
  --dsl-terminal-line-height: 18px;
  --dsl-terminal-output-max-height: 224px;
  --dsl-terminal-command-whitespace: pre-wrap;
  margin: 4px 0 4px 4px;
  border: 0.5px solid var(--dsw-alias-border-l1);
}
.bsh-ioCard {
  display: grid;
  grid-template-columns: max-content minmax(0, 1fr);
  column-gap: 14px;
  margin: 4px 0 4px 4px;
  border: 0.5px solid var(--dsw-alias-border-l1);
  border-radius: var(--dsw-radius-lg);
  background: var(--dsw-alias-markdown-code-block);
  font: var(--dsw-font-markdown-code-block-small);
}
.bsh-ioSection {
  display: grid;
  grid-column: 1 / -1;
  grid-template-columns: subgrid;
  align-items: baseline;
  padding: 12px 16px;
  max-height: 150px;
  overflow-y: auto;
}
.bsh-ioSection::-webkit-scrollbar-thumb {
  border: 2px solid transparent;
  background-clip: padding-box;
  border-radius: var(--dsw-radius-sm);
}
.bsh-ioSection::-webkit-scrollbar-track {
  margin: 6px 0;
}
.bsh-ioLabel {
  position: sticky;
  top: 0;
  align-self: start;
  color: var(--dsw-alias-label-caption);
}
.bsh-ioDivider {
  grid-column: 1 / -1;
  height: 0.5px;
  background: var(--dsw-alias-border-l2);
}
.bsh-ioText {
  min-width: 0;
  white-space: pre-wrap;
  word-break: break-word;
  color: var(--dsw-alias-label-secondary);
}
.bsh-ioText[data-error] {
  color: var(--dsw-alias-state-error-primary);
}
.bsh-commandInput {
  --dsl-command-whitespace: pre-wrap;
  color: var(--dsw-alias-label-secondary);
}
.bsh-root[data-expandable] {
  cursor: pointer;
}
.bsh-root {
  display: flex;
  align-items: center;
  height: calc(24px + var(--dsh-content-font-delta, 0px));
  min-width: 0;
  color: var(--dsw-alias-label-tertiary);
  transition: color 100ms ease;
}
@media (hover: hover) {
  .bsh-root:hover {
    color: var(--dsw-alias-label-secondary);
  }
}
@media (prefers-reduced-motion: reduce) {
  .bsh-root {
    transition: none;
  }
}
.bsh-leading {
  position: relative; 
  flex: none;
  width: calc(16px + var(--dsh-content-font-delta, 0px));
  height: calc(16px + var(--dsh-content-font-delta, 0px));
  display: inline-flex;
  align-items: center;
  justify-content: center;
  margin-right: 6px;
  color: inherit;
}
.bsh-leading svg:not([data-state]) {
  width: calc(14px + var(--dsh-content-font-delta, 0px));
  height: calc(14px + var(--dsh-content-font-delta, 0px));
}
.bsh-chevron {
  color: inherit;
}
.bsh-iconIdle {
  display: inline-flex;
  opacity: 1;
  transition: opacity 100ms ease;
}
.bsh-chevronHover {
  position: absolute;
  inset: 0;
  margin: auto;
  opacity: 0;
  transition: opacity 100ms ease;
}
@media (hover: hover) {
  .bsh-root:hover .bsh-iconIdle {
    opacity: 0;
  }
  .bsh-root:hover .bsh-chevronHover {
    opacity: 1;
  }
}
.bsh-title {
  flex: none;
  font-size: var(--dsh-content-font-size-secondary, 13px);
  line-height: calc(24px + var(--dsh-content-font-delta, 0px));
}
.bsh-sep {
  flex: none;
  width: 2px;
  height: 2px;
  border-radius: 1px;
  margin: 0 8px;
  background: var(--dsw-alias-label-caption);
}
.bsh-summary {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--dsh-content-font-size-secondary, 13px);
  line-height: calc(24px + var(--dsh-content-font-delta, 0px));
}
.bsh-errorSummary {
  color: var(--dsw-alias-state-error-primary);
}
.bsh-stoppedSummary {
  color: var(--dsw-alias-state-warn-label);
}
.bsh-bodyWrap {
  display: flex;
  flex-direction: column;
}
.bsh-inspectButton {
  display: inline-flex;
  align-self: flex-start;
  align-items: center;
  gap: 4px;
  margin: 4px 0 2px 4px;
  padding: 2px 8px;
  border: 0.5px solid var(--dsw-alias-border-l4);
  border-radius: 999px;
  corner-shape: round;
  background: var(--dsw-alias-bg-base);
  color: var(--dsw-alias-label-secondary);
  font-size: 11px;
  line-height: 16px;
  cursor: pointer;
  opacity: 0;
  transition: opacity 100ms ease;
}
.bsh-inspectButton:focus-visible {
  opacity: 1;
}
@media (hover: hover) {
  .bsh-card:hover .bsh-inspectButton {
    opacity: 1;
  }
}
@media (hover: hover) {
  .bsh-inspectButton:hover {
    background: var(--dsw-alias-interactive-bg-hover-solid);
    color: var(--dsw-alias-label-primary);
  }
}
.bsh-visuallyHidden {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip: rect(0 0 0 0);
  white-space: nowrap;
}
@media (hover: none) {
  .bsh-inspectButton { opacity: 1; }
}
"#;

/// Exact oracle MessageIconActions.module.css + MessageFeedbackActions.module.css port.
pub const MESSAGE_ACTIONS_CSS: &str = r#"
.mia-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  height: calc(28px + var(--dsh-content-font-delta, 0px));
}
.mia-timeStart {
  padding-right: 12px;
  font-size: var(--dsh-content-font-size-secondary, 13px);
  line-height: calc(24px + var(--dsh-content-font-delta, 0px));
  color: var(--dsw-alias-label-tertiary);
  white-space: nowrap;
}
.mia-timeEnd {
  font-size: calc(var(--dsh-content-font-size-secondary, 13px) - 1px);
  line-height: calc(24px + var(--dsh-content-font-delta, 0px));
  color: inherit;
  white-space: nowrap;
}
.mia-endInfo {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  margin-left: 8px;
  color: var(--dsw-alias-label-tertiary);
}
@media (hover: hover) {
  [data-actions-reveal='hover'] .mia-actions,
  :is([data-chat-flow-kind='user'], [data-chat-flow-kind='steering']):has(
    ~ :is([data-chat-flow-kind='user'], [data-chat-flow-kind='steering'])
  ) .mia-actions {
    opacity: 0;
    transition: opacity 80ms ease;
  }
  [data-actions-reveal='hover']:hover .mia-actions,
  [data-actions-reveal='hover']:focus-within .mia-actions,
  :is([data-chat-flow-kind='user'], [data-chat-flow-kind='steering']):has(
    ~ :is([data-chat-flow-kind='user'], [data-chat-flow-kind='steering'])
  ):hover .mia-actions,
  :is([data-chat-flow-kind='user'], [data-chat-flow-kind='steering']):has(
    ~ :is([data-chat-flow-kind='user'], [data-chat-flow-kind='steering'])
  ):focus-within .mia-actions {
    opacity: 1;
  }
}
.mia-action {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: calc(28px + var(--dsh-content-font-delta, 0px));
  height: calc(28px + var(--dsh-content-font-delta, 0px));
  padding: 6px;
  border: none;
  border-radius: var(--dsw-radius-sm);
  background: transparent;
  color: var(--dsw-alias-label-tertiary);
  cursor: pointer;
}
.mia-action svg {
  width: calc(15px + var(--dsh-content-font-delta, 0px));
  height: calc(15px + var(--dsh-content-font-delta, 0px));
}
.mia-actions[data-clock='end'] .mia-action svg {
  flex: none;
  width: calc(16px + var(--dsh-content-font-delta, 0px));
  height: calc(16px + var(--dsh-content-font-delta, 0px));
}
@media (hover: hover) {
  .mia-action:hover {
    background: var(--dsw-alias-interactive-bg-hover);
    color: var(--dsw-alias-label-secondary);
  }
}
.mia-action[data-unavailable] {
  cursor: default;
  opacity: 0.4;
}
@media (hover: hover) {
  .mia-action[data-unavailable]:hover {
    background: transparent;
    color: var(--dsw-alias-label-tertiary);
  }
}
.mia-visuallyHidden {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip: rect(0 0 0 0);
  white-space: nowrap;
}

.fdb-action {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: calc(28px + var(--dsh-content-font-delta, 0px));
  height: calc(28px + var(--dsh-content-font-delta, 0px));
  padding: 6px;
  border: none;
  border-radius: var(--dsw-radius-sm);
  background: transparent;
  color: var(--dsw-alias-label-tertiary);
  cursor: pointer;
}
.fdb-action svg {
  flex: none;
  width: calc(16px + var(--dsh-content-font-delta, 0px));
  height: calc(16px + var(--dsh-content-font-delta, 0px));
}
@media (hover: hover) {
  .fdb-action:hover {
    background: var(--dsw-alias-interactive-bg-hover);
    color: var(--dsw-alias-label-secondary);
  }
}
.fdb-action:disabled {
  cursor: default;
  opacity: 0.4;
}
.fdb-action[data-active] {
  color: var(--dsw-alias-label-tertiary);
}
.fdb-failure {
  padding-left: 4px;
  color: var(--dsw-alias-label-tertiary);
  font-size: 13px;
  line-height: 20px;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn input(result: &str, error: bool, args: &str) -> BashRowInput {
        BashRowInput {
            call_id: "c1".into(),
            parent_call_id: None,
            name: "bash".into(),
            arguments: args.into(),
            result_text: result.into(),
            is_error: error,
            phase: "completed".into(),
            meta: None,
            session_cwd: Some("/Users/devin".into()),
        }
    }

    #[test]
    fn success_row_is_terminal_with_done_state() {
        let v = bash_row_view(&input(
            "hello\n\n[exit code: 0]",
            false,
            r#"{"command":"echo hello","description":"Say hello"}"#,
        ));
        assert_eq!(v.state.as_str(), "ok");
        assert!(matches!(v.body, Some(BashRowBody::Terminal(_))));
        assert_eq!(v.summary, "Say hello");
        assert_eq!(v.exit_label, None);
        if let Some(BashRowBody::Terminal(t)) = &v.body {
            assert_eq!(t.output.as_deref(), Some("hello\n"));
        }
    }

    #[test]
    fn nonzero_exit_flips_to_error_with_badge() {
        let v = bash_row_view(&input(
            "oops\n\n[exit code: 1]",
            false,
            r#"{"command":"ls /nope","description":"List"}"#,
        ));
        assert_eq!(v.state.as_str(), "error");
        assert_eq!(v.exit_label.as_deref(), Some("exit code 1"));
    }

    #[test]
    fn exit_marker_null_gives_no_exit_code_badge() {
        let v = bash_row_view(&input(
            "partial\n\n[exit code: null]",
            false,
            r#"{"command":"x","description":"d"}"#,
        ));
        assert_eq!(v.exit_label.as_deref(), Some("no exit code"));
    }

    #[test]
    fn signal_marker() {
        let v = bash_row_view(&input(
            "half\n\n[killed by signal: 9]",
            false,
            r#"{"command":"x","description":"d"}"#,
        ));
        assert_eq!(v.state.as_str(), "error");
        assert_eq!(v.exit_label.as_deref(), Some("signal 9"));
    }

    #[test]
    fn errored_call_falls_back_to_generic_io() {
        let v = bash_row_view(&input(
            "sandbox denied",
            true,
            r#"{"command":"echo x","description":"d"}"#,
        ));
        assert_eq!(v.state.as_str(), "error");
        assert!(matches!(v.body, Some(BashRowBody::GenericIo { .. })));
    }

    #[test]
    fn persistent_shell_without_description_uses_generic() {
        let v = bash_row_view(&input(
            "out\n\n[exit code: 0]",
            false,
            r#"{"command":"echo x"}"#,
        ));
        assert!(matches!(v.body, Some(BashRowBody::GenericIo { .. })));
    }

    #[test]
    fn summary_falls_back_to_command_first_line() {
        let v = bash_row_view(&input(
            "ok\n\n[exit code: 0]",
            false,
            r#"{"command":"echo one\necho two"}"#,
        ));
        // persistent (no description) -> generic, but summary derivation still applies
        assert_eq!(v.summary, "echo one");
    }

    #[test]
    fn terminal_node_structure_matches_oracle() {
        let v = bash_row_view(&input(
            "line1\nline2\n\n[exit code: 0]",
            false,
            r#"{"command":"echo hi","description":"d"}"#,
        ));
        let node = bash_row_component(&v, true, true);
        let html = node.to_html();
        assert!(html.contains("trm-block"), "{html}");
        assert!(html.contains("trm-promptLine"));
        assert!(html.contains("trm-copyButton"));
        assert!(html.contains("trm-output"));
        assert!(html.contains("bsh-root"));
        assert!(html.contains("data-state=\"ok\""));
    }

    #[test]
    fn collapsed_row_has_chevron_not_body() {
        let v = bash_row_view(&input(
            "x\n\n[exit code: 0]",
            false,
            r#"{"command":"echo hi","description":"d"}"#,
        ));
        let html = bash_row_component(&v, false, true).to_html();
        assert!(html.contains("aria-expanded=\"false\""));
        assert!(!html.contains("trm-block"));
    }

    #[test]
    fn actions_clock_start_orders_clock_before_copy() {
        let view = MessageActionsView {
            text: "hello".into(),
            time: Some(1700000000000),
            now: 1700000000000 + 60_000,
            clock: ClockSide::Start,
            copied: false,
            branch: MessageBranchState::Hidden,
            feedback: Some(FeedbackRating::None),
            usage_html: None,
        };
        let html = message_actions_component(&view).to_html();
        let clock_pos = html.find("mia-timeStart").unwrap();
        let copy_pos = html.find("data-action=\"message-copy\"").unwrap();
        assert!(clock_pos < copy_pos, "{html}");
    }

    #[test]
    fn actions_clock_end_has_like_dislike_and_usage_seat() {
        let view = MessageActionsView {
            text: "hello".into(),
            time: Some(1700000000000),
            now: 1700000000000 + 60_000,
            clock: ClockSide::End,
            copied: false,
            branch: MessageBranchState::Available,
            feedback: Some(FeedbackRating::Positive),
            usage_html: Some("3.2k tok".into()),
        };
        let html = message_actions_component(&view).to_html();
        assert!(html.contains("data-action=\"feedback-like\""), "{html}");
        assert!(html.contains("data-action=\"feedback-dislike\""));
        assert!(html.contains("aria-pressed=\"true\""));
        assert!(html.contains("mia-usageSeat"));
        assert!(html.contains("mia-timeEnd"));
        // no share action exists in oracle
        assert!(!html.contains("share"));
    }

    #[test]
    fn write_browser_harness_page() {
        if std::env::var("V29_GEN_HARNESS").is_err() {
            return;
        }
        let mut rows = String::new();
        let cases = [
            (
                "echo WEB_E2E_OK\n\n[exit code: 0]",
                false,
                r#"{"command":"echo WEB_E2E_OK","description":"Print the success marker"}"#,
                true,
            ),
            (
                "ls: /nonexistent-dir-v29: No such file or directory\n\n[exit code: 1]",
                false,
                r#"{"command":"ls /nonexistent-dir-v29","description":"List a missing directory"}"#,
                true,
            ),
            (
                "partial output\n\n[exit code: null]",
                false,
                r#"{"command":"flaky-cmd","description":"A flaky command"}"#,
                true,
            ),
            (
                "half\n\n[killed by signal: 9]",
                false,
                r#"{"command":"sleep 100","description":"Long sleep"}"#,
                true,
            ),
            (
                "sandbox denied the command",
                true,
                r#"{"command":"echo nope","description":"Denied command"}"#,
                true,
            ),
            (
                "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n20\n21\n22\n23\n24\n25\n26\n27\n28\n29\n30\n31\n32\n33\n34\n35\n36\n37\n38\n39\n40\n\n[exit code: 0]",
                false,
                r#"{"command":"seq 1 40","description":"Print forty lines"}"#,
                true,
            ),
        ];
        for (result, error, args, open) in cases {
            let v = bash_row_view(&BashRowInput {
                call_id: "c".into(),
                parent_call_id: None,
                name: "bash".into(),
                arguments: args.into(),
                result_text: result.into(),
                is_error: error,
                phase: "completed".into(),
                meta: None,
                session_cwd: Some("/Users/devin".into()),
            });
            rows.push_str(&bash_row_component(&v, open, true).to_html());
            rows.push_str("<div style=\"height:6px\"></div>");
        }
        // collapsed example
        let v = bash_row_view(&BashRowInput {
            call_id: "c".into(),
            parent_call_id: None,
            name: "bash".into(),
            arguments: r#"{"command":"echo collapsed","description":"Collapsed row"}"#.into(),
            result_text: "collapsed\n\n[exit code: 0]".into(),
            is_error: false,
            phase: "completed".into(),
            meta: None,
            session_cwd: Some("/Users/devin".into()),
        });
        rows.push_str(&bash_row_component(&v, false, true).to_html());
        let actions = message_actions_component(&MessageActionsView {
            text: "assistant text".into(),
            time: Some(1700000000000),
            now: 1700000000000 + 3_600_000,
            clock: ClockSide::End,
            copied: false,
            branch: MessageBranchState::Available,
            feedback: Some(FeedbackRating::Positive),
            usage_html: Some("1.2k tokens".into()),
        });
        let actions_user = message_actions_component(&MessageActionsView {
            text: "user text".into(),
            time: Some(1700000000000),
            now: 1700000000000 + 3_600_000,
            clock: ClockSide::Start,
            copied: false,
            branch: MessageBranchState::Hidden,
            feedback: None,
            usage_html: None,
        });
        let page = format!(
            "<!doctype html><html><head><meta charset=utf-8><style>body{{background:#0d1117;color:#e6edf3;font-family:ui-sans-serif,system-ui;padding:24px;margin:0}}.seat{{max-width:760px;margin:0 auto}}{BASH}{MIA}</style></head><body><div class=seat><h3 style=\"font-size:13px\">user actions (clock start)</h3>{au}<h3 style=\"font-size:13px\">assistant actions (clock end, liked)</h3>{a}<h3 style=\"font-size:13px\">bash rows expanded</h3>{rows}</div></body></html>",
            BASH = BASH_DETAIL_CSS,
            MIA = MESSAGE_ACTIONS_CSS,
            rows = rows,
            a = actions.to_html(),
            au = actions_user.to_html()
        );
        std::fs::write("/tmp/v29/harness.html", page).unwrap();
    }
}
