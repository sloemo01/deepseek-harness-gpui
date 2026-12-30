//! The read-only source view: find in file, the caret's keys and copying. The
//! file's preview keeps the scroll position, pointer selection, line marks and
//! incremental loading.
mod caret;
mod index;
mod search;
mod store;
mod texts;

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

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
use caret::{Caret, Move};
pub(in crate::app) use index::Index;
use search::{Options, SELECTED_MATCH_LIMIT, Search};
pub(in crate::app) use store::{Ask, Frame};
use store::Store;

const NS: &str = "sidebarSourcePreview";
/// Matches the count numbers; more show as this number and a plus sign.
const COUNT_LIMIT: usize = 10_000;

/// Larger texts are searched beside the drawing thread.
const SEARCH_AT_ONCE: usize = 256 * 1024;

/// Owned by a single loaded file, including while another pane is focused.
/// Only the source view has an editor.
#[derive(Default)]
pub(in crate::app) struct Slot {
    editor: RefCell<Option<Editor>>,
    store: Rc<RefCell<Store>>,
}

impl Slot {
    /// The rows of the plain or source view for one frame.
    pub(in crate::app) fn frame(&self, ask: &Ask<'_>, cx: &mut Context<Hero>) -> Frame {
        store::frame(&self.store, ask, cx)
    }

    pub(super) fn measure(&self, row: usize) -> AnyElement {
        store::measure(&self.store, row)
    }

    /// Let the rows go while another viewer shows the file.
    pub(super) fn rest(&self) {
        *self.store.borrow_mut() = Store::default();
    }

    pub(super) fn index(&self) -> Option<Arc<Index>> {
        self.store.borrow().index().cloned()
    }

    /// Where the reader is, in the measure of a file read again.
    pub(in crate::app) fn kept_offset(&self, scroll: &ScrollHandle) -> gpui::Point<gpui::Pixels> {
        self.store.borrow().kept_offset(scroll)
    }

    pub(super) fn mount(&self, viewer: Viewer, cx: &App) -> Option<Editor> {
        let mut slot = self.editor.borrow_mut();
        if viewer != Viewer::Code {
            *slot = None;
            return None;
        }
        let editor = slot.get_or_insert_with(|| Editor {
            focus: cx.focus_handle().tab_stop(true),
            doc: Rc::new(RefCell::new(Document::default())),
        });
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
    /// The text as the rows show it.
    index: Arc<Index>,
    field: Option<Field>,
    query: String,
    options: Options,
    search: Search,
    caret: Caret,
    reveal: Cell<Option<usize>>,
    /// The revealed place only has to be in view, as after a caret key.
    nearby: bool,
    whole_document: bool,
    /// The matches are still to be found, beside the drawing thread.
    stale: bool,
    searching: bool,
    /// Changes with every new thing to search for or in.
    asked: u64,
    /// Go to the first match once it is known.
    seeking: bool,
}

impl Document {
    fn set_index(&mut self, index: Arc<Index>) {
        if Arc::ptr_eq(&self.index, &index) {
            return;
        }
        let appended = index.extends == Some(self.index.id);
        self.index = index;
        if !appended {
            self.search.clear_selection();
            self.caret.clear();
        }
        self.caret.fit(&self.index.text);
        self.refresh(appended);
    }

    #[cfg(test)]
    fn set_text(&mut self, text: &SharedString) {
        let before = Some((self.index.id, self.index.text.clone()));
        self.set_index(Arc::new(Index::build(text.clone(), false, before)));
    }

    /// Search again. `valid` says that the matches found before still lie in
    /// the text.
    fn refresh(&mut self, valid: bool) {
        self.reveal.set(None);
        self.whole_document = false;
        self.asked += 1;
        self.stale = !self.query.is_empty() && self.index.text.len() > SEARCH_AT_ONCE;
        if !self.stale {
            self.search.update(&self.index.text, &self.query, self.options);
        } else if !valid {
            self.search = Search::default();
        }
    }

