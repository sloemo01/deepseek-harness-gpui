//! Native Markdown row rendering built on the streaming-safe parser in `ui-prelude`.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use dsh_ui_prelude::gpui::{
    AnyElement, App, FontStyle, FontWeight, HighlightStyle, InteractiveText, StrikethroughStyle,
    StyledText, UnderlineStyle, Window, div, px,
};
use dsh_ui_prelude::markdown::{MarkdownKind, MarkdownNode, Tag, parse};
use dsh_ui_prelude::{ActiveTheme, IntoElement, ParentElement, Styled};

/// Callback invoked with the Markdown link destination. Shell integration chooses
/// sidebar versus browser according to Chat settings.
pub type MarkdownLinkHandler = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// One inline link span, in byte offsets of the flattened visible paragraph text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkSpan {
    pub range: Range<usize>,
    pub destination: String,
    pub title: String,
}

/// Flattened rich inline Markdown with byte-range highlights and links.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InlineMarkdown {
    pub text: String,
    pub highlights: Vec<(Range<usize>, HighlightStyle)>,
    pub links: Vec<LinkSpan>,
}

fn push_inline(
    nodes: &[MarkdownNode],
    out: &mut InlineMarkdown,
    style: HighlightStyle,
    palette: &dsh_ui_prelude::theme::Palette,
) {
    for node in nodes {
        let start = out.text.len();
        match &node.kind {
            MarkdownKind::Text(text) => out.text.push_str(text),
            MarkdownKind::InlineCode(code) => {
                out.text.push_str(code);
                let end = out.text.len();
                out.highlights.push((
                    start..end,
                    HighlightStyle {
                        background_color: Some(palette.alias_markdown_inline_code.into()),
                        ..style
                    },
                ));
                continue;
            }
            MarkdownKind::SoftBreak => out.text.push('\n'),
            MarkdownKind::HardBreak => out.text.push('\n'),
            MarkdownKind::Rule => out.text.push_str("───"),
            MarkdownKind::TaskMarker(checked) => {
                out.text.push_str(if *checked { "☑ " } else { "☐ " })
            }
            MarkdownKind::FootnoteReference(name) => {
                out.text.push('[');
                out.text.push_str(name);
                out.text.push(']');
            }
            MarkdownKind::CodeBlock { text, .. } => out.text.push_str(text),
            MarkdownKind::Container(tag) => {
                let mut nested = style;
                let mut link = None;
                match tag {
                    // `.markdown strong { font-weight: 600 }` in the oracle sheet.
                    Tag::Strong => nested.font_weight = Some(FontWeight::SEMIBOLD),
                    Tag::Emphasis => nested.font_style = Some(FontStyle::Italic),
                    Tag::Strikethrough => {
                        nested.strikethrough = Some(StrikethroughStyle {
                            thickness: px(1.0),
                            color: None,
                        })
                    }
                    Tag::Link {
                        dest_url, title, ..
                    } => {
                        nested.color = Some(palette.alias_link.into());
                        nested.underline = Some(UnderlineStyle {
                            color: Some(palette.alias_link.into()),
                            thickness: px(1.0),
                            wavy: false,
                        });
                        link = Some((dest_url.to_string(), title.to_string()));
                    }
                    _ => {}
                }
                push_inline(&node.children, out, nested, palette);
                if let Some((destination, title)) = link {
                    let end = out.text.len();
                    if end > start {
                        out.links.push(LinkSpan {
                            range: start..end,
                            destination,
                            title,
                        });
                    }
                }
                continue;
            }
        }
        let end = out.text.len();
        if end > start && style != HighlightStyle::default() {
            out.highlights.push((start..end, style));
        }
    }
}

/// Flatten one block's inline content while preserving bold, italic, strike,
/// code, and link ranges. Raw HTML never reaches this projection.
pub fn inline_markdown(
    nodes: &[MarkdownNode],
    palette: &dsh_ui_prelude::theme::Palette,
) -> InlineMarkdown {
    let mut out = InlineMarkdown::default();
    push_inline(nodes, &mut out, HighlightStyle::default(), palette);
    // Later nested highlights must win over broader parent ranges in GPUI's run converter.
    out.highlights
        .sort_by_key(|(range, _)| (range.start, range.end));
    out
}

