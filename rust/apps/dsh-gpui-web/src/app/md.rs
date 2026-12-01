//! Assistant reply markdown from the oracle `MarkdownText` stylesheet: 16px
//! block rhythm, 32/16px heading margins, 18px list indentation with 6px item
//! gaps, linked text in the link alias, inline-code chips, file-link chips for
//! the turn's produced files, and syntax-highlighted fences.

use std::ops::Range;
use std::rc::Rc;

use dsh_ui_prelude::{
    ActiveTheme,
    markdown::{self, HeadingLevel, MarkdownKind, MarkdownNode, Tag},
};
use gpui::{
    AnyElement, App, FontStyle, FontWeight, HighlightStyle, Hsla, InteractiveElement,
    InteractiveText, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    StrikethroughStyle, Styled, StyledText, TextStyle, Window, div, px,
};

use super::highlight;

/// Opens a workspace path from a file chip.
pub(super) type OpenPath = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// Inline-code and file-link resolution for one reply: the oracle
/// `producedFileMentions` vocabulary (a produced path, or its basename when
/// that names exactly one produced path).
#[derive(Clone, Default)]
pub(super) struct Mentions {
    pub(super) paths: Vec<SharedString>,
    pub(super) open: Option<OpenPath>,
}

impl Mentions {
    fn resolve(&self, value: &str) -> Option<String> {
        let mut found = self.paths.iter().filter(|path| {
            path.as_ref() == value || path.rsplit(['/', '\\']).next() == Some(value)
        });
        let first = found.next()?;
        found.next().is_none().then(|| first.to_string())
    }
}

/// Six-per-em spaces standing in for the chip's 5px inline padding.
const CHIP_PAD: &str = "\u{2006}\u{2006}";
/// Space reserved for the oracle's inline `LinkIconMedium` (1.1em box with a
/// 0.25em lead and 0.125em trail); `GlyphOverlay` paints the SVG over it.
const ICON_SLOT: &str = "\u{2003}\u{2005}\u{2006}";

const BLOCK_GAP: f32 = 16.0;
const LIST_INDENT: f32 = 18.0;
const ITEM_GAP: f32 = 6.0;

struct Inline<'m> {
    text: String,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    /// Ranges set in the code family.
    code: Vec<Range<usize>>,
    /// Clickable file chips and the path each opens.
    files: Vec<(Range<usize>, String)>,
    /// Byte offsets of reserved icon slots and the path each icon classifies.
    glyphs: Vec<(usize, String)>,
    mentions: &'m Mentions,
    in_link: bool,
}

/// Oracle `classifyLinkPath` code category for the chip glyph.
fn is_code_path(path: &str) -> bool {
    let ext = path
        .rsplit_once('.')
        .map_or("", |(_, ext)| ext)
        .to_ascii_lowercase();
    dsh_util_code_language_ext(&ext)
}

fn dsh_util_code_language_ext(ext: &str) -> bool {
    matches!(
        ext,
        "ts" | "tsx"
            | "mts"
            | "cts"
            | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "sh"
            | "bash"
            | "zsh"
            | "fish"
            | "json"
            | "jsonc"
            | "py"
            | "pyw"
            | "pyi"
            | "rb"
            | "go"
            | "rs"
            | "java"
            | "c"
            | "h"
            | "cc"
            | "cpp"
            | "cxx"
            | "hh"
            | "hpp"
            | "hxx"
            | "cs"
            | "kt"
            | "kts"
            | "swift"
            | "php"
            | "yaml"
            | "yml"
            | "toml"
            | "ini"
            | "html"
            | "htm"
            | "css"
            | "scss"
            | "less"
            | "vue"
            | "svelte"
            | "sql"
            | "lua"
            | "r"
            | "scala"
            | "dart"
            | "xml"
            | "ps1"
    )
}

fn push_chip(
    out: &mut Inline<'_>,
    value: &str,
    style: HighlightStyle,
    path: Option<String>,
    cx: &App,
) {
    let p = cx.theme().palette;
    let chip = HighlightStyle {
        background_color: Some(p.alias_markdown_inline_code.into()),
        ..style
    };
    let start = out.text.len();
    push(out, CHIP_PAD, chip);
    let body = out.text.len();
    match path {
        Some(path) => {
            let link = HighlightStyle {
                color: Some(p.alias_link.into()),
                font_weight: Some(FontWeight::MEDIUM),
                ..chip
            };
            if is_code_path(&path) {
                push_slot(out, &path, link);
            }
            push(out, value, link);
            out.files.push((body..out.text.len(), path));
        }
        None => push(out, value, chip),
    }
    push(out, CHIP_PAD, chip);
    out.code.push(start..out.text.len());
}

