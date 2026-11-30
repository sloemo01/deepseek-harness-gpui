//! Assistant reply markdown from the oracle `MarkdownText` stylesheet: 16px
//! block rhythm, 32/16px heading margins, 18px list indentation with 6px item
//! gaps, linked text in the link alias, and monospace code.

use std::ops::Range;

use dsh_ui_prelude::{
    ActiveTheme,
    markdown::{self, HeadingLevel, MarkdownKind, MarkdownNode, Tag},
};
use gpui::{
    AnyElement, App, FontStyle, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, StrikethroughStyle, Styled,
    StyledText, div, px,
};

const BLOCK_GAP: f32 = 16.0;
const LIST_INDENT: f32 = 18.0;
const ITEM_GAP: f32 = 6.0;

struct Inline {
    text: String,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
}

fn collect_inline(nodes: &[MarkdownNode], style: HighlightStyle, out: &mut Inline, cx: &App) {
    let p = cx.theme().palette;
    for node in nodes {
        match &node.kind {
            MarkdownKind::Text(text) => push(out, text, style),
            MarkdownKind::SoftBreak => push(out, " ", style),
            MarkdownKind::HardBreak => push(out, "\n", style),
            MarkdownKind::InlineCode(code) => push(
                out,
                code,
                HighlightStyle {
                    background_color: Some(p.alias_markdown_code_segment_unselected.into()),
                    ..style
                },
            ),
            MarkdownKind::TaskMarker(checked) => {
                push(out, if *checked { "☑ " } else { "☐ " }, style);
            }
            MarkdownKind::FootnoteReference(name) => push(out, &format!("[{name}]"), style),
            MarkdownKind::Container(tag) => {
                let nested = match tag {
                    Tag::Strong => HighlightStyle {
                        font_weight: Some(FontWeight::SEMIBOLD),
                        ..style
                    },
                    Tag::Emphasis => HighlightStyle {
                        font_style: Some(FontStyle::Italic),
                        ..style
                    },
                    Tag::Strikethrough => HighlightStyle {
                        strikethrough: Some(StrikethroughStyle {
                            thickness: px(1.0),
                            color: None,
                        }),
                        ..style
                    },
                    Tag::Link { .. } => HighlightStyle {
                        color: Some(p.alias_link.into()),
                        font_weight: Some(FontWeight::MEDIUM),
                        ..style
                    },
                    _ => style,
                };
                collect_inline(&node.children, nested, out, cx);
            }
            MarkdownKind::CodeBlock { text, .. } => push(out, text, style),
            MarkdownKind::Rule => {}
        }
    }
}

fn push(out: &mut Inline, text: &str, style: HighlightStyle) {
    let start = out.text.len();
    out.text.push_str(text);
    if style != HighlightStyle::default() {
        out.highlights.push((start..out.text.len(), style));
    }
}

fn inline_element(nodes: &[MarkdownNode], cx: &App) -> AnyElement {
    let mut inline = Inline {
        text: String::new(),
        highlights: Vec::new(),
    };
    collect_inline(nodes, HighlightStyle::default(), &mut inline, cx);
    StyledText::new(SharedString::from(inline.text))
        .with_highlights(inline.highlights)
        .into_any_element()
}

/// Margin above a block: none for the first block, 32px before headings.
fn block_top(node: &MarkdownNode, first: bool) -> f32 {
    if first {
        return 0.0;
    }
    match &node.kind {
        MarkdownKind::Container(Tag::Heading { level, .. })
            if matches!(
                level,
                HeadingLevel::H1 | HeadingLevel::H2 | HeadingLevel::H3
            ) =>
        {
            32.0
        }
        _ => BLOCK_GAP,
    }
}

