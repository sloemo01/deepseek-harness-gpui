//! Body and header controls of the sidebar's file preview: numbered source,
//! rendered Markdown, or plain text.

pub(super) mod source;

use dsh_ui_prelude::menu_style::MenuStyle;
use dsh_client_ui_core::theme::Elevation;
use dsh_client_ui_sidebar_documentpreview::units::u166a::markdown::{
    parse_fields, split_frontmatter,
};
use dsh_ui_prelude::{ActiveTheme, Localize, hint::Side, hint::hint, icon, metrics::radius};
use gpui::{
    AnyElement, App, Context, FontFeatures, HighlightStyle, SharedString, Stateful, StyledText,
    div, prelude::*, px,
};

use super::panels::Preview;
use super::{Hero, md, menu, press};

const VIEWER_MENU: &str = "file-viewer";
/// Code lines: `--dsw-font-markdown-code-block`.
const LINE: f32 = 19.0;

/// What a line of a `.diff` or `.patch` file is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::app) enum DiffLine {
    Added,
    Deleted,
    Header,
    Hunk,
    Other,
}

const DIFF_HEADERS: &[&str] = &[
    "--- ", "+++ ", "index ", "old mode ", "new mode ", "new file mode ", "deleted file mode ",
    "similarity index ", "dissimilarity index ", "rename from ", "rename to ", "copy from ", "copy to ",
    "Binary files ", "GIT binary patch",
];

/// The source lines a `@@ -a,b +c,d @@` line announces, old and new together.
fn hunk_size(line: &str) -> i64 {
    let mut parts = line.split(' ').skip(1);
    let mut side = |sign: char| -> Option<i64> {
        let range = parts.next()?.strip_prefix(sign)?;
        range.split_once(',').map_or(Some(1), |(_, count)| count.parse().ok())
    };
    match (side('-'), side('+'), parts.next()) {
        (Some(old), Some(new), Some("@@")) => old.saturating_add(new),
        _ => 0,
    }
}

/// While a hunk has lines left, `--- ` and `+++ ` are changes, not headers.
fn diff_lines<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<DiffLine> {
    let mut left = 0;
    lines
        .map(|line| {
            if line.starts_with("@@") {
                left = hunk_size(line);
                DiffLine::Hunk
            } else if line.starts_with("diff --git ") {
                left = 0;
                DiffLine::Header
            } else if line.starts_with("\\ No newline")
                || (left <= 0 && DIFF_HEADERS.iter().any(|header| line.starts_with(header)))
            {
                DiffLine::Header
            } else if line.starts_with('+') {
                left -= 1;
                DiffLine::Added
            } else if line.starts_with('-') {
                left -= 1;
                DiffLine::Deleted
            } else {
                // A line of context is one of the old and one of the new side.
                if left > 0 {
                    left -= 2;
                }
                DiffLine::Other
            }
        })
        .collect()
}

/// How a file is shown.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Viewer {
    Image,
    Pdf,
    Sheet,
    Html,
    Markdown,
    Code,
    Text,
    /// A binary file no viewer reads.
    Unsupported,
}

/// Whether the Host converts the file to a PDF for its preview.
pub(super) fn is_office(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        ["doc", "docx", "ppt", "pptx"]
            .iter()
            .any(|office| ext.eq_ignore_ascii_case(office))
    })
}

/// Suffixes whose bytes are never readable text.
const BINARY: &[&str] = &[
    "mp4", "mov", "avi", "mkv", "webm", "flv", "wmv", "m4v", "mp3", "wav", "flac", "ogg", "m4a",
    "aac", "wma", "opus", "zip", "gz", "tgz", "bz2", "xz", "zst", "7z", "rar", "tar", "jar", "odt",
    "ods", "odp", "pages", "numbers", "exe", "dll", "so", "dylib", "bin", "o", "class", "pyc",
    "wasm", "ttf", "otf", "woff", "woff2", "eot", "dmg", "iso", "img", "sqlite", "db", "psd", "ai",
    "sketch", "tiff", "tif", "heic", "heif", "avif",
];

