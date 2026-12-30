//! The read-only source view: find in file, the caret's keys and copying. The
//! file's preview keeps the scroll position, pointer selection, line marks and
//! incremental loading.
mod caret;
mod search;
mod texts;

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::{
    TextInput, TextInputEvent, text_input_mouse_handlers,
};
use dsh_ui_prelude::{
    ActiveTheme, Catalog, Localize,
    components::hairline,
    hint::{Side, hint},
    icon,
    metrics::radius,
};
use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, FocusHandle, HighlightStyle,
    KeyDownEvent, MouseButton, MouseDownEvent, ScrollHandle, SharedString, Stateful, Subscription,
    TextLayout, TextSelection, Window, div, point, prelude::*, px,
};

use super::Viewer;
use crate::app::live_mark::{Moves, live_mark};
use crate::app::{Hero, clip};
use caret::{Caret, Move, Rows};
use search::{Options, SELECTED_MATCH_LIMIT, Search};

const NS: &str = "sidebarSourcePreview";
/// Matches the count numbers; more show as this number and a plus sign.
const COUNT_LIMIT: usize = 10_000;

/// Owned by a single loaded file, including while another pane is focused.
/// Only the source view has an editor.
#[derive(Default)]
pub(in crate::app) struct Slot(RefCell<Option<Editor>>);

impl Slot {
    pub(super) fn mount(&self, viewer: Viewer, text: &SharedString, cx: &App) -> Option<Editor> {
        let mut slot = self.0.borrow_mut();
        if viewer != Viewer::Code {
            *slot = None;
            return None;
        }
        let editor = slot.get_or_insert_with(|| Editor {
            focus: cx.focus_handle().tab_stop(true),
            doc: Rc::new(RefCell::new(Document::default())),
        });
        editor.doc.borrow_mut().set_text(text);
        Some(editor.clone())
    }
}

#[derive(Clone)]
pub(super) struct Editor {
    focus: FocusHandle,
    doc: Rc<RefCell<Document>>,
}

struct Field {
    input: Entity<TextInput>,
    _subscription: Subscription,
}

#[derive(Default)]
struct Document {
    text: SharedString,
    /// Where each line starts.
    starts: Vec<usize>,
    field: Option<Field>,
    query: String,
    options: Options,
    search: Search,
    caret: Caret,
    reveal: Cell<Option<usize>>,
    /// The revealed place only has to be in view, as after a caret key.
    nearby: bool,
    whole_document: bool,
}

impl Rows for Document {
    fn count(&self) -> usize {
        self.starts.len()
    }

    fn range(&self, row: usize) -> Range<usize> {
        self.starts[row]..self.starts.get(row + 1).map_or(self.text.len(), |next| next - 1)
    }

    fn row_at(&self, at: usize) -> usize {
        self.starts.partition_point(|&start| start <= at).saturating_sub(1)
    }
}

impl Document {
    fn set_text(&mut self, text: &SharedString) {
        if self.text.as_ptr() == text.as_ptr() && self.text.len() == text.len() {
            return;
        }
        let appended = text.starts_with(self.text.as_str());
        self.text = text.clone();
        self.starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        if !appended {
            self.search.clear_selection();
            self.caret.clear();
        }
        self.caret.fit(&self.text);
        self.refresh();
    }

    fn refresh(&mut self) {
        self.reveal.set(None);
        self.whole_document = false;
        self.search.update(&self.text, &self.query, self.options);
    }

    fn clear(&mut self) {
        self.whole_document = false;
        self.search.clear_selection();
        self.reveal.set(None);
    }

    fn selected_text(&self) -> Option<String> {
        if self.whole_document {
            return Some(self.text.to_string());
        }
        self.search.selected_text(&self.text).or_else(|| {
            self.caret.selected().next()?;
            self.caret.copy(&self.text)
        })
    }

    /// Make the chosen match the caret's selection and bring it into view.
    fn take(&mut self, hit: Option<Range<usize>>) {
        self.whole_document = false;
        self.nearby = false;
        if let Some(hit) = &hit {
            self.caret.select(hit.clone());
        }
        self.reveal.set(hit.map(|hit| hit.start));
    }