fn block(node: &MarkdownNode, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    match &node.kind {
        MarkdownKind::Container(Tag::Paragraph) => div()
            .child(inline_element(&node.children, cx))
            .into_any_element(),
        MarkdownKind::Container(Tag::Heading { level, .. }) => {
            let (size, line) = match level {
                HeadingLevel::H1 => (20.0, 30.0),
                HeadingLevel::H2 => (18.0, 28.0),
                HeadingLevel::H3 => (16.0, 26.0),
                _ => (14.0, 24.0),
            };
            div()
                .mb(px(
                    if matches!(
                        level,
                        HeadingLevel::H1 | HeadingLevel::H2 | HeadingLevel::H3
                    ) {
                        16.0 - BLOCK_GAP
                    } else {
                        0.0
                    },
                ))
                .text_size(px(size))
                .line_height(px(line))
                .font_weight(FontWeight::SEMIBOLD)
                .child(inline_element(&node.children, cx))
                .into_any_element()
        }
        MarkdownKind::Container(Tag::List(start)) => {
            let start = *start;
            div()
                .flex()
                .flex_col()
                .gap(px(ITEM_GAP))
                .children(node.children.iter().enumerate().map(|(ix, item)| {
                    let marker: SharedString = match start {
                        Some(first) => format!("{}.", first + ix as u64).into(),
                        None => "•".into(),
                    };
                    div()
                        .flex()
                        .child(
                            div()
                                .flex_none()
                                .w(px(LIST_INDENT))
                                .text_color(p.alias_label_secondary)
                                .child(marker),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(4.0))
                                .children(list_item(item, cx)),
                        )
                }))
                .into_any_element()
        }
        MarkdownKind::Container(Tag::BlockQuote(_)) => div()
            .pl(px(12.0))
            .border_l(px(3.0))
            .border_color(p.alias_border_l3)
            .text_color(p.alias_label_secondary)
            .child(blocks(&node.children, cx))
            .into_any_element(),
        MarkdownKind::CodeBlock { info, text } => {
            let code = text.trim_end_matches('\n').to_owned();
            let lang = info
                .as_deref()
                .and_then(|info| info.split_whitespace().next())
                .filter(|lang| !lang.is_empty())
                .map(|lang| SharedString::from(lang.to_owned()));
            let copy = code.clone();
            let tool = |glyph: &'static str| {
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(24.0))
                    .rounded(px(6.0))
                    .child(
                        dsh_ui_prelude::icon(glyph)
                            .size(14.0)
                            .color(p.alias_label_tertiary),
                    )
            };
            div()
                .flex()
                .flex_col()
                .rounded(px(16.0))
                .bg(p.alias_markdown_code_block)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(40.0))
                        .pl(px(20.0))
                        .pr(px(14.0))
                        .text_size(px(12.0))
                        .text_color(p.alias_label_tertiary)
                        .font_family(theme.typography.code_family.clone())
                        .child(div().flex_1().children(lang))
                        .child(tool("wrap-lines-outline"))
                        .child(
                            tool("copy-outline")
                                .id(SharedString::from(format!(
                                    "code-copy-{}",
                                    node.source.start
                                )))
                                .cursor_pointer()
                                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        copy.clone(),
                                    ));
                                }),
                        ),
                )
                .child(
                    div()
                        .px(px(20.0))
                        .pb(px(18.0))
                        .font_family(theme.typography.code_family.clone())
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .child(SharedString::from(code)),
                )
                .into_any_element()
        }
        MarkdownKind::Rule => div().h(px(1.0)).bg(p.alias_border_l2).into_any_element(),
        MarkdownKind::Container(_) => blocks(&node.children, cx),
        _ => inline_element(std::slice::from_ref(node), cx),
    }
}

/// Tight list items hold bare inline nodes; loose items hold paragraphs.
fn list_item(item: &MarkdownNode, cx: &App) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let mut run: Vec<MarkdownNode> = Vec::new();
    for child in &item.children {
        let is_block = matches!(
            &child.kind,
            MarkdownKind::Container(
                Tag::Paragraph | Tag::List(_) | Tag::BlockQuote(_) | Tag::Heading { .. }
            ) | MarkdownKind::CodeBlock { .. }
        );
        if is_block {
            if !run.is_empty() {
                out.push(inline_element(&std::mem::take(&mut run), cx));
            }
            out.push(block(child, cx));
        } else {
            run.push(child.clone());
        }
    }
    if !run.is_empty() {
        out.push(inline_element(&run, cx));
    }
    out
}

fn blocks(nodes: &[MarkdownNode], cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .children(nodes.iter().enumerate().map(|(ix, node)| {
            div()
                .mt(px(block_top(node, ix == 0)))
                .child(block(node, cx))
        }))
        .into_any_element()
}

/// Render one assistant reply. Parsing runs per paint of the visible row only,
/// because the transcript list lays out rows near the viewport.
pub(super) fn render(source: &str, cx: &App) -> AnyElement {
    blocks(&markdown::parse(source), cx)
}