impl Viewer {
    /// Viewers for `path`, the default first.
    pub(super) fn all(path: &str) -> Vec<Self> {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let ext = name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase());
        let mut all = Vec::new();
        match super::file_image::media_type(path) {
            // SVG source is worth reading; other images are not text.
            Some("image/svg+xml") => all.push(Self::Image),
            Some(_) => return vec![Self::Image],
            None => {}
        }
        if ext.as_deref().is_some_and(|ext| BINARY.contains(&ext)) {
            return vec![Self::Unsupported];
        }
        if ext.as_deref() == Some("pdf") || is_office(path) {
            return vec![Self::Pdf];
        }
        if matches!(ext.as_deref(), Some("xlsx" | "xls")) {
            return vec![Self::Sheet];
        }
        if matches!(ext.as_deref(), Some("csv" | "tsv")) {
            all.push(Self::Sheet);
        }
        if matches!(ext.as_deref(), Some("html" | "htm")) {
            all.push(Self::Html);
        }
        if matches!(ext.as_deref(), Some("md" | "markdown")) {
            all.push(Self::Markdown);
        }
        if dsh_util_code_language::units::u073c::language_for_path(path).is_some() {
            all.push(Self::Code);
        }
        all.push(Self::Text);
        all
    }

    fn label(self, cx: &App) -> SharedString {
        match self {
            Self::Image => cx.t("sidebarImage", "title"),
            Self::Pdf => cx.t("sidebarPdf", "title"),
            Self::Sheet => cx.t("sidebarExcel", "title"),
            Self::Html => cx.t("documentHtml", "title"),
            Self::Markdown => cx.t("documentMarkdown", "viewer.label"),
            Self::Code => cx.t("sidebarCodePreview", "title"),
            Self::Text | Self::Unsupported => cx.t("sidebarDocumentPreview", "viewer.text"),
        }
    }
}

/// One 28px header control with its tooltip.
pub(super) fn tool(
    id: &'static str,
    glyph: &'static str,
    tip: SharedString,
    cx: &App,
) -> Stateful<gpui::Div> {
    toggle_tool(id, glyph, tip, false, cx)
}

/// A [`tool`] that stays lit while `on`.
pub(super) fn toggle_tool(
    id: &'static str,
    glyph: &'static str,
    tip: SharedString,
    on: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let color = if on {
        p.alias_label_primary
    } else {
        p.alias_label_secondary
    };
    bare_tool(id, glyph, color, p.alias_interactive_bg_hover, on)
        .child(hint(id, tip, Side::Bottom).delay(500).live())
}

/// A toolbar button without a tooltip, over `fill` when hovered or `on`.
pub(super) fn bare_tool(
    id: &'static str,
    glyph: &'static str,
    color: gpui::Rgba,
    fill: gpui::Rgba,
    on: bool,
) -> Stateful<gpui::Div> {
    tool_seat(id, fill, on).child(icon(glyph).size(15.0).color(color))
}

/// [`bare_tool`] without its icon.
pub(super) fn tool_seat(id: &'static str, fill: gpui::Rgba, on: bool) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .when(on, |tool| tool.bg(fill))
        .hover(move |style| style.bg(fill))
}

/// The path with its end in view; a clipped start fades out.
pub(super) fn path_label(directory: String, name: String, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    let base = gpui::Hsla::from(p.alias_bg_base);
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .mr(px(12.0))
        .justify_end()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .child(
            div()
                .relative()
                .flex()
                .flex_none()
                .mr_auto()
                .child(
                    div()
                        .flex_none()
                        .text_color(p.alias_label_tertiary)
                        .child(directory),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(p.alias_label_primary)
                        .child(name),
                )
                .child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let mut fade = window.content_mask().bounds;
                            if bounds.left() < fade.left() {
                                fade.size.width = px(28.0);
                                window.paint_quad(gpui::fill(
                                    fade,
                                    gpui::linear_gradient(
                                        90.0,
                                        gpui::linear_color_stop(base, 0.0),
                                        gpui::linear_color_stop(base.opacity(0.0), 1.0),
                                    ),
                                ));
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                ),
        )
}

