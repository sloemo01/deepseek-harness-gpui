//! The last row of a menu whose choices could not be read: what happened on the
//! left, Retry on the right.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Div, ElementId, Stateful, Transformation, div, prelude::*, px,
    radians, svg,
};

use crate::icons::{IconWeight, icon_asset_path};
use crate::menu_style::MenuStyle;
use crate::theme::ActiveTheme;

/// A press shows the spinner at least this long, however fast the answer is.
pub const RETRY_SPIN: Duration = Duration::from_millis(800);

/// The row, without its press: while `busy` a spinner stands for `retry`.
pub fn retry_row(
    id: impl Into<ElementId>,
    message: &'static str,
    retry: &'static str,
    busy: bool,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let action = if busy {
        svg()
            .path(icon_asset_path("loading-outline", IconWeight::Regular))
            .size(px(14.0))
            .text_color(p.alias_label_tertiary)
            .with_animation(
                "retry-spin",
                Animation::new(Duration::from_millis(1500)).repeat(),
                |image, turn| {
                    image.with_transformation(Transformation::rotate(radians(
                        turn * std::f32::consts::TAU,
                    )))
                },
            )
            .into_any_element()
    } else {
        div()
            .text_color(p.alias_brand_primary)
            .child(retry)
            .into_any_element()
    };
    div()
        .id(id)
        .menu_row()
        .w_full()
        .justify_between()
        .when(!busy, |row| {
            row.cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .focus(move |style| style.bg(p.alias_interactive_bg_hover))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(p.alias_label_tertiary)
                .child(message),
        )
        .child(div().flex().flex_none().justify_end().child(action))
}
