use std::{cell::{Cell, RefCell}, collections::HashMap, time::Duration};

use crate::{
    AlignSelf, AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, Instant, IntoElement, LayoutId, ParentElement, Pixels, Style, Styled, Window, div,
    px, size,
};

type Build = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

/// A part of a long document that is built only near the visible area, as wide
/// as the column it is in. Away from it, the part takes the height it had when it was last drawn.
pub struct LazyBlock {
    id: ElementId,
    content: u64,
    top: Pixels,
    build: Option<Build>,
    child: Option<AnyElement>,
    estimate: Option<Pixels>,
    /// It takes the estimated height in this frame.
    guessed: bool,
    margin: Option<Pixels>,
}

/// What `build` draws, `top` below the part before it. `id` is unique among its
/// siblings. `content` changes with everything the height depends on other than
/// the width, which the parent sets. `build` applies no outer margin.
pub fn lazy_block(
    id: impl Into<ElementId>,
    content: u64,
    top: Pixels,
    build: impl FnOnce(&mut Window, &mut App) -> AnyElement + 'static,
) -> LazyBlock {
    LazyBlock {
        id: id.into(),
        content,
        top,
        build: Some(Box::new(build)),
        child: None,
        estimate: None,
        guessed: false,
        margin: None,
    }
}

/// Least time between two parts that are built only to learn their height.
const MEASURE_EVERY: Duration = Duration::from_millis(6);
/// Heights of one generation that are remembered.
const REMEMBERED: usize = 4096;

#[derive(Default)]
struct Heights {
    new: HashMap<u64, Drawn>,
    old: HashMap<u64, Drawn>,
}

thread_local! {
    /// Parts by their content, for those that come back under another id.
    static HEIGHTS: RefCell<Heights> = RefCell::default();
    static MEASURED: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn recall(content: u64) -> Option<Drawn> {
    HEIGHTS.with_borrow(|heights| {
        let drawn = heights.new.get(&content).or_else(|| heights.old.get(&content))?;
        Some(Drawn { near: false, ..*drawn })
    })
}

fn remember(drawn: Drawn) {
    HEIGHTS.with_borrow_mut(|heights| {
        if heights.new.len() >= REMEMBERED {
            heights.old = std::mem::take(&mut heights.new);
        }
        heights.new.insert(drawn.content, drawn);
    });
}

/// Whether this frame may build one more part to learn its height.
fn may_measure() -> bool {
    MEASURED.get().is_none_or(|at| at.elapsed() >= MEASURE_EVERY)
}

/// The part as it was last drawn.
#[doc(hidden)]
#[derive(Clone, Copy, Default)]
pub struct Drawn {
    content: u64,
    width: Pixels,
    height: Pixels,
    /// Selectable texts inside.
    texts: usize,
    near: bool,
}

impl LazyBlock {
    /// Take `height` until the part was drawn. Parts away from the visible area
    /// are then drawn one a frame instead of all in the first.
    pub fn estimate(mut self, height: Pixels) -> Self {
        self.estimate = Some(height);
        self
    }

    /// Build the part up to `margin` outside the visible area, instead of as far as
    /// that area is high. For short parts that cost little to build while scrolling.
    pub fn within(mut self, margin: Pixels) -> Self {
        self.margin = Some(margin);
        self
    }

    fn drawn(id: &GlobalElementId, window: &mut Window) -> Option<Drawn> {
        window.with_element_state(id, |drawn: Option<Option<Drawn>>, _| {
            let drawn = drawn.flatten();
            (drawn, drawn)
        })
    }

    fn keep(id: &GlobalElementId, drawn: Drawn, window: &mut Window) {
        window.with_element_state(id, |_: Option<Option<Drawn>>, _| ((), Some(drawn)));
    }

    fn built(&mut self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.build.take().map(|build| build(window, cx))
    }
}

impl Element for LazyBlock {
    type RequestLayoutState = ();
    type PrepaintState = Drawn;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let away = id
            .and_then(|id| Self::drawn(id, window))
            .filter(|drawn| drawn.content == self.content)
            .or_else(|| recall(self.content));
        let height = match (away, self.estimate) {
            (Some(drawn), _) => (!drawn.near).then_some(drawn.height),
            (None, estimate) => {
                self.guessed = estimate.is_some();
                estimate
            }
        };
        // A width of 100% is that of the content while the parent's is open, and
        // a part that is not built has none.
        let mut style = Style {
            flex_shrink: 0.0,
            align_self: Some(AlignSelf::Stretch),
            ..Style::default()
        };
        style.margin.top = self.top.into();
        if let Some(height) = height {
            style.size.height = height.into();
            return (window.request_layout(style, [], cx), ());
        }
        self.child = self.built(window, cx);
        let child = self.child.as_mut().map(|child| child.request_layout(window, cx));
        (window.request_layout(style, child, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Drawn {
        let seen = window.content_mask().bounds;
        let margin = self.margin.unwrap_or(seen.size.height);
        let near = bounds.top() <= seen.bottom() + margin && bounds.bottom() >= seen.top() - margin;
        let mut drawn = id
            .and_then(|id| Self::drawn(id, window))
            .filter(|drawn| drawn.content == self.content)
            .or_else(|| recall(self.content))
            .unwrap_or_default();
        drawn.near = near;
        if let Some(child) = &mut self.child {
            child.prepaint(window, cx);
            drawn.height = bounds.size.height;
        } else {
            let resized = if self.guessed {
                may_measure()
            } else {
                (drawn.width - bounds.size.width).abs() > px(0.5)
            };
            let selected =
                window.text_scope.as_ref().is_some_and(|scope| scope.lacks_text());
            if (near || resized || selected)
                && let Some(child) = self.built(window, cx)
            {
                // The column the child fills, which a root of its own need not.
                let mut child = div().w(bounds.size.width).child(child).into_any_element();
                let height = child
                    .layout_as_root(
                        size(
                            AvailableSpace::Definite(bounds.size.width),
                            AvailableSpace::MinContent,
                        ),
                        window,
                        cx,
                    )
                    .height;
                child.prepaint_at(bounds.origin, window, cx);
                self.child = Some(child);
                if self.guessed {
                    MEASURED.set(Some(Instant::now()));
                }
                if (bounds.size.height - height).abs() > px(0.5) {
                    window.request_animation_frame();
                }
                drawn.height = height;
            }
        }
        drawn.width = bounds.size.width;
        drawn.content = self.content;
        drawn
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        drawn: &mut Drawn,
        window: &mut Window,
        cx: &mut App,
    ) {
        let scope = window.text_scope.clone();
        match &mut self.child {
            Some(child) => {
                let before = scope.as_ref().map_or(0, |scope| scope.texts());
                child.paint(window, cx);
                drawn.texts = scope.as_ref().map_or(0, |scope| scope.texts()) - before;
            }
            None if self.guessed => {
                window.request_animation_frame();
                return;
            }
            None => {
                if scope.as_ref().is_some_and(|scope| scope.pass(drawn.texts)) {
                    window.request_animation_frame();
                }
            }
        }
        remember(*drawn);
        if let Some(id) = id {
            Self::keep(id, *drawn, window);
        }
    }
}

impl IntoElement for LazyBlock {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}
