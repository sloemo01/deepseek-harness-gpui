//! Text selection in the transcript: press and drag, word and line clicks,
//! scrolling at the edges, and the copy shortcut.

use std::cell::RefCell;
use std::rc::Rc;

use dsh_ui_prelude::{ActiveTheme, touch};
use dsh_ui_prelude::caret::selection_color;
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, HitboxBehavior, IntoElement,
    KeystrokeEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollWheelEvent, Styled,
    Subscription, TextSelection, TouchPhase, Window, px,
};

use super::Hero;
use super::chat::ChatLine;

/// Share of the pointer's distance past an edge that one frame scrolls.
const EDGE_SPEED: f32 = 0.25;
/// Most one frame scrolls.
const EDGE_MAX: f32 = 40.0;

/// Copy the selected transcript or preview text on the platform shortcut.
pub(super) fn copy_shortcut(cx: &mut Context<Hero>) -> Subscription {
    let hero = cx.weak_entity();
    cx.intercept_keystrokes(move |event: &KeystrokeEvent, window, cx: &mut App| {
        if super::plugin_bridge::full_client_active() {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        if event.keystroke.key == "escape" {
            let open = hero.read_with(cx, |hero, _| hero.quote_action_open());
            if let Ok(true) = open {
                let _ = hero.update(cx, |hero, cx| hero.dismiss_quote_action(cx));
                cx.stop_propagation();
            }
            return;
        }
        if event.keystroke.key != "c"
            || !(modifiers.platform || modifiers.control)
            || modifiers.shift
            || modifiers.alt
        {
            return;
        }
        let result = hero.read_with(cx, |hero, _| {
            if hero.turn.selection.defer_member_copy() {
                return (true, None);
            }
            let transcript = hero.turn.selection.text();
            let text = transcript
                .map(|text| super::md::without_padding(&text))
                .or_else(|| hero.selected_preview_text());
            (false, text)
        });
        match result {
            Ok((true, _)) => {
                window.refresh();
                cx.stop_propagation();
            }
            Ok((false, Some(text))) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                cx.stop_propagation();
            }
            _ => {}
        }
    })
}

impl Hero {
    /// Mouse handling of the selection. Place it before the rows, so that the
    /// controls in them handle a press first.
    pub(super) fn selection_layer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hero = cx.weak_entity();
        let changed = hero.clone();
        layer(
            self.turn.selection.clone(),
            self.selection_quotes.layer.clone(),
            move |step, window, cx| {
                let _ = hero.update(cx, |hero, cx| {
                    hero.turn.list.scroll_by(step);
                    hero.transcript_wheeled(-step, window, cx);
                });
            },
            move |window, cx| {
                let _ = changed.update(cx, |hero, cx| hero.selection_changed(window, cx));
            },
            cx,
        )
    }
}

/// Mouse handling of one selection. `scroll` moves the content by a distance
/// while a drag is past an edge.
pub(super) fn layer<
    Scroll: Fn(Pixels, &mut Window, &mut App) + 'static,
    Changed: Fn(&mut Window, &mut App) + 'static,
