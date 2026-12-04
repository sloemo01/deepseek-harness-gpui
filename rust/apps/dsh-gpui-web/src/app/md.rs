//! Assistant reply markdown from the oracle `MarkdownText` stylesheet: 16px
//! block rhythm, 32/16px heading margins, 18px list indentation with 6px item
//! gaps, linked text in the link alias, inline-code chips, file-link chips for
//! the turn's produced files, measured tables, and syntax-highlighted fences
//! with wrap and copy controls.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use dsh_client_ui_primitives::units::u130a::{LinkIconKind, classify_link_path};
use dsh_client_ui_primitives::units::u130c::{
    DiffFence, DiffRowKind, is_diff_content, is_diff_fence_language, parse_diff_fence,
};
use dsh_client_ui_primitives::units::u146c::file_link::{FileLink, parse_file_link};
use dsh_ui_prelude::{
    ActiveTheme, Localize,
    components::hairline,
    hint::{Side, hint},
    markdown::{self, Alignment, HeadingLevel, MarkdownKind, MarkdownNode, Tag},
};
use gpui::{
    AnyElement, App, Div, FontFeatures, FontStyle, FontWeight, HighlightStyle, Hsla, InteractiveElement,
    InteractiveText, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    StrikethroughStyle, Styled, StyledText, TextStyle, Window, div, prelude::FluentBuilder, px,
};

use super::{clip, highlight, object_menu::Object};

thread_local! {
    /// Link under the pointer: its paragraph and index there.
    static HOVERED_LINK: RefCell<Option<(SharedString, usize)>> = const { RefCell::new(None) };
    /// Code cards whose line wrapping was switched from its default.
    static REWRAPPED: RefCell<HashSet<String>> = RefCell::default();
}

/// Destination of one clickable range.
#[derive(Clone)]
enum Target {
    File(FileLink),
    Url(String),
}

/// Opens a workspace path from a file chip.
pub(super) type OpenPath = Rc<dyn Fn(FileLink, &mut Window, &mut App)>;

/// Inline-code and file-link resolution for one reply: the oracle
/// `producedFileMentions` vocabulary (a produced path, or its basename when
/// that names exactly one produced path).
#[derive(Clone, Default)]
pub(super) struct Mentions {
    pub(super) paths: Vec<SharedString>,
    pub(super) open: Option<OpenPath>,
    /// Draws an image destination with its alt text; `None` keeps the alt text.
    pub(super) image: Option<ImageHook>,
}

/// Draws one Markdown image from its destination and alt text.
pub(super) type ImageHook = Rc<dyn Fn(&str, SharedString, &App) -> Option<AnyElement>>;

impl Mentions {
    fn resolve(&self, value: &str) -> Option<String> {
        let mut found = self.paths.iter().filter(|path| {
            path.as_ref() == value || path.rsplit(['/', '\\']).next() == Some(value)
        });
        let first = found.next()?;
        found.next().is_none().then(|| first.to_string())
    }
}

/// Spaces standing in for the chip's 5px inline padding and its border. The
/// outer ones are `ATOM_EDGE`s, so a chip wraps as one box.
const CHIP_PAD: [&str; 2] = ["\u{2005}\u{2009}\u{200A}", "\u{200A}\u{2009}\u{2005}"];
/// The same for the 3px padding of Think chips, which wrap as text.
const COMPACT_PAD: &str = "\u{2009}";
/// What [`COMPACT_PAD`] lacks of the padding and border.
const COMPACT_OUTSET: f32 = 1.0;
/// Content area of inline code in a Think body, and its border.
const COMPACT_CHIP_HEIGHT: f32 = 18.0;
/// Inline code size in thousandths of the surrounding text.
const CODE_SIZE: u32 = 875;
/// Chip box: a 19px line and its border.
const CHIP_HEIGHT: f32 = 20.0;
/// Space reserved for the oracle's inline `LinkIconMedium` (1.1em box with a
/// 0.25em lead and 0.125em trail); `GlyphOverlay` paints the SVG over it.
const ICON_SLOT: &str = "\u{2003}\u{2009}\u{2009}\u{2006}";
/// The same for a user message reference (oracle `.refChip` 2px margin, 1em
/// icon and 4px gap).
const REFERENCE_SLOT: &str = "\u{2003}\u{2009}\u{2006}\u{200A}";

/// Selected text without the spaces that make room for chips and icons.
pub(super) fn without_padding(text: &str) -> String {
    [ICON_SLOT, REFERENCE_SLOT, CHIP_PAD[0], CHIP_PAD[1], COMPACT_PAD]
        .iter()
        .fold(text.to_owned(), |text, pad| text.replace(pad, ""))
}

const BLOCK_GAP: f32 = 16.0;
/// Destination prefix marking a user message's folder reference.
const FOLDER_REFERENCE: &str = "dsh-folder-reference:";
const LIST_INDENT: f32 = 18.0;
const ITEM_GAP: f32 = 6.0;

