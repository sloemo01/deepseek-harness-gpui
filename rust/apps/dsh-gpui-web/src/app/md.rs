//! Assistant reply markdown from the oracle `MarkdownText` stylesheet: 16px
//! block rhythm, 32/16px heading margins, 18px list indentation with 6px item
//! gaps, linked text in the link alias, inline-code chips, file-link chips for
//! the turn's produced files, measured tables, and syntax-highlighted fences
//! with wrap and copy controls.

use std::cell::RefCell;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use dsh_client_ui_primitives::units::u130a::{LinkIconKind, classify_link_path};
use dsh_client_ui_primitives::units::u130c::{
    DiffFence, DiffRowKind, is_diff_content, is_diff_fence_language, parse_diff_fence,
};
use dsh_client_ui_primitives::units::u146c::file_link::{FileLink, parse_file_link};
use dsh_ui_prelude::{
    ActiveTheme, Localize,
    app_names::{self, AppNames},
    components::hairline,
    hint::{Side, hint},
    markdown::{self, Alignment, HeadingLevel, MarkdownKind, MarkdownNode, Tag},
};
use gpui::{
    AnyElement, App, Div, FontFeatures, FontStyle, FontWeight, HighlightStyle, Hsla, InteractiveElement,
    InteractiveText, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    StrikethroughStyle, Styled, StyledText, TextStyle, Window, div, prelude::FluentBuilder, px,
};

use super::live_mark::{Moves, live_mark};
use super::stream::Pace;
use super::{clip, highlight, math::{self, Formula}, object_menu::Object};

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
    /// The eye of a hidden value.
    Secret((SharedString, SharedString)),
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
    /// Leave raw HTML out, as code hosts do with comments and unknown tags.
    /// Without it the HTML shows as the text it is written in.
    pub(super) omit_html: bool,
    /// Plugins may take over the code blocks.
    pub(super) plugins: bool,
}

/// Draws one Markdown image from its destination and alt text.
pub(super) type ImageHook = Rc<dyn Fn(&str, SharedString, &App) -> Option<AnyElement>>;

impl Mentions {
    /// Text written on a code host, with its pictures at most `column` wide.
    pub(super) fn hosted(hero: gpui::WeakEntity<super::Hero>, column: f32) -> Self {
        Self {
            image: Some(Rc::new(move |address, alt, cx| {
                let picture = super::message_images::Picture::remote(address)?;
                Some(super::message_images::markdown_image(
                    &picture, alt, None, &hero, column, cx,
                ))
            })),
            omit_html: true,
            ..Self::default()
        }
    }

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
/// The same for the 3px padding of Think chips, which wrap as text. A thin
/// space would be lost from copied text such as `10\u{2009}000`.
const COMPACT_PAD: &str = "\u{2006}";
/// The same for replies on a touch screen, 3.5px at 14px, also `ATOM_EDGE`s.
const TOUCH_PAD: &str = "\u{2005}";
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
pub(super) const REFERENCE_SLOT: &str = "\u{2003}\u{2009}\u{2006}\u{200A}";

/// Selected text without the spaces that make room for chips and icons, and
/// with the TeX of its formulas.
pub(super) fn without_padding(text: &str) -> String {
    [ICON_SLOT, REFERENCE_SLOT, CHIP_PAD[0], CHIP_PAD[1], TOUCH_PAD, COMPACT_PAD]
        .iter()
        .fold(math::with_sources(text), |text, pad| text.replace(pad, ""))
}

const BLOCK_GAP: f32 = 16.0;

fn block_gap() -> f32 {
    dsh_ui_prelude::touch::pick(BLOCK_GAP, 12.0)
}

/// Space above a heading, and around a rule.
fn section_gap() -> f32 {
    dsh_ui_prelude::touch::pick(32.0, 20.0)
}

/// Space between a code card's sides and its text.
pub(super) fn code_side() -> f32 {
    dsh_ui_prelude::touch::pick(22.0, 14.0)
}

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
    /// Space kept for each formula.
    formulas: Vec<(Range<usize>, Formula)>,
    mentions: &'m Mentions,
    in_link: bool,
    compact: bool,
    /// Links are user-message file references.
    reference: bool,
    /// Weight of strong text.
    strong: FontWeight,
    pace: Option<&'m Pace>,
    fades: Vec<(Range<usize>, HighlightStyle)>,
    /// How opaque the box of each entry of `code` is.
    boxes: Vec<f32>,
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

/// Push inline code whose `value` is written at byte `source`.
fn push_chip(
    out: &mut Inline<'_>,
    source: usize,
    value: &str,
    style: HighlightStyle,
    path: Option<String>,
    cx: &App,
) {
    let p = cx.theme().palette;
    let chip = style;
    let start = out.text.len();
    let [open, close] = match out.compact {
        true => [COMPACT_PAD; 2],
        false if dsh_ui_prelude::touch::is() => [TOUCH_PAD; 2],
        false => CHIP_PAD,
    };
    push(out, open, chip);
    let body = out.text.len();
    let faded = out.fades.len();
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
            fade(out, source, value);
            push(out, value, link);
            out.files
                .push((body..out.text.len(), Target::File(FileLink { path, line: None })));
        }
        None => {
            fade(out, source, value);
            push(out, value, chip);
        }
    }
    let text_start = out.text.len() - value.len();
    // The box comes with the first word in it.
    let out_by = out.fades[faded..]
        .first()
        .filter(|(range, _)| range.start == text_start)
        .and_then(|(_, style)| style.fade_out);
    out.boxes.push(1.0 - out_by.unwrap_or(0.0));
    push(out, close, chip);
    out.code.push(start..out.text.len());
}