fn markdown_text_id(text: &str) -> dsh_ui_prelude::gpui::ElementId {
    let mut hash = DefaultHasher::new();
    text.hash(&mut hash);
    dsh_ui_prelude::gpui::ElementId::Name(format!("markdown-text-{:x}", hash.finish()).into())
}

fn styled_inline(inline: InlineMarkdown, handler: Option<&MarkdownLinkHandler>) -> AnyElement {
    let id = markdown_text_id(&inline.text);
    let text = StyledText::new(inline.text).with_highlights(inline.highlights);
    if inline.links.is_empty() {
        return text.into_any_element();
    }
    let ranges: Vec<Range<usize>> = inline.links.iter().map(|link| link.range.clone()).collect();
    let destinations: Vec<String> = inline
        .links
        .iter()
        .map(|link| link.destination.clone())
        .collect();
    let handler = handler.cloned();
    InteractiveText::new(id, text)
        .on_click(ranges, move |index, window, cx| {
            if let (Some(handler), Some(destination)) = (&handler, destinations.get(index)) {
                handler(destination.clone(), window, cx);
            }
        })
        .into_any_element()
}

fn block_container(tag: &Tag<'_>, children: AnyElement, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    match tag {
        Tag::BlockQuote(_) => div()
            .border_l(px(2.0))
            .border_color(p.alias_label_caption)
            .pl(px(14.0))
            .child(children)
            .into_any_element(),
        Tag::List(first) => {
            // `li:not(:first-child) { margin-top: 6px }` in the oracle sheet.
            let list = div().flex().flex_col().gap(px(6.0));
            let start = first.unwrap_or(1);
            // Item numbers are supplied by the children renderer through ordered_list_item.
            let _ = start;
            list.child(children).into_any_element()
        }
        Tag::Item => div()
            .flex()
            .flex_row()
            .gap(px(8.0))
            .child(children)
            .into_any_element(),
        _ => div().child(children).into_any_element(),
    }
}

fn markdown_list_item(
    node: &MarkdownNode,
    marker: String,
    handler: Option<&MarkdownLinkHandler>,
    cx: &App,
) -> AnyElement {
    let base = cx.theme().typography.markdown_base();
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(8.0))
        .child(
            div()
                .flex_none()
                .w(px(18.0))
                .text_size(px(base.size))
                .line_height(px(base.line_height))
                .text_color(cx.theme().palette.alias_label_secondary)
                .child(marker),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(8.0))
                .children(
                    node.children
                        .iter()
                        .map(|child| markdown_block(child, handler, cx)),
                ),
        )
        .into_any_element()
}