    fn searched(&mut self, asked: u64, found: Search) {
        if asked != self.asked {
            return;
        }
        self.stale = false;
        self.search.adopt(found);
        if std::mem::take(&mut self.seeking) {
            self.seek();
        }
    }

    fn clear(&mut self) {
        self.whole_document = false;
        self.search.clear_selection();
        self.reveal.set(None);
    }

    fn selected_text(&self) -> Option<String> {
        if self.whole_document {
            return Some(self.index.text.to_string());
        }
        self.search.selected_text(&self.index.text).or_else(|| {
            self.caret.selected().next()?;
            self.caret.copy(&self.index.text)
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
        self.refresh(false);
        self.seeking = self.stale;
        if !self.stale {
            self.seek();
        }
    }

    fn seek(&mut self) {
        if self.search.current().is_none() {
            let at = self.caret.range().map_or(0, |range| range.start);
            let hit = self.search.next_from(at, false);
            self.take(hit);
        }
    }

    /// What stands beside the search field.
    fn count_label(&self, language: &str) -> String {
        if self.stale {
            return "…".to_owned();
        }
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
        caret.step(to, extend, page, &self.index.text, &*self.index);
        self.caret = caret;
        self.clear();
        self.nearby = true;
        self.reveal.set(self.caret.head());
    }

    fn next_same(&mut self) {
        self.clear();
        self.nearby = true;
        let found = self.caret.next_same(&self.index.text);
        self.reveal.set(found);
    }
}

impl Editor {
    /// Follow the rows the preview shows.
    pub(super) fn show(&self, index: Arc<Index>) {
        self.doc.borrow_mut().set_index(index);
    }

    /// What a frame has to bring into view.
    pub(super) fn reveal(&self) -> Option<(usize, bool)> {
        let doc = self.doc.borrow();
        doc.reveal.get().map(|at| (at, doc.nearby))
    }

    /// Find the matches of a large text on another thread.
    pub(super) fn search_beside(&self, cx: &mut Context<Hero>) {
        {
            let mut doc = self.doc.borrow_mut();
            if !doc.stale || doc.searching {
                return;
            }
            doc.searching = true;
        }
        let doc = Rc::downgrade(&self.doc);
        cx.spawn(async move |hero, cx| {
            loop {
                let Some(held) = doc.upgrade() else { return };
                let (asked, text, query, options) = {
                    let mut held = held.borrow_mut();
                    if !held.stale {
                        held.searching = false;
                        return;
                    }
                    (held.asked, held.index.text.clone(), held.query.clone(), held.options)
                };
                drop(held);
                let found = cx
                    .background_executor()
                    .spawn(async move {
                        let mut search = Search::default();
                        search.update(&text, &query, options);
                        search
                    })
                    .await;
                let Some(held) = doc.upgrade() else { return };
                held.borrow_mut().searched(asked, found);
                if hero.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn open(&self, window: &mut Window, cx: &mut Context<Hero>) {
        let mut doc = self.doc.borrow_mut();
        if doc.field.is_none() {
            doc.refresh(false);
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
                        let line = || in_text.then(|| doc.caret.copy(&doc.index.text)).flatten();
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
            // The shared mouse-selection layer blurs on press, and puts that off
            // once if it has to paint everything first. So this waits twice.
            let focus = editor.focus.clone();
            window.defer(cx, move |window, cx| {
                window.defer(cx, move |window, _| focus.focus(window));
            });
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
        let text = doc.index.text.clone();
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
                                    // Nothing yet while a large file is first read.
                                    if !text.is_empty() {
                                        clip::copy(&copy_id, text.to_string(), window, cx)
                                    }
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
                        doc.seeking = false;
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
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let body = self
                .hero
                .update(cx, |hero, cx| hero.file_content(&self.preview, true, cx));
            // Like the sidebar beside the file, which a still frame shows again.
            let beside = (!window.keeps("beside", 1)).then(|| div().into_any_element());
            div()
                .flex()
                .flex_col()
                .size_full()
                .child(div().h(px(1.0)).child(gpui::kept("beside", 1, beside)))
                .child(body)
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
            let editor = fixture.preview.source.editor.borrow().clone().unwrap();
            let other = Slot::default();
            assert!(other.mount(Viewer::Text, cx).is_none());
            let sibling = other.mount(Viewer::Code, cx).unwrap();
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
    fn a_press_in_the_text_leaves_its_keys_with_the_file(cx: &mut TestAppContext) {
        let (fixture, cx) = window(cx);
        let editor = fixture.update_in(cx, |fixture, _, _| {
            fixture.preview.source.editor.borrow().clone().unwrap()
        });
        for still in [false, true] {
            cx.update(|window, cx| {
                window.blur();
                window.refresh();
                window.draw(cx).clear();
                if still {
                    window.only_moves(|_| fixture.update(cx, |_, cx| cx.notify()));
                    window.draw(cx).clear();
                }
                assert_eq!(window.still(), still);
                assert!(!editor.focus.is_focused(window));
            });
            cx.simulate_click(
                gpui::point(px(160.0), px(70.0)),
                gpui::Modifiers::none(),
            );
            cx.run_until_parked();
            cx.update(|window, _| assert!(editor.focus.is_focused(window), "still: {still}"));
        }
        cx.simulate_keystrokes(if gpui::is_macos() { "cmd-f" } else { "ctrl-f" });
        assert!(editor.doc.borrow().field.is_some());
    }

    #[gpui::test]
    fn the_keys_of_the_text_move_a_caret_and_copy_its_line(cx: &mut TestAppContext) {
        let (fixture, cx) = window(cx);
        let primary = |key: &str| format!("{}-{key}", if gpui::is_macos() { "cmd" } else { "ctrl" });
        let editor = fixture.update_in(cx, |fixture, window, _| {
            let editor = fixture.preview.source.editor.borrow().clone().unwrap();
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

    #[gpui::test]
    fn a_long_file_builds_only_the_rows_in_view_and_colors_them(cx: &mut TestAppContext) {
        let (fixture, cx) = window(cx);
        fixture.update(cx, |fixture, cx| {
            fixture.preview.text = "let a = 1;\n".repeat(200_000).into();
            cx.notify();
        });
        cx.run_until_parked();
        fixture.update(cx, |fixture, cx| {
            fixture.preview.scroll.set_offset(point(px(0.), px(-14_999. * 19.)));
            cx.notify();
        });
        cx.redraw_debug_bounds();
        assert!(cx.debug_bounds("file-row-15000").is_some());
        assert!(cx.debug_bounds("file-row-0").is_none());
        assert!(cx.debug_bounds("file-row-16000").is_none());
        let frame = fixture.update(cx, |fixture, cx| {
            let preview = &fixture.preview;
            fixture.hero.update(cx, |_, cx| {
                let ask = Ask {
                    text: &preview.text,
                    scroll: &preview.scroll,
                    diff: false,
                    language: Some("rust"),
                    wrapped: true,
                    line_height: 19.,
                    padding: 12.,
                    advance: 8.,
                    first: 1,
                    digit: 8.,
                    chrome: 44.,
                    mark: None,
                    reveal: None,
                    shared: false,
                };
                preview.source.frame(&ask, cx)
            })
        });
        assert!(frame.rows.len() < 100, "{:?}", frame.rows);
        assert!(!frame.colors[15_000 - frame.rows.start].is_empty());
        // The matches of a large file are found beside the drawing.
        let editor = fixture.update(cx, |fixture, cx| {
            let editor = fixture.preview.source.editor.borrow().clone().unwrap();
            editor.doc.borrow_mut().query = "a = 1".into();
            editor.doc.borrow_mut().find();
            cx.notify();
            editor
        });
        assert_eq!(editor.doc.borrow().count_label("en"), "…");
        fixture.update(cx, |fixture, cx| fixture.hero.update(cx, |_, cx| editor.search_beside(cx)));
        cx.run_until_parked();
        assert!(editor.doc.borrow().count_label("en").ends_with("of 10000+"));
    }
}