fn collect_inline(nodes: &[MarkdownNode], style: HighlightStyle, out: &mut Inline<'_>, cx: &App) {
    let p = cx.theme().palette;
    for node in nodes {
        match &node.kind {
            MarkdownKind::Text(text) => {
                fade(out, node.source.start, text);
                push(out, text, style);
            }
            MarkdownKind::SoftBreak => push(out, " ", style),
            MarkdownKind::HardBreak => push(out, "\n", style),
            MarkdownKind::Math { tex, .. } => push_formula(out, tex, style, cx),
            MarkdownKind::InlineCode(code) => {
                // Inline code renders line endings as spaces, as mdast-to-hast.
                let value = code.replace(['\r', '\n'], " ");
                let path = (!out.in_link)
                    .then(|| out.mentions.resolve(&value))
                    .flatten();
                push_chip(out, node.source.start + 1, &value, style, path, cx);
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

fn push_formula(out: &mut Inline<'_>, tex: &str, style: HighlightStyle, cx: &App) {
    let formula = Formula::new(tex, false);
    if !formula.is_readable() {
        let color = Some(gpui::rgb(KATEX_ERROR).into());
        return push(out, tex, HighlightStyle { color, ..style });
    }
    let start = out.text.len();
    out.text.push_str(&formula.slot(formula_scale(out.compact), space_widths(cx)));
    out.formulas.push((start..out.text.len(), formula));
}

/// KaTeX's stock `errorColor`.
const KATEX_ERROR: u32 = 0xcc0000;

fn formula_scale(compact: bool) -> f32 {
    if compact { 1.0 } else { math::SCALE }
}

fn interface_font(cx: &App) -> gpui::FontId {
    cx.text_system()
        .resolve_font(&gpui::font(cx.theme().typography.text_family.clone()))
}

fn space_widths(cx: &App) -> impl Fn(char) -> f32 + '_ {
    math::space_widths(cx.text_system(), interface_font(cx))
}

/// How far the interface font's baseline is below a line's middle, in ems.
fn baseline_drop(cx: &App) -> f32 {
    let (system, font) = (cx.text_system(), interface_font(cx));
    let (ascent, descent) = (system.ascent(font, px(100.0)), system.descent(font, px(100.0)));
    (f32::from(ascent) - f32::from(descent).abs()) / 200.0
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

/// Note which part of `text`, pushed next and written at byte `source`, fades in.
fn fade(out: &mut Inline<'_>, source: usize, text: &str) {
    if let Some(pace) = out.pace {
        out.fades.extend(pace.highlights(source, out.text.len(), text));
    }
}

fn push(out: &mut Inline<'_>, text: &str, style: HighlightStyle) {
    let start = out.text.len();
    out.text.push_str(text);
    if style != HighlightStyle::default() {
        out.highlights.push((start..out.text.len(), style));
    }
}

/// How strong the blue behind an application name is.
const APP_FILL: f32 = 0.12;

/// The box of an application name, and its icon.
type AppMark = (Range<usize>, Option<std::sync::Arc<gpui::RenderImage>>);

/// Colour the names of allowed applications in a sent message, and make room
/// for the icon of each before it.
fn mark_apps(
    inline: &mut Inline<'_>,
    stands: &mut [(Range<usize>, SharedString)],
    eyes: &mut [(Range<usize>, bool)],
    cx: &App,
) -> Vec<AppMark> {
    let mut marks: Vec<AppMark> = Vec::new();
    let Some(names) = cx.try_global::<AppNames>() else {
        return marks;
    };
    let color: Hsla = cx.theme().palette.alias_state_business_primary.into();
    // From the back, so that the places still to do stay where they were found.
    for found in app_names::find(&inline.text, &names.0).into_iter().rev() {
        // Links, labels and keys keep their own look.
        let taken = inline
            .highlights
            .iter()
            .map(|(range, _)| range)
            .chain(inline.files.iter().map(|(range, _)| range))
            .chain(&inline.code)
            .any(|range| range.start < found.end && found.start < range.end);
        if taken {
            continue;
        }
        let icon = super::app_chips::icon(&inline.text[found.clone()], cx);
        let slot = if icon.is_some() { REFERENCE_SLOT } else { "" };
        let shift = |range: &mut Range<usize>| {
            if range.start >= found.start {
                *range = range.start + slot.len()..range.end + slot.len();
            }
        };
        inline.highlights.iter_mut().for_each(|(range, _)| shift(range));
        inline.files.iter_mut().for_each(|(range, _)| shift(range));
        inline.code.iter_mut().for_each(shift);
        stands.iter_mut().for_each(|(range, _)| shift(range));
        eyes.iter_mut().for_each(|(range, _)| shift(range));
        marks.iter_mut().for_each(|(range, _)| shift(range));
        inline.glyphs.iter_mut().filter(|(at, _)| *at >= found.start).for_each(|(at, _)| *at += slot.len());
        inline.text.insert_str(found.start, slot);
        let name = found.start + slot.len()..found.end + slot.len();
        let at = inline.highlights.partition_point(|(range, _)| range.start < found.start);
        inline.highlights.insert(at, (name.clone(), HighlightStyle { color: Some(color), ..Default::default() }));
        marks.push((found.start..name.end, icon.flatten()));
    }
    marks
}

/// Shorten the keys of a sent message, in the code family and with an eye each.
fn hide_secrets(
    inline: &mut Inline<'_>,
    id: &str,
    stands: &mut Vec<(Range<usize>, SharedString)>,
    eyes: &mut Vec<(Range<usize>, bool)>,
) {
    // Link text and folder labels are highlighted, and stay whole.
    let links: Vec<_> = inline.highlights.iter().map(|(range, _)| range.clone())
        .chain(inline.files.iter().map(|(range, _)| range.clone()))
        .collect();
    let Some(masked) = super::secrets::mask(id, &inline.text, &links, REFERENCE_SLOT) else {
        return;
    };
    let moved = |range: &Range<usize>| masked.moved(range.start)..masked.moved(range.end);
    inline.highlights.iter_mut().for_each(|(range, _)| *range = moved(range));
    inline.files.iter_mut().for_each(|(range, _)| *range = moved(range));
    inline.glyphs.iter_mut().for_each(|(at, _)| *at = masked.moved(*at));
    *stands = masked.stands();
    for value in &masked.values {
        inline.code.push(value.at.clone());
        inline.files.push((value.eye.clone(), Target::Secret(value.key.clone())));
        eyes.push((value.eye.clone(), value.shown));
    }
    inline.text = masked.text;
}

fn inline_element(nodes: &[MarkdownNode], ctx: &Ctx<'_>, cx: &App) -> AnyElement {
    let mut inline = Inline {
        text: String::new(),
        highlights: Vec::new(),
        code: Vec::new(),
        files: Vec::new(),
        glyphs: Vec::new(),
        formulas: Vec::new(),
        mentions: ctx.mentions,
        in_link: false,
        compact: ctx.compact,
        reference: ctx.reference,
        strong: ctx.heading.unwrap_or(FontWeight::SEMIBOLD),
        pace: ctx.pace.map(|(pace, _)| pace),
        fades: Vec::new(),
        boxes: Vec::new(),
    };
    collect_inline(nodes, HighlightStyle::default(), &mut inline, cx);
    let mut stands = Vec::new();
    let mut eyes = Vec::new();
    let mut apps = Vec::new();
    if ctx.reference {
        hide_secrets(&mut inline, ctx.id, &mut stands, &mut eyes);
        apps = mark_apps(&mut inline, &mut stands, &mut eyes, cx);
    }
    if !inline.fades.is_empty() {
        inline.highlights = gpui::combine_highlights(inline.highlights, inline.fades).collect();
    }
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
    let styled = styled.stands_for(stands);
    let glyphs = inline.glyphs;
    let formulas = inline.formulas;
    let scale = formula_scale(ctx.compact);
    let drop = baseline_drop(cx);
    // CSS grows the one line a tall formula is on. Lines of one text share a
    // height here, so they all grow.
    let (size, line) = ctx.text;
    let grown = formulas
        .iter()
        .map(|(_, formula)| {
            let (_, height, depth) = formula.extent();
            let above = height * scale * size + drop * size;
            let below = depth * scale * size - drop * size;
            above.max(below) * 2.0
        })
        .fold(line, f32::max);
    let chips: Vec<_> = inline.code.into_iter().zip(inline.boxes).collect();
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
            .click_slop(super::selection::click_slop())
            .on_click(ranges.clone(), move |ix, window, cx| match targets.get(ix) {
                Some(Target::File(file)) => {
                    if let Some(open) = &open {
                        open(file.clone(), window, cx);
                    }
                }
                Some(Target::Url(url)) => super::account::open_url(url),
                Some(Target::Secret(key)) => super::secrets::toggle(key, window),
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
        let text = if eyes.is_empty() {
            text
        } else {
            let eyes = eyes.clone();
            text.tooltip(move |index, _, cx| {
                let (_, shown) = eyes.iter().find(|(eye, _): &&(Range<usize>, bool)| eye.contains(&index))?;
                Some(super::secrets::tooltip(*shown, cx))
            })
        };
        div()
            .on_mouse_down(gpui::MouseButton::Right, move |event, _, cx| {
                let link = HOVERED_LINK.with_borrow(|link| {
                    let (id, ix) = link.as_ref()?;
                    (*id == menu_id).then_some(*ix)
                });
                let object = match link.and_then(|ix| menu_targets.get(ix)) {
                    Some(Target::File(file)) => Object::File(file.path.clone()),
                    Some(Target::Url(url)) => Object::Url(url.clone()),
                    Some(Target::Secret(_)) | None => return,
                };
                super::object_menu::open(object, event, cx);
            })
            .child(text)
            .into_any_element()
    };
    if glyphs.is_empty() && chips.is_empty() && ranges.is_empty() && formulas.is_empty() && apps.is_empty() {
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
    let (chip_fill, chip_border) = (Hsla::from(p.alias_markdown_inline_code), Hsla::from(p.alias_border_l1));
    let compact = ctx.compact;
    let reference = ctx.reference;
    let slot_len = if reference { REFERENCE_SLOT.len() } else { ICON_SLOT.len() };
    let behind = layout.clone();
    let app_fill = Hsla::from(p.alias_state_business_primary).opacity(APP_FILL);
    let app_boxes: Vec<_> = apps.iter().map(|(range, _)| range.clone()).collect();
    let outlines = Rc::new(RefCell::new(Vec::new()));
    let outlined = outlines.clone();
    let color = ctx.color;
    div()
        .relative()
        .when(grown > line + 1.0, |text| text.line_height(px(grown)))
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
                    for app in &app_boxes {
                        for mut bounds in behind.range_bounds(app.clone()) {
                            bounds.origin.x -= px(2.0);
                            bounds.size.width += px(4.0);
                            bounds.origin.y += px(1.0);
                            bounds.size.height -= px(2.0);
                            window.paint_smooth_quad(gpui::fill(bounds, app_fill).corner_radii(px(5.0)));
                        }
                    }
                    for (chip, shown) in &chips {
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
                            let clear = gpui::transparent_black();
                            window.paint_smooth_quad(gpui::quad(
                                bounds,
                                px(corner),
                                chip_fill.opacity(*shown),
                                hairline(),
                                clear,
                                gpui::BorderStyle::Solid,
                            ));
                            // Drawn after the text, so that a selection leaves it.
                            outlines.borrow_mut().push(gpui::quad(
                                bounds,
                                px(corner),
                                clear,
                                hairline(),
                                chip_border.opacity(*shown),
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
                    for outline in outlined.borrow_mut().drain(..) {
                        window.paint_smooth_quad(outline);
                    }
                    let line = layout.line_height();
                    let font = window.text_style().font_size.to_pixels(window.rem_size());
                    let size = if reference { font } else { font * 1.1 };
                    let lead = if reference { px(2.0) } else { font * 0.18 };
                    let em = f32::from(font) * scale;
                    for (range, formula) in &formulas {
                        let Some(slot) = layout.range_bounds(range.clone()).into_iter().next() else {
                            continue;
                        };
                        let spare = slot.size.width - px(formula.extent().0 * em);
                        let at = gpui::point(
                            slot.origin.x + spare.max(px(0.0)) / 2.0,
                            slot.origin.y + line / 2.0 + font * drop,
                        );
                        formula.paint(at, em, color, window, cx);
                    }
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
                    for (range, icon) in &apps {
                        let Some(icon) = icon else { continue };
                        let slot = layout.range_bounds(range.start..range.start + slot_len);
                        let Some(origin) = slot.first().map(|slot| slot.origin) else {
                            continue;
                        };
                        let bounds = gpui::Bounds {
                            origin: gpui::point(origin.x + lead, origin.y + (line - size) / 2.0),
                            size: gpui::size(size, size),
                        };
                        let _ = window.paint_image(bounds, gpui::Corners::all(px(3.0)), icon.clone(), 0, false);
                    }
                    for (eye, shown) in &eyes {
                        let color = p.alias_label_secondary.into();
                        super::secrets::paint_eye(&layout, eye.clone(), *shown, color, window, cx);
                    }
                    let hovered = HOVERED_LINK.with_borrow(|hovered| {
                        hovered.as_ref().filter(|(hovered, _)| *hovered == id).map(|(_, ix)| *ix)
                    });
                    // Links in a Think body are always underlined.
                    let lined = ranges.iter().enumerate().filter(|(ix, range)| {
                        (compact || hovered == Some(*ix)) && !eyes.iter().any(|(eye, _)| eye == *range)
                    });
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

/// KaTeX's `.katex-display`: a centered formula that scrolls sideways when it
/// is too wide, with its tag at the right edge.
fn display_formula(tex: &str, source: usize, ctx: &Ctx<'_>, cx: &App) -> AnyElement {
    let formula = Formula::new(tex, true);
    if !formula.is_readable() {
        return div()
            .text_color(gpui::rgb(KATEX_ERROR))
            .child(tex.to_owned())
            .into_any_element();
    }
    let scale = formula_scale(ctx.compact);
    let em = ctx.text.0 * scale;
    let (width, height, depth) = formula.extent();
    let total = px((height + depth) * em);
    // The spaces carry the formula's TeX into a selection.
    let slot = StyledText::new(SharedString::from(formula.slot(scale, space_widths(cx))));
    let layout = slot.layout().clone();
    let color = ctx.color;
    let tag = formula.has_tag().then(|| {
        let formula = formula.clone();
        gpui::canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let at = gpui::point(bounds.right(), bounds.top() + px(height * em));
                formula.paint_tag(at, em, color, window);
            },
        )
        .absolute()
        .size_full()
    });
    let mut scroller = div().id(SharedString::from(format!("{}:math:{source}", ctx.id)));
    scroller.style().restrict_scroll_to_axis = Some(true);
    div()
        .relative()
        .w_full()
        .child(
            scroller.flex().w_full().overflow_x_scroll().child(
                div()
                    .relative()
                    .flex_none()
                    .mx_auto()
                    .min_w(px(width * em))
                    .h(total)
                    .line_height(total)
                    .whitespace_nowrap()
                    .child(slot)
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            move |bounds, (), window, cx| {
                                let left = layout
                                    .range_bounds(0..layout.len())
                                    .first()
                                    .map_or(bounds.left(), |slot| slot.left());
                                let at = gpui::point(left, bounds.top() + px(height * em));
                                formula.paint(at, em, color, window, cx);
                            },
                        )
                        .absolute()
                        .inset_0()
                        .size_full(),
                    ),
            ),
        )
        .children(tag)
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
    /// Size and line height of the surrounding text.
    text: (f32, f32),
    /// Sets TeX as formulas, which the oracle does once a reply is complete.
    math: bool,
    /// Whether more of the text may arrive.
    live: bool,
    /// What shows of a text that still comes in, and its whole source.
    pace: Option<(&'a Pace, &'a str)>,
    /// The color behind the text, where a table's edges may fade into it.
    ground: Option<Hsla>,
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
        _ if minor(node) => (block_gap(), if next.is_some_and(is_list) { 8.0 } else { block_gap() }),
        MarkdownKind::Container(Tag::Heading { .. }) => (section_gap(), block_gap()),
        MarkdownKind::Container(Tag::List(_)) => {
            (if previous.is_some_and(minor) { 8.0 } else { block_gap() }, block_gap())
        }
        MarkdownKind::Container(Tag::BlockQuote(_)) => (block_gap(), 0.0),
        MarkdownKind::Container(Tag::Table(_)) => (0.0, 0.0),
        MarkdownKind::CodeBlock { .. } => (block_gap(), 11.0),
        MarkdownKind::Rule => (section_gap(), section_gap()),
        _ => (block_gap(), block_gap()),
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

fn item_gap(compact: bool) -> f32 {
    if compact { 2.0 } else { dsh_ui_prelude::touch::pick(ITEM_GAP, 4.0) }
}

/// Item `ix` of a list that counts from `start`, with its marker.
fn list_row(
    start: Option<u64>,
    ix: usize,
    item: &MarkdownNode,
    ctx: &Ctx<'_>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let marker = match start {
        Some(first) => div().child(format!("{}.", first + ix as u64)).into_any_element(),
        None => bullet(
            ctx.depth,
            if ctx.compact { 7.5 } else { 10.0 },
            if ctx.compact { ctx.color } else { p.alias_label_secondary.into() },
        ),
    };
    let ctx = &Ctx { depth: ctx.depth + 1, ..*ctx };
    div()
        .flex()
        .child(
            div()
                .flex_none()
                .w(px(LIST_INDENT))
                .map(|seat| match start {
                    // Numbers end just before the text, as CSS outside markers
                    // do.
                    Some(_) => seat.flex().justify_end().pr(px(4.0)).whitespace_nowrap(),
                    None => seat.relative(),
                })
                .when(!ctx.compact, |seat| seat.text_color(p.alias_label_secondary))
                .child(marker),
        )
        .child(div().flex().flex_col().flex_1().min_w_0().children(list_item(item, ctx, cx)))
        .into_any_element()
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
                        text: if ctx.compact { ctx.text } else { (size, line) },
                        ..*ctx
                    },
                    cx,
                ))
                .into_any_element()
        }
        MarkdownKind::Container(Tag::List(start)) => {
            let items = node.children.iter().enumerate();
            div()
                .flex()
                .flex_col()
                .gap(px(item_gap(ctx.compact)))
                .children(items.map(|(ix, item)| list_row(*start, ix, item, ctx, cx)))
                .into_any_element()
        }
        MarkdownKind::Container(Tag::BlockQuote(_)) => div()
            .pl(px(if ctx.compact { 8.0 } else { 14.0 }))
            .border_l(px(2.0))
            .border_color(p.alias_label_caption)
            .child(blocks(&node.children, &Ctx { quoted: true, ..*ctx }, cx))
            .into_any_element(),
        MarkdownKind::Math { tex, display: true } => {
            display_formula(tex, node.source.start, ctx, cx)
        }
        MarkdownKind::CodeBlock { info, text }
            if ctx.math && info.as_deref().is_some_and(is_math_fence) =>
        {
            display_formula(text, node.source.start, ctx, cx)
        }
        MarkdownKind::CodeBlock { info, text } if ctx.record => record_code(
            format!("{}:fence:{}", ctx.id, node.source.start),
            info.as_deref(),
            text,
            cx,
        ),
        MarkdownKind::CodeBlock { info, text } => {
            let card = paced_code_card(
                format!("{}:fence:{}", ctx.id, node.source.start),
                info.as_deref(),
                text,
                !ctx.compact,
                ctx.pace.map_or_else(Vec::new, |(pace, source)| {
                    let code = text.strip_suffix('\n').unwrap_or(text);
                    pace.highlights(markdown::code_start(source, node), 0, code)
                }),
                cx,
            );
            if ctx.mentions.plugins {
                super::plugin_bridge::code_block(ctx.id, node.source.start, card)
            } else {
                card
            }
        }
        MarkdownKind::Container(Tag::Table(aligns)) => table(node, aligns, ctx, cx),
        MarkdownKind::Rule => div().h(hairline()).bg(p.alias_border_l2).into_any_element(),
        MarkdownKind::Container(_) => blocks(&node.children, ctx, cx),
        _ => inline_element(std::slice::from_ref(node), ctx, cx),
    }
}

fn is_math_fence(info: &str) -> bool {
    info.split_whitespace().next() == Some("math")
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
                | MarkdownKind::Math { display: true, .. }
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
                MarkdownKind::Container(Tag::List(_)) => (4.0, block_gap()),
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

/// Parts from which a text draws only those near the visible area.
const LONG: usize = 24;
/// Parts that a long text passes over together, so that a frame costs about the
/// same however long the text is.
const RUN: usize = 24;
/// Runs at each end of a text whose height is never estimated.
const EXACT: usize = 2;

/// Whether `node` holds an image, whose height its source does not tell.
fn pictured(node: &MarkdownNode) -> bool {
    matches!(node.kind, MarkdownKind::Container(Tag::Image { .. }))
        || node.children.iter().any(pictured)
}

/// A block of a whole text, or one item of a list there.
#[derive(Clone, Copy)]
struct Part {
    block: usize,
    item: Option<usize>,
    /// Space above it.
    top: f32,
}

fn parts(nodes: &[MarkdownNode], compact: bool) -> Vec<Part> {
    let mut parts = Vec::new();
    for (block, node) in nodes.iter().enumerate() {
        let top = block_top(nodes, block, compact);
        if is_list(node) && !node.children.is_empty() {
            parts.extend((0..node.children.len()).map(|item| Part {
                block,
                item: Some(item),
                top: if item == 0 { top } else { item_gap(compact) },
            }));
        } else {
            parts.push(Part { block, item: None, top });
        }
    }
    parts
}

/// A whole text being drawn, with the owned form of its [`Ctx`].
struct Document {
    nodes: Vec<MarkdownNode>,
    source: String,
    id: String,
    mentions: Mentions,
    pace: Option<Pace>,
    color: Hsla,
    compact: bool,
    text: (f32, f32),
    math: bool,
    ground: Option<Hsla>,
}

impl Document {
    fn node(&self, part: Part) -> &MarkdownNode {
        let block = &self.nodes[part.block];
        part.item.map_or(block, |item| &block.children[item])
    }

    fn draw(&self, part: Part, cx: &App) -> AnyElement {
        let ctx = Ctx {
            id: &self.id,
            mentions: &self.mentions,
            color: self.color,
            quoted: false,
            depth: 0,
            heading: None,
            compact: self.compact,
            record: false,
            reference: false,
            text: self.text,
            math: self.math,
            live: false,
            pace: self.pace.as_ref().map(|pace| (pace, self.source.as_str())),
            ground: self.ground,
        };
        let node = self.node(part);
        match (part.item, &self.nodes[part.block].kind) {
            (Some(item), MarkdownKind::Container(Tag::List(start))) => {
                list_row(*start, item, node, &ctx, cx)
            }
            _ => block(node, &ctx, cx),
        }
    }

    /// Changes with what the height of `part` depends on, the width aside.
    fn content(&self, part: Part, code_size: f32) -> u64 {
        let range = &self.node(part).source;
        let shown = self.pace.as_ref().map_or(self.source.len(), |pace| pace.end);
        let end = range.end.min(shown).max(range.start);
        let source = self.source.as_bytes().get(range.start..end).unwrap_or_default();
        let math = self.math
            && source.iter().any(|byte| matches!(byte, b'$' | b'\\'))
            && std::str::from_utf8(source).is_ok_and(markdown::has_math);
        let mut content = std::hash::DefaultHasher::new();
        source.hash(&mut content);
        (math, self.compact).hash(&mut content);
        [self.text.0, self.text.1, code_size].map(f32::to_bits).hash(&mut content);
        if self.mentions.plugins {
            super::plugin_bridge::code_block_heights(&self.id, range).hash(&mut content);
        }
        content.finish()
    }

    /// About the height of `part`.
    fn estimate(&self, part: Part) -> f32 {
        const LINE_CHARS: usize = 100;
        let node = self.node(part);
        let written = self.source.get(node.source.clone()).unwrap_or_default();
        let lines: usize = written
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len().div_ceil(LINE_CHARS))
            .sum();
        let card = if matches!(node.kind, MarkdownKind::CodeBlock { .. }) { 30.0 } else { 0.0 };
        part.top + lines as f32 * self.text.1 + card
    }

    /// Names `part` among the parts of the text, also while more comes in.
    fn name(&self, part: Part) -> String {
        match part.item {
            Some(item) => format!("{}/{item}", part.block),
            None => part.block.to_string(),
        }
    }

    /// The parts `run`, without the space above the first.
    fn run(self: &Rc<Self>, run: &[Part], code_size: f32, cx: &App) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .children(run.iter().enumerate().map(|(ix, &part)| {
                let top = px(if ix == 0 { 0.0 } else { part.top });
                if pictured(self.node(part)) {
                    return div().mt(top).child(self.draw(part, cx)).into_any_element();
                }
                let id = SharedString::from(format!("{}/{}", self.id, self.name(part)));
                let text = self.clone();
                gpui::lazy_block(id, self.content(part, code_size), top, move |_, cx| {
                    text.draw(part, cx)
                })
                .into_any_element()
            }))
            .into_any_element()
    }
}