/// Render one top-level Markdown block. Tables remain semantic rows/cells; wide
/// tables are clipped by their row container rather than forcing transcript horizontal scroll.
pub fn markdown_block(
    node: &MarkdownNode,
    handler: Option<&MarkdownLinkHandler>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    match &node.kind {
        // Oracle CodeBlock: radius-lg code-block background, banner in the
        // banner tone with an 11/18 code-family infostring, 16px content
        // padding, content in the markdown code-block font (11/19 + delta).
        MarkdownKind::CodeBlock { info, text } => {
            let scale = &cx.theme().typography;
            let code_delta = scale.code_font_size - 11.0;
            div()
                .flex()
                .flex_col()
                .rounded(px(dsh_ui_prelude::metrics::radius::LG))
                .bg(p.alias_markdown_code_block)
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(9.0))
                        .rounded_t(px(dsh_ui_prelude::metrics::radius::LG))
                        .bg(p.alias_markdown_code_block_banner)
                        .font_family(cx.theme().typography.code_family.clone())
                        .text_size(px(11.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_primary)
                        .child(info.clone().unwrap_or_else(|| "text".into())),
                )
                .child(
                    div()
                        .p(px(16.0))
                        .font_family(cx.theme().typography.code_family.clone())
                        .text_size(px(scale.code_font_size))
                        .line_height(px(19.0 + code_delta))
                        .child(text.clone()),
                )
                .into_any_element()
        }
        MarkdownKind::Container(tag) => {
            let inline = inline_markdown(&node.children, &p);
            match tag {
                Tag::Paragraph => {
                    let base = cx.theme().typography.markdown_base();
                    div()
                        .text_size(px(base.size))
                        .line_height(px(base.line_height))
                        .child(styled_inline(inline, handler))
                        .into_any_element()
                }
                Tag::Heading { level, .. } => {
                    let scale = &cx.theme().typography;
                    let token = match level {
                        dsh_ui_prelude::markdown::HeadingLevel::H1 => scale.markdown_h1(),
                        dsh_ui_prelude::markdown::HeadingLevel::H2 => scale.markdown_h2(),
                        dsh_ui_prelude::markdown::HeadingLevel::H3 => scale.markdown_h3(),
                        _ => scale.markdown_h4(),
                    };
                    div()
                        .font_weight(token.weight)
                        .text_size(px(token.size))
                        .line_height(px(token.line_height))
                        .child(styled_inline(inline, handler))
                        .into_any_element()
                }
                Tag::List(first) => {
                    let ordered = first.is_some();
                    let start = first.unwrap_or(1);
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .children(node.children.iter().enumerate().map(|(index, child)| {
                            if matches!(child.kind, MarkdownKind::Container(Tag::Item)) {
                                let marker = if ordered {
                                    format!("{}.", start + index as u64)
                                } else {
                                    "•".to_owned()
                                };
                                markdown_list_item(child, marker, handler, cx)
                            } else {
                                markdown_block(child, handler, cx)
                            }
                        }))
                        .into_any_element()
                }
                Tag::BlockQuote(_) | Tag::Item => {
                    // `li > p { margin: 8px 0 }` collapses to an 8px inner gap.
                    let content = div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .children(
                            node.children
                                .iter()
                                .map(|child| markdown_block(child, handler, cx)),
                        )
                        .into_any_element();
                    block_container(tag, content, cx)
                }
                Tag::Table(_) => div()
                    .w_full()
                    .overflow_hidden()
                    .rounded(px(8.0))
                    .border(px(0.5))
                    .border_color(p.alias_border_l2)
                    .children(
                        node.children
                            .iter()
                            .map(|child| markdown_block(child, handler, cx)),
                    )
                    .into_any_element(),
                Tag::TableHead | Tag::TableRow => div()
                    .flex()
                    .flex_row()
                    .border_b(px(0.5))
                    .border_color(p.alias_border_l2)
                    .children(
                        node.children
                            .iter()
                            .map(|child| markdown_block(child, handler, cx)),
                    )
                    .into_any_element(),
                Tag::TableCell => {
                    let table = cx.theme().typography.markdown_table();
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(8.0))
                        .py(px(6.0))
                        .text_size(px(table.size))
                        .line_height(px(table.line_height))
                        .child(styled_inline(inline, handler))
                        .into_any_element()
                }
                _ => {
                    let base = cx.theme().typography.markdown_base();
                    div()
                        .text_size(px(base.size))
                        .line_height(px(base.line_height))
                        .child(styled_inline(inline, handler))
                        .into_any_element()
                }
            }
        }
        MarkdownKind::Text(text) => div().child(text.clone()).into_any_element(),
        MarkdownKind::InlineCode(code) => div()
            .font_family(cx.theme().typography.code_family.clone())
            .bg(p.alias_markdown_inline_code)
            .child(code.clone())
            .into_any_element(),
        MarkdownKind::SoftBreak | MarkdownKind::HardBreak => div().h(px(12.0)).into_any_element(),
        // `.markdown hr { margin: 32px 0; height: 0.5px }` in the oracle sheet.
        MarkdownKind::Rule => div()
            .my(px(32.0))
            .h(px(0.5))
            .bg(p.alias_border_l2)
            .into_any_element(),
        MarkdownKind::TaskMarker(checked) => div()
            .child(if *checked { "☑" } else { "☐" })
            .into_any_element(),
        MarkdownKind::FootnoteReference(name) => {
            div().child(format!("[{name}]")).into_any_element()
        }
    }
}

