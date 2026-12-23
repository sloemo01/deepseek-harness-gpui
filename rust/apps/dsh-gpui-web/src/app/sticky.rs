//! `position: sticky; top: 0` for the header of an open row.

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, ParentElement, Pixels, Styled, Window, div, point, px,
};

/// Keep `header` at the top edge of the enclosing scroller while any part of
/// `body` is below it. The header must paint its own background.
pub(super) fn sticky(header: impl IntoElement, body: impl IntoElement) -> Sticky {
    Sticky {
        header: header.into_any_element(),
        body: body.into_any_element(),
    }
}

pub(super) struct Sticky {
    header: AnyElement,
    body: AnyElement,
}

/// How far the header moves down inside a row of `height`.
fn shift(row_top: Pixels, height: Pixels, header: Pixels, edge: Pixels) -> Pixels {
    (edge - row_top).clamp(px(0.0), (height - header).max(px(0.0)))
}

impl Element for Sticky {
    type RequestLayoutState = LayoutId;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutId) {
        let header = self.header.request_layout(window, cx);
        let body = self.body.request_layout(window, cx);
        let mut style = div().flex().flex_col().w_full().min_w_0();
        let mut resolved = gpui::Style::default();
        gpui::Refineable::refine(&mut resolved, style.style());
        (window.request_layout(resolved, [header, body], cx), header)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        header: &mut LayoutId,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.body.prepaint(window, cx);
        let height = window.layout_bounds(*header).size.height;
        let edge = window.content_mask().bounds.top();
        let down = shift(bounds.top(), bounds.size.height, height, edge);
        window.with_element_offset(point(px(0.0), down), |window| {
            self.header.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.body.paint(window, cx);
        self.header.paint(window, cx);
    }
}

impl IntoElement for Sticky {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_stays_inside_its_row() {
        let at = |row_top: f32| shift(px(row_top), px(300.0), px(24.0), px(50.0));
        assert_eq!(at(80.0), px(0.0));
        assert_eq!(at(20.0), px(30.0));
        assert_eq!(at(-240.0), px(276.0));
    }
}