struct Inline<'m> {
    text: String,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    /// Ranges set in the code family.
    code: Vec<Range<usize>>,
    /// Clickable file chips and links, and what each opens.
    files: Vec<(Range<usize>, Target)>,
    /// Byte offsets of reserved icon slots and each icon's category.
    glyphs: Vec<(usize, LinkIconKind)>,
    mentions: &'m Mentions,
    in_link: bool,
    compact: bool,
    /// Links are user-message file references.
    reference: bool,
    /// Weight of strong text.
    strong: FontWeight,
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
    let chip = style;
    let start = out.text.len();
    let [open, close] = if out.compact { [COMPACT_PAD; 2] } else { CHIP_PAD };
    push(out, open, chip);
    let body = out.text.len();
    match path {
        Some(path) => {
            let link = HighlightStyle {
                color: Some(p.alias_link.into()),
                font_weight: Some(FontWeight::MEDIUM),
                ..chip
            };
            if is_code_path(&path) {
                push_slot(out, classify_link_path(&path), link);
            }
            push(out, value, link);
            out.files
                .push((body..out.text.len(), Target::File(FileLink { path, line: None })));
        }
        None => push(out, value, chip),
    }
    push(out, close, chip);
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
                        font_weight: Some(out.strong),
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
                    Tag::Link { .. } if !out.compact => HighlightStyle {
                        color: Some(if out.reference {
                            p.alias_state_business_primary.into()
                        } else {
                            p.alias_link.into()
                        }),
                        font_weight: Some(FontWeight::MEDIUM),
                        ..style
                    },
                    _ => style,
                };
                // A user message's folder reference: a glyph and label, no action.
                let folder = matches!(tag, Tag::Link { dest_url, .. }
                    if out.reference && dest_url.starts_with(FOLDER_REFERENCE));
                let target = match tag {
                    _ if folder => None,
                    Tag::Link { dest_url, .. } => match parse_file_link(dest_url) {
                        Some(file) => Some((classify_link_path(&file.path), Target::File(file))),
                        None => is_safe_url(dest_url)
                            .then(|| (LinkIconKind::Url, Target::Url(dest_url.to_string()))),
                    },
                    _ => None,
                };
                let was_link = out.in_link;
                out.in_link |= matches!(tag, Tag::Link { .. });
                let start = out.text.len();
                if let Some((kind, _)) = &target {
                    push_slot(out, *kind, nested);
                } else if folder {
                    push_slot(out, LinkIconKind::Folder, nested);
                }
                collect_inline(&node.children, nested, out, cx);
                if let Some((_, target)) = target {
                    out.files.push((start..out.text.len(), target));
                }
                out.in_link = was_link;
            }
            MarkdownKind::CodeBlock { text, .. } => push(out, text, style),
            MarkdownKind::Rule => {}
        }
    }
}

/// Oracle `renderSafeLink` protocols.
fn is_safe_url(url: &str) -> bool {
    let url = url.trim_start().to_ascii_lowercase();
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
}