    fn navigate(&mut self, backwards: bool) {
        let from = self.search.selected().is_empty().then(|| self.caret.range()).flatten();
        let hit = match from {
            Some(range) => {
                let at = if backwards { range.start } else { range.end };
                self.search.next_from(at, backwards)
            }
            None => self.search.next(backwards),
        };
        self.take(hit);
    }

    /// After the query changed: the first match from the caret on.
    fn find(&mut self) {
        self.refresh();
        if self.search.current().is_none() {
            let at = self.caret.range().map_or(0, |range| range.start);
            let hit = self.search.next_from(at, false);
            self.take(hit);
        }
    }

    /// What stands beside the search field.
    fn count_label(&self, language: &str) -> String {
        let total = self.search.matches().len();
        if total == 0 {
            return texts::copy(language, "noResults").to_owned();
        }
        let chosen = match self.search.selected() {
            [one] => Some(one.clone()),
            _ => self.caret.range(),
        };
        let current = chosen
            .and_then(|range| self.search.number(&range, COUNT_LIMIT))
            .map_or_else(|| "?".to_owned(), |number| number.to_string());
        let total = if total > COUNT_LIMIT { format!("{COUNT_LIMIT}+") } else { total.to_string() };
        texts::copy(language, "matchCount")
            .replace("{current}", &current)
            .replace("{total}", &total)
    }

    /// A key that moves the caret or takes text with it.
    fn caret_key(&mut self, to: Move, extend: bool, page: usize) {
        let mut caret = std::mem::take(&mut self.caret);
        caret.step(to, extend, page, &self.text, self);
        self.caret = caret;
        self.clear();
        self.nearby = true;
        self.reveal.set(self.caret.head());
    }

    fn next_same(&mut self) {
        self.clear();
        self.nearby = true;
        let found = self.caret.next_same(&self.text);
        self.reveal.set(found);
    }
}

impl Editor {
    fn open(&self, window: &mut Window, cx: &mut Context<Hero>) {
        let mut doc = self.doc.borrow_mut();
        if doc.field.is_none() {
            doc.refresh();
            let language = cx.global::<Catalog>().locale().code();
            let input = cx.new(|cx| {
                let mut input = TextInput::new(&doc.query, 13., window, cx);
                input.placeholder = texts::copy(language, "find").to_owned();
                input
            });
            let weak = Rc::downgrade(&self.doc);
            let subscription = cx.subscribe(&input, move |_, input, event, cx| {
                if *event != TextInputEvent::Changed {
                    return;
                }
                if let Some(doc) = weak.upgrade() {
                    let mut doc = doc.borrow_mut();
                    doc.query = input.read(cx).value().to_owned();
                    doc.find();
                    cx.notify();
                }
            });
            doc.field = Some(Field {
                input,
                _subscription: subscription,
            });
        }
        if let Some(field) = &doc.field {
            field.input.update(cx, |input, cx| {
                input.draft.select_all();
                input.focus.focus(window);
                cx.notify();
            });
        }
        cx.notify();
    }

    fn close(&self, window: &mut Window, cx: &mut Context<Hero>) {
        let mut doc = self.doc.borrow_mut();
        doc.field = None;
        doc.search = Search::default();
        doc.clear();
        self.focus.focus(window);
        cx.notify();
    }

