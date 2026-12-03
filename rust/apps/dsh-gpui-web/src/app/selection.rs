//! Text selection in the transcript: press and drag, word and line clicks,
//! scrolling at the edges, and the copy shortcut.

use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::caret::selection_color;
use gpui::{
    App, ClipboardItem, Context, DispatchPhase, HitboxBehavior, IntoElement, KeystrokeEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Styled, Subscription,
    Window, px,
};

use super::Hero;

/// Share of the pointer's distance past an edge that one frame scrolls.
const EDGE_SPEED: f32 = 0.25;
/// Most one frame scrolls.
const EDGE_MAX: f32 = 40.0;

/// Copy the selected transcript text on the platform shortcut.
pub(super) fn copy_shortcut(cx: &mut Context<Hero>) -> Subscription {
    let hero = cx.weak_entity();
    cx.intercept_keystrokes(move |event: &KeystrokeEvent, _, cx: &mut App| {
        let modifiers = event.keystroke.modifiers;
        if event.keystroke.key != "c"
            || !(modifiers.platform || modifiers.control)
            || modifiers.shift
            || modifiers.alt
        {
            return;
        }
        let text = hero.read_with(cx, |hero, _| hero.turn.selection.text());
        if let Ok(Some(text)) = text {
            let text = super::md::without_padding(&text);
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            cx.stop_propagation();
        }
    })
}

impl Hero {
    /// Mouse handling of the selection. Place it before the rows, so that the
    /// controls in them handle a press first.
    pub(super) fn selection_layer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selection = self.turn.selection.clone();
        let color = selection_color(cx.theme());
        let hero = cx.weak_entity();
        gpui::canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                if selection.is_dragging() {
                    let pointer = window.mouse_position();
                    selection.drag(pointer);
                    let past = past_edge(pointer.y, bounds.top(), bounds.bottom());
                    if past != 0.0 {
                        let hero = hero.clone();
                        window.on_next_frame(move |window, cx| {
                            let _ = hero.update(cx, |hero, cx| {
                                let step = px((past * EDGE_SPEED).clamp(-EDGE_MAX, EDGE_MAX));
                                hero.turn.list.scroll_by(step);
                                hero.transcript_wheeled(-step, window, cx);
                            });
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
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _: &mut Window, _| {
                    if phase == DispatchPhase::Capture {
                        selection.release();
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

/// How far `at` lies past an edge: negative above, positive below.
fn past_edge(at: Pixels, top: Pixels, bottom: Pixels) -> f32 {
    f32::from((at - top).min(px(0.0)) + (at - bottom).max(px(0.0)))
}
