//! The one set of sizes that every menu shares.

use gpui::{Styled, px};

use crate::metrics::radius;

/// Space between a menu's edge and its rows.
pub const PAD: f32 = 6.0;
/// Space between two rows.
pub const GAP: f32 = 2.0;
/// Height of a row with one line of text.
pub const ROW: f32 = 32.0;
/// Space between a row's edge and its content.
pub const ROW_PAD: f32 = 10.0;
/// Space between a row's icon, label and trailing parts.
pub const ROW_GAP: f32 = 8.0;
/// Space between a menu and the control that opens it.
pub const ANCHOR: f32 = 6.0;
/// A label starts here in a row that leaves its icon's place empty.
pub const INDENT: f32 = ROW_PAD + 14.0 + ROW_GAP;

/// Height of a row that a mouse sees as `mouse` points. A finger gets a little
/// more than in a list.
pub fn row(mouse: f32) -> f32 {
    crate::touch::pick(mouse, mouse.max(40.0))
}

/// Height of a menu of `rows` one-line rows.
pub fn height(rows: usize) -> f32 {
    let rows = rows as f32;
    rows * row(ROW) + (rows - 1.0).max(0.0) * GAP + 2.0 * PAD
}

/// Sizes of a menu's parts. Colors stay with the caller.
pub trait MenuStyle: Styled + Sized {
    /// The card around the rows.
    fn menu_card(self) -> Self {
        self.flex().flex_col().p(px(PAD)).gap(px(GAP)).rounded(px(radius::LG))
    }
    /// One row. Its corners share their center with the card's.
    fn menu_row(self) -> Self {
        self.flex()
            .flex_none()
            .items_center()
            .gap(px(ROW_GAP))
            .min_h(px(row(ROW)))
            .px(px(ROW_PAD))
            .py(px(6.0))
            .rounded(px(radius::LG - PAD))
            .text_size(px(13.0))
            .line_height(px(20.0))
    }
    /// A roomier [`Self::menu_row`], for the short menu of the account.
    fn menu_row_large(self) -> Self {
        self.menu_row().min_h(px(row(38.0))).text_size(px(14.0)).line_height(px(22.0))
    }
    /// The name of a group of rows.
    fn menu_label(self) -> Self {
        self.flex_none()
            .px(px(ROW_PAD))
            .pt(px(8.0))
            .pb(px(4.0))
            .text_size(px(11.0))
            .line_height(px(16.0))
    }
    /// The line between two groups. Give it a height and a color.
    fn menu_separator(self) -> Self {
        self.flex_none().my(px(4.0)).mx(px(ROW_PAD))
    }
}

impl<T: Styled> MenuStyle for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_is_as_tall_as_its_rows() {
        assert_eq!(height(1), 44.0);
        assert_eq!(height(3), 3.0 * 32.0 + 2.0 * 2.0 + 12.0);
        crate::touch::set(true);
        assert_eq!(height(1), 52.0);
        crate::touch::set(false);
    }
}
