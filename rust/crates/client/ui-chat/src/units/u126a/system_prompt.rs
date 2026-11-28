//! Hidden system-prompt disclosure row.

use crate::units::u115a::locale::t;
use crate::units::u126a::commands::UiAction;
use crate::units::u126a::contracts::SystemPromptData;
use dsh_ui_prelude::gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, px,
};
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, icon, metrics::radius};

/// Oracle DisclosureRow geometry shared by system-prompt rows.
pub const SYSTEM_PROMPT_ROW_HEIGHT: f32 = 24.0;
pub const SYSTEM_PROMPT_LEADING_WIDTH: f32 = 16.0;
pub const SYSTEM_PROMPT_ICON_SIZE: f32 = 14.0;
pub const SYSTEM_PROMPT_BODY_INDENT: f32 = 22.0;
pub const SYSTEM_PROMPT_BODY_MAX_HEIGHT: f32 = 141.0;
pub const SYSTEM_PROMPT_BODY_TOP_MARGIN: f32 = 4.0;
pub const SYSTEM_PROMPT_OPEN_BOTTOM_PADDING: f32 = 4.0;

fn toggle_key(
    action: UiAction,
) -> impl Fn(&dsh_ui_prelude::gpui::KeyDownEvent, &mut dsh_ui_prelude::gpui::Window, &mut App) {
    move |event, window, cx| {
        if event.is_held || !matches!(event.keystroke.key.as_str(), "enter" | "space") {
            return;
        }
        cx.stop_propagation();
        action(window, cx);
    }
}

/// Render a collapsed-by-default raw system prompt. The body mounts only while
/// open and bypasses Markdown/chat decoration, exactly as the opaque context row.
///
/// The whole 24px title row is the disclosure target, matching
/// `expandOnRowClick`: pointer click, Enter, and Space toggle it. Its collapsed
/// leading affordance is the browse glyph with the chevron revealed on hover;
/// the expanded row uses the up chevron. The body keeps the oracle's 22px
/// indent, 141px capped scrollport, code surface, and raw line breaks.
pub fn render_system_prompt_row(
    data: &SystemPromptData,
    open: bool,
    on_toggle: Option<UiAction>,
    locale: Locale,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let title = if data.update == Some(true) {
        t(locale, "message.systemPromptUpdate")
    } else {
        t(locale, "message.systemPrompt")
    };
    let leading = if open {
        icon("chevron-up-outline")
            .size(SYSTEM_PROMPT_ICON_SIZE)
            .into_any_element()
    } else {
        div()
            .relative()
            .size(px(SYSTEM_PROMPT_LEADING_WIDTH))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .child(
                div()
                    .group_hover("system-prompt-row", |style| style.opacity(0.0))
                    .child(icon("browse-outline").size(SYSTEM_PROMPT_ICON_SIZE)),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.0)
                    .group_hover("system-prompt-row", |style| style.opacity(1.0))
                    .child(icon("chevron-down-outline").size(SYSTEM_PROMPT_ICON_SIZE)),
            )
            .into_any_element()
    };

    let mut header = div()
        .id("system-prompt-row")
        .group("system-prompt-row")
        .flex()
        .flex_row()
        .items_center()
        .h(px(SYSTEM_PROMPT_ROW_HEIGHT))
        .min_w_0()
        .overflow_hidden()
        .text_size(px(13.0))
        .line_height(px(SYSTEM_PROMPT_ROW_HEIGHT))
        .text_color(p.alias_label_tertiary)
        .child(div().flex_none().child(leading))
        .child(div().flex_none().ml(px(6.0)).child(title));
    if let Some(action) = on_toggle {
        header = header
            .cursor_pointer()
            .focusable()
            .tab_index(0)
            .focus_ring(cx)
            .hover(|style| style.text_color(p.alias_label_secondary))
            .on_click({
                let action = action.clone();
                move |_, window, cx| action(window, cx)
            })
            .on_key_down(toggle_key(action));
    }

    let mut row = div().flex().flex_col().min_w_0().w_full();
    if open {
        row = row.pb(px(SYSTEM_PROMPT_OPEN_BOTTOM_PADDING));
    }
    row = row.child(header);
    if open {
        row = row.child(
            div()
                .id("system-prompt-body")
                .w_full()
                .max_h(px(SYSTEM_PROMPT_BODY_MAX_HEIGHT))
                .mt(px(SYSTEM_PROMPT_BODY_TOP_MARGIN))
                .ml(px(SYSTEM_PROMPT_BODY_INDENT))
                .overflow_y_scroll()
                .pl(px(12.0))
                .pr(px(16.0))
                .pt(px(10.0))
                .pb(px(12.0))
                .rounded(px(radius::MD))
                .bg(p.alias_markdown_code_block)
                .text_color(p.alias_label_tertiary)
                .font_family(cx.theme().typography.code_family.clone())
                .text_size(px(11.0))
                .line_height(px(16.0))
                .child(data.text.clone()),
        );
    }
    row.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oracle_disclosure_geometry_is_pinned() {
        assert_eq!(SYSTEM_PROMPT_ROW_HEIGHT, 24.0);
        assert_eq!(SYSTEM_PROMPT_LEADING_WIDTH, 16.0);
        assert_eq!(SYSTEM_PROMPT_ICON_SIZE, 14.0);
        assert_eq!(SYSTEM_PROMPT_BODY_INDENT, 22.0);
        assert_eq!(SYSTEM_PROMPT_BODY_MAX_HEIGHT, 141.0);
        assert_eq!(SYSTEM_PROMPT_BODY_TOP_MARGIN, 4.0);
        assert_eq!(SYSTEM_PROMPT_OPEN_BOTTOM_PADDING, 4.0);
    }
}