>(
    selection: TextSelection,
    bounds_out: Rc<RefCell<Bounds<Pixels>>>,
    scroll: Scroll,
    changed: Changed,
    cx: &App,
) -> impl IntoElement + use<Scroll, Changed> {
    let color = selection_color(cx.theme());
    let scroll = Rc::new(scroll);
    let changed = Rc::new(changed);
    gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _cx| {
            *bounds_out.borrow_mut() = bounds;
            if selection.is_dragging() {
                let pointer = window.mouse_position();
                selection.drag(pointer);
                let past = past_edge(pointer.y, bounds.top(), bounds.bottom());
                if past != 0.0 {
                    let scroll = scroll.clone();
                    window.on_next_frame(move |window, cx| {
                        let step = (past * EDGE_SPEED).clamp(-EDGE_MAX, EDGE_MAX);
                        scroll(px(step), window, cx);
                    });
                }
            }
            selection.begin_frame(color);
            let pressed = selection.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let inside = hitbox.is_hovered(window);
                // What lies over the text gets a press first: the actions for the
                // selection still need it on the release.
                let covered = !inside && bounds.contains(&event.position);
                let clears = if covered { DispatchPhase::Bubble } else { DispatchPhase::Capture };
                if !inside {
                    if phase == clears && pressed.clear() {
                        window.refresh();
                    }
                } else if phase == DispatchPhase::Bubble
                    && (event.button == MouseButton::Left || held(event))
                    && !window.pointer_is_claimed()
                {
                    // A finger held on a word selects it.
                    let clicks = if held(event) { 2 } else { event.click_count };
                    let (pressed, event) = (pressed.clone(), event.clone());
                    window.with_all_painted(cx, move |window, _| {
                        pressed.press(event.position, clicks, event.modifiers.shift);
                        window.blur();
                        window.refresh();
                    });
                }
            });
            let moved = selection.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _| {
                if phase != DispatchPhase::Capture || !moved.is_dragging() {
                    return;
                }
                if event.pressed_button != Some(MouseButton::Left) {
                    moved.release();
                } else {
                    // Past an edge the redraw also scrolls.
                    moved.drag(event.position);
                    window.refresh();
                }
            });
            let scrolled = selection.clone();
            window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, _| {
                // A scroll shows rows again without noting where their text is,
                // which what a finger has at the ends goes by.
                let ends = matches!(event.touch_phase, TouchPhase::Ended);
                if phase == DispatchPhase::Capture && ends && touch::is() && !scrolled.is_empty() {
                    window.refresh();
                }
            });
            let released = changed.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    selection.release();
                    released(window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A finger that stayed down, which arrives as a press of the right button.
fn held(event: &MouseDownEvent) -> bool {
    event.button == MouseButton::Right && touch::is()
}

/// Size of a knob, of the area around it that a finger takes it by, and of the
/// line that leads to it.
const KNOB: f32 = 12.0;
const KNOB_REACH: f32 = 44.0;
const KNOB_LINE: f32 = 2.0;

/// What a finger moves the ends of a selection by: a knob above the first line
/// and one below the last. Place it over the text.
pub(super) fn knobs(selection: &TextSelection, cx: &App) -> Option<impl IntoElement + use<>> {
    if !touch::is() || selection.is_empty() {
        return None;
    }
    let color = cx.theme().palette.alias_link;
    let (selection, drawn) = (selection.clone(), selection.clone());
    let canvas = gpui::canvas(
        move |_, window, _| {
            let ends = drawn.ends();
            let mut take = |caret: Option<Bounds<Pixels>>, first| {
                caret.map(|caret| window.insert_hitbox(around(knob(caret, first)), HitboxBehavior::Normal))
            };
            let taken = [take(ends[0], true), take(ends[1], false)];
            (ends, taken)
        },
        move |bounds, (placed, taken), window, _| {
            let ends = selection.ends();
            if ends != placed {
                // The text moved since the last frame: take the knobs along.
                window.on_next_frame(|window, _| window.refresh());
            }
            for (last, caret) in ends.into_iter().enumerate() {
                let Some(caret) = caret.filter(|caret| bounds.intersects(&caret.dilate(px(1.0)))) else { continue };
                let line = Bounds::centered_at(caret.center(), gpui::size(px(KNOB_LINE), caret.size.height));
                window.paint_quad(gpui::fill(line, color));
                window.paint_quad(gpui::fill(knob(caret, last == 0), color).corner_radii(px(KNOB / 2.0)));
            }
            for (last, hitbox) in taken.into_iter().enumerate() {
                let Some(hitbox) = hitbox else { continue };
                window.set_cursor_style(CursorStyle::OpenHand, &hitbox);
                let selection = selection.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    let taken = event.button == MouseButton::Left && hitbox.is_hovered(window);
                    if phase == DispatchPhase::Capture && taken && !selection.is_dragging() {
                        selection.take_end(last == 1, event.position);
                        window.refresh();
                        cx.stop_propagation();
                    }
                });
            }
        },
    );
    Some(canvas.absolute().inset_0())
}