fn primitive_markdown_labels(
    locale: dsh_ui_prelude::Locale,
) -> dsh_client_ui_primitives::units::u130c::MarkdownLabels {
    let labels = crate::units::u126a::markdown::markdown_labels(locale);
    dsh_client_ui_primitives::units::u130c::MarkdownLabels {
        code: dsh_client_ui_primitives::units::u130c::MarkdownCodeLabels {
            copy_label: labels.code.copy_label,
            copied_label: labels.code.copied_label,
            toolbar_labels: Some(dsh_client_ui_primitives::units::u131a::CodeToolbarLabels {
                code_label: labels.code.toolbar_labels.code_label,
                wrap_label: labels.code.toolbar_labels.wrap_label,
                unwrap_label: labels.code.toolbar_labels.unwrap_label,
            }),
        },
        footnotes: labels.footnotes,
    }
}

/// Render a complete assistant Markdown document in source order.
///
/// This adapter deliberately delegates block geometry, raw-HTML policy,
/// footnotes, images, file mentions, code chrome, and link identity to the
/// shared primitive migrated from `MarkdownText`; keeping a second renderer
/// here previously made assistant prose visibly diverge from the oracle.
pub fn markdown_document_with_variant(
    source: &str,
    handler: Option<&MarkdownLinkHandler>,
    variant: dsh_client_ui_primitives::units::u130c::MarkdownVariant,
    cx: &App,
) -> AnyElement {
    let options = dsh_client_ui_primitives::units::u130c::MarkdownRenderOptions {
        labels: Some(primitive_markdown_labels(
            cx.try_global::<dsh_ui_prelude::locale::Catalog>()
                .map_or_else(dsh_ui_prelude::Locale::detect, |catalog| catalog.locale()),
        )),
        variant,
        omit_html: false,
        link_handler: handler.cloned(),
        ..Default::default()
    };
    dsh_client_ui_primitives::units::u130c::markdown_document(source, &options, cx)
}

/// Render assistant body Markdown with the oracle's body variant.
pub fn markdown_document(
    source: &str,
    handler: Option<&MarkdownLinkHandler>,
    cx: &App,
) -> AnyElement {
    markdown_document_with_variant(
        source,
        handler,
        dsh_client_ui_primitives::units::u130c::MarkdownVariant::Body,
        cx,
    )
}

/// Render reasoning Markdown with the oracle's compact variant.
pub fn compact_markdown_document(
    source: &str,
    handler: Option<&MarkdownLinkHandler>,
    cx: &App,
) -> AnyElement {
    markdown_document_with_variant(
        source,
        handler,
        dsh_client_ui_primitives::units::u130c::MarkdownVariant::Compact,
        cx,
    )
}

/// Render without link activation; useful for static previews and tests.
pub fn static_markdown_document(source: &str, cx: &App) -> AnyElement {
    markdown_document(source, None, cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_ui_prelude::theme::{Appearance, Platform, Theme, ThemePreference};

    #[test]
    fn exact_assistant_bold_sentence_is_strong_without_literal_asterisks() {
        let theme = Theme::new(ThemePreference::Light, Appearance::Light, Platform::MacOs);
        let parsed = parse("**I am a large language model.**");
        let inline = inline_markdown(&parsed[0].children, &theme.palette);
        assert_eq!(inline.text, "I am a large language model.");
        assert!(!inline.text.contains('*'));
        assert_eq!(inline.highlights.len(), 1, "{inline:?}");
        assert_eq!(inline.highlights[0].0, 0..inline.text.len());
        assert_eq!(
            inline.highlights[0].1.font_weight,
            Some(FontWeight::SEMIBOLD)
        );
    }

    #[test]
    fn inline_markdown_preserves_nested_style_and_link_ranges() {
        let theme = Theme::new(ThemePreference::Light, Appearance::Light, Platform::MacOs);
        let parsed = parse("plain **bold [link](https://example.com)** `code`");
        let inline = inline_markdown(&parsed[0].children, &theme.palette);
        assert_eq!(inline.text, "plain bold link code");
        assert_eq!(inline.links[0].destination, "https://example.com");
        assert!(
            inline
                .highlights
                .iter()
                .any(|(_, style)| style.font_weight == Some(FontWeight::SEMIBOLD))
        );
    }
}