/// The blocks of `source`, a reply or thinking text that [`Ctx::id`] names
/// alone.
fn document(source: &str, ctx: &Ctx<'_>, cx: &App) -> AnyElement {
    let whole = if ctx.live {
        markdown::tail(source).complete(source)
    } else {
        source.into()
    };
    let source = &*whole;
    let ctx = &Ctx { pace: ctx.pace.map(|(pace, _)| (pace, source)), ..*ctx };
    let nodes = parse(source, ctx);
    if ctx.mentions.plugins {
        let mut found = Vec::new();
        code_blocks(&nodes, ctx.math, &mut found);
        let live = ctx.live || ctx.pace.is_some();
        super::plugin_bridge::reply_code_blocks(ctx.id, live, found.into_iter());
    }
    let parts = parts(&nodes, ctx.compact);
    if parts.len() < LONG {
        return blocks(&nodes, ctx, cx);
    }
    let text = Rc::new(Document {
        nodes,
        source: source.to_owned(),
        id: ctx.id.to_owned(),
        mentions: ctx.mentions.clone(),
        pace: ctx.pace.map(|(pace, _)| pace.clone()),
        color: ctx.color,
        compact: ctx.compact,
        text: ctx.text,
        math: ctx.math,
        ground: ctx.ground,
    });
    let code_size = cx.theme().typography.code_font_size;
    let runs = parts.len().div_ceil(RUN);
    div()
        .flex()
        .flex_col()
        .children(parts.chunks(RUN).enumerate().map(|(nth, run)| {
            let top = px(run[0].top);
            // A picture's height is known only once it is there.
            if run.iter().any(|part| pictured(text.node(*part))) {
                return div().mt(top).child(text.run(run, code_size, cx)).into_any_element();
            }
            let mut content = std::hash::DefaultHasher::new();
            for part in run {
                (text.content(*part, code_size), part.top.to_bits()).hash(&mut content);
            }
            let id = format!("{}/run/{}", text.id, text.name(run[0]));
            // A text that long is opened without measuring all of it at once.
            // Its first runs show then, or its last ones, which also change.
            let estimate = (EXACT..runs.saturating_sub(EXACT)).contains(&nth).then(|| {
                run.iter().map(|part| text.estimate(*part)).sum::<f32>() - run[0].top
            });
            let (text, run) = (text.clone(), run.to_vec());
            let block = gpui::lazy_block(SharedString::from(id), content.finish(), top, {
                move |_, cx| text.run(&run, code_size, cx)
            });
            match estimate {
                Some(height) => block.estimate(px(height)).into_any_element(),
                None => block.into_any_element(),
            }
        }))
        .into_any_element()
}