/// Where the knob of the caret goes: over the `first` one, under the other.
fn knob(caret: Bounds<Pixels>, first: bool) -> Bounds<Pixels> {
    let y = if first { caret.top() - px(KNOB / 2.0) } else { caret.bottom() + px(KNOB / 2.0) };
    Bounds::centered_at(gpui::point(caret.left(), y), gpui::size(px(KNOB), px(KNOB)))
}

fn around(knob: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::centered_at(knob.center(), gpui::size(px(KNOB_REACH), px(KNOB_REACH)))
}

/// The part of `layer` that the selection takes, where a finger's actions for it
/// belong: none while a finger still selects, or scrolls.
pub(super) fn reach(selection: &TextSelection, layer: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
    if selection.is_dragging() {
        return None;
    }
    let ends = selection.ends();
    if ends == [None, None] {
        return None;
    }
    let place = |knob: Option<Bounds<Pixels>>, edge: Pixels| {
        knob.unwrap_or_else(|| Bounds::centered_at(gpui::point(layer.center().x, edge), gpui::size(px(0.0), px(0.0))))
    };
    let first = place(ends[0].map(|caret| caret.union(&knob(caret, true))), layer.top());
    let last = place(ends[1].map(|caret| caret.union(&knob(caret, false))), layer.bottom());
    Some(first.union(&last))
}

/// A way to copy the selected text by finger, for text without other actions.
pub(super) fn copy_action(
    selection: &TextSelection,
    layer: Bounds<Pixels>,
    cx: &App,
) -> Option<AnyElement> {
    let bounds = touch::is().then(|| reach(selection, layer)).flatten()?;
    let text = super::md::without_padding(&selection.text()?);
    super::quotes::finger_actions(bounds, layer, text, selection.clone(), None, cx)
}

/// How far the pointer may move between press and release of a click.
pub(super) fn click_slop() -> Pixels {
    px(touch::pick(10.0, 4.0))
}

/// Whether a click ends a selection by dragging rather than asks for what it is on.
pub(super) fn dragged(event: &gpui::ClickEvent) -> bool {
    let gpui::ClickEvent::Mouse(click) = event else {
        return false;
    };
    let moved = click.up.position - click.down.position;
    f32::from(moved.x).hypot(f32::from(moved.y)) > f32::from(click_slop())
}

/// Rows that hold only labels and controls stay out of selections and copies.
pub(super) fn without_labels(line: Option<&ChatLine>, row: AnyElement) -> AnyElement {
    match line {
        Some(
            ChatLine::Live { .. }
            | ChatLine::Disclosure { .. }
            | ChatLine::Inherited { .. }
            | ChatLine::Plans { .. }
            | ChatLine::Presented { .. }
            | ChatLine::Changes { .. }
            | ChatLine::ActionCard { .. }
            | ChatLine::Actions { .. },
        ) => gpui::unselectable(row).into_any_element(),
        _ => row,
    }
}

