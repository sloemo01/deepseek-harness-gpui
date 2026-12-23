//! Text selection in the transcript: press and drag, word and line clicks,
//! scrolling at the edges, and the copy shortcut.

use std::cell::RefCell;
use std::rc::Rc;

use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::caret::selection_color;
use gpui::{
    App, Bounds, ClipboardItem, Context, DispatchPhase, HitboxBehavior, IntoElement,
    KeystrokeEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Styled,
    Subscription, TextSelection, Window, px,
};

use super::Hero;

/// Share of the pointer's distance past an edge that one frame scrolls.
const EDGE_SPEED: f32 = 0.25;
/// Most one frame scrolls.
const EDGE_MAX: f32 = 40.0;

/// Copy the selected transcript or preview text on the platform shortcut.
pub(super) fn copy_shortcut(cx: &mut Context<Hero>) -> Subscription {
    let hero = cx.weak_entity();
    cx.intercept_keystrokes(move |event: &KeystrokeEvent, _, cx: &mut App| {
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
        let text = hero.read_with(cx, |hero, _| {
            let transcript = hero.turn.selection.text();
            transcript
                .map(|text| super::md::without_padding(&text))
                .or_else(|| hero.selected_preview_text())
        });
        if let Ok(Some(text)) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            cx.stop_propagation();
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
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
                let inside = hitbox.is_hovered(window);
                if phase == DispatchPhase::Capture {
                    if !inside && pressed.clear() {
                        window.refresh();
                    }
                } else if inside
                    && event.button == MouseButton::Left
                    && !window.pointer_is_claimed()
                {
                    pressed.press(event.position, event.click_count, event.modifiers.shift);
                    window.blur();
                    window.refresh();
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

/// How far `at` lies past an edge: negative above, positive below.
fn past_edge(at: Pixels, top: Pixels, bottom: Pixels) -> f32 {
    f32::from((at - top).min(px(0.0)) + (at - bottom).max(px(0.0)))
}
