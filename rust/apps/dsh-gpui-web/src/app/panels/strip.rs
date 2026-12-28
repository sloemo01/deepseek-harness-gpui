//! A pane's row of tab chips: it scrolls to the active chip and fades where
//! chips are out of view.

use std::{cell::Cell, rc::Rc};

use dsh_ui_prelude::{ActiveTheme, edge_fade};
use gpui::{App, Hsla, ScrollHandle, Window, div, prelude::*, px};

/// Share of the remaining distance that one frame of a glide covers.
const GLIDE: f32 = 0.25;

/// Scroll position of one pane's chips.
#[derive(Clone, Default)]
pub(super) struct Strip {
    handle: ScrollHandle,
    /// Active chip and number of chips the position was last chosen for.
    placed: Rc<Cell<Option<(usize, usize)>>>,
    /// Offset a glide is heading to.
    target: Rc<Cell<Option<f32>>>,
}

impl Strip {
    /// `tabs` with the chip at `active` of `count` kept in view. Every chip but
    /// the first follows a separator.
    pub(super) fn render(
        &self,
        tabs: gpui::Stateful<gpui::Div>,
        active: usize,
        count: usize,
        cx: &App,
    ) -> gpui::Div {
        let ground: Hsla = cx.theme().palette.alias_bg_base.into();
        let strip = self.clone();
        div()
            .relative()
            .flex()
            .min_w_0()
            .when(dsh_ui_prelude::touch::is(), |strip| strip.h_full())
            .child(tabs.track_scroll(&self.handle))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        strip.follow(active, count, window);
                        edge_fade::paint(bounds, &strip.handle, ground, window);
                    },
                )
                .absolute()
                .inset_0(),
            )
    }

    fn follow(&self, active: usize, count: usize, window: &mut Window) {
        let first = self.placed.get().is_none();
        if self.placed.replace(Some((active, count))) != Some((active, count)) {
            self.target.set(self.offset_showing(active * 2));
        }
        let Some(target) = self.target.get() else {
            return;
        };
        let offset = self.handle.offset();
        let left = target - f32::from(offset.x);
        let x = if first || super::super::motion::reduced() || left.abs() < 0.5 {
            self.target.set(None);
            target
        } else {
            f32::from(offset.x) + left * GLIDE
        };
        self.handle.set_offset(gpui::point(px(x), offset.y));
        window.request_frame_here();
    }

    /// The offset that brings a child into view. `None` when it already is.
    fn offset_showing(&self, child: usize) -> Option<f32> {
        let seat = self.handle.bounds();
        let chip = self.handle.bounds_for_item(child)?;
        let offset = self.handle.offset().x;
        let fade = px(edge_fade::WIDTH);
        let x = if chip.left() + offset < seat.left() {
            seat.left() - chip.left() + fade
        } else if chip.right() + offset > seat.right() {
            seat.right() - chip.right() - fade
        } else {
            return None;
        };
        Some(f32::from(x.clamp(-self.handle.max_offset().width, px(0.0))))
    }
}