/// How far `at` lies past an edge: negative above, positive below.
fn past_edge(at: Pixels, top: Pixels, bottom: Pixels) -> f32 {
    f32::from((at - top).min(px(0.0)) + (at - bottom).max(px(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        Entity, FontWeight, InteractiveElement as _, ParentElement as _, Render, ScrollDelta, TestAppContext,
        VisualTestContext, div, point, size,
    };

    /// Two rows of text of 20px each, at 100px from the top.
    struct Page {
        selection: TextSelection,
        layer: Rc<RefCell<Bounds<Pixels>>>,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let rows = ["The quick brown fox", "jumps over the lazy dog"].into_iter().enumerate();
            let rows = rows.map(|(ix, text)| gpui::selectable_row(&self.selection, ix, div().h(px(20.0)).child(text)));
            div()
                .relative()
                .size_full()
                .pt(px(100.0))
                .text_size(px(14.0))
                .line_height(px(20.0))
                .font_weight(FontWeight(400.0))
                .child(layer(self.selection.clone(), self.layer.clone(), |_, _, _| {}, |window, _| window.refresh(), cx))
                .children(rows)
                .children(knobs(&self.selection, cx))
                .children(copy_action(&self.selection, *self.layer.borrow(), cx).map(|pill| {
                    div().debug_selector(|| "pill".into()).absolute().size_full().child(pill)
                }))
        }
    }

    fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
        cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Light, dsh_ui_prelude::Locale::En));
        touch::set(true);
        let (page, cx) = cx.add_window_view(|_, _| Page { selection: TextSelection::default(), layer: Rc::default() });
        cx.simulate_resize(size(px(402.0), px(714.0)));
        cx.run_until_parked();
        (page, cx)
    }

    fn drag(cx: &mut VisualTestContext, button: MouseButton, from: gpui::Point<Pixels>, to: gpui::Point<Pixels>) {
        cx.simulate_mouse_down(from, button, Default::default());
        cx.simulate_mouse_move(to, Some(MouseButton::Left), Default::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Default::default());
        // The knobs follow what the last frame drew.
        for _ in 0..3 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn a_finger_selects_a_word_and_moves_both_ends(cx: &mut TestAppContext) {
        let (page, cx) = page(cx);
        let selection = page.read_with(cx, |page, _| page.selection.clone());
        // A held finger, which arrives as the right button, on the first word.
        let word = point(px(4.0), px(110.0));
        drag(cx, MouseButton::Right, word, word);
        assert_eq!(selection.text().as_deref(), Some("The"));
        let [first, last] = selection.ends().map(|end| end.expect("both ends are drawn"));
        let layer = page.read_with(cx, |page, _| *page.layer.borrow());
        assert!(reach(&selection, layer).is_some(), "the finger is offered to copy");

        // The last end goes down to the next row, held by its knob.
        let grab = knob(last, false).center();
        drag(cx, MouseButton::Left, grab, grab + point(px(0.0), px(20.0)));
        let text = selection.text().expect("a selection");
        assert!(text.starts_with("The quick brown fox\n\njum"), "{text:?}");
        assert_eq!(selection.ends()[0], Some(first), "the other end stays");

        // The first end goes past the last one, which then is the first.
        let end = selection.ends()[1].expect("drawn");
        let grab = knob(first, true).center();
        drag(cx, MouseButton::Left, grab, grab + point(px(200.0), px(20.0)));
        assert_eq!(selection.ends()[0], Some(end));

        // A tap elsewhere drops the selection.
        cx.simulate_click(point(px(300.0), px(600.0)), Default::default());
        assert!(selection.is_empty());
    }

    #[gpui::test]
    fn a_finger_copies_what_it_selected(cx: &mut TestAppContext) {
        let (page, cx) = page(cx);
        let selection = page.read_with(cx, |page, _| page.selection.clone());
        let word = point(px(4.0), px(110.0));
        drag(cx, MouseButton::Right, word, word);
        // As a tap arrives: the page is drawn between the press and the release.
        let tap = |cx: &mut VisualTestContext, at| {
            cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            cx.simulate_mouse_up(at, MouseButton::Left, Default::default());
            cx.run_until_parked();
        };
        let copy = cx.debug_bounds("copy-selection-action").expect("the finger is offered to copy");
        tap(cx, copy.center());
        assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("The"));
        assert!(selection.is_empty(), "copied, and done");
        touch::set(false);
    }

    #[gpui::test]
    fn a_sideways_finger_does_not_scroll_down(cx: &mut TestAppContext) {
        struct Tall(gpui::ScrollHandle);
        impl Render for Tall {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                use gpui::StatefulInteractiveElement as _;
                let page = div().id("page").size_full().overflow_y_scroll().track_scroll(&self.0);
                page.child(div().h(px(3000.0)))
            }
        }
        let (page, cx) = cx.add_window_view(|_, _| Tall(gpui::ScrollHandle::new()));
        cx.run_until_parked();
        let mut scroll = |finger, delta| {
            cx.simulate_event(ScrollWheelEvent {
                position: point(px(100.0), px(100.0)),
                delta: ScrollDelta::Pixels(delta),
                finger,
                ..Default::default()
            });
            page.read_with(cx, |page, _| page.0.offset().y)
        };
        assert_eq!(scroll(true, point(px(-50.0), px(0.0))), px(0.0));
        assert_eq!(scroll(true, point(px(0.0), px(-50.0))), px(-50.0));
        assert_eq!(scroll(false, point(px(-50.0), px(0.0))), px(-100.0), "a wheel still turns");
    }

    /// A link over a row that folds, as a tool row holds one.
    struct Clicks {
        opened: Rc<std::cell::Cell<usize>>,
        folded: Rc<std::cell::Cell<usize>>,
    }

    impl Render for Clicks {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use gpui::StatefulInteractiveElement as _;
            let (opened, folded) = (self.opened.clone(), self.folded.clone());
            div()
                .id("row")
                .w(px(300.0))
                .h(px(60.0))
                .on_click(move |event, _, _| {
                    if !dragged(event) {
                        folded.set(folded.get() + 1);
                    }
                })
                .child(
                    gpui::InteractiveText::new("link", gpui::StyledText::new("a rather long link"))
                        .click_slop(click_slop())
                        .on_click(vec![0..18], move |_, _, cx| {
                            opened.set(opened.get() + 1);
                            cx.stop_propagation();
                        }),
                )
        }
    }

    fn press_and_release(cx: &mut VisualTestContext, from: gpui::Point<Pixels>, to: gpui::Point<Pixels>, clicks: usize) {
        let button = MouseButton::Left;
        let down = MouseDownEvent { button, position: from, click_count: clicks, ..Default::default() };
        let up = MouseUpEvent { button, position: to, click_count: clicks, ..Default::default() };
        cx.update(|window, cx| window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx));
        cx.simulate_mouse_move(to, button, gpui::Modifiers::default());
        cx.update(|window, cx| window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn selecting_over_a_link_or_a_row_neither_opens_nor_folds(cx: &mut TestAppContext) {
        let opened = Rc::new(std::cell::Cell::new(0));
        let folded = Rc::new(std::cell::Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| Clicks { opened: opened.clone(), folded: folded.clone() });
        cx.run_until_parked();
        let (from, to) = (point(px(2.0), px(8.0)), point(px(60.0), px(8.0)));
        press_and_release(cx, from, to, 1);
        assert_eq!((opened.get(), folded.get()), (0, 0), "a drag over the link");
        press_and_release(cx, from, from, 1);
        assert_eq!((opened.get(), folded.get()), (1, 0), "a click opens the link alone");
        press_and_release(cx, from, from, 2);
        assert_eq!((opened.get(), folded.get()), (1, 0), "the second click of a double click");
        let (from, to) = (point(px(2.0), px(40.0)), point(px(60.0), px(40.0)));
        press_and_release(cx, from, to, 1);
        assert_eq!(folded.get(), 0, "a drag over the row");
        press_and_release(cx, from, from, 1);
        assert_eq!(folded.get(), 1, "a click folds it");
    }

    /// An error line with its title, above a row that is a label throughout.
    struct Labels(TextSelection);

    impl Render for Labels {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0.begin_frame(gpui::rgb(0xaaccff).into());
            let title = "Turn error\u{2002}";
            let error = gpui::StyledText::new(format!("{title}it broke")).unselectable_prefix(title.len());
            let line = ChatLine::Inherited { key: "inherited".into() };
            let label = div().h(px(20.0)).child("Inherited history").into_any_element();
            div()
                .flex()
                .flex_col()
                .line_height(px(20.0))
                .child(gpui::selectable_row(&self.0, 0, div().h(px(20.0)).child(error)))
                .child(gpui::selectable_row(&self.0, 1, without_labels(Some(&line), label)))
        }
    }

    #[gpui::test]
    fn labels_are_not_selected(cx: &mut TestAppContext) {
        let selection = TextSelection::default();
        let (_, cx) = cx.add_window_view(|_, _| Labels(selection.clone()));
        cx.update(|window, cx| window.draw(cx).clear());
        selection.press(point(px(0.0), px(8.0)), 1, false);
        selection.drag(point(px(500.0), px(30.0)));
        selection.release();
        // A frame collects the text of what is selected.
        cx.update(|window, cx| window.draw(cx).clear());
        assert_eq!(selection.text().as_deref(), Some("it broke"));
        selection.press(point(px(10.0), px(30.0)), 2, false);
        selection.release();
        assert!(selection.is_empty(), "a double click on a label takes no word from the text above");
    }
}
