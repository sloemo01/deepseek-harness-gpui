//! Assistant reasoning disclosure from `ReasoningRow.tsx`.

use std::time::Duration;

use dsh_client_ui_primitives::units::u130c::{
    MarkdownCodeLabels, MarkdownLabels, MarkdownRenderOptions, MarkdownVariant, markdown_document,
};
use dsh_client_ui_primitives::units::u131a::CodeToolbarLabels;
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    Animation, AnimationExt, AnyElement, App, AvailableSpace, Bounds, Element, ElementId,
    GlobalElementId, InspectorElementId, LayoutId, Pixels, Rgba, Window, div, linear_color_stop,
    linear_gradient, point, px, relative, size,
};
use dsh_ui_prelude::{ActiveTheme, FluentBuilder, Locale, icon};

use crate::units::u115a::format::reasoning_text;
use crate::units::u115a::locale::t;
use crate::units::u116b::controls::{RowCallback, action_control};
use crate::units::u126a::markdown::markdown_labels;

/// First physical line, without trimming.
pub fn first_line(text: &str) -> &str {
    match text.find('\n') {
        Some(newline) => &text[..newline],
        None => text,
    }
}

fn blank_paragraph_separator(text: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut start = from;
    while start < bytes.len() {
        let first_end = if bytes[start] == b'\n' {
            start + 1
        } else if bytes[start] == b'\r' && bytes.get(start + 1) == Some(&b'\n') {
            start + 2
        } else {
            start += 1;
            continue;
        };
        let mut cursor = first_end;
        let mut repeats = 0usize;
        loop {
            let mut end = cursor;
            while matches!(bytes.get(end), Some(&byte) if byte == b'\t' || byte == b' ') {
                end += 1;
            }
            if bytes.get(end) == Some(&b'\n') {
                cursor = end + 1;
                repeats += 1;
            } else if bytes.get(end) == Some(&b'\r') && bytes.get(end + 1) == Some(&b'\n') {
                cursor = end + 2;
                repeats += 1;
            } else {
                break;
            }
        }
        if repeats > 0 {
            return Some((start, cursor));
        }
        start += 1;
    }
    None
}

/// First line of the latest paragraph whose first line has completed.
///
/// This is the streaming preview rule in the TypeScript row. Paragraph
/// separators are two or more line breaks and may carry horizontal whitespace
/// on their blank lines. Only non-empty trimmed first lines advance the summary.
pub fn latest_completed_paragraph_first_line(text: &str) -> String {
    let mut summary = String::new();
    let mut paragraph_start = 0usize;
    let mut search_from = 0usize;
    loop {
        let next = blank_paragraph_separator(text, search_from);
        let paragraph_end = match next {
            Some((start, _end)) => {
                // The source regex asks for the first `\n` inside the matched
                // separator; for CRLF that index is one after the `\r`.
                start + usize::from(text.as_bytes().get(start) == Some(&b'\r'))
            }
            None => text.len(),
        };
        if let Some(relative_newline) = text[paragraph_start..].find('\n') {
            let newline = paragraph_start + relative_newline;
            if newline <= paragraph_end {
                let candidate = text[paragraph_start..newline].trim();
                if !candidate.is_empty() {
                    summary.clear();
                    summary.push_str(candidate);
                }
            }
        }
        let Some((_start, end)) = next else {
            return summary;
        };
        paragraph_start = end;
        search_from = end;
    }
}

/// Prepared reasoning-row state independent of the widget toolkit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReasoningRowModel {
    pub raw_text: String,
    pub text: String,
    pub running: bool,
    pub expanded: bool,
    pub hidden: bool,
    pub summary: String,
    pub preview: bool,
}

fn leading_glyph(expanded: bool) -> &'static str {
    if expanded {
        "chevron-up-outline"
    } else {
        "think-outline"
    }
}

/// Apply the exact preparation, hidden-signature, summary, and preview rules.
pub fn reasoning_row_model(
    raw_text: impl Into<String>,
    running: bool,
    expanded: bool,
    settled_reasoning_preview: bool,
) -> ReasoningRowModel {
    let raw_text = raw_text.into();
    let text = reasoning_text(&raw_text).to_owned();
    let hidden = text != raw_text && text.trim().is_empty();
    let summary_text = if running {
        latest_completed_paragraph_first_line(&text)
    } else {
        first_line(&text).to_owned()
    };
    let summary = summary_text.replace("**", "");
    let preview = !expanded && !summary.is_empty() && (running || settled_reasoning_preview);
    ReasoningRowModel {
        raw_text,
        text,
        running,
        expanded,
        hidden,
        summary,
        preview,
    }
}

