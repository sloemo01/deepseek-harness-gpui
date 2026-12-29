//! Whole-row assembly mirroring the slot-specific Tool row wrappers.
//!
//! The individual card validators are deliberately strict. This assembler applies
//! the same priority order as the React rows and leaves malformed or unknown data
//! on the generic IN/OUT fallback path.

use dsh_ui_prelude::gpui::{AnyElement, App, Window, div, prelude::*};

use crate::units::u127a::ask::{AskQuestionInputs, ask_question_row_model};
use crate::units::u127a::cards::{
    diff_card_model, image_card_model, read_card_header, read_card_model, search_card_model,
    terminal_card_header, terminal_card_model, web_card_model, web_fetch_href,
};
use crate::units::u127a::details::details_card_model;
use crate::units::u127a::render::{ToolRowActions, ToolRowRenderModel, tool_row};
use crate::units::u127a::row::{ToolRowState, tool_row_model};
use crate::units::u127a::types::{ToolCallBlock, TranslateFn, tr};

/// Assemble the complete generic/specialized row input for one recorded block.
pub fn assemble_tool_row(
    block: &ToolCallBlock,
    tool_name: &str,
    session_cwd: Option<&str>,
    home: Option<&str>,
    locale: &str,
    expanded: bool,
    t: &TranslateFn<'_>,
) -> ToolRowRenderModel {
    assemble(block, tool_name, session_cwd, home, locale, expanded, true, t)
}

/// Assemble the closed row's labels and card eligibility without read lines or terminal output.
pub fn assemble_tool_row_header(
    block: &ToolCallBlock, tool_name: &str, session_cwd: Option<&str>, home: Option<&str>,
    locale: &str, t: &TranslateFn<'_>,
) -> ToolRowRenderModel {
    assemble(block, tool_name, session_cwd, home, locale, false, false, t)
}

fn assemble(
    block: &ToolCallBlock, tool_name: &str, session_cwd: Option<&str>, home: Option<&str>,
    locale: &str, expanded: bool, include_lines: bool, t: &TranslateFn<'_>,
) -> ToolRowRenderModel {
    let base = tool_row_model(tool_name, block, session_cwd, home, None);
    let terminal = if include_lines { terminal_card_model(block, session_cwd) }
        else { terminal_card_header(block, session_cwd) };
    let diff = if terminal.is_none() {
        diff_card_model(block)
    } else {
        None
    };
    let read = if terminal.is_none() && diff.is_none() {
        if include_lines { read_card_model(block, session_cwd, home) }
        else { read_card_header(block, session_cwd, home) }
    } else {
        None
    };
    let image = if terminal.is_none() && diff.is_none() && read.is_none() {
        image_card_model(block)
    } else {
        None
    };
    let search = if terminal.is_none() && diff.is_none() && read.is_none() && image.is_none() {
        search_card_model(block)
    } else {
        None
    };
    let web = if terminal.is_none()
        && diff.is_none()
        && read.is_none()
        && image.is_none()
        && search.is_none()
    {
        web_card_model(block)
    } else {
        None
    };
    let details = if terminal.is_none()
        && diff.is_none()
        && read.is_none()
        && image.is_none()
        && search.is_none()
        && web.is_none()
    {
        details_card_model(block, t, locale)
    } else {
        None
    };
    let ask = (tool_name == "ask_user_question"
        && (base.state == ToolRowState::Running || block.is_result()))
    .then(|| {
        ask_question_row_model(
            block.call_id(),
            tool_name,
            block,
            &AskQuestionInputs::default(),
            t,
        )
    });
    let summary = ask
        .as_ref()
        .map(|ask| ask.summary.clone())
        .unwrap_or_else(|| {
            details
                .as_ref()
                .and_then(|details| details.summary.clone())
                .unwrap_or(base.summary)
        });
    ToolRowRenderModel {
        variant: base.variant,
        tool_name: Some(tool_name.to_string()),
        title: tr(t, &base.title_key),
        summary,
        summary_suffix: None,
        body_raw: base.body_raw,
        output: base.output,
        ask_question: ask.as_ref().and_then(|ask| ask.transcript.clone()),
        error_summary: base.error_summary,
        terminal,
        diff,
        read,
        image,
        search,
        web,
        details,
        state: ask.map_or(base.state, |ask| ask.state),
        file_path: base.file_path,
        file_path_line: None,
        file_targets: base.file_targets,
        href: web_fetch_href(block),
        expanded,
    }
}