    /// Capture only inside this focus subtree. In particular, a hidden file or
    /// a sibling pane cannot consume the composer's shortcuts.
    pub(super) fn bind(
        &self,
        column: Div,
        selection: TextSelection,
        scroll: ScrollHandle,
        cx: &Context<Hero>,
    ) -> Div {
        let editor = self.clone();
        column
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(move |_, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                let mods = event.keystroke.modifiers;
                let shortcut = !mods.alt
                    && !mods.shift
                    && if gpui::is_macos() {
                        mods.platform && !mods.control
                    } else {
                        mods.control && !mods.platform
                    };
                let plain = !mods.alt && !mods.control && !mods.platform;
                let open = editor.doc.borrow().field.is_some();
                let in_text = editor.focus.is_focused(window);
                match key {
                    "f" if shortcut => {
                        selection.clear();
                        editor.open(window, cx);
                    }
                    "escape" if open => editor.close(window, cx),
                    "enter" if open && plain => {
                        let mut doc = editor.doc.borrow_mut();
                        if doc
                            .field
                            .as_ref()
                            .is_some_and(|f| f.input.read(cx).draft.is_composing())
                        {
                            return;
                        }
                        doc.navigate(mods.shift);
                    }
                    "a" if shortcut && in_text => {
                        selection.clear();
                        let mut doc = editor.doc.borrow_mut();
                        doc.clear();
                        doc.whole_document = true;
                    }
                    "d" if shortcut && in_text => {
                        selection.clear();
                        editor.doc.borrow_mut().next_same();
                    }
                    "c" if shortcut => {
                        // Keep the query's own selection ahead of a result selected by Enter.
                        let doc = editor.doc.borrow();
                        if doc.field.as_ref().is_some_and(|field| {
                            let input = field.input.read(cx);
                            input.focus.is_focused(window) && !input.draft.selection().is_empty()
                        }) {
                            return;
                        }
                        let line = || in_text.then(|| doc.caret.copy(&doc.text)).flatten();
                        let Some(text) = doc.selected_text().or_else(line) else {
                            return;
                        };
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                    _ => {
                        let Some(to) = Move::of(key).filter(|_| plain && in_text) else {
                            return;
                        };
                        selection.clear();
                        let page = (f32::from(scroll.bounds().size.height) / super::LINE) as usize;
                        editor.doc.borrow_mut().caret_key(to, mods.shift, page.max(1));
                    }
                }
                cx.stop_propagation();
                cx.notify();
            }))
    }

    pub(super) fn focus_on_press(&self, body: Stateful<Div>) -> Stateful<Div> {
        let editor = self.clone();
        body.on_mouse_down(MouseButton::Left, move |_, window, cx| {
            editor.doc.borrow_mut().clear();
            // The shared mouse-selection layer blurs on press.
            let focus = editor.focus.clone();
            window.defer(cx, move |window, _| focus.focus(window));
            window.refresh();
        })
    }

    /// Put the caret where the row holding `line` is pressed.
    pub(super) fn row_press(&self, row: Div, line: &Range<usize>, layout: &TextLayout) -> Div {
        let (editor, layout, line) = (self.clone(), layout.clone(), line.clone());
        row.on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, _| {
            let at = layout.closest_index_for_position(event.position);
            let mut doc = editor.doc.borrow_mut();
            doc.caret.place(line.start + at.min(line.len()), event.modifiers.shift);
        })
    }
}