/// Reserves icon space before a link and records where to paint it.
fn push_slot(out: &mut Inline<'_>, kind: LinkIconKind, style: HighlightStyle) {
    out.glyphs.push((out.text.len(), kind));
    push(out, if out.reference { REFERENCE_SLOT } else { ICON_SLOT }, style);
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
        compact: ctx.compact,
        reference: ctx.reference,
        strong: ctx.heading.unwrap_or(FontWeight::SEMIBOLD),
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
            font_weight: ctx.heading.unwrap_or_default(),
            ..TextStyle::default()
        };
        // Ligatures stay off, and code in replies is set smaller and lighter
        // than the text around it, also in headings.
        let mut features = vec![("calt".to_string(), 0)];
        if !ctx.compact {
            features.push(("DSsz".to_string(), CODE_SIZE));
        }
        let features = FontFeatures(std::sync::Arc::new(features));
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
        // Chips without a highlight of their own share the prose run.
        let mut split = Vec::with_capacity(runs.len() + inline.code.len() * 2);
        let mut offset = 0;
        for run in runs {
            let end = offset + run.len;
            while offset < end {
                let chip = inline.code.iter().find(|code| code.end > offset);
                let (stop, code) = match chip {
                    Some(chip) if chip.start <= offset => (chip.end.min(end), true),
                    Some(chip) => (chip.start.min(end), false),
                    None => (end, false),
                };
                let mut part = run.clone();
                part.len = stop - offset;
                if code {
                    part.font.family = typography.code_family.clone();
                    part.font.features = features.clone();
                    if !ctx.compact {
                        part.font.weight = FontWeight::NORMAL;
                    }
                }
                split.push(part);
                offset = stop;
            }
        }
        StyledText::new(text).with_runs(split)
    };
    let glyphs = inline.glyphs;
    let chips = inline.code;
    let layout = styled.layout().clone();
    let id = SharedString::from(format!(
        "{}:{}",
        ctx.id,
        nodes.first().map_or(0, |node| node.source.start)
    ));
    let ranges: Vec<Range<usize>> = inline.files.iter().map(|(range, _)| range.clone()).collect();
    let text_element = if inline.files.is_empty() {
        styled.into_any_element()
    } else {
        let open = ctx.mentions.open.clone();
        let targets: Vec<_> = inline.files.into_iter().map(|(_, target)| target).collect();
        let (hover_id, hover_ranges) = (id.clone(), ranges.clone());
        let (menu_id, menu_targets) = (id.clone(), targets.clone());
        let text = InteractiveText::new(id.clone(), styled)
            .on_click(ranges.clone(), move |ix, window, cx| match targets.get(ix) {
                Some(Target::File(file)) => {
                    if let Some(open) = &open {
                        open(file.clone(), window, cx);
                    }
                }
                Some(Target::Url(url)) => super::account::open_url(url),
                None => {}
            })
            .on_hover(move |index, _, window, _| {
                let link = index
                    .and_then(|index| hover_ranges.iter().position(|range| range.contains(&index)))
                    .map(|ix| (hover_id.clone(), ix));
                HOVERED_LINK.with_borrow_mut(|hovered| {
                    // Another paragraph may already own the hover.
                    let ours = hovered.as_ref().is_some_and(|(id, _)| *id == hover_id);
                    if *hovered != link && (link.is_some() || ours) {
                        *hovered = link;
                        window.refresh();
                    }
                });
            });
        div()
            .on_mouse_down(gpui::MouseButton::Right, move |event, _, cx| {
                let link = HOVERED_LINK.with_borrow(|link| {
                    let (id, ix) = link.as_ref()?;
                    (*id == menu_id).then_some(*ix)
                });
                let object = match link.and_then(|ix| menu_targets.get(ix)) {
                    Some(Target::File(file)) => Object::File(file.path.clone()),
                    Some(Target::Url(url)) => Object::Url(url.clone()),
                    None => return,
                };
                super::object_menu::open(object, event, cx);
            })
            .child(text)
            .into_any_element()
    };
    if glyphs.is_empty() && chips.is_empty() && ranges.is_empty() {
        return text_element;
    }
    let p = cx.theme().palette;
    let link_color: Hsla = if ctx.compact {
        ctx.color
    } else if ctx.reference {
        p.alias_state_business_primary.into()
    } else {
        p.alias_link.into()
    };
    let (chip_fill, chip_border) = (p.alias_markdown_inline_code, p.alias_border_l1);
    let compact = ctx.compact;
    let reference = ctx.reference;
    let slot_len = if reference { REFERENCE_SLOT.len() } else { ICON_SLOT.len() };
    let behind = layout.clone();
    div()
        .relative()
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |_, (), window, _| {
                    let line = behind.line_height();
                    use dsh_ui_prelude::metrics::radius;
                    let (height, corner) = if compact {
                        (px(COMPACT_CHIP_HEIGHT), radius::XS)
                    } else {
                        (px(CHIP_HEIGHT), radius::SM)
                    };
                    for chip in &chips {
                        let mut pieces = behind.range_bounds(chip.clone());
                        if !compact {
                            // One box, however many lines its text takes.
                            let whole = pieces.into_iter().reduce(|all, piece| all.union(&piece));
                            pieces = whole.into_iter().collect();
                        }
                        for mut bounds in pieces {
                            bounds.origin.y += (line - height) / 2.0;
                            bounds.size.height -= line - height;
                            if compact {
                                bounds.origin.x -= px(COMPACT_OUTSET);
                                bounds.size.width += px(COMPACT_OUTSET * 2.0);
                            }
                            window.paint_smooth_quad(gpui::quad(
                                bounds,
                                px(corner),
                                chip_fill,
                                hairline(),
                                chip_border,
                                gpui::BorderStyle::Solid,
                            ));
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .child(text_element)
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |_, (), window, cx| {
                    let line = layout.line_height();
                    let font = window.text_style().font_size.to_pixels(window.rem_size());
                    let size = if reference { font } else { font * 1.1 };
                    let lead = if reference { px(2.0) } else { font * 0.18 };
                    for (index, kind) in &glyphs {
                        let slot = layout.range_bounds(*index..*index + slot_len);
                        let Some(origin) = slot.first().map(|slot| slot.origin) else {
                            continue;
                        };
                        let bounds = gpui::Bounds {
                            origin: gpui::point(origin.x + lead, origin.y + (line - size) / 2.0),
                            size: gpui::size(size, size),
                        };
                        let _ = window.paint_svg(
                            bounds,
                            if reference {
                                dsh_ui_prelude::icons::icon_asset_path(
                                    if matches!(kind, LinkIconKind::Folder) { "folder-close" } else { "browse-outline" },
                                    dsh_ui_prelude::icons::IconWeight::Regular,
                                )
                            } else {
                                dsh_ui_prelude::icons::icon_asset_path(
                                    link_glyph(*kind),
                                    dsh_ui_prelude::icons::IconWeight::Medium,
                                )
                            },
                            gpui::TransformationMatrix::default(),
                            link_color,
                            cx,
                        );
                    }
                    let hovered = HOVERED_LINK.with_borrow(|hovered| {
                        hovered.as_ref().filter(|(hovered, _)| *hovered == id).map(|(_, ix)| *ix)
                    });
                    // Links in a Think body are always underlined.
                    let lined = ranges.iter().enumerate().filter(|(ix, _)| compact || hovered == Some(*ix));
                    for (_, range) in lined {
                        let mut range = range.clone();
                        if glyphs.iter().any(|(index, _)| *index == range.start) {
                            range.start += slot_len;
                        }
                        for span in layout.range_bounds(range) {
                            // A dotted line 3px under the baseline.
                            let y = span.origin.y + line / 2.0 + font * 0.36 + px(3.0);
                            let mut x = span.left();
                            while x < span.right() {
                                let dot = gpui::Bounds {
                                    origin: gpui::point(x, y),
                                    size: gpui::size(px(1.0), px(1.0)),
                                };
                                window.paint_quad(gpui::fill(dot, link_color));
                                x += px(2.0);
                            }
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .into_any_element()
}

/// A paragraph's text, with each image on its own line where the reply's
/// image hook draws it.
fn paragraph(children: &[MarkdownNode], ctx: &Ctx<'_>, cx: &App) -> AnyElement {
    let image = |node: &MarkdownNode| match &node.kind {
        MarkdownKind::Container(Tag::Image { dest_url, .. }) => {
            let hook = ctx.mentions.image.as_ref()?;
            let mut alt = String::new();
            plain_text(&node.children, &mut alt);
            hook(dest_url, alt.into(), cx)
        }
        _ => None,
    };
    let mut parts = Vec::new();
    let mut run = 0;
    for (ix, node) in children.iter().enumerate() {
        if let Some(drawn) = image(node) {
            let text = &children[run..ix];
            if text.iter().any(|node| !matches!(&node.kind, MarkdownKind::Text(text) if text.trim().is_empty()) ) {
                parts.push(inline_element(text, ctx, cx));
            }
            parts.push(drawn);
            run = ix + 1;
        }
    }
    if run == 0 {
        return div().child(inline_element(children, ctx, cx)).into_any_element();
    }
    if children[run..].iter().any(|node| !matches!(&node.kind, MarkdownKind::Text(text) if text.trim().is_empty())) {
        parts.push(inline_element(&children[run..], ctx, cx));
    }
    div().flex().flex_col().items_start().children(parts).into_any_element()
}

/// Asset glyph of one link-icon category.
fn link_glyph(kind: LinkIconKind) -> &'static str {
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
    /// Inside a blockquote, where every table fills the column.
    quoted: bool,
    /// Enclosing lists, which pick the bullet.
    depth: usize,
    /// Weight of the surrounding heading.
    heading: Option<FontWeight>,
    /// Oracle `compact` variant (Think bodies): one text size, tight margins.
    compact: bool,
    /// Trajectory record: smaller headings.
    record: bool,
    /// User-message file references: the oracle `ReferenceChip` file glyph.
    reference: bool,
}

/// Disc, circle, then square, as CSS nests them. Drawn rather than typeset:
/// the bundled faces have no circle or square.
fn bullet(depth: usize, top: f32, color: Hsla) -> AnyElement {
    let mark = div().absolute().left(px(2.0)).top(px(top)).size(px(5.0));
    match depth {
        0 => mark.rounded_full().bg(color),
        1 => mark.rounded_full().border_1().border_color(color),
        _ => mark.bg(color),
    }
    .into_any_element()
}

fn is_list(node: &MarkdownNode) -> bool {
    matches!(node.kind, MarkdownKind::Container(Tag::List(_)))
}

fn heading_level(node: &MarkdownNode) -> Option<HeadingLevel> {
    match node.kind {
        MarkdownKind::Container(Tag::Heading { level, .. }) => Some(level),
        _ => None,
    }
}

/// Top and bottom margins of one block between `previous` and `next`.
fn margins(
    node: &MarkdownNode,
    previous: Option<&MarkdownNode>,
    next: Option<&MarkdownNode>,
    compact: bool,
) -> (f32, f32) {
    if compact {
        return match &node.kind {
            MarkdownKind::Container(Tag::Heading { .. }) => (8.0, 4.0),
            MarkdownKind::Rule => (8.0, 8.0),
            _ => (4.0, 4.0),
        };
    }
    let minor = |node: &MarkdownNode| {
        heading_level(node).is_some_and(|level| {
            matches!(level, HeadingLevel::H4 | HeadingLevel::H5 | HeadingLevel::H6)
        })
    };
    match &node.kind {
        // h4-h6 sit 8px above a following list.
        _ if minor(node) => (BLOCK_GAP, if next.is_some_and(is_list) { 8.0 } else { BLOCK_GAP }),
        MarkdownKind::Container(Tag::Heading { .. }) => (32.0, BLOCK_GAP),
        MarkdownKind::Container(Tag::List(_)) => {
            (if previous.is_some_and(minor) { 8.0 } else { BLOCK_GAP }, BLOCK_GAP)
        }
        MarkdownKind::Container(Tag::BlockQuote(_)) => (BLOCK_GAP, 0.0),
        MarkdownKind::Container(Tag::Table(_)) => (0.0, 0.0),
        MarkdownKind::CodeBlock { .. } => (BLOCK_GAP, 11.0),
        MarkdownKind::Rule => (32.0, 32.0),
        _ => (BLOCK_GAP, BLOCK_GAP),
    }
}

/// Collapsed margin above block `ix`; none for the first block.
fn block_top(nodes: &[MarkdownNode], ix: usize, compact: bool) -> f32 {
    if ix == 0 {
        return 0.0;
    }
    let before = (ix >= 2).then(|| &nodes[ix - 2]);
    let (_, bottom) = margins(&nodes[ix - 1], before, nodes.get(ix), compact);
    let (top, _) = margins(&nodes[ix], nodes.get(ix - 1), nodes.get(ix + 1), compact);
    top.max(bottom)
}

fn block(node: &MarkdownNode, ctx: &Ctx<'_>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    match &node.kind {
        MarkdownKind::Container(Tag::Paragraph) => paragraph(&node.children, ctx, cx),
        MarkdownKind::Container(Tag::Heading { level, .. }) => {
            let (size, line) = match level {
                HeadingLevel::H1 if ctx.record => (16.0, 22.0),
                HeadingLevel::H2 if ctx.record => (15.0, 22.0),
                _ if ctx.record => (14.0, 20.0),
                HeadingLevel::H1 => (21.0, 30.0),
                HeadingLevel::H2 => (19.0, 28.0),
                HeadingLevel::H3 => (18.0, 26.0),
                _ => (14.0, 24.0),
            };
            let weight = match level {
                HeadingLevel::H1 | HeadingLevel::H2 | HeadingLevel::H3
                    if !ctx.record && !ctx.compact =>
                {
                    FontWeight::BOLD
                }
                _ => FontWeight::SEMIBOLD,
            };
            div()
                .when(!ctx.compact, |heading| {
                    heading.text_size(px(size)).line_height(px(line))
                })
                .font_weight(weight)
                .child(inline_element(
                    &node.children,
                    &Ctx {
                        heading: Some(weight),
                        ..*ctx
                    },
                    cx,
                ))
                .into_any_element()
        }
        MarkdownKind::Container(Tag::List(start)) => {
            let start = *start;
            let depth = ctx.depth;
            let ctx = &Ctx {
                depth: ctx.depth + 1,
                ..*ctx
            };
            div()
                .flex()
                .flex_col()
                .gap(px(if ctx.compact { 2.0 } else { ITEM_GAP }))
                .children(node.children.iter().enumerate().map(|(ix, item)| {
                    let marker = match start {
                        Some(first) => div().child(format!("{}.", first + ix as u64)).into_any_element(),
                        None => bullet(
                            depth,
                            if ctx.compact { 7.5 } else { 10.0 },
                            if ctx.compact { ctx.color } else { p.alias_label_secondary.into() },
                        ),
                    };
                    div()
                        .flex()
                        .child(
                            div()
                                .flex_none()
                                .w(px(LIST_INDENT))
                                .map(|seat| match start {
                                    // Numbers end just before the text, as CSS
                                    // outside markers do.
                                    Some(_) => {
                                        seat.flex().justify_end().pr(px(4.0)).whitespace_nowrap()
                                    }
                                    None => seat.relative(),
                                })
                                .when(!ctx.compact, |seat| seat.text_color(p.alias_label_secondary))
                                .child(marker),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .children(list_item(item, ctx, cx)),
                        )
                }))
                .into_any_element()
        }
        MarkdownKind::Container(Tag::BlockQuote(_)) => div()
            .pl(px(if ctx.compact { 8.0 } else { 14.0 }))
            .border_l(px(2.0))
            .border_color(p.alias_label_caption)
            .child(blocks(&node.children, &Ctx { quoted: true, ..*ctx }, cx))
            .into_any_element(),
        MarkdownKind::CodeBlock { info, text } if ctx.record => record_code(
            format!("{}:fence:{}", ctx.id, node.source.start),
            info.as_deref(),
            text,
            cx,
        ),
        MarkdownKind::CodeBlock { info, text } => code_card(
            format!("{}:fence:{}", ctx.id, node.source.start),
            info.as_deref(),
            text,
            !ctx.compact,
            cx,
        ),
        MarkdownKind::Container(Tag::Table(aligns)) => table(node, aligns, ctx, cx),
        MarkdownKind::Rule => div().h(hairline()).bg(p.alias_border_l2).into_any_element(),
        MarkdownKind::Container(_) => blocks(&node.children, ctx, cx),
        _ => inline_element(std::slice::from_ref(node), ctx, cx),
    }
}

/// Tight list items hold bare inline nodes; loose items hold paragraphs.
fn list_item(item: &MarkdownNode, ctx: &Ctx<'_>, cx: &App) -> Vec<AnyElement> {
    let mut out: Vec<AnyElement> = Vec::new();
    let mut run: Vec<MarkdownNode> = Vec::new();
    // Oracle `li > p` margins are 8px and a nested list's top margin is 4px.
    let mut above = 0.0_f32;
    // `:first-child` skips text, so a block after plain text has no top margin.
    let mut first_element = true;
    for child in &item.children {
        let is_block = matches!(
            &child.kind,
            MarkdownKind::Container(
                Tag::Paragraph
                    | Tag::List(_)
                    | Tag::BlockQuote(_)
                    | Tag::Heading { .. }
                    | Tag::Table(_)
            ) | MarkdownKind::CodeBlock { .. }
        );
        if is_block {
            if !run.is_empty() {
                first_element &= run
                    .iter()
                    .all(|node| matches!(node.kind, MarkdownKind::Text(_) | MarkdownKind::SoftBreak));
                out.push(inline_element(&std::mem::take(&mut run), ctx, cx));
                above = 0.0;
            }
            let (top, bottom) = match &child.kind {
                _ if ctx.compact => margins(child, None, None, true),
                MarkdownKind::Container(Tag::Paragraph) => (8.0, 8.0),
                MarkdownKind::Container(Tag::List(_)) => (4.0, BLOCK_GAP),
                _ => margins(child, None, None, ctx.compact),
            };
            let gap = if std::mem::take(&mut first_element) {
                0.0
            } else {
                above.max(top)
            };
            out.push(div().mt(px(gap)).child(block(child, ctx, cx)).into_any_element());
            above = bottom;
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
                .mt(px(block_top(nodes, ix, ctx.compact)))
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
        quoted: false,
        depth: 0,
        heading: None,
        compact: false,
        record: false,
        reference: false,
    };
    blocks(&markdown::parse_with_html_text(source), &ctx, cx)
}

/// Render a user message's text: verbatim, except that each `@path` mention
/// the Host confirmed becomes a file link that opens the file and has the
/// file's right-click menu (oracle `FileReference`). Folder mentions and
/// unconfirmed paths keep their spelling.
pub(super) fn render_user(text: &str, session: Option<&str>, id: &str, open: OpenPath, cx: &App) -> AnyElement {
    let text_node = |text: &str| MarkdownNode {
        source: 0..0,
        kind: MarkdownKind::Text(text.to_owned()),
        children: Vec::new(),
    };
    let mut nodes = Vec::new();
    let push_text = |nodes: &mut Vec<MarkdownNode>, text: &str| {
        for (ix, line) in text.split('\n').enumerate() {
            if ix > 0 {
                nodes.push(MarkdownNode {
                    source: 0..0,
                    kind: MarkdownKind::HardBreak,
                    children: Vec::new(),
                });
            }
            if !line.is_empty() {
                nodes.push(text_node(line));
            }
        }
    };
    let mut at = 0;
    for mention in super::mentions::mentions(text) {
        let Some(session) = session else {
            continue;
        };
        if !super::mentions::present(session, &mention.path) {
            continue;
        }
        let dest = if mention.folder {
            format!("{FOLDER_REFERENCE}{}", mention.path)
        } else {
            mention.path.clone()
        };
        let link = markdown::parse(&format!("[x](<{dest}>)"))
            .into_iter()
            .flat_map(|paragraph| paragraph.children)
            .find(|node| matches!(node.kind, MarkdownKind::Container(Tag::Link { .. })));
        let Some(mut link) = link else {
            continue;
        };
        link.children = vec![text_node(&mention.label)];
        push_text(&mut nodes, &text[at..mention.range.start]);
        nodes.push(link);
        at = mention.range.end;
    }
    push_text(&mut nodes, &text[at..]);
    let mentions = Mentions {
        paths: Vec::new(),
        open: Some(open),
        image: None,
    };
    let ctx = Ctx {
        id,
        mentions: &mentions,
        color: cx.theme().palette.alias_label_primary.into(),
        quoted: false,
        depth: 0,
        heading: None,
        compact: false,
        record: false,
        reference: true,
    };
    inline_element(&nodes, &ctx, cx)
}

/// Render a Think body: every block in the surrounding 13px tertiary text.
pub(super) fn render_compact(source: &str, id: &str, cx: &App) -> AnyElement {
    let ctx = Ctx {
        id,
        mentions: &Mentions::default(),
        color: cx.theme().palette.alias_label_tertiary.into(),
        quoted: false,
        depth: 0,
        heading: None,
        compact: true,
        record: false,
        reference: false,
    };
    blocks(&markdown::parse_with_html_text(source), &ctx, cx)
}

/// Render a Trajectory record in the surrounding 13px text. A preview halves
/// the space between blocks.
pub(super) fn render_record(source: &str, preview: bool, cx: &App) -> AnyElement {
    let ctx = Ctx {
        id: "trajectory-record",
        mentions: &Mentions::default(),
        color: cx.theme().palette.alias_label_primary.into(),
        quoted: false,
        depth: 0,
        heading: None,
        compact: false,
        record: true,
        reference: false,
    };
    let nodes = markdown::parse_with_html_text(source);
    if !preview {
        return blocks(&nodes, &ctx, cx);
    }
    // The original's bare HTML text is no paragraph, so the paragraph after it
    // is the first and has no space above.
    let html_first = source.trim_start().starts_with('<');
    div()
        .flex()
        .flex_col()
        .children(nodes.iter().enumerate().map(|(ix, node)| {
            let gap = match ix {
                0 => 0.0,
                1 if html_first => 0.0,
                _ => block_top(&nodes, ix, false) / 2.0,
            };
            div().mt(px(gap)).child(block(node, &ctx, cx))
        }))
        .into_any_element()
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

/// Whether the code card `key` wraps its lines.
pub(super) fn wraps(key: &str, default: bool) -> bool {
    default != REWRAPPED.with_borrow(|cards| cards.contains(key))
}

/// Contents of a code card's header.
pub(super) struct CodeBar<'a> {
    pub(super) key: &'a str,
    pub(super) lang: Option<&'a str>,
    pub(super) title: Option<SharedString>,
    pub(super) status: Option<SharedString>,
    pub(super) copy: Option<String>,
    pub(super) wrapped: bool,
    /// Whether the header has its own wrap control.
    pub(super) rewraps: bool,
}

/// `CodeToolbar`: language and title, then the wrap and copy controls.
pub(super) fn code_bar(bar: CodeBar<'_>, cx: &App) -> Div {
    let theme = cx.theme();
    let p = theme.palette;
    let label = match bar.lang.filter(|lang| highlight::supports(lang)) {
        Some(lang) => SharedString::from(lang.to_owned()),
        None => cx.t("common", "codeBlock.title"),
    };
    let copy_key = format!("{}:copy", bar.key);
    let wrap_key = format!("{}:wrap", bar.key);
    let hover = p.alias_interactive_bg_hover;
    let tool = |id: &str, glyph: &'static str, tip: SharedString| {
        div()
            .id(SharedString::from(id.to_owned()))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(24.0))
            .rounded(px(dsh_ui_prelude::metrics::radius::SM))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(
                dsh_ui_prelude::icon(glyph)
                    .size(14.0)
                    .color(p.alias_label_secondary),
            )
            .child(hint(id.to_owned(), tip, Side::Top).live())
    };
    let wrap = tool(
        &wrap_key,
        if bar.wrapped { "nowrap-fill" } else { "wrap-fill" },
        cx.t(
            "common",
            if bar.wrapped { "codeBlock.unwrap" } else { "codeBlock.wrap" },
        ),
    )
    .on_click({
        let key = bar.key.to_owned();
        move |_, window, _| {
            REWRAPPED.with_borrow_mut(|cards| {
                if !cards.remove(&key) {
                    cards.insert(key.clone());
                }
            });
            window.refresh();
        }
    });
    let copy = bar.copy.map(|code| {
        tool(
            &copy_key,
            clip::glyph(&copy_key),
            cx.t("common", if clip::copied(&copy_key) { "copied" } else { "copy" }),
        )
        .on_click(move |_, window, cx| clip::copy(&copy_key, code.clone(), window, cx))
    });
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .pt(px(10.0))
        .pb(px(8.0))
        .pl(px(22.0))
        .pr(px(18.0))
        .text_size(px(11.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_tertiary)
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_none()
                        .font_family(theme.typography.code_family.clone())
                        .child(label),
                )
                .children(bar.title.map(dsh_ui_prelude::components::truncated)),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .children(
                    bar.status
                        .map(|status| div().mr(px(8.0)).whitespace_nowrap().child(status)),
                )
                .when(bar.rewraps, |tools| tools.child(wrap))
                .children(copy),
        )
}

/// A fence of a trajectory record: its language and a written copy control over
/// the wrapped source.
fn record_code(key: String, info: Option<&str>, text: &str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    let code = text.strip_suffix('\n').unwrap_or(text).to_owned();
    let lang = info.and_then(|info| info.split_whitespace().next());
    let copy_key = format!("{key}:copy");
    let copied = code.clone();
    let banner = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .px(px(14.0))
        .py(px(9.0))
        .text_size(px(11.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_primary)
        .child(
            dsh_ui_prelude::components::truncated(lang.unwrap_or_default().to_owned())
                .font_family(theme.typography.code_family.clone()),
        )
        .child(
            div()
                .id(SharedString::from(copy_key.clone()))
                .flex_none()
                .cursor_pointer()
                .child(cx.t(
                    "common",
                    if clip::copied(&copy_key) {
                        "copied"
                    } else {
                        "copy"
                    },
                ))
                .on_click(move |_, window, cx| clip::copy(&copy_key, copied.clone(), window, cx)),
        );
    let card = div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(dsh_ui_prelude::metrics::radius::LG))
        .bg(p.alias_markdown_code_block)
        .child(banner);
    if is_diff_fence_language(lang) {
        let rows = diff_rows(&code, true, cx);
        return card
            .child(super::tool_cards::code_rows(
                key,
                true,
                (16.0, 16.0),
                rows,
                cx,
            ))
            .into_any_element();
    }
    let size = theme.typography.code_font_size;
    let mut body = div()
        .p(px(16.0))
        .font_family(theme.typography.code_family.clone())
        .text_size(px(size))
        .line_height(px(8.0 + size));
    body.text_style()
        .get_or_insert_with(Default::default)
        .font_features = Some(FontFeatures::disable_ligatures());
    card.child(body.child(fence_text(code, lang, cx)))
        .into_any_element()
}

/// One code card: language, wrap and copy controls, then the source, with
/// syntax colors when `colored`.
pub(super) fn code_card(
    key: String,
    info: Option<&str>,
    text: &str,
    colored: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    let code = text.strip_suffix('\n').unwrap_or(text).to_owned();
    let lang = info.and_then(|info| info.split_whitespace().next());
    let wrapped = wraps(&key, true);
    let bar = code_bar(
        CodeBar {
            key: &key,
            lang,
            title: None,
            status: None,
            copy: Some(code.clone()),
            wrapped,
            rewraps: true,
        },
        cx,
    );
    let card = div()
        .flex()
        .flex_col()
        .rounded(px(dsh_ui_prelude::metrics::radius::LG))
        .bg(p.alias_markdown_code_block)
        .child(bar);
    if is_diff_fence_language(lang) {
        let rows = diff_rows(&code, colored, cx);
        return card
            .overflow_hidden()
            .child(super::tool_cards::code_rows(
                key,
                wrapped,
                (8.0, 16.0),
                rows,
                cx,
            ))
            .into_any_element();
    }
    let size = theme.typography.code_font_size;
    let mut body = div()
        .id(SharedString::from(key))
        .px(px(22.0))
        .pt(px(6.0))
        .pb(px(20.0))
        .font_family(theme.typography.code_family.clone())
        .text_size(px(size))
        .line_height(px(8.0 + size));
    // The bundled code face joins operators such as `->`; the oracle's does not.
    body.text_style()
        .get_or_insert_with(Default::default)
        .font_features = Some(FontFeatures::disable_ligatures());
    let source = fence_text(code, lang.filter(|_| colored), cx);
    body = if wrapped {
        body.child(source)
    } else {
        // A vertical wheel over the card keeps scrolling the transcript.
        body.style().restrict_scroll_to_axis = Some(true);
        body.flex()
            .overflow_x_scroll()
            .whitespace_nowrap()
            .child(div().flex_none().pr(px(22.0)).child(source))
    };
    card.child(body).into_any_element()
}

/// Token colors of each content row of a diff fence. Each file's old and new
/// sides are read on their own, so a string left open in a removed line does
/// not color the added ones.
fn diff_highlights(diff: &DiffFence, cx: &App) -> Vec<Vec<(Range<usize>, HighlightStyle)>> {
    let appearance = cx.theme().appearance;
    let mut rows = vec![Vec::new(); diff.rows.len()];
    for (file, lang) in &diff.languages {
        for other in [DiffRowKind::Add, DiffRowKind::Del] {
            let side: Vec<_> = diff
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.file == *file && is_diff_content(row) && row.kind != other)
                .collect();
            let code = side
                .iter()
                .map(|(_, row)| row.body.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let Some(spans) = highlight::spans(&code, lang) else {
                continue;
            };
            let mut start = 0;
            for (ix, row) in side {
                let end = start + row.body.len();
                // Context rows keep the old side's colors.
                if other == DiffRowKind::Add || row.kind == DiffRowKind::Add {
                    rows[ix] = spans
                        .iter()
                        .filter(|span| span.range.start < end && span.range.end > start)
                        .filter_map(|span| {
                            let range = span.range.start.max(start) - start
                                ..span.range.end.min(end) - start;
                            Some((range, span.style(appearance)?))
                        })
                        .collect();
                }
                start = end + 1;
            }
        }
    }
    rows
}

/// The full-width rows of a `diff` fence.
fn diff_rows(code: &str, colored: bool, cx: &App) -> Vec<AnyElement> {
    let theme = cx.theme();
    let p = theme.palette;
    let diff = parse_diff_fence(code);
    let mut highlights = if colored {
        diff_highlights(&diff, cx)
    } else {
        Vec::new()
    };
    let column = px(theme.typography.code_font_size * 0.6);
    diff.rows
        .iter()
        .enumerate()
        .map(|(ix, row)| {
            let colors = match row.kind {
                DiffRowKind::Add => Some((p.alias_file_diff_added_bg, p.alias_file_diff_added_marker)),
                DiffRowKind::Del => {
                    Some((p.alias_file_diff_deleted_bg, p.alias_file_diff_deleted_marker))
                }
                _ => None,
            };
            let line = div()
                .relative()
                .flex()
                .px(px(16.0))
                .min_h(px(8.0 + theme.typography.code_font_size))
                .when_some(colors, |line, (fill, marker)| {
                    line.bg(fill).child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(px(3.0))
                            .bg(marker),
                    )
                });
            match row.kind {
                DiffRowKind::Hunk => line
                    .text_color(p.alias_label_secondary)
                    .child(row.raw.clone()),
                DiffRowKind::Meta => line
                    .text_color(p.alias_label_tertiary)
                    .child(row.raw.clone()),
                _ => {
                    let text = StyledText::new(SharedString::from(row.body.clone()));
                    let text = match highlights.get_mut(ix).map(std::mem::take) {
                        Some(runs) if !runs.is_empty() => text.with_highlights(runs),
                        _ => text,
                    };
                    line.when(row.kind == DiffRowKind::Context, |line| {
                        line.text_color(p.alias_label_secondary)
                    })
                    .child(
                        div()
                            .flex_none()
                            .w(column * (row.marker.len() + 1) as f32)
                            .when_some(colors, |cell, (_, marker)| cell.text_color(marker))
                            .child(row.marker.clone()),
                    )
                    .child(div().flex_1().min_w_0().child(text))
                }
            }
            .into_any_element()
        })
        .collect()
}

