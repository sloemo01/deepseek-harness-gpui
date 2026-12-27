//! A part of known width that is laid out on its own.
//!
//! A flexible box measures its children several times before it places them,
//! and every box around it does so again. A part whose width is known anyway
//! needs one layout, whatever is around it.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, ParentElement as _, Pixels, Style, Styled as _, Window, div, size,
};

pub(super) struct Apart {
    width: Pixels,
    part: AnyElement,
}

/// `part` at `width`, as high as it needs to be.
pub(super) fn apart(width: Pixels, part: impl IntoElement) -> Apart {
    // A part laid out alone is as wide as its content; in a box it fills it.
    Apart { width, part: div().w(width).child(part).into_any_element() }
}

impl IntoElement for Apart {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Apart {
    type RequestLayoutState = ();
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
    ) -> (LayoutId, ()) {
        let room = size(AvailableSpace::Definite(self.width), AvailableSpace::MinContent);
        let needed = self.part.layout_as_root(room, window, cx);
        let style = Style {
            size: size(self.width.into(), needed.height.into()),
            flex_shrink: 0.0,
            ..Default::default()
        };
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.part.prepaint_at(bounds.origin, window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.part.paint(window, cx);
    }
}