impl Editor {
    pub(super) fn toolbar(
        &self,
        lang: Option<&'static str>,
        eof: bool,
        failed: bool,
        cx: &Context<Hero>,
    ) -> Div {
        let p = cx.theme().palette;
        let language = cx.global::<Catalog>().locale().code();
        let editor = self.clone();
        let doc = self.doc.borrow();
        let open = doc.field.is_some();
        let copy_id = format!("source:{:?}", self.focus);
        let copied = clip::copied(&copy_id);
        let text = doc.text.clone();
        let action = |id: &'static str, glyph: &'static str, label: &'static str| {
            let key = if id == "source-copy" { copy_id.as_str() } else { id };
            div()
                .id(id)
                .debug_selector(move || id.into())
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.))
                .rounded(px(radius::SM))
                .cursor_pointer()
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                .child(live_mark(key, glyph, Moves::on_press(key), 14., p.alias_label_secondary.into()))
                .child({
                    let tip = hint(id, label, Side::Bottom).delay(500).live();
                    if id == "source-find" { tip.keys(find_keys()) } else { tip }
                })
        };
        let notice = |label: SharedString| {
            div()
                .px(px(16.))
                .pb(px(8.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(p.alias_label_secondary)
                .child(label)
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .pt(px(10.))
                    .pr(px(18.))
                    .pb(px(8.))
                    .pl(px(22.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.))
                            .line_height(px(18.))
                            .font_family(cx.theme().typography.code_family.clone())
                            .text_color(p.alias_label_tertiary)
                            .child(lang.unwrap_or_default()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap(px(4.))
                            .child(
                                action("source-find", "search-outline", texts::copy(language, "search"))
                                    .when(open, |button| button.bg(p.alias_interactive_bg_hover))
                                    .on_click(cx.listener(move |_, _, window, cx| {
                                        if editor.doc.borrow().field.is_some() {
                                            editor.close(window, cx)
                                        } else {
                                            editor.open(window, cx)
                                        }
                                    })),
                            )
                            .child(
                                action(
                                    "source-copy",
                                    clip::glyph(&copy_id),
                                    texts::copy(language, if copied { "copied" } else { "copy" }),
                                )
                                .on_click(move |_, window, cx| {
                                    clip::copy(&copy_id, text.to_string(), window, cx)
                                }),
                            ),
                    ),
            )
            .children(self.search_row(&doc, language, cx))
            .when(!eof, |bar| bar.child(notice(texts::copy(language, "partial").into())))
            .when(doc.search.limited(), |bar| {
                bar.child(notice(cx.t_with(
                    NS,
                    "selectionLimited",
                    &[("count", &SELECTED_MATCH_LIMIT.to_string())],
                )))
            })
            .when(failed, |bar| bar.child(notice(texts::copy(language, "highlightFailed").into())))
    }

    /// The search bar, a row of its own above the text.
    fn search_row(&self, doc: &Document, language: &str, cx: &Context<Hero>) -> Option<Div> {
        let input = doc.field.as_ref()?.input.clone();
        let p = cx.theme().palette;
        let invalid = !doc.query.is_empty() && !doc.search.valid();
        let empty = doc.search.matches().is_empty();
        let toggle = |id: &'static str, glyph: &'static str, key: &str, on: bool| {
            let label = texts::copy(language, key);
            let editor = self.clone();
            div()
                .id(id)
                .debug_selector(move || id.into())
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h(px(20.))
                .min_w(px(20.))
                .px(px(2.))
                .rounded(px(3.))
                .cursor_pointer()
                .text_color(if on { p.alias_label_primary } else { p.alias_label_tertiary })
                .when(on, |button| button.bg(p.alias_interactive_bg_hover))
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                .child(div().when(id == "source-word", |text| text.underline()).child(glyph))
                .child(hint(id, label, Side::Bottom).delay(500).live())
                .on_click(cx.listener(move |_, _, _, cx| {
                    let mut doc = editor.doc.borrow_mut();
                    let option = match id {
                        "source-case" => &mut doc.options.case_sensitive,
                        "source-regexp" => &mut doc.options.regexp,
                        _ => &mut doc.options.whole_word,
                    };
                    *option = !*option;
                    doc.find();
                    cx.notify();
                }))
        };
        let step = |id: &'static str, glyph: &'static str, label: SharedString| {
            let editor = self.clone();
            div()
                .id(id)
                .debug_selector(move || id.into())
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.))
                .rounded(px(radius::SM))
                .child(icon(glyph).size(14.).color(p.alias_label_secondary))
                .child(hint(id, label, Side::Bottom).delay(500).live())
                .when(empty, |button| button.opacity(0.4))
                .when(!empty, |button| {
                    button.cursor_pointer().hover(move |s| s.bg(p.alias_interactive_bg_hover))
                })
                .on_click(cx.listener(move |_, _, window, cx| {
                    let mut doc = editor.doc.borrow_mut();
                    if id == "source-all" {
                        doc.whole_document = false;
                        doc.nearby = false;
                        doc.search.select_all();
                        doc.reveal.set(doc.search.current().map(|hit| hit.start));
                        // So that the copy key finds them.
                        if !doc.search.selected().is_empty() {
                            editor.focus.focus(window);
                        }
                    } else {
                        doc.navigate(id == "source-previous");
                    }
                    cx.notify();
                }))
        };
        let close = self.clone();
        Some(
            div()
                .debug_selector(|| "source-search".into())
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.))
                .pl(px(16.))
                .pr(px(18.))
                .pb(px(8.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(p.alias_label_primary)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_grow()
                        .flex_basis(px(160.))
                        .max_w(px(360.))
                        .min_w_0()
                        .gap(px(2.))
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(radius::SM))
                        .border(hairline())
                        .border_color(if invalid {
                            p.alias_state_error_primary
                        } else {
                            p.alias_border_l2
                        })
                        .child(
                            text_input_mouse_handlers(div(), input.clone())
                                .flex_1()
                                .min_w_0()
                                .child(input),
                        )
                        .child(toggle("source-case", "Aa", "matchCase", doc.options.case_sensitive))
                        .child(toggle("source-word", "ab", "wholeWord", doc.options.whole_word))
                        .child(toggle("source-regexp", ".*", "regexp", doc.options.regexp)),
                )
                .child(
                    div()
                        .debug_selector(|| "source-count".into())
                        .flex_none()
                        .min_w(px(64.))
                        .px(px(4.))
                        .text_color(p.alias_label_secondary)
                        .child(doc.count_label(language)),
                )
                .child(step("source-previous", "chevron-up-outline", texts::copy(language, "previous").into()))
                .child(step("source-next", "chevron-down-outline", texts::copy(language, "next").into()))
                .child(step("source-all", "checklist-outline", cx.t(NS, "all")))
                .child(
                    super::tool("source-close", "close-outline", texts::copy(language, "close").into(), cx)
                        .size(px(24.))
                        .on_click(cx.listener(move |_, _, window, cx| close.close(window, cx))),
                ),
        )
    }
}