/// Cell text and wrapped-width limits of the oracle table sheet.
const CELL_MIN: f32 = 100.0;
const CELL_MAX: f32 = 320.0;
const CELL_PAD: f32 = 16.0;
const TABLE_TEXT: f32 = 13.0;

fn plain_text(nodes: &[MarkdownNode], out: &mut String) {
    for node in nodes {
        match &node.kind {
            MarkdownKind::Text(text) | MarkdownKind::InlineCode(text) => out.push_str(text),
            MarkdownKind::SoftBreak | MarkdownKind::HardBreak => out.push(' '),
            _ => plain_text(&node.children, out),
        }
    }
}

/// Unwrapped width of one cell's text.
fn text_width(cell: &MarkdownNode, weight: FontWeight, cx: &App) -> f32 {
    let mut text = String::new();
    plain_text(&cell.children, &mut text);
    line_width(&text, TABLE_TEXT, weight, cx).ceil()
}

/// Unwrapped width of `text` in the interface font.
pub(super) fn line_width(text: &str, size: f32, weight: FontWeight, cx: &App) -> f32 {
    let system = cx.text_system();
    let mut font = gpui::font(cx.theme().typography.text_family.clone());
    font.weight = weight;
    let font = system.resolve_font(&font);
    text.chars()
        .map(|ch| {
            system
                .advance(font, px(size), ch)
                .map_or(size, |size| f32::from(size.width))
        })
        .sum::<f32>()
}