/// Render the reasoning disclosure. `expanded_body` is the already-composed
/// reasoning body slot; when absent and the row is expanded, the unit falls
/// back to the package's native Markdown projection of the prepared text.
pub fn render_reasoning_row(
    key: &str,
    model: &ReasoningRowModel,
    expanded_body: Option<AnyElement>,
    toggle: RowCallback,
    locale: Locale,
    cx: &App,
) -> AnyElement {
    if model.hidden {
        return div().into_any_element();
    }
    let palette = cx.theme().palette;
    // `DisclosureRow.module.css` keeps one tertiary row color in every state;
    // the running state reads through the shimmer rather than a hue change.
    let header_color = palette.alias_label_tertiary;
    // DisclosureRow chrome: 24px+delta row, secondary-tier title at 24px+delta
    // line height (`DisclosureRow.module.css` `.row`/`.title`).
    let delta = cx.theme().typography.delta();
    let group = format!("reasoning-row-{key}");
    let icon_size = 14.0 + delta;
    let mut leading = div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.0 + delta))
        .child(
            div()
                .when(!model.expanded, |element| {
                    element.group_hover(group.clone(), |style| style.opacity(0.0))
                })
                .child(icon(leading_glyph(model.expanded)).size(icon_size)),
        );
    if !model.expanded {
        leading = leading.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.0)
                .group_hover(group.clone(), |style| style.opacity(1.0))
                .child(icon("chevron-down-outline").size(icon_size)),
        );
    }
    let mut header = div()
        .group(group.clone())
        .flex()
        .flex_row()
        .items_center()
        .min_w_0()
        .h(px(24.0 + delta))
        .overflow_hidden()
        .text_size(px(cx.theme().typography.secondary_size()))
        .line_height(px(24.0 + delta))
        .text_color(header_color)
        .hover(|style| style.text_color(palette.alias_label_secondary))
        .child(leading)
        .child(
            div()
                .flex_none()
                .ml(px(6.0))
                .child(t(locale, "message.think")),
        );
    if model.preview {
        header = header
            .child(
                div()
                    .flex_none()
                    .size(px(2.0))
                    .mx(px(8.0))
                    .rounded(px(1.0))
                    .bg(palette.alias_label_caption),
            )
            .child({
                let line_height = px(7.0 + cx.theme().typography.secondary_size());
                let mut summary = div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h(line_height)
                    .line_height(line_height)
                    .overflow_hidden()
                    .text_color(header_color)
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .whitespace_nowrap()
                            .when(!model.running, |line| line.text_ellipsis())
                            .child(model.summary.clone()),
                    );
                if model.running {
                    let text = model.summary.clone();
                    summary = summary.child(div().absolute().inset_0().with_animation(
                        ElementId::Name(format!("{group}-shimmer").into()),
                        Animation::new(Duration::from_millis(1500)).repeat(),
                        move |mut overlay, progress| {
                            if progress < 2.0 / 3.0 {
                                let sweep = (progress * 48.0).floor() / 32.0 * 1.3 - 0.3;
                                for (band, opacity) in
                                    [0.25, 0.55, 1.0, 0.55, 0.25].into_iter().enumerate()
                                {
                                    const BAND_WIDTH: f32 = 0.06;
                                    let left = sweep + band as f32 * BAND_WIDTH;
                                    overlay = overlay.child(
                                        div()
                                            .absolute()
                                            .top_0()
                                            .h_full()
                                            .left(relative(left))
                                            .w(relative(BAND_WIDTH))
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .absolute()
                                                    .top_0()
                                                    .left(relative(-left / BAND_WIDTH))
                                                    .whitespace_nowrap()
                                                    .text_color(Rgba {
                                                        a: palette.alias_label_shimmer.a * opacity,
                                                        ..palette.alias_label_shimmer
                                                    })
                                                    .child(text.clone()),
                                            ),
                                    );
                                }
                            }
                            overlay
                        },
                    ));
                    summary = summary.child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .bottom_0()
                            .w(px(48.0))
                            .bg(linear_gradient(
                                90.0,
                                linear_color_stop(
                                    Rgba {
                                        a: 0.0,
                                        ..palette.alias_bg_base
                                    },
                                    0.0,
                                ),
                                linear_color_stop(palette.alias_bg_base, 1.0),
                            )),
                    );
                }
                summary
            });
    }
    if model.expanded {
        header = header.bg(palette.alias_bg_base);
    }
    let header = action_control(ElementId::Name(group.into()), header, toggle, cx);
    let header_height = px(24.0 + delta);
    let root = div().flex().flex_col().min_w_0();
    if !model.expanded {
        return root.h(header_height).child(header).into_any_element();
    }
    let body = expanded_body.unwrap_or_else(|| {
        let labels = markdown_labels(locale);
        markdown_document(
            &model.text,
            &MarkdownRenderOptions {
                variant: MarkdownVariant::Compact,
                labels: Some(MarkdownLabels {
                    code: MarkdownCodeLabels {
                        copy_label: labels.code.copy_label,
                        copied_label: labels.code.copied_label,
                        toolbar_labels: Some(CodeToolbarLabels {
                            code_label: labels.code.toolbar_labels.code_label,
                            wrap_label: labels.code.toolbar_labels.wrap_label,
                            unwrap_label: labels.code.toolbar_labels.unwrap_label,
                        }),
                    },
                    footnotes: labels.footnotes,
                }),
                ..Default::default()
            },
            cx,
        )
    });
    PinnedReasoning {
        body: root
            .child(div().flex_none().h(header_height))
            .child(div().min_w_0().pl(px(22.0 + delta)).child(body))
            .into_any_element(),
        header: header.w_full().into_any_element(),
    }
    .into_any_element()
}

