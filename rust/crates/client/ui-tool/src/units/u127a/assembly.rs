//! Whole-row assembly mirroring the slot-specific Tool row wrappers.
//!
//! The individual card validators are deliberately strict. This assembler applies
//! the same priority order as the React rows and leaves malformed or unknown data
//! on the generic IN/OUT fallback path.

use dsh_ui_prelude::gpui::{AnyElement, App, Window, div, prelude::*};

use crate::units::u127a::ask::{AskQuestionInputs, ask_question_row_model};
use crate::units::u127a::cards::{
    diff_card_model, image_card_model, read_card_model, search_card_model, terminal_card_model,
    web_card_model, web_fetch_href,
};
use crate::units::u127a::details::details_card_model;
use crate::units::u127a::render::{ToolRowActions, ToolRowRenderModel, tool_row};
use crate::units::u127a::row::tool_row_model;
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
    assemble_tool_row_with_ask_inputs(
        block,
        tool_name,
        session_cwd,
        home,
        locale,
        expanded,
        None,
        t,
    )
}

/// Assemble a row with the current user-question projection facts. Callers
/// without that projection use [`assemble_tool_row`], matching a composition
/// whose projection has no entries for the call.
#[allow(clippy::too_many_arguments)]
pub fn assemble_tool_row_with_ask_inputs(
    block: &ToolCallBlock,
    tool_name: &str,
    session_cwd: Option<&str>,
    home: Option<&str>,
    locale: &str,
    expanded: bool,
    ask_inputs: Option<&AskQuestionInputs>,
    t: &TranslateFn<'_>,
) -> ToolRowRenderModel {
    let base = tool_row_model(tool_name, block, session_cwd, home, None);
    let default_ask_inputs;
    let ask_inputs = match ask_inputs {
        Some(inputs) => inputs,
        None => {
            default_ask_inputs = AskQuestionInputs::default();
            &default_ask_inputs
        }
    };
    let ask = (tool_name == "ask_user_question")
        .then(|| ask_question_row_model(block.call_id(), tool_name, block, ask_inputs, t));
    let terminal = if ask.is_none() {
        terminal_card_model(block, session_cwd)
    } else {
        None
    };
    let diff = if ask.is_none() && terminal.is_none() {
        diff_card_model(block)
    } else {
        None
    };
    let read = if ask.is_none() && terminal.is_none() && diff.is_none() {
        read_card_model(block, session_cwd, home)
    } else {
        None
    };
    let image = if ask.is_none() && terminal.is_none() && diff.is_none() && read.is_none() {
        image_card_model(block)
    } else {
        None
    };
    let search = if ask.is_none()
        && terminal.is_none()
        && diff.is_none()
        && read.is_none()
        && image.is_none()
    {
        search_card_model(block)
    } else {
        None
    };
    let web = if ask.is_none()
        && terminal.is_none()
        && diff.is_none()
        && read.is_none()
        && image.is_none()
        && search.is_none()
    {
        web_card_model(block)
    } else {
        None
    };
    let details = if ask.is_none()
        && terminal.is_none()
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
    let summary = ask
        .as_ref()
        .map(|ask| ask.summary.clone())
        .unwrap_or_else(|| {
            details
                .as_ref()
                .and_then(|details| details.summary.clone())
                .unwrap_or_else(|| base.summary.clone())
        });
    ToolRowRenderModel {
        variant: base.variant,
        tool_name: Some(tool_name.to_string()),
        title: tr(t, &base.title_key),
        summary,
        summary_suffix: None,
        body_raw: ask
            .as_ref()
            .map(|ask| ask.body_raw.clone())
            .unwrap_or(base.body_raw),
        output: ask
            .as_ref()
            .map(|ask| ask.output.clone())
            .unwrap_or(base.output),
        ask_question: ask.as_ref().and_then(|ask| ask.transcript.clone()),
        error_summary: base.error_summary,
        terminal,
        diff,
        read,
        image,
        search,
        web,
        details,
        state: ask.as_ref().map_or(base.state, |ask| ask.state),
        file_path: base.file_path,
        file_path_line: None,
        file_targets: base.file_targets,
        href: web_fetch_href(block),
        expanded,
        panel_label: ask.as_ref().and_then(|ask| ask.action_label.clone()),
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
