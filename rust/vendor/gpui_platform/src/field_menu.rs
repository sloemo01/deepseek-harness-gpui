//! The menu a finger gets in a text field: when it opens, and what it asks for.
//!
//! The app draws the menu. iOS lets a page paste only while it handles a short
//! tap, and holds the page up until the person has answered, so what a menu
//! button asks for waits until gpui is done with the tap.

use std::cell::{Cell, RefCell};

use futures::channel::mpsc;
use gpui::{Bounds, Pixels};

/// What the menu is over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldMenu {
    /// The selection, or the caret.
    pub at: Bounds<Pixels>,
    pub selected: bool,
    pub empty: bool,
    /// The text is hidden, as a password is.
    pub secret: bool,
}

/// What a button of the menu asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldWish {
    /// Offer to paste: iOS shows its own button at the finger.
    Paste,
    /// Open the menu again, over a selection the button changed.
    Again,
}

thread_local! {
    static LISTENER: RefCell<Option<mpsc::UnboundedSender<Option<FieldMenu>>>> = const { RefCell::new(None) };
    static OPEN: Cell<bool> = const { Cell::new(false) };
    static WISH: Cell<Option<FieldWish>> = const { Cell::new(None) };
}

/// The menus to show from now on; `None` closes the one that is open.
pub fn field_menus() -> mpsc::UnboundedReceiver<Option<FieldMenu>> {
    let (sender, receiver) = mpsc::unbounded();
    LISTENER.set(Some(sender));
    receiver
}

/// The app closed the menu itself.
pub fn field_menu_closed() {
    OPEN.set(false);
}

/// Do this once the tap is handled in which it is called.
pub fn wish_for_field(wish: FieldWish) {
    WISH.set(Some(wish));
}

/// What a menu button asked for since the last call.
pub fn take_wish() -> Option<FieldWish> {
    WISH.take()
}

pub fn is_open() -> bool {
    OPEN.get()
}

/// Asks the app for `menu`, or to move the one that is open.
pub fn open(menu: FieldMenu) {
    OPEN.set(tell(Some(menu)));
}

pub fn close() {
    if OPEN.replace(false) {
        tell(None);
    }
}

fn tell(menu: Option<FieldMenu>) -> bool {
    LISTENER.with_borrow(|listener| {
        listener.as_ref().is_some_and(|listener| listener.unbounded_send(menu).is_ok())
    })
}