fn collect_inline(nodes: &[MarkdownNode], style: HighlightStyle, out: &mut Inline<'_>, cx: &App) {
    let p = cx.theme().palette;
    for node in nodes {
        match &node.kind {
            MarkdownKind::Text(text) => push(out, text, style),
            MarkdownKind::SoftBreak => push(out, " ", style),
            MarkdownKind::HardBreak => push(out, "\n", style),
            MarkdownKind::InlineCode(code) => {
                // Inline code renders line endings as spaces, as mdast-to-hast.
                let value = code.replace(['\r', '\n'], " ");
                let path = (!out.in_link)
                    .then(|| out.mentions.resolve(&value))
                    .flatten();
                push_chip(out, &value, style, path, cx);
            }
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
                let file = match tag {
                    Tag::Link { dest_url, .. } => local_file(dest_url),
                    _ => None,
                };
                let was_link = out.in_link;
                out.in_link |= matches!(tag, Tag::Link { .. });
                let start = out.text.len();
                if let Some(path) = file.as_deref() {
                    push_slot(out, path, nested);
                }
                collect_inline(&node.children, nested, out, cx);
                if let Some(path) = file {
                    out.files.push((start..out.text.len(), path));
                }
                out.in_link = was_link;
            }
            MarkdownKind::CodeBlock { text, .. } => push(out, text, style),
            MarkdownKind::Rule => {}
        }
    }
}

/// A link destination naming a local file (oracle `parseFileLink`): no URL
/// scheme, with an optional `#L<line>` suffix dropped.
fn local_file(dest: &str) -> Option<String> {
    let dest = dest.trim();
    if dest.is_empty()
        || dest.starts_with('#')
        || dest.contains("://")
        || dest.starts_with("mailto:")
    {
        return None;
    }
    let path = dest.strip_prefix("file://").unwrap_or(dest);
    let path = path.split_once('#').map_or(path, |(path, _)| path);
    (!path.is_empty()).then(|| path.to_owned())
}

/// Reserves icon space before a file link and records where to paint it.
fn push_slot(out: &mut Inline<'_>, path: &str, style: HighlightStyle) {
    out.glyphs.push((out.text.len(), path.to_owned()));
    push(out, ICON_SLOT, style);
}

fn push(out: &mut Inline<'_>, text: &str, style: HighlightStyle) {
    let start = out.text.len();
    out.text.push_str(text);
    if style != HighlightStyle::default() {
        out.highlights.push((start..out.text.len(), style));
    }
}

