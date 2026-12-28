//! Opt-in read-only source preview. The normal document owner retains the
//! scroll position, pointer selection, line marks and incremental loading.
mod search;

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::{
    TextInput, TextInputEvent, text_input_mouse_handlers,
};
use dsh_ui_prelude::{
    ActiveTheme, Localize,
    components::hairline,
    hint::{Side, hint},
    icon,
    metrics::radius,
};
use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, FocusHandle, HighlightStyle,
    KeyDownEvent, MouseButton, ScrollHandle, SharedString, Stateful, Subscription, TextLayout,
    TextSelection, Window, div, point, prelude::*, px,
};

use super::Viewer;
use crate::app::live_mark::{Moves, live_mark};
use crate::app::{Hero, clip};
use search::{Options, SELECTED_MATCH_LIMIT, Search};

const NS: &str = "sidebarSourcePreview";

/// Owned by a single loaded file, including while another pane is focused.
/// Legacy previews allocate neither an input nor an editor.
#[derive(Default)]
pub(in crate::app) struct Slot(RefCell<Option<Editor>>);

impl Slot {
    pub(super) fn mount(
        &self,
        viewer: Viewer,
        enabled: bool,
        text: &SharedString,
        cx: &App,
    ) -> Option<Editor> {
        let mut slot = self.0.borrow_mut();
        if !enabled || viewer != Viewer::Code {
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
    field: Option<Field>,
    query: String,
    options: Options,
    search: Search,
    reveal: Cell<Option<usize>>,
    panel_bottom: Cell<bool>,
    whole_document: bool,
}

impl Document {
    fn set_text(&mut self, text: &SharedString) {
        if self.text.as_ptr() == text.as_ptr() && self.text.len() == text.len() {
            return;
        }
        if !text.starts_with(self.text.as_str()) {
            self.search.clear_selection();
        }
        self.text = text.clone();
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
            Some(self.text.to_string())
        } else {
            self.search.selected_text(&self.text)
        }
    }

    fn navigate(&mut self, backwards: bool) {
        self.whole_document = false;
        self.reveal
            .set(self.search.next(backwards).map(|hit| hit.start));
    }
}

impl Editor {
    fn open(&self, window: &mut Window, cx: &mut Context<Hero>) {
        let mut doc = self.doc.borrow_mut();
        if doc.field.is_none() {
            doc.refresh();
            let placeholder = cx.t(NS, "find").to_string();
            let input = cx.new(|cx| {
                let mut input = TextInput::new(&doc.query, 13., window, cx);
                input.placeholder = placeholder;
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
                    doc.refresh();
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
        doc.panel_bottom.set(false);
        doc.clear();
        self.focus.focus(window);
        cx.notify();
    }

    /// Capture only inside this focus subtree. In particular, a hidden file or
    /// a sibling pane cannot consume the composer's shortcuts.
    pub(super) fn bind(&self, column: Div, selection: TextSelection, cx: &Context<Hero>) -> Div {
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
                    "a" if shortcut && editor.focus.is_focused(window) => {
                        selection.clear();
                        let mut doc = editor.doc.borrow_mut();
                        doc.clear();
                        doc.whole_document = true;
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
                        let Some(text) = doc.selected_text() else {
                            return;
                        };
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                    _ => return,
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
        let editor = self.clone();
        let doc = self.doc.borrow();
        let copy_id = format!("source:{:?}", self.focus);
        let copied = clip::copied(&copy_id);
        let text = doc.text.clone();
        let action = |id: &'static str, glyph: &'static str, label: SharedString| {
            let key = if id == "source-copy" { copy_id.as_str() } else { id };
            div()
                .id(id)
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
                .child(hint(id, label, Side::Bottom).delay(500).live())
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
                                action("source-find", "search-outline", cx.t(NS, "search"))
                                    .on_click(
                                        cx.listener(move |_, _, window, cx| {
                                            editor.open(window, cx)
                                        }),
                                    ),
                            )
                            .child(
                                action(
                                    "source-copy",
                                    clip::glyph(&copy_id),
                                    cx.t(NS, if copied { "copied" } else { "copy" }),
                                )
                                .on_click(move |_, window, cx| {
                                    clip::copy(&copy_id, text.to_string(), window, cx)
                                }),
                            ),
                    ),
            )
            .when(!eof, |bar| bar.child(notice(cx.t(NS, "partial"))))
            .when(doc.search.limited(), |bar| {
                bar.child(notice(cx.t_with(
                    NS,
                    "selectionLimited",
                    &[("count", &SELECTED_MATCH_LIMIT.to_string())],
                )))
            })
            .when(failed, |bar| bar.child(notice(cx.t(NS, "highlightFailed"))))
    }

    pub(super) fn panel(&self, cx: &Context<Hero>) -> Option<AnyElement> {
        let doc = self.doc.borrow();
        let input = doc.field.as_ref()?.input.clone();
        let p = cx.theme().palette;
        let invalid = !doc.query.is_empty() && !doc.search.valid();
        let field = text_input_mouse_handlers(div(), input.clone())
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(radius::SM))
            .border(hairline())
            .border_color(if invalid {
                p.alias_state_error_primary
            } else {
                p.alias_border_l2
            })
            .child(input);
        let mut buttons = div().flex().flex_wrap().items_center().gap(px(8.)).w_full();
        for (name, checked) in [
            ("next", None),
            ("previous", None),
            ("all", None),
            ("matchCase", Some(doc.options.case_sensitive)),
            ("regexp", Some(doc.options.regexp)),
            ("wholeWord", Some(doc.options.whole_word)),
        ] {
            let editor = self.clone();
            let disabled = checked.is_none() && doc.search.matches().is_empty();
            buttons = buttons.child(
                div()
                    .id(name)
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .min_h(px(24.))
                    .py(px(2.))
                    .px(px(6.))
                    .rounded(px(radius::SM))
                    .text_color(p.alias_label_secondary)
                    .when_some(checked, |button, checked| {
                        button.child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(14.))
                                .rounded(px(3.))
                                .border_1()
                                .border_color(p.alias_border_l2)
                                .when(checked, |s| {
                                    s.bg(p.alias_state_business_primary).child(
                                        icon("check-outline").size(12.).color(p.alias_bg_base),
                                    )
                                }),
                        )
                    })
                    .child(cx.t(NS, name))
                    .when(disabled, |button| button.opacity(0.5))
                    .when(!disabled, |button| {
                        button
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    })
                    .on_click(cx.listener(move |_, _, window, cx| {
                        let mut doc = editor.doc.borrow_mut();
                        match name {
                            "next" | "previous" => doc.navigate(name == "previous"),
                            "all" => {
                                doc.whole_document = false;
                                doc.search.select_all();
                                doc.reveal.set(doc.search.current().map(|hit| hit.start));
                            }
                            _ => {
                                let option = match name {
                                    "matchCase" => &mut doc.options.case_sensitive,
                                    "regexp" => &mut doc.options.regexp,
                                    _ => &mut doc.options.whole_word,
                                };
                                *option = !*option;
                                doc.refresh();
                            }
                        }
                        if checked.is_none() && !doc.search.selected().is_empty() {
                            editor.focus.focus(window);
                        }
                        cx.notify();
                    })),
            );
        }
        let editor = self.clone();
        buttons = buttons.child(
            super::tool("source-close", "close-outline", cx.t(NS, "close"), cx)
                .size(px(24.))
                .on_click(cx.listener(move |_, _, window, cx| editor.close(window, cx))),
        );
        let panel = div()
            .id("source-find-panel")
            .max_h_full()
            .overflow_y_scroll()
            .occlude()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(400.))
            .min_w_0()
            .gap(px(8.))
            .py(px(8.))
            .px(px(16.))
            .rounded(px(radius::LG))
            .bg(p.alias_bg_layer_1)
            .shadow(cx.theme().elevation_panel(p.alias_border_l1))
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(p.alias_label_primary)
            .child(field)
            .child(buttons);
        Some(
            div()
                .absolute()
                .max_h(gpui::relative(0.94))
                .left(px(16.))
                .right(px(16.))
                .flex()
                .justify_end()
                .when(!doc.panel_bottom.get(), |panel| panel.top(px(8.)))
                .when(doc.panel_bottom.get(), |panel| panel.bottom(px(8.)))
                .child(panel)
                .into_any_element(),
        )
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
    ) -> (Highlights, Option<AnyElement>) {
        let doc = self.doc.borrow();
        let reveal = doc
            .reveal
            .get()
            .filter(|&at| line.start <= at && at <= line.end)
            .map(|at| {
                let offset = at - line.start;
                let layout = layout.clone();
                let scroll = scroll.clone();
                let owner = self.doc.clone();
                // The text immediately before this canvas has been prepainted. Its
                // real glyph position also handles a wrapped or very long line.
                gpui::canvas(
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
                        let y = (old.y + viewport.top() + viewport.size.height * 0.6 - pos.y)
                            .clamp(-max.height, px(0.));
                        scroll.set_offset(point(x, y));
                        // If the first rows cannot scroll below the floating panel,
                        // place it on the opposite edge until the next navigation.
                        doc.panel_bottom
                            .set(pos.y + y - old.y < viewport.top() + viewport.size.height * 0.5);
                        window.request_animation_frame();
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
                .into_any_element()
            });
        let p = cx.theme().palette;
        let normal = HighlightStyle {
            background_color: Some(p.alias_bg_document_selection.into()),
            ..Default::default()
        };
        if doc.whole_document {
            return (
                gpui::combine_highlights(syntax, [(0..line.len(), normal)]).collect(),
                reveal,
            );
        }
        if doc.field.is_none() {
            return (syntax, reveal);
        }
        let matches = on_line(doc.search.matches(), line);
        if matches.is_empty() {
            return (syntax, reveal);
        }
        let selected = doc.search.selected();
        let active = HighlightStyle {
            background_color: Some(gpui::Hsla::from(p.alias_state_business_primary).opacity(0.65)),
            ..Default::default()
        };
        let colors = matches.iter().map(|hit| {
            let range = hit.start.max(line.start) - line.start..hit.end.min(line.end) - line.start;
            let chosen = selected
                .binary_search_by_key(&hit.start, |range| range.start)
                .is_ok();
            (range, if chosen { active } else { normal })
        });
        (gpui::combine_highlights(syntax, colors).collect(), reveal)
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

    #[gpui::test]
    fn only_opted_in_code_gets_a_focused_file_local_find(cx: &mut TestAppContext) {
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
                    text: "let first = 1;\nlet last = 2;".into(),
                    first: 1,
                    next: 3,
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
        fixture.update_in(cx, |fixture, _, cx| {
            assert!(fixture.preview.source.0.borrow().is_none());
            fixture.hero.update(cx, |hero, cx| {
                hero.settings.namespaces = vec![serde_json::json!({"ns":"ui-sidebar-documentpreview", "revision":1, "value":{"newFilePreview":true}})];
                cx.notify();
            });
            cx.notify();
        });
        cx.run_until_parked();
        let editor = fixture.update_in(cx, |fixture, window, cx| {
            let editor = fixture.preview.source.0.borrow().clone().unwrap();
            let other = Slot::default();
            assert!(
                other
                    .mount(Viewer::Text, true, &fixture.preview.text, cx)
                    .is_none()
            );
            let sibling = other
                .mount(Viewer::Code, true, &fixture.preview.text, cx)
                .unwrap();
            assert_ne!(editor.focus, sibling.focus);
            editor.focus.focus(window);
            editor
        });
        cx.simulate_keystrokes(if gpui::is_macos() { "cmd-f" } else { "ctrl-f" });
        assert!(editor.doc.borrow().field.is_some());
        cx.simulate_input("let");
        cx.simulate_keystrokes("shift-enter");
        assert_eq!(editor.doc.borrow().search.current(), Some(15..18));
        cx.simulate_keystrokes("enter");
        assert_eq!(editor.doc.borrow().search.current(), Some(0..3));
        cx.simulate_keystrokes("escape");
        assert!(editor.doc.borrow().field.is_none());
        cx.update(|window, _| assert!(editor.focus.is_focused(window)));
        fixture.update_in(cx, |fixture, _, cx| {
            fixture.hero.update(cx, |hero, cx| {
                hero.settings.namespaces.clear();
                cx.notify();
            });
            cx.notify();
        });
        cx.run_until_parked();
        fixture.update_in(cx, |fixture, _, _| {
            assert!(fixture.preview.source.0.borrow().is_none())
        });
    }
}