/// Render one assembled block using native GPUI.
pub fn render_assembled_tool_row(
    block: &ToolCallBlock,
    tool_name: &str,
    session_cwd: Option<&str>,
    home: Option<&str>,
    locale: &str,
    expanded: bool,
    actions: &ToolRowActions,
    t: &TranslateFn<'_>,
    cx: &App,
) -> AnyElement {
    let model = assemble_tool_row(block, tool_name, session_cwd, home, locale, expanded, t);
    tool_row(&model, actions, t, cx)
}

/// Native vertical `ToolCallTree` container. The host supplies one assembled row
/// per block in exact conversation order; nested calls are already flattened by
/// the conversation projection that owns tree state.
pub fn tool_call_tree(rows: Vec<AnyElement>) -> impl IntoElement {
    div().flex().flex_col().children(rows)
}

/// Resolve a session-relative path exactly like `toolFileInject` when supplied
/// with the session directory by the host integration.
pub fn resolve_tool_file_path(session_directory: &str, path: &str) -> String {
    crate::units::u127a::types::resolve_workspace_path(Some(session_directory), path)
}

/// Native row renderer convenience used by keyed toolview integration.
#[allow(clippy::too_many_arguments)]
pub fn render_tool_call_block(
    block: &ToolCallBlock,
    tool_name: &str,
    session_cwd: Option<&str>,
    home: Option<&str>,
    locale: &str,
    expanded: bool,
    actions: &ToolRowActions,
    t: &TranslateFn<'_>,
    _window: &mut Window,
    cx: &App,
) -> AnyElement {
    render_assembled_tool_row(
        block,
        tool_name,
        session_cwd,
        home,
        locale,
        expanded,
        actions,
        t,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u127a::ask::AskQuestionCardModel;
    use crate::units::u127a::types::{
        RunningPhase, RunningToolCall, ToolArgs, ToolCallHead, ToolContentBlock, ToolResultNode,
    };

    #[test]
    fn started_ask_question_shows_waiting_without_replacing_raw_input() {
        let name = "ask_user_question";
        let args = r#"{"questions":[{"question":"Which label?"}]}"#;
        let call = RunningToolCall {
            phase: RunningPhase::Start,
            call_id: "ask-1".into(),
            parent_call_id: None,
            name: name.into(),
            args: ToolArgs::streaming(args),
            args_raw: Some(args.into()),
            sub_calls: Vec::new(),
        };
        let translate = |key: &str, _: &[(&str, String)]| key.to_owned();
        let started = assemble_tool_row(
            &ToolCallBlock::Running(call.clone()),
            name,
            None,
            None,
            "en",
            true,
            &translate,
        );
        assert_eq!(started.summary, "ask.waiting");
        assert_eq!(started.body_raw.as_deref(), Some(args));

        let preparing = assemble_tool_row(
            &ToolCallBlock::Running(RunningToolCall {
                phase: RunningPhase::Preparing,
                ..call
            }),
            name,
            None,
            None,
            "en",
            false,
            &translate,
        );
        assert_ne!(preparing.summary, "ask.waiting");
    }

    #[test]
    fn settled_ask_question_shows_answer_card() {
        let name = "ask_user_question";
        let args = r#"{"questions":[{"id":"choice","question":"Which label?"}]}"#;
        let content =
            ToolContentBlock::text(r#"{"answers":[{"id":"choice","selected":["Alpha"]}]}"#);
        let block = ToolCallBlock::Result(ToolResultNode {
            kind: "tool-result".into(),
            seq: 1,
            time: 1,
            call_id: "ask-1".into(),
            parent_call_id: None,
            name: name.into(),
            args: ToolArgs::streaming(args),
            call: Some(ToolCallHead {
                name: name.into(),
                args_raw: args.into(),
            }),
            call_time: Some(0),
            content: vec![content],
            is_error: false,
            error: None,
            meta: None,
            sub_calls: Vec::new(),
        });
        let translate = |key: &str, _: &[(&str, String)]| key.to_owned();
        let row = assemble_tool_row(&block, name, None, None, "en", true, &translate);
        assert_eq!(row.summary, "ask.answered");
        let Some(AskQuestionCardModel::Answered { questions, .. }) = row.ask_question else {
            panic!("expected answered question card");
        };
        assert_eq!(questions[0].question, "Which label?");
        assert_eq!(questions[0].answers, ["Alpha"]);
    }
}