/// Outer width of each column from its widest cell.
fn column_widths(content: &[f32]) -> Vec<f32> {
    content
        .iter()
        .enumerate()
        .map(|(ix, width)| {
            // A header keeps its end padding, so only the first column is narrower.
            let pads = if ix == 0 { 1.0 } else { 2.0 };
            width.clamp(CELL_MIN, CELL_MAX) + pads * CELL_PAD
        })
        .collect()
}

fn table(node: &MarkdownNode, aligns: &[Alignment], ctx: &Ctx<'_>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let columns = aligns.len();
    let mut content = vec![0.0_f32; columns];
    for row in &node.children {
        let head = matches!(row.kind, MarkdownKind::Container(Tag::TableHead));
        let weight = if head { FontWeight::MEDIUM } else { FontWeight::NORMAL };
        for (ix, cell) in row.children.iter().take(columns).enumerate() {
            content[ix] = content[ix].max(text_width(cell, weight, cx));
        }
    }
    let widths = column_widths(&content);
    // Four or more columns keep their natural width and scroll sideways.
    let wide = columns >= 4 && !ctx.quoted;
    let rows = node.children.iter().map(|row| {
        let head = matches!(row.kind, MarkdownKind::Container(Tag::TableHead));
        div()
            .flex()
            .border_b(hairline())
            .border_color(if head { p.alias_border_l3 } else { p.alias_border_l2 })
            .when(head, |row| row.font_weight(FontWeight::MEDIUM))
            .children((0..columns).map(|ix| {
                let pad = |inside: bool| px(if inside { CELL_PAD } else { 0.0 });
                div()
                    .when(wide, |cell| cell.flex_none().w(px(widths[ix])))
                    .when(!wide, |cell| {
                        cell.flex_basis(px(widths[ix]))
                            .min_w(px(CELL_MIN.min(widths[ix])))
                            .map(|mut cell| {
                                cell.style().flex_grow = Some(widths[ix]);
                                cell.style().flex_shrink = Some(1.0);
                                cell
                            })
                    })
                    .pl(pad(ix > 0))
                    // Only body cells drop the last column's end padding.
                    .pr(pad(head || ix + 1 < columns))
                    .py(px(if ctx.compact { 4.0 } else { 10.0 }))
                    .map(|cell| match aligns[ix] {
                        Alignment::Center => cell.text_center(),
                        Alignment::Right => cell.text_right(),
                        Alignment::Left | Alignment::None => cell,
                    })
                    .children(
                        row.children
                            .get(ix)
                            .map(|cell| inline_element(&cell.children, ctx, cx)),
                    )
            }))
    });
    let body = div()
        .flex()
        .flex_col()
        .text_size(px(TABLE_TEXT))
        .line_height(px(if ctx.compact { 20.0 } else { 22.0 }))
        .children(rows);
    if !wide {
        return gpui::selectable_table(body.w_full()).into_any_element();
    }
    let mut scroller = div().id(SharedString::from(format!(
        "{}:table:{}",
        ctx.id, node.source.start
    )));
    scroller.style().restrict_scroll_to_axis = Some(true);
    scroller
        .flex()
        .w_full()
        .pb(px(5.0))
        .overflow_x_scroll()
        .child(gpui::selectable_table(body.flex_none()))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_clamp_text_and_drop_the_outer_padding() {
        assert_eq!(column_widths(&[10.0, 500.0, 150.0]), [116.0, 352.0, 182.0]);
    }

    #[test]
    fn copied_text_drops_chip_padding() {
        let chip = format!("a {}b c{}.", CHIP_PAD[0], CHIP_PAD[1]);
        assert_eq!(without_padding(&chip), "a b c.");
    }

    #[test]
    fn adjacent_margins_collapse() {
        let tops = |source: &str| {
            let nodes = markdown::parse(source);
            (0..nodes.len()).map(|ix| block_top(&nodes, ix, false)).collect::<Vec<_>>()
        };
        assert_eq!(tops("a\n\n# b\n\nc"), [0.0, 32.0, 16.0]);
        assert_eq!(tops("#### a\n\n- b"), [0.0, 8.0]);
        assert_eq!(tops("a\n\n---\n\nb"), [0.0, 32.0, 32.0]);
    }

    #[test]
    fn only_web_and_mail_links_open() {
        assert!(is_safe_url("https://example.com"));
        assert!(is_safe_url("mailto:a@example.com"));
        assert!(!is_safe_url("javascript:alert(1)"));
    }
}