/// The code blocks in `nodes`, in order: start, language and text. A formula
/// is none once it is set.
fn code_blocks<'a>(nodes: &'a [MarkdownNode], math: bool, found: &mut Vec<(usize, &'a str, &'a str)>) {
    for node in nodes {
        match &node.kind {
            MarkdownKind::CodeBlock { info, text } if !(math && info.as_deref().is_some_and(is_math_fence)) => {
                let language = info.as_deref().and_then(|info| info.split_whitespace().next()).unwrap_or_default();
                found.push((node.source.start, language, text.strip_suffix('\n').unwrap_or(text)));
            }
            _ => code_blocks(&node.children, math, found),
        }
    }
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

fn parse(source: &str, ctx: &Ctx<'_>) -> Vec<MarkdownNode> {
    let mut nodes = if ctx.mentions.omit_html {
        markdown::parse_without_html(source)
    } else if ctx.math {
        markdown::parse_with_math(source)
    } else {
        let mut nodes = markdown::parse_with_html_text(source);
        if let Some((pace, _)) = ctx.pace {
            markdown::cut(&mut nodes, source, pace.end);
        }
        nodes
    };
    super::action_cards::hide_blocks(&mut nodes, !ctx.math);
    nodes
}

/// Size and line height of reply text.
fn reply_text(cx: &App) -> (f32, f32) {
    let size = cx.theme().typography.content_font_size;
    (size, size + dsh_ui_prelude::touch::pick(10.0, 8.0))
}

/// Render one complete Markdown document, such as an assistant reply. Parsing
/// runs per paint of the visible row only, because the transcript list lays
/// out rows near the viewport.
pub(super) fn render(source: &str, id: &str, mentions: &Mentions, cx: &App) -> AnyElement {
    render_reply(source, id, mentions, true, None, None, cx)
}

/// [`render`], with TeX left as written while the reply is not `settled`, and
/// only the part that `pace` shows. `ground` is the color behind it, if known.
pub(super) fn render_reply(
    source: &str,
    id: &str,
    mentions: &Mentions,
    settled: bool,
    pace: Option<&Pace>,
    ground: Option<Hsla>,
    cx: &App,
) -> AnyElement {
    let ctx = Ctx {
        pace: pace.map(|pace| (pace, source)),
        id,
        mentions,
        color: cx.theme().palette.alias_label_primary.into(),
        quoted: false,
        depth: 0,
        heading: None,
        compact: false,
        record: false,
        reference: false,
        text: reply_text(cx),
        math: settled && pace.is_none(),
        live: !settled,
        ground,
    };
    document(source, &ctx, cx)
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
        if !super::mentions::present(session, &mention.path, cx) {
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
        ..Mentions::default()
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
        text: reply_text(cx),
        math: false,
        live: false,
        pace: None,
        ground: None,
    };
    inline_element(&nodes, &ctx, cx)
}

/// Render a Think body: every block in the surrounding 13px tertiary text.
pub(super) fn render_compact(
    source: &str,
    id: &str,
    settled: bool,
    pace: Option<&Pace>,
    cx: &App,
) -> AnyElement {
    let size = reply_text(cx).0 - 1.0;
    let ctx = Ctx {
        pace: pace.map(|pace| (pace, source)),
        id,
        mentions: &Mentions::default(),
        color: cx.theme().palette.alias_label_tertiary.into(),
        quoted: false,
        depth: 0,
        heading: None,
        compact: true,
        record: false,
        reference: false,
        text: (size, size + 7.0),
        math: settled && pace.is_none(),
        live: !settled,
        ground: None,
    };
    document(source, &ctx, cx)
}

/// A comment from a code host: [`render_compact`] in the plain text colour,
/// with what its links and images lead to.
pub(super) fn render_compact_with(source: &str, id: &str, mentions: &Mentions, cx: &App) -> AnyElement {
    let ctx = Ctx {
        pace: None,
        id,
        mentions,
        color: cx.theme().palette.alias_label_primary.into(),
        quoted: false,
        depth: 0,
        heading: None,
        compact: true,
        record: false,
        reference: false,
        text: (13.0, 20.0),
        math: true,
        live: false,
        ground: None,
    };
    document(source, &ctx, cx)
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
        text: (13.0, 20.0),
        math: true,
        live: false,
        pace: None,
        ground: None,
    };
    let nodes = parse(source, &ctx);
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
fn fence_text(
    code: String,
    lang: Option<&str>,
    fades: Vec<(Range<usize>, HighlightStyle)>,
    cx: &App,
) -> StyledText {
    let appearance = cx.theme().appearance;
    let spans = lang.and_then(|lang| highlight::spans(&code, lang));
    let text = StyledText::new(SharedString::from(code));
    let colors: Vec<_> = spans
        .iter()
        .flat_map(|spans| spans.iter())
        .filter_map(|span| Some((span.range.clone(), span.style(appearance)?)))
        .collect();
    if fades.is_empty() {
        return text.with_highlights(colors);
    }
    text.with_highlights(gpui::combine_highlights(colors, fades).collect::<Vec<_>>())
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
            .hit_slop(dsh_ui_prelude::touch::slop(32.0), dsh_ui_prelude::touch::slop(24.0))
            .size(px(24.0))
            .rounded(px(dsh_ui_prelude::metrics::radius::SM))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(live_mark(
                id,
                glyph,
                Moves::on_press(id),
                14.0,
                p.alias_label_secondary.into(),
            ))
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
        .pt(px(dsh_ui_prelude::touch::pick(10.0, 7.0)))
        .pb(px(dsh_ui_prelude::touch::pick(8.0, 3.0)))
        .pl(px(code_side()))
        .pr(px(dsh_ui_prelude::touch::pick(18.0, 9.0)))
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
                .child(clip::label(
                    &copy_key,
                    cx.t("common", "copy"),
                    cx.t("common", "copied"),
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
    card.child(body.child(fence_text(code, lang, Vec::new(), cx)))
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
    paced_code_card(key, info, text, colored, Vec::new(), cx)
}

/// [`code_card`], of which `fades` is still fading in.
fn paced_code_card(
    key: String,
    info: Option<&str>,
    text: &str,
    colored: bool,
    fades: Vec<(Range<usize>, HighlightStyle)>,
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
        .child(gpui::unselectable(bar));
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
        .px(px(code_side()))
        .pt(px(dsh_ui_prelude::touch::pick(6.0, 3.0)))
        .pb(px(dsh_ui_prelude::touch::pick(20.0, 12.0)))
        .font_family(theme.typography.code_family.clone())
        .text_size(px(size))
        .line_height(px(8.0 + size));
    // The bundled code face joins operators such as `->`; the oracle's does not.
    body.text_style()
        .get_or_insert_with(Default::default)
        .font_features = Some(FontFeatures::disable_ligatures());
    let source = fence_text(code, lang.filter(|_| colored), fades, cx);
    body = if wrapped {
        body.child(source)
    } else {
        // A vertical wheel over the card keeps scrolling the transcript.
        body.style().restrict_scroll_to_axis = Some(true);
        body.flex()
            .overflow_x_scroll()
            .whitespace_nowrap()
            .child(div().flex_none().pr(px(code_side())).child(source))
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
            // Tokenization emits ordered, non-overlapping ranges. Keep a span
            // crossing a newline until the last row it can color.
            let mut first = 0;
            for (ix, row) in side {
                let end = start + row.body.len();
                // Context rows keep the old side's colors.
                if other == DiffRowKind::Add || row.kind == DiffRowKind::Add {
                    while first < spans.len() && spans[first].range.end <= start {
                        first += 1;
                    }
                    rows[ix] = spans[first..]
                        .iter()
                        .take_while(|span| span.range.start < end)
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
/// The widest word a phone keeps whole; a longer one, such as a path, breaks.
const WORD_MAX: f32 = 160.0;

fn plain_text(nodes: &[MarkdownNode], out: &mut String) {
    for node in nodes {
        match &node.kind {
            MarkdownKind::Text(text) | MarkdownKind::InlineCode(text) => out.push_str(text),
            MarkdownKind::SoftBreak | MarkdownKind::HardBreak => out.push(' '),
            MarkdownKind::Math { tex, .. } => out.push_str(tex),
            _ => plain_text(&node.children, out),
        }
    }
}

/// [`plain_text`] without the formulas, and the width of those in text ems.
fn text_and_formulas(nodes: &[MarkdownNode], compact: bool, out: &mut String) -> f32 {
    nodes
        .iter()
        .map(|node| match &node.kind {
            MarkdownKind::Math { tex, .. } => {
                Formula::new(tex, false).extent().0 * formula_scale(compact)
            }
            MarkdownKind::Container(_) => text_and_formulas(&node.children, compact, out),
            _ => {
                plain_text(std::slice::from_ref(node), out);
                0.0
            }
        })
        .sum()
}

/// Unwrapped width of one cell's text.
fn text_width(cell: &MarkdownNode, weight: FontWeight, compact: bool, cx: &App) -> f32 {
    let mut text = String::new();
    let formulas = text_and_formulas(&cell.children, compact, &mut text);
    (line_width(&text, TABLE_TEXT, weight, cx) + formulas * TABLE_TEXT).ceil()
}

/// Width of the longest word in one cell. Text without spaces between its words,
/// such as Chinese, may break anywhere.
fn word_width(cell: &MarkdownNode, weight: FontWeight, cx: &App) -> f32 {
    let mut text = String::new();
    plain_text(&cell.children, &mut text);
    text.split(|ch: char| ch.is_whitespace() || ch >= '\u{2e80}')
        .map(|word| line_width(word, TABLE_TEXT, weight, cx).ceil())
        .fold(0.0, f32::max)
        .min(WORD_MAX)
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
    let line = if ctx.compact { 20.0 } else { 22.0 };
    let ctx = &Ctx {
        text: (TABLE_TEXT, line),
        ..*ctx
    };
    let columns = aligns.len();
    let touch = dsh_ui_prelude::touch::is();
    let mut content = vec![0.0_f32; columns];
    let mut words = vec![0.0_f32; columns];
    for row in &node.children {
        let head = matches!(row.kind, MarkdownKind::Container(Tag::TableHead));
        let weight = if head { FontWeight::MEDIUM } else { FontWeight::NORMAL };
        for (ix, cell) in row.children.iter().take(columns).enumerate() {
            content[ix] = content[ix].max(text_width(cell, weight, ctx.compact, cx));
            if touch {
                words[ix] = words[ix].max(word_width(cell, weight, cx));
            }
        }
    }
    let widths = column_widths(&content);
    // Four or more columns keep their natural width and scroll sideways.
    let wide = columns >= 4 && !ctx.quoted;
    // On a phone a table whose words do not fit scrolls instead of breaking them.
    let least: Vec<f32> = (0..columns)
        .map(|ix| {
            let pads = if ix == 0 { 1.0 } else { 2.0 };
            CELL_MIN.min(widths[ix]).max(words[ix] + pads * CELL_PAD)
        })
        .collect();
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
                            .min_w(px(least[ix]))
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
        .line_height(px(line))
        .children(rows);
    let body = if wide {
        body.flex_none()
    } else if touch && !ctx.quoted {
        body.flex_none().w_full().min_w(px(least.iter().sum()))
    } else {
        return gpui::selectable_table(body.w_full()).into_any_element();
    };
    let key = format!("{}:table:{}", ctx.id, node.source.start);
    let (handle, _) = super::tool_cards::scroller(&key);
    let mut scroller = div().id(SharedString::from(key));
    scroller.style().restrict_scroll_to_axis = Some(true);
    let scroller = scroller
        .flex()
        .w_full()
        .pb(px(if wide { 5.0 } else { 0.0 }))
        .overflow_x_scroll()
        .child(gpui::selectable_table(body));
    match ctx.ground {
        Some(ground) => dsh_ui_prelude::edge_fade::strip(div().w_full(), scroller, &handle, ground),
        None => scroller.track_scroll(&handle).into_any_element(),
    }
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

#[cfg(test)]
mod long_texts {
    use std::collections::HashMap;

    use super::*;
    use gpui::{
        Context, ListAlignment, ListState, Render, TestAppContext, VisualTestContext, lazy_block,
        list, size,
    };

    struct Page {
        list: ListState,
        built: Rc<RefCell<Vec<usize>>>,
        tall: f32,
        selection: gpui::TextSelection,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (built, tall) = (self.built.clone(), self.tall);
            let selection = self.selection.clone();
            let frame = selection.clone();
            built.borrow_mut().clear();
            let rows = list(self.list.clone(), move |_, _, _| {
                let parts = div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .children((0..100).map(|ix| {
                        let built = built.clone();
                        lazy_block(ix, tall as u64, px(10.0), move |_, _| {
                            built.borrow_mut().push(ix);
                            let text = SharedString::from(format!("part {ix}"));
                            div().h(px(tall)).child(text).into_any_element()
                        })
                    }));
                gpui::selectable_row(&selection, 0, parts).into_any_element()
            })
            .size_full();
            let start = gpui::canvas(
                |_, _, _| {},
                move |_, _, _, _| frame.begin_frame(gpui::black()),
            );
            div().size_full().child(start).child(rows)
        }
    }

    const THOUGHT: &str = r##"**Looking at the parser**

The user wants to know why `parse_line` drops the *last* token. Let me check the `Tokenizer` first, then the **buffer** logic in `src/parser.rs`.

1. `Tokenizer::next` returns `None` on an empty tail.
2. The buffer is flushed only on `\n`.
   - so a file without a final newline loses its **last** token
   - and `flush()` is never called from `Drop`

**Checking the tests**

There is a test called `keeps_every_token`, but it ends with a newline:

```rust
#[test]
fn keeps_every_token() {
    let tokens: Vec<_> = Tokenizer::new("a b c\n").collect();
    assert_eq!(tokens.len(), 3);
}
```

| Input | Expected | Got |
|:--|--:|--:|
| `a b c\n` | 3 | 3 |
| `a b c` | 3 | **2** |

## Planning the fix

I could call `flush` in `next` when the source is at its end. See [the docs](https://doc.rust-lang.org/std/iter) for `FusedIterator`:

- keep the state in one place
- do **not** allocate
- return `None` twice in a row

> The iterator must stay fused, or `collect` could loop.

Wait, what about `\r\n`? The split is on `\n` only, so `\r` stays in the token. That is a *second* problem.

"##;

    /// The start of [`THOUGHT`], written many times, in an open row.
    struct Thought {
        list: ListState,
        id: &'static str,
        shown: usize,
        /// Draw it as one whole instead of by its near parts.
        whole: bool,
        sticky: bool,
    }

    fn whole_text(source: &str, pace: &Pace, cx: &App) -> AnyElement {
        let size = reply_text(cx).0 - 1.0;
        let ctx = Ctx {
            id: "t",
            mentions: &Mentions::default(),
            color: cx.theme().palette.alias_label_tertiary.into(),
            quoted: false,
            depth: 0,
            heading: None,
            compact: true,
            record: false,
            reference: false,
            text: (size, size + 7.0),
            math: false,
            live: true,
            pace: Some((pace, source)),
            ground: None,
        };
        blocks(&parse(&markdown::tail(source).complete(source), &ctx), &ctx, cx)
    }

    impl Render for Thought {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (id, shown, whole, sticky) = (self.id, self.shown, self.whole, self.sticky);
            list(self.list.clone(), move |_, _, cx| {
                let source = THOUGHT.repeat(shown / THOUGHT.len() + 1);
                let pace = Pace { end: shown, fades: Vec::new() };
                let source = &source[..shown];
                let parts = if whole {
                    whole_text(source, &pace, cx)
                } else {
                    render_compact(source, id, false, Some(&pace), cx)
                };
                let header = div().h(px(24.0)).child("Think");
                let body = div().pl(px(22.0)).min_w_0().whitespace_normal().child(parts);
                let row = div().flex().flex_col();
                let row = if sticky {
                    row.child(crate::app::sticky::sticky(header, body))
                } else {
                    row.child(header).child(body)
                };
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(div().w(px(760.0)).max_w_full().child(row))
                    .into_any_element()
            })
            .size_full()
        }
    }

    /// A reply that holds one table, and the key of its scroller.
    struct Table(&'static str, &'static str);

    impl Render for Table {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let page = div().size_full().whitespace_normal();
            page.child(render(self.0, self.1, &Mentions::default(), cx))
        }
    }

    #[gpui::test]
    fn a_phone_scrolls_a_table_instead_of_breaking_its_words(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        dsh_ui_prelude::touch::set(true);
        let short = "| A | B | C |\n|---|---|---|\n| one | two words | three |";
        let long = "| Area | Status | Notes |\n|---|---|---|\n| Internationalization | Implementation | Responsibilities |";
        for (source, id, scrolls) in [(short, "short", false), (long, "long", true)] {
            let (_, cx) = cx.add_window_view(|_, _| Table(source, id));
            cx.simulate_resize(size(px(361.0), px(600.0)));
            cx.run_until_parked();
            let (handle, _) = crate::app::tool_cards::scroller(&format!("{id}:table:0"));
            assert!(handle.bounds().size.width > px(300.0), "{id} was not drawn");
            assert_eq!(handle.max_offset().width > px(0.0), scrolls, "{id}");
        }
        dsh_ui_prelude::touch::set(false);
    }

    #[gpui::test]
    fn a_long_text_is_laid_out_as_a_whole_one(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let mut heights = |whole, sticky, width: f32| {
            let list = ListState::new(1, ListAlignment::Bottom, px(0.0));
            let (view, cx) = cx.add_window_view(|_, _| Thought {
                list: list.clone(),
                id: "t",
                shown: 1,
                whole,
                sticky,
            });
            cx.simulate_resize(size(px(width), px(600.0)));
            let mut heights = Vec::new();
            for shown in (1..THOUGHT.len() * 3).step_by(53) {
                // The newest text shows, then the start, then the newest again.
                for at in [f32::MAX, 0.0, f32::MAX] {
                    view.update(cx, |view, cx| {
                        view.shown = shown;
                        view.list.reset(1);
                        if at == 0.0 {
                            view.list.scroll_to(gpui::ListOffset::default());
                        }
                        cx.notify();
                    });
                    cx.run_until_parked();
                }
                heights.push(f32::from(list.max_offset_for_scrollbar().height).round());
            }
            heights
        };
        for width in [900.0, 420.0] {
            let whole = heights(true, false, width);
            assert!(whole.last().is_some_and(|height| *height > 1000.0));
            for sticky in [false, true] {
                for (nth, (parts, whole)) in heights(false, sticky, width).iter().zip(&whole).enumerate() {
                    // Parts round their places on their own.
                    assert!((parts - whole).abs() <= 1.0, "{width} {nth}: {parts} for {whole}");
                }
            }
        }
    }

    #[gpui::test]
    fn a_very_long_text_is_measured_over_frames(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let mut open = |whole, id| {
            let list = ListState::new(1, ListAlignment::Bottom, px(0.0));
            let (view, cx) = cx.add_window_view(|_, _| Thought {
                list: list.clone(),
                id,
                shown: THOUGHT.len() * 12,
                whole,
                sticky: true,
            });
            cx.simulate_resize(size(px(900.0), px(600.0)));
            let mut heights = Vec::new();
            for _ in 0..24 {
                view.update(cx, |view, cx| {
                    view.list.reset(1);
                    cx.notify();
                });
                cx.run_until_parked();
                heights.push(f32::from(list.max_offset_for_scrollbar().height));
                std::thread::sleep(std::time::Duration::from_millis(7));
            }
            heights
        };
        let whole = open(true, "t")[0];
        let heights = open(false, "t");
        // The estimate is near, and ends as the height of the whole text.
        assert!((heights[0] / whole - 1.0).abs() < 0.2, "{} for {whole}", heights[0]);
        assert!((heights[23] - whole).abs() <= 2.0, "{} for {whole}", heights[23]);
        // Under another id nothing is measured again.
        let again = open(false, "u");
        assert!(again.iter().all(|height| (height - whole).abs() <= 2.0), "{again:?}");
    }

    #[test]
    fn a_list_is_drawn_by_its_items() {
        let nodes = markdown::parse("a\n\n- b\n- c\n\n1. d\n\n# e");
        let parts: Vec<_> =
            parts(&nodes, false).iter().map(|part| (part.block, part.item, part.top)).collect();
        let top = |ix| block_top(&nodes, ix, false);
        assert_eq!(
            parts,
            [
                (0, None, 0.0),
                (1, Some(0), top(1)),
                (1, Some(1), ITEM_GAP),
                (2, Some(0), top(2)),
                (3, None, top(3)),
            ]
        );
    }

    #[gpui::test]
    fn only_the_parts_near_the_visible_ones_are_built(cx: &mut TestAppContext) {
        let built = Rc::new(RefCell::new(Vec::new()));
        let state = ListState::new(1, ListAlignment::Top, px(0.0));
        let (view, cx) = cx.add_window_view(|_, _| Page {
            list: state.clone(),
            built: built.clone(),
            tall: 40.0,
            selection: gpui::TextSelection::default(),
        });
        cx.simulate_resize(size(px(400.0), px(500.0)));
        let draw = |cx: &mut VisualTestContext| {
            view.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            let mut parts = built.borrow().clone();
            parts.sort();
            parts
        };
        draw(cx);
        let all = state.max_offset_for_scrollbar();
        assert_eq!(draw(cx), (0..20).collect::<Vec<_>>());
        assert_eq!(state.max_offset_for_scrollbar(), all);

        // A jump draws the parts it lands on in the same frame.
        state.scroll_to(gpui::ListOffset { item_ix: 0, offset_in_item: px(2500.0) });
        let landed = draw(cx);
        assert!((50..60).all(|ix| landed.contains(&ix)), "{landed:?}");
        assert!(!landed.contains(&99));
        assert_eq!(draw(cx), (39..70).collect::<Vec<_>>());

        // A selection names the parts under the pointer, and draws no others.
        // Part 52 starts 110 below the top.
        let selection = view.read_with(cx, |document, _| document.selection.clone());
        selection.press(gpui::point(px(0.0), px(115.0)), 1, false);
        selection.drag(gpui::point(px(300.0), px(165.0)));
        selection.release();
        assert_eq!(draw(cx), (39..70).collect::<Vec<_>>());
        assert_eq!(selection.text().as_deref(), Some("part 52\n\npart 53"));

        // Extended to parts that were skipped since, it reads them once.
        state.scroll_to(gpui::ListOffset { item_ix: 0, offset_in_item: px(0.0) });
        draw(cx);
        assert_eq!(draw(cx), (0..20).collect::<Vec<_>>());
        selection.press(gpui::point(px(0.0), px(15.0)), 1, true);
        selection.release();
        draw(cx);
        draw(cx);
        let text = selection.text().unwrap_or_default();
        assert_eq!(text.matches("part").count(), 52, "{text}");
        assert!(text.starts_with("part 0\n\npart 1\n"), "{text}");
        assert_eq!(draw(cx), (0..20).collect::<Vec<_>>());
        selection.clear();

        // Another height is measured for every part, seen or not.
        view.update(cx, |document, _| document.tall = 60.0);
        assert_eq!(draw(cx).len(), 100);
        assert_eq!(state.max_offset_for_scrollbar().height, all.height + px(2000.0));
    }

    /// Texts with every construct that draws other characters than it is
    /// written with.
    const MIXED: [&str; 16] = [
        "Run `date`, `ls -la`, `é`, `日本` and ``a`b``, then `src/main.rs`.",
        "**`bold`** *it `x`* ~~no~~ [`link`](https://a.b) [a **b**](src/lib.rs) <https://a.b>",
        "# `a` b\n\n> q `b`\n> c\n\n- [ ] `t`\n- [x] two\n  1. `n` x",
        "| a `b` | **c** |\n|:--|--:|\n| `d` | é 日本 |\n| x\\|y | `z` |\n\nafter",
        "```rust\nlet é = \"日本\"; // x\n```\n\n~~~\nplain\n~~~\n\n    indented `x`",
        "a &amp; `b` &lt;c&gt; \\* d\\\ne  \nf 👩\u{200d}💻 🇮🇳 e\u{301} <b>h</b> `i`",
        "**注意：**内容，针对**“`重`连”**，约 ~30 分~ 继续。",
        "![shot](/Users/a/my work/a.png)\n\n- ![](./my work/b.png)",
        "日本語の文章と`コード`です。[リンク](https://a.b) $x^2$ \\(y\\) $$z$$",
        "note[^1] `a`\n\n[^1]: `b` c\n\n```diff\n-a\n+b é\n```\n\n---\n\n![alt `x`](a.png) end",
        "``日本`b`` and ` é ` then `` ` `` ```日``本``` **``é`日``** ``  日  ``",
        "a&nbsp;b &mdash; &eacute;`日`&#x65E5;&#128512; &hellip;&hellip; [&eacute; `é`](a.rs) &copy;",
        "1. one\n   ```rust\n   let é = 1;\n   日本\n     // é\n   ```\n2. `日`\n\n> ```\n> é 日本\n> 日\n> ```\n> é",
        "x\n\n    é 日本\n    日 `x`\n\n    é\n\ny `é`",
        "é\r\n`日`\r\n日本  \r\né `x`\\\r\n日\r\n\r\n```js\r\né = 日\r\n本\r\n```\r\n\r\n- é\r\n- `日`",
        "日  \n`é`   \n本\t`日`\n\n| 日 | `é\\|日` |\n|-|-|\n| &mdash; `日` | 日 |",
    ];

    struct Fading(Rc<RefCell<(&'static str, Pace, bool)>>);

    impl Render for Fading {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let (source, pace, compact) = &*self.0.borrow();
            let mentions =
                Mentions { paths: vec!["src/main.rs".into()], ..Mentions::default() };
            div().w(px(400.0)).child(if *compact {
                render_compact(source, "t", false, Some(pace), cx)
            } else {
                render_reply(source, "r", &mentions, false, Some(pace), None, cx)
            })
        }
    }

    #[gpui::test]
    fn every_part_of_a_text_can_fade_in(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let shown = Rc::new(RefCell::new((MIXED[0], Pace { end: 0, fades: Vec::new() }, false)));
        let (view, cx) = cx.add_window_view(|_, _| Fading(shown.clone()));
        for source in MIXED {
            let ends = source.char_indices().map(|(at, _)| at).chain([source.len()]);
            for (end, width) in ends.flat_map(|end| [(end, 1), (end, 2), (end, 5), (end, 400)]) {
                let place = |at: usize| (0..=at).rev().find(|at| source.is_char_boundary(*at)).unwrap();
                let mut fades: Vec<_> = (0..4)
                    .map(|nth| {
                        let range = end.saturating_sub(width * (nth + 1))..end.saturating_sub(width * nth);
                        (place(range.start)..place(range.end), 0.2 * (nth + 1) as f32)
                    })
                    .filter(|(range, _)| !range.is_empty())
                    .collect();
                fades.reverse();
                for compact in [false, true] {
                    *shown.borrow_mut() = (source, Pace { end, fades: fades.clone() }, compact);
                    view.update(cx, |_, cx| cx.notify());
                    cx.run_until_parked();
                }
            }
        }
    }

    #[gpui::test]
    fn diff_colors_span_context_and_both_sides_of_a_multiline_comment(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            let diff = parse_diff_fence(concat!(
                "diff --git a/mod.rs b/mod.rs\n--- a/mod.rs\n+++ b/mod.rs\n",
                "@@ -1,4 +1,4 @@\n /* open\n-αβ\n+東京\n  */\n let x = 1;\n",
            ));
            let highlights = diff_highlights(&diff, cx);
            for body in ["αβ", "東京"] {
                let index = diff.rows.iter().position(|row| row.body == body).unwrap();
                assert!(highlights[index].iter().any(|(range, _)| *range == (0..body.len())));
            }
        });
    }

    /// A tap on a trackpad can press and release between two frames.
    #[gpui::test]
    fn a_link_opens_when_pressed_and_released_in_one_frame(cx: &mut gpui::TestAppContext) {
        struct Link(Rc<std::cell::Cell<usize>>);
        impl gpui::Render for Link {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let opened = self.0.clone();
                InteractiveText::new("link", StyledText::new("a link"))
                    .on_click(vec![0..6], move |_, _, _| opened.set(opened.get() + 1))
            }
        }
        let opened = Rc::new(std::cell::Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| Link(opened.clone()));
        cx.run_until_parked();
        let position = gpui::point(px(4.0), px(8.0));
        cx.simulate_mouse_move(position, None, gpui::Modifiers::default());
        let button = gpui::MouseButton::Left;
        cx.update(|window, cx| {
            window.dispatch_event(
                gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                    button,
                    position,
                    click_count: 1,
                    ..Default::default()
                }),
                cx,
            );
            window.dispatch_event(
                gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                    button,
                    position,
                    click_count: 1,
                    ..Default::default()
                }),
                cx,
            );
        });
        assert_eq!(opened.get(), 1);
        cx.simulate_click(position, gpui::Modifiers::default());
        assert_eq!(opened.get(), 2);
    }
}