fn find_keys() -> Vec<String> {
    if dsh_ui_prelude::touch::is() {
        Vec::new()
    } else if gpui::is_macos() {
        vec!["⌘".into(), "F".into()]
    } else {
        vec!["Ctrl".into(), "F".into()]
    }
}

/// Ranges intersecting one source row. Use binary search rather than scanning
/// the complete document's matches again for each displayed line.
fn on_line<'a>(hits: &'a [Range<usize>], line: &Range<usize>) -> &'a [Range<usize>] {
    let start = hits.partition_point(|hit| hit.end <= line.start);
    let tail = &hits[start..];
    &tail[..tail.partition_point(|hit| hit.start < line.end)]
}

type Highlights = Vec<(Range<usize>, HighlightStyle)>;

impl Editor {
    pub(super) fn decorate(
        &self,
        line: &Range<usize>,
        syntax: Highlights,
        layout: &TextLayout,
        scroll: &ScrollHandle,
        cx: &App,
    ) -> (Highlights, Vec<AnyElement>) {
        let doc = self.doc.borrow();
        let mut marks: Vec<AnyElement> = Vec::new();
        if let Some(at) = doc.reveal.get().filter(|&at| line.start <= at && at <= line.end) {
            let offset = at - line.start;
            let layout = layout.clone();
            let scroll = scroll.clone();
            let owner = self.doc.clone();
            // The text immediately before this canvas has been prepainted. Its
            // real glyph position also handles a wrapped or very long line.
            let reveal = gpui::canvas(
                move |_, window, _| {
                    let doc = owner.borrow();
                    if doc.reveal.take() != Some(at) {
                        return;
                    }
                    let Some(pos) = layout.position_for_index(offset) else {
                        return;
                    };
                    let viewport = scroll.bounds();
                    let max = scroll.max_offset();
                    let old = scroll.offset();
                    let x = if pos.x < viewport.left() || pos.x + px(32.) > viewport.right() {
                        (old.x + viewport.left() + px(16.) - pos.x).clamp(-max.width, px(0.))
                    } else {
                        old.x
                    };
                    let line_height = px(super::LINE);
                    // A caret moves the view only as far as it has to.
                    let y = if !doc.nearby {
                        old.y + viewport.top() + viewport.size.height * 0.6 - pos.y
                    } else if pos.y < viewport.top() {
                        old.y + viewport.top() - pos.y
                    } else if pos.y + line_height > viewport.bottom() {
                        old.y + viewport.bottom() - pos.y - line_height
                    } else {
                        old.y
                    };
                    let y = y.clamp(-max.height, px(0.));
                    if (x, y) != (old.x, old.y) {
                        scroll.set_offset(point(x, y));
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            );
            marks.push(reveal.absolute().inset_0().into_any_element());
        }
        let p = cx.theme().palette;
        if let Some(head) = doc.caret.head().filter(|&head| line.start <= head && head <= line.end) {
            let (layout, focus) = (layout.clone(), self.focus.clone());
            let index = head - line.start;
            let color = p.alias_label_primary;
            let bar = gpui::canvas(
                |_, _, _| {},
                move |_, (), window, _| {
                    if !focus.is_focused(window) {
                        return;
                    }
                    if let Some(at) = layout.position_for_index(index) {
                        let size = gpui::size(px(1.), layout.line_height());
                        window.paint_quad(gpui::fill(gpui::Bounds::new(at, size), color));
                    }
                },
            );
            marks.push(bar.absolute().inset_0().into_any_element());
        }
        let normal = HighlightStyle {
            background_color: Some(p.alias_bg_document_selection.into()),
            ..Default::default()
        };
        let clip = |range: &Range<usize>| {
            let range = range.start.max(line.start)..range.end.min(line.end);
            (range.start < range.end).then(|| range.start - line.start..range.end - line.start)
        };
        if doc.whole_document {
            return (
                gpui::combine_highlights(syntax, [(0..line.len(), normal)]).collect(),
                marks,
            );
        }
        let mut syntax = syntax;
        let mut picked: Vec<Range<usize>> = doc.caret.selected().filter_map(|range| clip(&range)).collect();
        if !picked.is_empty() {
            picked.sort_by_key(|range| range.start);
            let picked = picked.into_iter().map(|range| (range, normal));
            syntax = gpui::combine_highlights(syntax, picked).collect();
        }
        if doc.field.is_none() {
            return (syntax, marks);
        }
        let matches = on_line(doc.search.matches(), line);
        if matches.is_empty() {
            return (syntax, marks);
        }
        let selected = doc.search.selected();
        let active = HighlightStyle {
            background_color: Some(gpui::Hsla::from(p.alias_state_business_primary).opacity(0.65)),
            ..Default::default()
        };
        let colors = matches.iter().filter_map(|hit| {
            let range = clip(hit)?;
            let chosen = selected
                .binary_search_by_key(&hit.start, |range| range.start)
                .is_ok();
            Some((range, if chosen { active } else { normal }))
        });
        (gpui::combine_highlights(syntax, colors).collect(), marks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::panels::Preview;
    use gpui::TestAppContext;

    #[test]
    fn row_matches_include_cross_line_ranges_and_skip_neighbors() {
        let hits = [0..2, 3..9, 10..12, 14..18];
        assert_eq!(on_line(&hits, &(6..14)), &[3..9, 10..12]);
        assert!(on_line(&hits, &(12..14)).is_empty());
    }

    #[test]
    fn append_keeps_the_query_and_replacement_drops_the_selection() {
        let mut doc = Document {
            query: "β".into(),
            ..Default::default()
        };
        doc.set_text(&"αβ".into());
        doc.navigate(false);
        assert_eq!(doc.reveal.get(), Some(2));
        doc.set_text(&"αβ\nβ".into());
        assert_eq!(doc.search.current(), Some(2..4));
        doc.navigate(false);
        assert_eq!(doc.search.current(), Some(5..7));
        doc.set_text(&"β".into());
        assert_eq!(doc.search.matches(), &[0..2]);
        assert!(doc.selected_text().is_none());
        assert!(doc.reveal.get().is_none());
    }

    // Render the active file body without a session, file service or storage.
    struct Fixture {
        hero: Entity<Hero>,
        preview: Preview,
    }

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let body = self
                .hero
                .update(cx, |hero, cx| hero.file_content(&self.preview, true, cx));
            div().flex().flex_col().size_full().child(body)
        }
    }

    fn window(cx: &mut TestAppContext) -> (Entity<Fixture>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (fixture, cx) = cx.add_window_view(|window, cx| {
            let hero = cx.new(|cx| Hero::new(window, cx));
            cx.observe(&hero, |_, _, cx| cx.notify()).detach();
            Fixture {
                hero,
                preview: Preview {
                    path: "demo.rs".into(),
                    text: "let first = 1;\nlet last = 2;\nlet third = 3;".into(),
                    first: 1,
                    next: 4,
                    eof: true,
                    mark: None,
                    scroll: Default::default(),
                    bar: Default::default(),
                    selection: Default::default(),
                    text_bounds: Default::default(),
                    source: Default::default(),
                },
            }
        });
        cx.simulate_resize(gpui::size(px(440.), px(360.)));
        cx.run_until_parked();
        (fixture, cx)
    }

    #[gpui::test]
    fn every_source_view_finds_in_the_file_and_counts_the_matches(cx: &mut TestAppContext) {
        let (fixture, cx) = window(cx);
        let primary = |key: &str| format!("{}-{key}", if gpui::is_macos() { "cmd" } else { "ctrl" });
        // No setting is needed, and the old one changes nothing.
        fixture.update(cx, |fixture, cx| {
            fixture.hero.update(cx, |hero, cx| {
                hero.settings.namespaces = vec![serde_json::json!({"ns":"ui-sidebar-documentpreview", "revision":1, "value":{"newFilePreview":false}})];
                cx.notify();
            });
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("source-find").is_some());
        let editor = fixture.update_in(cx, |fixture, _, cx| {
            let editor = fixture.preview.source.0.borrow().clone().unwrap();
            let other = Slot::default();
            assert!(other.mount(Viewer::Text, &fixture.preview.text, cx).is_none());
            let sibling = other.mount(Viewer::Code, &fixture.preview.text, cx).unwrap();
            assert_ne!(editor.focus, sibling.focus);
            editor
        });
        // With the focus elsewhere the key is not taken.
        cx.simulate_keystrokes(&primary("f"));
        assert!(editor.doc.borrow().field.is_none());
        cx.update(|window, _| editor.focus.focus(window));
        cx.simulate_keystrokes(&primary("f"));
        cx.run_until_parked();
        cx.simulate_input("let");
        cx.run_until_parked();
        let count = || editor.doc.borrow().count_label("en");
        assert_eq!(count(), "1 of 3");
        cx.simulate_keystrokes("enter");
        assert_eq!(count(), "2 of 3");
        cx.simulate_keystrokes("enter enter");
        assert_eq!(count(), "1 of 3");
        cx.simulate_keystrokes("shift-enter");
        assert_eq!(count(), "3 of 3");
        cx.simulate_input("x");
        cx.run_until_parked();
        assert_eq!(count(), "No results");
        cx.simulate_keystrokes("escape");
        assert!(editor.doc.borrow().field.is_none());
        cx.update(|window, _| assert!(editor.focus.is_focused(window)));
    }

    #[gpui::test]
    fn the_keys_of_the_text_move_a_caret_and_copy_its_line(cx: &mut TestAppContext) {
        let (fixture, cx) = window(cx);
        let primary = |key: &str| format!("{}-{key}", if gpui::is_macos() { "cmd" } else { "ctrl" });
        let editor = fixture.update_in(cx, |fixture, window, _| {
            let editor = fixture.preview.source.0.borrow().clone().unwrap();
            editor.focus.focus(window);
            editor
        });
        let copied = |cx: &mut gpui::VisualTestContext| {
            cx.simulate_keystrokes(&primary("c"));
            cx.read_from_clipboard().and_then(|item| item.text())
        };
        cx.simulate_keystrokes("down");
        assert_eq!(copied(cx).as_deref(), Some("let last = 2;"));
        cx.simulate_keystrokes("shift-end");
        assert_eq!(copied(cx).as_deref(), Some("let last = 2;"));
        cx.simulate_keystrokes("home");
        cx.simulate_keystrokes(&primary("d"));
        assert_eq!(copied(cx).as_deref(), Some("let"));
        cx.simulate_keystrokes(&primary("d"));
        assert_eq!(copied(cx).as_deref(), Some("let\nlet"));
        cx.simulate_keystrokes(&primary("a"));
        assert_eq!(editor.doc.borrow().selected_text().as_deref(), Some("let first = 1;\nlet last = 2;\nlet third = 3;"));
    }
}