struct PinnedReasoning {
    body: AnyElement,
    header: AnyElement,
}

impl IntoElement for PinnedReasoning {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

fn pinned_header_top(bounds: Bounds<Pixels>, clip_top: Pixels, height: Pixels) -> Pixels {
    clip_top.clamp(bounds.top(), (bounds.bottom() - height).max(bounds.top()))
}

impl Element for PinnedReasoning {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.body.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.body.prepaint(window, cx);
        let header_size = self.header.layout_as_root(
            size(
                AvailableSpace::Definite(bounds.size.width),
                AvailableSpace::MinContent,
            ),
            window,
            cx,
        );
        let top = pinned_header_top(
            bounds,
            window.content_mask().bounds.top(),
            header_size.height,
        );
        self.header
            .prepaint_at(point(bounds.left(), top), window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.body.paint(window, cx);
        self.header.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_header_sticks_to_the_clip_until_the_reasoning_ends() {
        let bounds = Bounds::from_corners(point(px(0.0), px(10.0)), point(px(100.0), px(200.0)));
        assert_eq!(pinned_header_top(bounds, px(0.0), px(24.0)), px(10.0));
        assert_eq!(pinned_header_top(bounds, px(60.0), px(24.0)), px(60.0));
        assert_eq!(pinned_header_top(bounds, px(190.0), px(24.0)), px(176.0));
    }

    #[test]
    fn first_line_is_physical() {
        assert_eq!(first_line("abc\ndef"), "abc");
        assert_eq!(first_line("abc"), "abc");
        assert_eq!(first_line("\nabc"), "");
    }

    #[test]
    fn streaming_preview_uses_latest_completed_paragraph() {
        assert_eq!(latest_completed_paragraph_first_line("one\nrest"), "one");
        assert_eq!(
            latest_completed_paragraph_first_line("one\n\nsecond\npartial"),
            "second"
        );
        assert_eq!(
            latest_completed_paragraph_first_line("one\n  \n\t\nsecond\nrest"),
            "second"
        );
        assert_eq!(
            latest_completed_paragraph_first_line("  \n\nreal\ntail"),
            "real"
        );
    }

    #[test]
    fn summary_removes_double_asterisks_and_signature_only_rows_hide() {
        let model = reasoning_row_model("**bold**\nrest", false, false, true);
        assert_eq!(model.summary, "bold");
        assert!(model.preview);
        let hidden = reasoning_row_model("<signature>secret", true, false, true);
        assert!(hidden.hidden);
    }

    #[test]
    fn settled_reasoning_discloses_the_body_instead_of_the_preview() {
        let text = "Read the file with **Read**.\nThen reply with DONE.";
        let collapsed = reasoning_row_model(text, false, false, true);
        assert!(collapsed.preview);
        assert_eq!(collapsed.summary, "Read the file with Read.");
        assert_eq!(leading_glyph(collapsed.expanded), "think-outline");
        let expanded = reasoning_row_model(text, false, true, true);
        assert!(!expanded.preview);
        assert_eq!(expanded.text, text);
        assert_eq!(leading_glyph(expanded.expanded), "chevron-up-outline");
    }
}