fn inline_element(nodes: &[MarkdownNode], ctx: &Ctx<'_>, cx: &App) -> AnyElement {
    let mut inline = Inline {
        text: String::new(),
        highlights: Vec::new(),
        code: Vec::new(),
        files: Vec::new(),
        glyphs: Vec::new(),
        mentions: ctx.mentions,
        in_link: false,
    };
    collect_inline(nodes, HighlightStyle::default(), &mut inline, cx);
    let text = SharedString::from(inline.text);
    let styled = if inline.code.is_empty() {
        StyledText::new(text).with_highlights(inline.highlights)
    } else {
        // Inline code switches family per run, which highlights cannot.
        let typography = &cx.theme().typography;
        let base = TextStyle {
            color: ctx.color,
            font_family: typography.text_family.clone(),
            ..TextStyle::default()
        };
        let mut runs = Vec::new();
        let mut ix = 0;
        for (range, style) in inline.highlights {
            if ix < range.start {
                runs.push(base.to_run(range.start - ix));
            }
            runs.push(base.clone().highlight(style).to_run(range.len()));
            ix = range.end;
        }
        if ix < text.len() {
            runs.push(base.to_run(text.len() - ix));
        }
        let mut offset = 0;
        for run in &mut runs {
            if inline.code.iter().any(|code| code.contains(&offset)) {
                run.font.family = typography.code_family.clone();
            }
            offset += run.len;
        }
        StyledText::new(text).with_runs(runs)
    };
    let glyphs = std::mem::take(&mut inline.glyphs);
    let layout = styled.layout().clone();
    let text_element = match (&ctx.mentions.open, inline.files.is_empty()) {
        (Some(open), false) => {
            let open = open.clone();
            let (ranges, paths): (Vec<_>, Vec<_>) = inline.files.into_iter().unzip();
            let id = SharedString::from(format!(
                "{}:{}",
                ctx.id,
                nodes.first().map_or(0, |node| node.source.start)
            ));
            InteractiveText::new(id, styled)
                .on_click(ranges, move |ix, window, cx| {
                    if let Some(path) = paths.get(ix) {
                        open(path.clone(), window, cx);
                    }
                })
                .into_any_element()
        }
        _ => styled.into_any_element(),
    };
    if glyphs.is_empty() {
        return text_element;
    }
    let color: Hsla = cx.theme().palette.alias_link.into();
    div()
        .relative()
        .child(text_element)
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |_, (), window, cx| {
                    let line = layout.line_height();
                    let size = window.text_style().font_size.to_pixels(window.rem_size()) * 1.1;
                    for (index, path) in &glyphs {
                        let Some(origin) = layout.position_for_index(*index) else {
                            continue;
                        };
                        let kind = dsh_client_ui_primitives::units::u130a::classify_link_path(path);
                        let bounds = gpui::Bounds {
                            origin: gpui::point(origin.x + size * (0.25 / 1.1), origin.y + (line - size) / 2.0),
                            size: gpui::size(size, size),
                        };
                        let _ = window.paint_svg(
                            bounds,
                            dsh_ui_prelude::icons::icon_asset_path(
                                link_glyph(kind),
                                dsh_ui_prelude::icons::IconWeight::Medium,
                            ),
                            gpui::TransformationMatrix::default(),
                            color,
                            cx,
                        );
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .into_any_element()
}

/// Asset glyph of one link-icon category.
fn link_glyph(kind: dsh_client_ui_primitives::units::u130a::LinkIconKind) -> &'static str {
    use dsh_client_ui_primitives::units::u130a::LinkIconKind;
    match kind {
        LinkIconKind::Url => "globe-outline",
        LinkIconKind::Folder => "folder-close",
        LinkIconKind::Code => "link-code",
        LinkIconKind::Image => "link-image",
        LinkIconKind::Document => "link-document",
        LinkIconKind::Other => "link-other",
    }
}

/// Per-reply render inputs.
#[derive(Clone, Copy)]
struct Ctx<'a> {
    id: &'a str,
    mentions: &'a Mentions,
    /// Inherited text color, needed when runs are built eagerly.
    color: Hsla,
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

fn block(node: &MarkdownNode, ctx: &Ctx<'_>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    match &node.kind {
        MarkdownKind::Container(Tag::Paragraph) => div()
            .child(inline_element(&node.children, ctx, cx))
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
                .child(inline_element(&node.children, ctx, cx))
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
                                .children(list_item(item, ctx, cx)),
                        )
                }))
                .into_any_element()
        }
        MarkdownKind::Container(Tag::BlockQuote(_)) => div()
            .pl(px(12.0))
            .border_l(px(3.0))
            .border_color(p.alias_border_l3)
            .text_color(p.alias_label_secondary)
            .child(blocks(
                &node.children,
                &Ctx {
                    color: p.alias_label_secondary.into(),
                    ..*ctx
                },
                cx,
            ))
            .into_any_element(),
        MarkdownKind::CodeBlock { info, text } => {
            let code = text.trim_end_matches('\n').to_owned();
            let lang = info
                .as_deref()
                .and_then(|info| info.split_whitespace().next())
                .filter(|lang| !lang.is_empty())
                .map(|lang| SharedString::from(lang.to_owned()));
            let copy = code.clone();
            let code_size = theme.typography.code_font_size;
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
                        .text_size(px(11.0))
                        .text_color(p.alias_label_tertiary)
                        .font_family(theme.typography.code_family.clone())
                        .child(div().flex_1().children(lang.clone()))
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
                        .px(px(22.0))
                        .pb(px(20.0))
                        .font_family(theme.typography.code_family.clone())
                        .text_size(px(code_size))
                        .line_height(px(8.0 + code_size))
                        .child(fence_text(code, lang.as_deref().map(|lang| &**lang), cx)),
                )
                .into_any_element()
        }
        MarkdownKind::Rule => div().h(px(1.0)).bg(p.alias_border_l2).into_any_element(),
        MarkdownKind::Container(_) => blocks(&node.children, ctx, cx),
        _ => inline_element(std::slice::from_ref(node), ctx, cx),
    }
}

/// Tight list items hold bare inline nodes; loose items hold paragraphs.
fn list_item(item: &MarkdownNode, ctx: &Ctx<'_>, cx: &App) -> Vec<AnyElement> {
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
                out.push(inline_element(&std::mem::take(&mut run), ctx, cx));
            }
            out.push(block(child, ctx, cx));
        } else {
            run.push(child.clone());
        }
    }
    if !run.is_empty() {
        out.push(inline_element(&run, ctx, cx));
    }
    out
}

fn blocks(nodes: &[MarkdownNode], ctx: &Ctx<'_>, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .children(nodes.iter().enumerate().map(|(ix, node)| {
            div()
                .mt(px(block_top(node, ix == 0)))
                .child(block(node, ctx, cx))
        }))
        .into_any_element()
}

/// Render one assistant reply. Parsing runs per paint of the visible row only,
/// because the transcript list lays out rows near the viewport.
pub(super) fn render(source: &str, id: &str, mentions: &Mentions, cx: &App) -> AnyElement {
    let ctx = Ctx {
        id,
        mentions,
        color: cx.theme().palette.alias_label_primary.into(),
    };
    blocks(&markdown::parse(source), &ctx, cx)
}

/// Fence body text with the oracle shiki token colors for `lang`.
fn fence_text(code: String, lang: Option<&str>, cx: &App) -> StyledText {
    let appearance = cx.theme().appearance;
    let spans = lang.and_then(|lang| highlight::spans(&code, lang));
    let text = StyledText::new(SharedString::from(code));
    match spans {
        Some(spans) => text.with_highlights(
            spans
                .iter()
                .filter_map(|span| Some((span.range.clone(), span.style(appearance)?)))
                .collect::<Vec<_>>(),
        ),
        None => text,
    }
}