/// The metadata box of a Markdown file: its fields, or the source as written
/// when it is not a mapping. `None` without content.
fn frontmatter(source: &str, cx: &App) -> Option<AnyElement> {
    let theme = cx.theme();
    let p = theme.palette;
    let code = theme.typography.code_family.clone();
    let content = match parse_fields(source) {
        Some(fields) if fields.is_empty() => return None,
        Some(fields) => {
            // The key column is as wide as its longest key in the code font.
            let longest = fields.iter().map(|field| field.key.chars().count()).max();
            let keys = (longest.unwrap_or_default() as f32 * 7.2).ceil();
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(fields.into_iter().map(|field| {
                    div()
                        .flex()
                        .gap(px(16.0))
                        .child(
                            div()
                                .flex_none()
                                .w(px(keys))
                                .font_family(code.clone())
                                .text_color(p.alias_label_secondary)
                                .child(field.key),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .when(field.block, |value| value.font_family(code.clone()))
                                .child(field.value),
                        )
                }))
        }
        None if source.is_empty() => return None,
        None => div().font_family(code).child(source.to_owned()),
    };
    Some(
        div()
            .mb(px(16.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(radius::MD))
            .border(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l2)
            .bg(p.alias_bg_layer_1)
            .text_size(px(12.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            .child(content)
            .into_any_element(),
    )
}

impl Hero {
    /// Viewer choice, wrap, reload, open and file tree controls.
    pub(super) fn file_tools(
        &self,
        path: &str,
        pane: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let p = cx.theme().palette;
        let viewers = Viewer::all(path);
        let viewer = self.file_viewer(path);
        let mut out = Vec::new();
        if viewers.len() > 1 {
            let open = self.panels.viewer_menu.as_deref() == Some(path);
            let hover = p.alias_interactive_bg_hover;
            let ink = p.alias_label_primary;
            let toggled = path.to_owned();
            out.push(
                div()
                    .relative()
                    .flex_none()
                    .child(
                        div()
                            .id("file-viewer")
                            .flex()
                            .items_center()
                            .h(px(28.0))
                            .max_w(px(160.0))
                            .px(px(6.0))
                            .rounded(px(radius::SM))
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .whitespace_nowrap()
                            .text_color(p.alias_label_secondary)
                            .hover(move |style| style.bg(hover).text_color(ink))
                            .on_click(cx.listener(move |hero, event, _, cx| {
                                if !press::closed_by(VIEWER_MENU, event) {
                                    hero.panels.viewer_menu = Some(toggled.clone());
                                    cx.notify();
                                }
                            }))
                            .child(viewer.label(cx)),
                    )
                    .when(open, |seat| {
                        let rows = viewers.into_iter().map(|choice| {
                            let path = path.to_owned();
                            div()
                                .id(("file-viewer-choice", choice as usize))
                                .menu_row()
                                .cursor_pointer()
                                .hover(move |style| style.bg(hover))
                                .on_click(cx.listener(move |hero, _, window, cx| {
                                    hero.panels.viewers.insert(path.clone(), choice);
                                    hero.panels.viewer_menu = None;
                                    // Pictures, pages and their source load separately.
                                    if !hero.panels.holds(&path, choice) {
                                        hero.preview_file(path.clone(), window, cx);
                                    }
                                    cx.notify();
                                }))
                                .child(div().flex_1().whitespace_nowrap().child(choice.label(cx)))
                                .when(choice == viewer, |row| {
                                    row.child(icon("check-outline").size(14.0).color(ink))
                                })
                        });
                        seat.child(
                            gpui::deferred(
                                super::motion::menu("viewer-menu", menu::surface(cx)
                                    .absolute()
                                    .top(px(32.0))
                                    .right_0()
                                    .children(rows)
                                    .on_mouse_down_out(cx.listener(
                                        |hero, event: &gpui::MouseDownEvent, _, cx| {
                                            press::dismissed(VIEWER_MENU, event.position);
                                            hero.panels.viewer_menu = None;
                                            cx.notify();
                                        },
                                    ))),
                            )
                            .with_priority(2),
                        )
                    })
                    .into_any_element(),
            );
        }
        if matches!(viewer, Viewer::Code | Viewer::Text) {
            let wrapped = !self.panels.unwrapped.contains(path);
            let path = path.to_owned();
            out.push(
                tool(
                    "file-wrap",
                    if wrapped { "nowrap-fill" } else { "wrap-fill" },
                    cx.t(
                        "sidebarDocumentPreview",
                        if wrapped {
                            "wrap.disable"
                        } else {
                            "wrap.enable"
                        },
                    ),
                    cx,
                )
                .on_click(cx.listener(move |hero, _, _, cx| {
                    if !hero.panels.unwrapped.remove(&path) {
                        hero.panels.unwrapped.insert(path.clone());
                    }
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
        out.extend(self.page_notice(path, cx));
        out.extend(self.font_notice(path, cx));
        out.extend(self.office_play(path, cx));
        if viewer != Viewer::Unsupported {
            let reloaded = path.to_owned();
            out.push(
                tool(
                    "file-reload",
                    "refresh-outline",
                    cx.t("sidebarDocumentPreview", "reload"),
                    cx,
                )
                .on_click(cx.listener(move |hero, _, window, cx| {
                    hero.preview_file(reloaded.clone(), window, cx);
                }))
                .into_any_element(),
            );
        }
        out.extend(self.preview_open_target(path, false, cx).map(|button| {
            div()
                .flex_none()
                .mx(px(6.0))
                .child(button)
                .into_any_element()
        }));
        let shown = pane.is_some_and(|pane| self.navigator_open(pane));
        out.push(
            toggle_tool(
                "file-tree",
                if shown { "folder-open" } else { "folder-close" },
                cx.t(
                    "sidebarFiles",
                    if shown {
                        "navigator.hide"
                    } else {
                        "navigator.show"
                    },
                ),
                shown,
                cx,
            )
            .on_click(cx.listener(move |hero, _, window, cx| match pane {
                Some(pane) => hero.toggle_navigator(pane, cx),
                None => hero.open_files_command(window, cx),
            }))
            .into_any_element(),
        );
        out
    }

    pub(super) fn file_viewer(&self, path: &str) -> Viewer {
        self.panels
            .viewers
            .get(path)
            .copied()
            .unwrap_or_else(|| Viewer::all(path)[0])
    }

    /// The loaded part of a file and the control for the rest of it.
    pub(super) fn file_content(
        &self,
        preview: &Preview,
        mark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let failure = self.page_failure(&preview.path, cx);
        let halted = failure.is_some();
        let viewer = self.file_viewer(&preview.path);
        let editor = preview.source.mount(viewer, cx);
        let wrapped = !self.panels.unwrapped.contains(&preview.path);
        let lang = dsh_util_code_language::units::u073c::language_for_path(&preview.path);
        let numbered = viewer == Viewer::Code;
        // Changes are marked by their line, not colored by a grammar.
        let diff = numbered && lang == Some("diff");
        let size = cx.theme().typography.code_font_size;
        // The rows come first: finding them may start work on the file.
        let frame = if viewer == Viewer::Markdown {
            preview.source.rest();
            Default::default()
        } else {
            let font = gpui::font(cx.theme().typography.code_family.clone());
            let text_system = cx.text_system();
            let font = text_system.resolve_font(&font);
            let advance = text_system.em_advance(font, px(size)).map_or(size * 0.6, f32::from);
            // Sides of the column, then what a row keeps from its text.
            let sides = if numbered { 2.0 * 16.0 + 12.0 } else { 2.0 * 8.0 + 20.0 };
            let ask = source::Ask {
                text: &preview.text,
                scroll: &preview.scroll,
                diff,
                language: lang.filter(|_| numbered && !diff),
                wrapped,
                line_height: LINE,
                padding: if numbered { 12.0 } else { 8.0 },
                advance,
                first: preview.first,
                digit: if numbered { size * 0.6 } else { 0.0 },
                chrome: sides + if diff { 12.0 } else { 0.0 },
                mark: preview.mark.as_ref().filter(|_| mark),
                reveal: editor.as_ref().and_then(source::Editor::reveal),
                shared: self.panels.shown_twice(&preview.path),
            };
            let frame = preview.source.frame(&ask, cx);
            if let (Some(editor), Some(index)) = (&editor, &frame.index) {
                editor.show(index.clone());
                editor.search_beside(cx);
            }
            frame
        };
        let theme = cx.theme();
        let p = theme.palette;
        let mut scroller = div()
            .id("file-preview")
            .size_full()
            .track_scroll(&preview.scroll);
        scroller = if viewer == Viewer::Markdown || wrapped {
            scroller.overflow_y_scroll()
        } else {
            scroller.overflow_scroll()
        };
        let path = preview.path.clone();
        let at_end = preview.scroll.clone();
        let eof = preview.eof;
        let content = match viewer {
            Viewer::Markdown => {
                let split = split_frontmatter(&preview.text);
                let document = div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .text_size(px(14.0))
                    .line_height(px(24.0))
                    .whitespace_normal()
                    .children(
                        split
                            .as_ref()
                            .and_then(|split| frontmatter(&split.source, cx)),
                    )
                    .child(md::render(
                        split.as_ref().map_or(&*preview.text, |split| &split.body),
                        &format!("file:{}", preview.path),
                        &md::Mentions::default(),
                        cx,
                    ));
                gpui::selectable_row(&preview.selection, 0, document).into_any_element()
            }
            _ => {
                let gutter = frame.gutter;
                let mut rows: Vec<AnyElement> = Vec::with_capacity(frame.rows.len() + 3);
                let spacer = |height: f32| div().flex_none().h(px(height)).into_any_element();
                rows.push(spacer(frame.above));
                let index = frame.index.clone().unwrap_or_default();
                let marked_row = preview
                    .mark
                    .as_ref()
                    .filter(|_| mark && frame.index.is_some())
                    .map(|target| (index.row_of_line(target.index), target));
                for (ix, spans) in frame.rows.clone().zip(&frame.colors) {
                    let range = index.range(ix);
                    let line = index.part(ix);
                    let continues = index.continues(ix);
                    let kind = index.diff_line(ix);
                    let tint = match kind {
                        Some(DiffLine::Added) => {
                            Some((p.alias_file_diff_added_bg, p.alias_file_diff_added_marker))
                        }
                        Some(DiffLine::Deleted) => {
                            Some((p.alias_file_diff_deleted_bg, p.alias_file_diff_deleted_marker))
                        }
                        _ => None,
                    };
                    // The sign of a change, or the whole of a header line.
                    let diff_ink = match kind {
                        Some(DiffLine::Added | DiffLine::Deleted) if !continues && !line.is_empty() => {
                            tint.map(|(_, marker)| (0..1, marker))
                        }
                        Some(DiffLine::Header) => Some((0..line.len(), p.alias_label_tertiary)),
                        Some(DiffLine::Hunk) => Some((0..line.len(), p.alias_label_secondary)),
                        _ => None,
                    };
                    let mut highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = spans
                        .iter()
                        .filter_map(|span| {
                            let range = span.range.start..span.range.end.min(line.len());
                            (range.start < range.end).then_some(())?;
                            Some((range, span.style(theme.appearance)?))
                        })
                        .collect();
                    highlights.extend(diff_ink.map(|(range, color)| {
                        (range, HighlightStyle { color: Some(color.into()), ..Default::default() })
                    }));
                    let mut text = StyledText::new(SharedString::from(line.to_owned()));
                    let marks = if let Some(editor) = &editor {
                        let (merged, marks) = editor.decorate(
                            &range, highlights, text.layout(), &preview.scroll, cx,
                        );
                        text = text.with_highlights(merged);
                        marks
                    } else {
                        text = text.with_highlights(highlights);
                        Vec::new()
                    };
                    let row = match &editor {
                        Some(editor) => editor.row_press(div(), &range, text.layout()),
                        None => div(),
                    };
                    let number = if continues {
                        String::new()
                    } else {
                        (preview.first + index.line_of(ix) as u64).to_string()
                    };
                    let built = row
                        .debug_selector(move || format!("file-row-{ix}"))
                        .relative()
                        .flex()
                        .flex_none()
                        .min_h(px(LINE))
                        .when(!numbered, |row| row.px(px(10.0)))
                        .when(diff, |row| row.px(px(6.0)))
                        .when_some(tint, |row, (fill, marker)| {
                            row.bg(fill).child(
                                div().absolute().left_0().top_0().bottom_0().w(px(3.0)).bg(marker),
                            )
                        })
                        .when(numbered, |row| {
                            row.child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .justify_end()
                                    .w(px(gutter))
                                    .mr(px(12.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(gpui::unselectable(number)),
                            )
                        })
                        .child(
                            div().min_w_0().when(wrapped, |text| text.flex_1()).child(text),
                        )
                        .children(marks)
                        .children(
                            marked_row
                                .filter(|(row, _)| *row == ix)
                                .map(|(_, target)| self.line_mark(target, &preview.scroll, cx)),
                        )
                        .when(frame.measures, |row| row.child(preview.source.measure(ix)));
                    rows.push(gpui::selectable_row(&preview.selection, ix, built).into_any_element());
                }
                rows.push(spacer(frame.below));
                // The widest row is laid out unseen, so that the view can be
                // scrolled sideways to its end wherever the reader is.
                if !wrapped && frame.index.is_some() {
                    let widest = SharedString::from(index.part(index.widest()).to_owned());
                    rows.push(
                        div()
                            .flex()
                            .flex_none()
                            .h(px(0.0))
                            .invisible()
                            .when(numbered, |row| row.child(div().flex_none().w(px(gutter + 12.0))))
                            .when(!numbered, |row| row.px(px(10.0)))
                            .when(diff, |row| row.px(px(6.0)))
                            .child(gpui::unselectable(widest))
                            .into_any_element(),
                    );
                }
                let (scroll, used) = (preview.scroll.clone(), frame.used);
                let shared = self.panels.shown_twice(&preview.path);
                let resized = gpui::canvas(
                    move |_, window, _| {
                        if !shared && scroll.bounds().size != used {
                            window.request_animation_frame();
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_0();
                let column = div()
                    .flex()
                    .flex_col()
                    .p(px(if numbered { 16.0 } else { 8.0 }))
                    .when(numbered, |column| column.py(px(12.0)))
                    .children(rows)
                    .child(resized);
                let mut body = div()
                    .font_family(theme.typography.code_family.clone())
                    .text_size(px(size))
                    .line_height(px(LINE))
                    .text_color(p.alias_label_primary);
                body.text_style()
                    .get_or_insert_with(Default::default)
                    .font_features = Some(FontFeatures::disable_ligatures());
                if wrapped {
                    body.child(column.whitespace_normal())
                } else {
                    body.flex()
                        .items_start()
                        .whitespace_nowrap()
                        .child(column.flex_none().min_w_full())
                }
                .into_any_element()
            }
        };
        let highlight_failed = frame.failed;
        let loading = self.panels.pending;
        let more = (!eof && !halted).then(|| {
            let path = path.clone();
            let hover = p.alias_bg_layer_3;
            div()
                .id("file-more")
                .flex_none()
                .mx(px(10.0))
                .my(px(8.0))
                .px(px(10.0))
                .py(px(4.0))
                .rounded(px(radius::SM))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l2)
                .bg(p.alias_bg_layer_2)
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_secondary)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(cx.listener(move |hero, _, window, cx| {
                    hero.preview_more(path.clone(), window, cx);
                }))
                .child(cx.t(
                    "sidebarDocumentPreview",
                    if loading { "loading" } else { "loadMore" },
                ))
        });
        let scroller = scroller
            .on_scroll_wheel(cx.listener(move |hero, _, window, cx| {
                // The offset moves after this listener, so look again next frame.
                let (path, at_end) = (path.clone(), at_end.clone());
                if !eof && !halted {
                    cx.on_next_frame(window, move |hero, window, cx| {
                        if -at_end.offset().y >= at_end.max_offset().height - px(1.0) {
                            hero.preview_more(path, window, cx);
                        }
                    });
                }
                let _ = hero;
            }))
            .child(content)
            .when_some(more, |scroller, more| {
                scroller.child(div().flex().child(more))
            })
            .children(failure);
        let bar = preview
            .bar
            .always(
                &preview.scroll,
                theme.scrollbar_thumb(Elevation::L2, false),
                theme.scrollbar_thumb(Elevation::L2, true),
            )
            .right_0();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .when_some(editor.as_ref(), |column, editor| {
                editor.bind(column, preview.selection.clone(), preview.scroll.clone(), cx)
                    .child(editor.toolbar(lang, preview.eof, highlight_failed, cx))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(super::selection::layer(
                        preview.selection.clone(),
                        preview.text_bounds.clone(),
                        {
                            let scroll = preview.scroll.clone();
                            move |step, window, _| {
                                let offset = scroll.offset();
                                let y =
                                    (offset.y - step).clamp(-scroll.max_offset().height, px(0.0));
                                scroll.set_offset(gpui::point(offset.x, y));
                                window.refresh();
                            }
                        },
                        |_, _| {},
                        cx,
                    ))
                    .child(scroller.when_some(editor.as_ref(), |body, editor| {
                        editor.focus_on_press(body)
                    }))
                    .child(bar)
                    .children(super::selection::knobs(&preview.selection, cx))
                    .children(self.preview_copy_action(preview, viewer, cx)),
            )
            .into_any_element()
    }

    /// The text selected in a file preview.
    pub(super) fn selected_preview_text(&self) -> Option<String> {
        self.panels
            .previews
            .iter()
            .find_map(|preview| selected_in(preview, self.file_viewer(&preview.path)))
    }

    /// What a finger copies a selection with. It takes the text of the file,
    /// which also holds the lines that were scrolled past unbuilt.
    fn preview_copy_action(&self, preview: &Preview, viewer: Viewer, cx: &App) -> Option<AnyElement> {
        let layer = *preview.text_bounds.borrow();
        if viewer == Viewer::Markdown {
            return super::selection::copy_action(&preview.selection, layer, cx);
        }
        let touch = dsh_ui_prelude::touch::is();
        let bounds = touch.then(|| super::selection::reach(&preview.selection, layer)).flatten()?;
        let text = selected_in(preview, viewer)?;
        super::quotes::finger_actions(bounds, layer, text, preview.selection.clone(), None, cx)
    }
}

fn selected_in(preview: &Preview, viewer: Viewer) -> Option<String> {
    if viewer == Viewer::Markdown {
        return Some(md::without_padding(&preview.selection.text()?));
    }
    let range = preview.selection.rows()?;
    let index = preview.source.index()?;
    let (from, to) = (index.offset(range.start)?, index.offset(range.end)?);
    index.text.get(from..to).map(str::to_owned)
}

#[cfg(test)]
mod diff_tests {
    use super::{DiffLine, diff_lines, hunk_size};

    #[test]
    fn a_line_that_looks_like_a_header_inside_a_hunk_is_a_change() {
        use DiffLine::{Added, Deleted, Header, Hunk, Other};
        let text = "diff --git a/q.sql b/q.sql\n--- a/q.sql\n+++ b/q.sql\n@@ -1,2 +1,2 @@ select\n\
                    --- x\n+++ y\n same\n\\ No newline at end of file\n--- a/r\n+++ b/r";
        assert_eq!(
            diff_lines(text.split('\n')),
            [Header, Header, Header, Hunk, Deleted, Added, Other, Header, Header, Header]
        );
    }

    #[test]
    fn a_hunk_without_counts_has_one_line_on_each_side() {
        assert_eq!(hunk_size("@@ -1 +1 @@"), 2);
        assert_eq!(hunk_size("@@ -10,4 +12 @@ fn a()"), 5);
        assert_eq!(hunk_size("@@ a note"), 0);
    }
}
