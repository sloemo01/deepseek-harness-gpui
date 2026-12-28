//! What a touch keyboard takes of the page, and what stays in place around it.

use std::{cell::Cell, rc::Rc};

use dsh_ui_prelude::touch;
use gpui::{Pixels, Size, canvas, prelude::*};

/// A browser's own bars change the page by less than any keyboard does.
pub(super) const LEAST_HEIGHT: f32 = 120.0;

/// Where the start page's block was while the keyboard was open.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Held {
    top: Option<f32>,
    text: Option<f32>,
}

#[derive(Default)]
pub(super) struct TouchKeyboard {
    /// The page's width, and its greatest height at that width.
    page: Cell<(f32, f32)>,
    held: Rc<Cell<Held>>,
    /// Heights of the Live View card, and of the message box's seat with it.
    card: Rc<Cell<f32>>,
    seat: Rc<Cell<f32>>,
    /// The seat without the card, as last shown.
    beside_card: Cell<f32>,
}

impl TouchKeyboard {
    /// Take in the page's size, before anything of it is laid out.
    pub(super) fn note(&self, page: Size<Pixels>) {
        let (width, height) = (f32::from(page.width), f32::from(page.height));
        let (known, tallest) = self.page.get();
        if known == width {
            self.page.set((width, tallest.max(height)));
        } else {
            self.page.set((width, height));
            self.held.set(Held::default());
        }
    }

    /// Whether the keyboard covers part of the screen.
    pub(super) fn open(&self, page: Size<Pixels>) -> bool {
        touch::is() && f32::from(page.height) < self.page.get().1 - LEAST_HEIGHT
    }

    /// The page's height without a keyboard.
    pub(super) fn tallest(&self) -> f32 {
        self.page.get().1
    }

    /// How far the start page's block is from the top, where it must not be
    /// centred: once the keyboard has closed over a draft, the block stays
    /// where it was typed in.
    pub(super) fn start_top(&self, page: Size<Pixels>, draft: bool) -> Option<f32> {
        if self.open(page) {
            return None;
        }
        if !draft {
            self.held.set(Held::default());
        }
        self.held.get().top
    }

    /// The most height the draft may take on the start page. `limit` is what
    /// the page has room for now.
    pub(super) fn start_text(&self, page: Size<Pixels>, limit: f32) -> f32 {
        if self.open(page) {
            self.held.set(Held { text: Some(limit), ..self.held.get() });
            return limit;
        }
        self.held.get().text.map_or(limit, |text| text.min(limit))
    }

    /// Notes the top of the start page's block while the keyboard is open.
    /// `page` is the top of the page the block lies in.
    pub(super) fn note_start(&self, page: Size<Pixels>, top_of_page: Rc<Cell<f32>>) -> impl IntoElement {
        let held = self.open(page).then(|| self.held.clone());
        canvas(
            move |bounds, _, _| {
                if let Some(held) = held {
                    let top = f32::from(bounds.origin.y) - top_of_page.get();
                    held.set(Held { top: Some(top), ..held.get() });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn measure_card(&self) -> impl IntoElement {
        measure(self.card.clone())
    }

    pub(super) fn measure_seat(&self) -> impl IntoElement {
        measure(self.seat.clone())
    }

    /// The height of what stands under the Live View card. `shown` is false
    /// while the message box makes room for typing into the card.
    pub(super) fn beside_card(&self, shown: bool) -> f32 {
        if !shown {
            return 0.0;
        }
        let beside = self.seat.get() - self.card.get();
        // With the box gone a moment ago, the last height it had is right.
        if beside > 1.0 {
            self.beside_card.set(beside);
        }
        self.beside_card.get()
    }
}

/// Notes the height of the element it is a child of, and draws again after a
/// change, for what depends on it.
fn measure(height: Rc<Cell<f32>>) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let now = f32::from(bounds.size.height);
            if (height.replace(now) - now).abs() > 0.5 {
                window.defer(cx, |window, _| window.refresh());
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{px, size};

    fn page(width: f32, height: f32) -> Size<Pixels> {
        size(px(width), px(height))
    }

    #[test]
    fn a_keyboard_is_told_from_the_browsers_bars() {
        touch::set(true);
        let keyboard = TouchKeyboard::default();
        keyboard.note(page(393.0, 740.0));
        assert!(!keyboard.open(page(393.0, 740.0)));
        assert!(!keyboard.open(page(393.0, 660.0)), "the address bar came back");
        assert!(keyboard.open(page(393.0, 412.0)));
        // Turned on its side, the page is low without a keyboard.
        keyboard.note(page(740.0, 393.0));
        assert!(!keyboard.open(page(740.0, 393.0)));
        touch::set(false);
        assert!(!keyboard.open(page(740.0, 100.0)), "a small window of a Mac");
    }

    #[test]
    fn a_draft_keeps_its_place_until_it_is_empty() {
        touch::set(true);
        let keyboard = TouchKeyboard::default();
        let (tall, low) = (page(393.0, 740.0), page(393.0, 412.0));
        keyboard.note(tall);
        assert_eq!(keyboard.start_text(tall, 336.0), 336.0);
        assert_eq!(keyboard.start_top(low, true), None, "centred above the keyboard");
        assert_eq!(keyboard.start_text(low, 106.0), 106.0);
        keyboard.held.set(Held { top: Some(60.0), ..keyboard.held.get() });
        assert_eq!(keyboard.start_top(tall, true), Some(60.0));
        assert_eq!(keyboard.start_text(tall, 336.0), 106.0);
        assert_eq!(keyboard.start_top(tall, false), None);
        assert_eq!(keyboard.start_text(tall, 336.0), 336.0);
        touch::set(false);
    }

    #[test]
    fn the_message_box_is_as_high_again_after_it_made_room() {
        let keyboard = TouchKeyboard::default();
        (keyboard.card.set(300.0), keyboard.seat.set(430.0));
        assert_eq!(keyboard.beside_card(true), 130.0);
        assert_eq!(keyboard.beside_card(false), 0.0);
        keyboard.seat.set(300.0);
        assert_eq!(keyboard.beside_card(true), 130.0);
    }
}
