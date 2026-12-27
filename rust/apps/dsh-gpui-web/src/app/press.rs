//! Second-click dismissal for popover triggers.
//!
//! A popover dismisses on a mouse-down outside its surface, which includes its
//! own trigger. The click that completes the same press would then find the
//! popover closed and open it again. The dismissal records itself here so the
//! trigger can treat that click as the close.

use std::cell::RefCell;

use gpui::{ClickEvent, Pixels, Point, SharedString};

/// Pointer travel still counted as the same press when a gesture carries no
/// click event.
const PRESS_SLOP: f32 = 4.0;

thread_local! {
    static DISMISSED: RefCell<Option<(SharedString, Point<Pixels>)>> = const { RefCell::new(None) };
}

/// Record that a mouse-down at `position` dismissed `popover`.
pub(super) fn dismissed(popover: impl Into<SharedString>, position: Point<Pixels>) {
    DISMISSED.set(Some((popover.into(), position)));
}

/// Whether the press ending at `position` already dismissed `popover`.
pub(super) fn closed_at(popover: &str, position: Point<Pixels>) -> bool {
    DISMISSED.take().is_some_and(|(id, at)| {
        id.as_ref() == popover
            && f32::from(at.x - position.x).hypot(f32::from(at.y - position.y)) <= PRESS_SLOP
    })
}

/// Whether the press behind `event` already dismissed `popover`. Keyboard
/// activation never follows a dismissal.
pub(super) fn closed_by(popover: &str, event: &ClickEvent) -> bool {
    match event {
        ClickEvent::Mouse(click) => closed_at(popover, click.down.position),
        ClickEvent::Keyboard(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, IntoElement, MouseButton, ParentElement, Styled, TestAppContext, point, px, size};
    use std::{cell::Cell, rc::Rc};

    use dsh_client_ui_conversation::units::u119c::input_bar::{
        InputBar, InputBarEvent, InputBarFacts, InputBarProps, InputBarSlot, InputBarVariant,
    };

    #[test]
    fn a_press_closes_only_its_own_popover() {
        let at = point(px(10.0), px(10.0));
        dismissed("one", at);
        assert!(closed_at("one", at));
        assert!(!closed_at("one", at), "the next press opens it again");
        dismissed("one", at);
        assert!(!closed_at("two", at), "a press on another trigger opens that one");
    }

    /// The menu of the add button closes on presses outside its seat, so the
    /// seat has to hold the button, which closes the menu itself.
    #[gpui::test]
    fn the_seat_of_the_command_menu_holds_the_add_button(cx: &mut TestAppContext) {
        cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
        let seat = Rc::new(Cell::new(gpui::Bounds::default()));
        let shown = seat.clone();
        let (bar, cx) = cx.add_window_view(|window, cx| {
            let props = InputBarProps {
                facts: InputBarFacts {
                    live_input: true,
                    live_keyboard: true,
                    live_actions: true,
                    session_present: true,
                    command_menu_open: true,
                    column_width: 800.0,
                    ..Default::default()
                },
                variant: InputBarVariant::Docked,
                language: "en".into(),
                render_slot: Some(Box::new(move |slot, _, _, _| {
                    let seat = shown.clone();
                    (slot == InputBarSlot::Overlay).then(|| {
                        gpui::canvas(|_, _, _| (), move |bounds, (), _, _| seat.set(bounds))
                            .absolute()
                            .inset_0()
                            .into_any_element()
                    })
                })),
            };
            InputBar::new(props, window, cx)
        });
        let toggles = Rc::new(Cell::new(0));
        cx.simulate_resize(size(px(800.0), px(300.0)));
        cx.run_until_parked();
        let count = toggles.clone();
        let _watch = cx.update(|_, cx| {
            cx.subscribe(&bar, move |_, event, _| {
                if matches!(event, InputBarEvent::ToggleCommandMenu) {
                    count.set(count.get() + 1);
                }
            })
        });
        let seat = seat.get();
        assert!(seat.size.height > px(60.0), "{seat:?}");
        // The add button is at the lower left corner of the box.
        let add = point(seat.left() + px(24.0), seat.bottom() - px(24.0));
        assert!(seat.contains(&add), "{seat:?} {add:?}");
        cx.simulate_mouse_down(add, MouseButton::Left, Modifiers::none());
        assert_eq!(toggles.get(), 1, "the menu follows the press");
        cx.simulate_mouse_up(add, MouseButton::Left, Modifiers::none());
        assert_eq!(toggles.get(), 1, "the release of the same press changes nothing");
    }
    /// While dictation records, the box keeps its width and stays in the bar.
    #[gpui::test]
    fn a_recording_keeps_the_box_its_width(cx: &mut TestAppContext) {
        cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
        for (width, narrow) in [(520.0, false), (520.0, true), (1000.0, false)] {
            let card = Rc::new(Cell::new(gpui::Bounds::default()));
            let shown = card.clone();
            let (_bar, cx) = cx.add_window_view(|window, cx| {
                let props = InputBarProps {
                    facts: InputBarFacts {
                        live_input: true,
                        live_keyboard: true,
                        live_actions: true,
                        session_present: true,
                        activity_expanded: true,
                        running: true,
                        narrow_frame: narrow,
                        draft: "Can you like keep the X first, X tab and then close the. Perished.".into(),
                        column_width: width,
                        ..Default::default()
                    },
                    variant: InputBarVariant::Docked,
                    language: "en".into(),
                    render_slot: Some(Box::new(move |slot, _, _, _| {
                        let card = shown.clone();
                        match slot {
                            InputBarSlot::Overlay => Some(
                                gpui::canvas(|_, _, _| (), move |bounds, (), _, _| card.set(bounds))
                                    .absolute()
                                    .inset_0()
                                    .into_any_element(),
                            ),
                            InputBarSlot::Activity => Some(
                                gpui::div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(gpui::div().h(px(32.0)).w_full())
                                    .into_any_element(),
                            ),
                            _ => None,
                        }
                    })),
                };
                InputBar::new(props, window, cx)
            });
            cx.simulate_resize(size(px(width), px(400.0)));
            cx.run_until_parked();
            let card = card.get();
            eprintln!("width {width} narrow {narrow}: card {card:?}");
            let side = if narrow { 8.0 } else { 16.0 };
            let expected = (width - 2.0 * side).min(if narrow { 912.0 } else { 712.0 });
            assert!(
                (f32::from(card.size.width) - expected).abs() < 2.0,
                "width {width} narrow {narrow}: {card:?}, expected {expected}"
            );
            assert!(card.bottom() <= px(400.0), "{card:?}");
        }
    }
}
