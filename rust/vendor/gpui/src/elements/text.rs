use crate::{
    ActiveTooltip, AnyView, App, Bounds, DispatchPhase, Element, ElementId, GlobalElementId,
    HighlightStyle, Hitbox, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Size, TextOverflow,
    TextRun, TextStyle, TooltipId, WhiteSpace, Window, WrappedLine, WrappedLineLayout, point, px,
    register_tooltip_mouse_handlers, set_tooltip_on_window, size,
};
use anyhow::Context as _;
use smallvec::SmallVec;
use std::{
    cell::{Cell, RefCell},
    mem,
    ops::Range,
    rc::Rc,
    sync::Arc,
};
use util::ResultExt;

impl Element for &'static str {
    type RequestLayoutState = TextLayout;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut state = TextLayout::default();
        let layout_id = state.layout(SharedString::from(*self), None, window, cx);
        (layout_id, state)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        text_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        text_layout.prepaint(bounds, self, window)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        text_layout: &mut TextLayout,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        text_layout.paint(self, window, cx)
    }
}

impl IntoElement for &'static str {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl IntoElement for String {
    type Element = SharedString;

    fn into_element(self) -> Self::Element {
        self.into()
    }
}

impl Element for SharedString {
    type RequestLayoutState = TextLayout;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut state = TextLayout::default();
        let layout_id = state.layout(self.clone(), None, window, cx);
        (layout_id, state)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        text_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        text_layout.prepaint(bounds, self.as_ref(), window)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        text_layout: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        text_layout.paint(self.as_ref(), window, cx)
    }
}

impl IntoElement for SharedString {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

/// Renders text with runs of different styles.
///
/// Callers are responsible for setting the correct style for each run.
/// For text with a uniform style, you can usually avoid calling this constructor
/// and just pass text directly.
pub struct StyledText {
    text: SharedString,
    runs: Option<Vec<TextRun>>,
    delayed_highlights: Option<Vec<(Range<usize>, HighlightStyle)>>,
    layout: TextLayout,
    glyph_highlight: Option<(crate::Hsla, f32)>,
    label: usize,
    stands: Option<Rc<[(Range<usize>, SharedString)]>>,
}

impl StyledText {
    /// Leave the first `bytes` of the text, a label, out of selections and copies.
    pub fn unselectable_prefix(mut self, bytes: usize) -> Self {
        self.label = bytes;
        self
    }

    /// Let selections and copies take, for each of these byte ranges they
    /// touch, the string beside it. The ranges are in order and apart.
    pub fn stands_for(mut self, stands: Vec<(Range<usize>, SharedString)>) -> Self {
        self.stands = (!stands.is_empty()).then(|| stands.into());
        self
    }

    /// Construct a new styled text element from the given string.
    pub fn new(text: impl Into<SharedString>) -> Self {
        StyledText {
            text: text.into(),
            runs: None,
            delayed_highlights: None,
            layout: TextLayout::default(),
            glyph_highlight: None,
            label: 0,
            stands: None,
        }
    }

    /// Get the layout for this element. This can be used to map indices to pixels and vice versa.
    pub fn layout(&self) -> &TextLayout {
        &self.layout
    }

    /// Overlay a diagonal sweep on the shaped glyphs, with an offset in text widths.
    pub fn with_glyph_highlight(mut self, tint: crate::Hsla, offset: f32) -> Self {
        self.glyph_highlight = Some((tint, offset));
        self
    }

    /// Set the styling attributes for the given text, as well as
    /// as any ranges of text that have had their style customized.
    pub fn with_default_highlights(
        mut self,
        default_style: &TextStyle,
        highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    ) -> Self {
        debug_assert!(
            self.delayed_highlights.is_none(),
            "Can't use `with_default_highlights` and `with_highlights`"
        );
        let runs = Self::compute_runs(&self.text, default_style, highlights);
        self.with_runs(runs)
    }

    /// Set the styling attributes for the given text, as well as
    /// as any ranges of text that have had their style customized.
    pub fn with_highlights(
        mut self,
        highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    ) -> Self {
        debug_assert!(
            self.runs.is_none(),
            "Can't use `with_highlights` and `with_default_highlights`"
        );
        self.delayed_highlights = Some(
            highlights
                .into_iter()
                .inspect(|(run, _)| {
                    debug_assert!(self.text.is_char_boundary(run.start));
                    debug_assert!(self.text.is_char_boundary(run.end));
                })
                .collect::<Vec<_>>(),
        );
        self
    }

    fn compute_runs(
        text: &str,
        default_style: &TextStyle,
        highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    ) -> Vec<TextRun> {
        let mut runs = Vec::new();
        let mut ix = 0;
        for (range, highlight) in highlights {
            if ix < range.start {
                debug_assert!(text.is_char_boundary(range.start));
                runs.push(default_style.clone().to_run(range.start - ix));
            }
            debug_assert!(text.is_char_boundary(range.end));
            runs.push(
                default_style
                    .clone()
                    .highlight(highlight)
                    .to_run(range.len()),
            );
            ix = range.end;
        }
        if ix < text.len() {
            runs.push(default_style.to_run(text.len() - ix));
        }
        runs
    }

    /// Set the text runs for this piece of text.
    pub fn with_runs(mut self, runs: Vec<TextRun>) -> Self {
        let mut text = &**self.text;
        for run in &runs {
            text = text.get(run.len..).expect("invalid text run");
        }
        assert!(text.is_empty(), "invalid text run");
        self.runs = Some(runs);
        self
    }
}

impl Element for StyledText {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let runs = self.runs.take().or_else(|| {
            self.delayed_highlights.take().map(|delayed_highlights| {
                Self::compute_runs(&self.text, &window.text_style(), delayed_highlights)
            })
        });

        let layout_id = self.layout.layout(self.text.clone(), runs, window, cx);
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        self.layout.prepaint(bounds, &self.text, window)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((tint, offset)) = self.glyph_highlight {
            // Highlighted status text changes constantly and is not selectable.
            let scope = window.text_scope.take();
            window.with_glyph_highlight(_bounds, tint, offset, |window| {
                self.layout.paint(&self.text, window, cx)
            });
            window.text_scope = scope;
            return;
        }
        if self.label == 0 && self.stands.is_none() {
            return self.layout.paint(&self.text, window, cx);
        }
        let scope = window.text_scope.clone();
        if let Some(scope) = &mut window.text_scope {
            scope.label = self.label;
            scope.stands = self.stands.clone();
        }
        self.layout.paint(&self.text, window, cx);
        window.text_scope = scope;
    }
}

impl IntoElement for StyledText {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

/// The Layout for TextElement. This can be used to map indices to pixels and vice versa.
#[derive(Default, Clone)]
pub struct TextLayout(Rc<RefCell<Option<TextLayoutInner>>>);

struct TextLayoutInner {
    len: usize,
    lines: SmallVec<[WrappedLine; 1]>,
    line_height: Pixels,
    wrap_width: Option<Pixels>,
    truncate_width: Option<Pixels>,
    size: Option<Size<Pixels>>,
    bounds: Option<Bounds<Pixels>>,
    align: crate::TextAlign,
    /// Present while the text can be selected.
    hitbox: Option<Hitbox>,
    /// Shaped truncations by measured width. Layout probes the same text at
    /// several widths and the last probe is not always the final one, so
    /// prepaint selects the variant that matches the final bounds.
    variants: Vec<TruncationVariant>,
    /// The same for text that wraps: what each probe shaped.
    wraps: Vec<TruncationVariant>,
    /// All of a text that stays on one line, from a probe without a limit.
    whole: Option<TruncationVariant>,
}

#[derive(Clone)]
struct TruncationVariant {
    width: Pixels,
    len: usize,
    lines: SmallVec<[WrappedLine; 1]>,
    size: Size<Pixels>,
}

impl TextLayout {
    fn layout(
        &self,
        text: SharedString,
        runs: Option<Vec<TextRun>>,
        window: &mut Window,
        _: &mut App,
    ) -> LayoutId {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let line_height = text_style
            .line_height
            .to_pixels(font_size.into(), window.rem_size());

        let runs = if let Some(runs) = runs {
            runs
        } else {
            vec![text_style.to_run(text.len())]
        };

        window.request_measured_layout(Default::default(), {
            let element_state = self.clone();

            move |known_dimensions, available_space, window, cx| {
                let wrap_width = if text_style.white_space == WhiteSpace::Normal {
                    known_dimensions.width.or(match available_space.width {
                        crate::AvailableSpace::Definite(x) => Some(x),
                        _ => None,
                    })
                } else {
                    None
                };

                let (truncate_width, truncation_suffix) =
                    if let Some(text_overflow) = text_style.text_overflow.clone() {
                        let width = known_dimensions.width.or(match available_space.width {
                            crate::AvailableSpace::Definite(x) if x.0 <= 1.0 => None,
                            crate::AvailableSpace::Definite(x) => Some(x),
                            _ => None,
                        });

                        match text_overflow {
                            TextOverflow::Truncate(s) => (width, s),
                        }
                    } else {
                        (None, "".into())
                    };

                if let Some(text_layout) = element_state.0.borrow().as_ref()
                    && text_layout.size.is_some()
                    // An unlimited width is a width of its own: what a narrow
                    // probe shaped or cut does not answer it.
                    && wrap_width == text_layout.wrap_width
                    && truncate_width == text_layout.truncate_width
                {
                    return text_layout.size.unwrap();
                }

                let mut line_wrapper = cx.text_system().line_wrapper(text_style.font(), font_size);
                // `truncate_line` rewrites the runs it is given; each probe starts
                // from the unmodified runs so a narrow probe cannot shorten them.
                let mut probe_runs = runs.clone();
                let clamp = text_style.line_clamp.filter(|lines| *lines > 1 && wrap_width.is_some());
                let text = if let (Some(truncate_width), Some(max_lines)) = (truncate_width, clamp) {
                    // Words that move to the next line leave room at the end of
                    // one, so the cut text can need more lines than its width
                    // suggests: shorten it until it fits with its suffix.
                    let fits = |text: &SharedString, runs: &[TextRun]| {
                        window
                            .text_system()
                            .shape_text(text.clone(), font_size, runs, wrap_width, Some(max_lines + 1))
                            .is_ok_and(|lines| {
                                lines.iter().map(|line| line.wrap_boundaries().len() + 1).sum::<usize>() <= max_lines
                            })
                    };
                    let mut shown = text.clone();
                    let mut room = truncate_width * max_lines;
                    while !fits(&shown, &probe_runs) && room > truncate_width * 0.5 {
                        probe_runs = runs.clone();
                        shown = line_wrapper.truncate_line(text.clone(), room, &truncation_suffix, &mut probe_runs);
                        room -= truncate_width * 0.04;
                    }
                    shown
                } else if let Some(truncate_width) = truncate_width {
                    line_wrapper.truncate_line(
                        text.clone(),
                        truncate_width,
                        &truncation_suffix,
                        &mut probe_runs,
                    )
                } else {
                    text.clone()
                };
                let len = text.len();

                let Some(lines) = window
                    .text_system()
                    .shape_text(
                        text,
                        font_size,
                        &probe_runs,
                        wrap_width,            // Wrap if we know the width.
                        text_style.line_clamp, // Limit the number of lines if line_clamp is set.
                    )
                    .log_err()
                else {
                    element_state.0.borrow_mut().replace(TextLayoutInner {
                        lines: Default::default(),
                        len: 0,
                        line_height,
                        wrap_width,
                        truncate_width,
                        size: Some(Size::default()),
                        bounds: None,
                        align: text_style.text_align,
                        hitbox: None,
                        variants: Vec::new(),
                        wraps: Vec::new(),
                        whole: None,
                    });
                    return Size::default();
                };

                let mut size: Size<Pixels> = Size::default();
                for line in &lines {
                    let line_size = line.size(line_height);
                    size.height += line_size.height;
                    size.width = size.width.max(line_size.width).ceil();
                }

                let mut variants = element_state
                    .0
                    .borrow_mut()
                    .as_mut()
                    .map(|state| std::mem::take(&mut state.variants))
                    .unwrap_or_default();
                if let Some(width) = truncate_width {
                    variants.retain(|variant| variant.width != width);
                    variants.push(TruncationVariant {
                        width,
                        len,
                        lines: lines.clone(),
                        size,
                    });
                    if variants.len() > 6 {
                        variants.remove(0);
                    }
                }
                let mut wraps = element_state
                    .0
                    .borrow_mut()
                    .as_mut()
                    .map(|state| std::mem::take(&mut state.wraps))
                    .unwrap_or_default();
                if truncate_width.is_none() && text_style.white_space == WhiteSpace::Normal {
                    let width = wrap_width.unwrap_or(Pixels::MAX);
                    wraps.retain(|variant| variant.width != width);
                    wraps.push(TruncationVariant {
                        width,
                        len,
                        lines: lines.clone(),
                        size,
                    });
                    if wraps.len() > 4 {
                        wraps.remove(0);
                    }
                }
                let mut whole = element_state
                    .0
                    .borrow_mut()
                    .as_mut()
                    .and_then(|state| state.whole.take());
                if truncate_width.is_none() && text_style.white_space == WhiteSpace::Nowrap {
                    whole = Some(TruncationVariant {
                        width: Pixels::MAX,
                        len,
                        lines: lines.clone(),
                        size,
                    });
                }
                element_state.0.borrow_mut().replace(TextLayoutInner {
                    lines,
                    len,
                    line_height,
                    wrap_width,
                    truncate_width,
                    size: Some(size),
                    bounds: None,
                    align: text_style.text_align,
                    hitbox: None,
                    variants,
                    wraps,
                    whole,
                });

                size
            }
        })
    }

    fn prepaint(&self, bounds: Bounds<Pixels>, text: &str, window: &mut Window) {
        let mut element_state = self.0.borrow_mut();
        let element_state = element_state
            .as_mut()
            .with_context(|| format!("measurement has not been performed on {text}"))
            .unwrap();
        element_state.bounds = Some(bounds);
        // Taffy sizes a measured leaf from its last probe, which can be the
        // zero-width min-content probe or, in a parent with a limited width, the
        // width around that parent. So the probe as wide as the parent's
        // overflow clip wins, then the one as wide as the leaf, then all of the
        // text where it fits; failing these, the widest one inside the clip, or
        // the widest of all.
        let room = window.content_mask().bounds.right() - bounds.left();
        let near = |width: Pixels| {
            let mut variants = element_state.variants.iter();
            variants.find(|variant| (variant.width - width).abs() < crate::px(0.5))
        };
        let widest = |limit: Pixels| {
            let fitting = element_state.variants.iter().filter(move |variant| variant.width <= limit);
            fitting.max_by(|a, b| f32::from(a.width).total_cmp(&f32::from(b.width)))
        };
        let exact = near(room).or_else(|| near(bounds.size.width)).cloned();
        let limit = room.min(bounds.size.width) + crate::px(0.5);
        let whole = element_state.whole.clone().filter(|whole| {
            exact.is_none() && !element_state.variants.is_empty() && whole.size.width <= limit
        });
        let chosen = exact
            .or_else(|| widest(room).cloned())
            .or_else(|| widest(Pixels::MAX).cloned());
        if let Some(whole) = whole {
            element_state.truncate_width = None;
            element_state.len = whole.len;
            element_state.lines = whole.lines;
            element_state.size = Some(whole.size);
        } else if let Some(variant) = chosen
            && element_state.truncate_width != Some(variant.width)
        {
            element_state.truncate_width = Some(variant.width);
            element_state.len = variant.len;
            element_state.lines = variant.lines;
            element_state.size = Some(variant.size);
        }
        // Wrapped text whose last probe was not the one its box came from.
        let fits = |size: Size<Pixels>| {
            (size.height - bounds.size.height).abs() < crate::px(0.5)
                && size.width <= bounds.size.width + crate::px(1.0)
        };
        if element_state.variants.is_empty()
            && element_state.size.is_some_and(|size| !fits(size))
            && let Some(wrap) = element_state.wraps.iter().find(|wrap| fits(wrap.size)).cloned()
        {
            element_state.wrap_width = (wrap.width != Pixels::MAX).then_some(wrap.width);
            element_state.len = wrap.len;
            element_state.lines = wrap.lines;
            element_state.size = Some(wrap.size);
        }
        // Paint bounds follow the chosen variant, not the probe-sized leaf box.
        if let Some(size) = element_state.size {
            let mut painted = bounds;
            painted.size.width = painted.size.width.max(size.width);
            element_state.bounds = Some(painted);
        }
        element_state.hitbox = (window.text_scope.is_some() && !text.is_empty())
            .then(|| window.insert_hitbox(bounds, HitboxBehavior::Normal));
    }

    /// Paint the selection behind the text and make the text selectable.
    fn paint_selection(&self, text: &str, window: &mut Window) {
        let Some(hitbox) = self.0.borrow().as_ref().and_then(|state| state.hitbox.clone()) else {
            return;
        };
        let Some(scope) = window.text_scope.clone() else {
            return;
        };
        window.set_selectable_text_cursor(&hitbox);
        let mask = window.content_mask().bounds;
        if let Some((range, color)) = scope.add(self, text, mask) {
            window.selection_paints = window.selection_paints.wrapping_add(1);
            for bounds in self.range_bounds(range) {
                window.paint_quad(crate::fill(bounds, color));
            }
        }
    }

    fn paint(&self, text: &str, window: &mut Window, cx: &mut App) {
        self.paint_selection(text, window);
        let element_state = self.0.borrow();
        let element_state = element_state
            .as_ref()
            .with_context(|| format!("measurement has not been performed on {text}"))
            .unwrap();
        let bounds = element_state
            .bounds
            .with_context(|| format!("prepaint has not been performed on {text}"))
            .unwrap();

        let line_height = element_state.line_height;
        let mut line_origin = bounds.origin;
        let text_style = window.text_style();
        if text_style.white_space == WhiteSpace::Nowrap {
            window.text_space = Some(match element_state.truncate_width {
                Some(width) => crate::AvailableSpace::Definite(width),
                None => crate::AvailableSpace::MaxContent,
            });
        }
        for line in &element_state.lines {
            line.paint_background(
                line_origin,
                line_height,
                text_style.text_align,
                Some(bounds),
                window,
                cx,
            )
            .log_err();
            line.paint(
                line_origin,
                line_height,
                text_style.text_align,
                Some(bounds),
                window,
                cx,
            )
            .log_err();
            line_origin.y += line.size(line_height).height;
        }
    }

    /// Get the byte index into the input of the pixel position.
    pub fn index_for_position(&self, mut position: Point<Pixels>) -> Result<usize, usize> {
        let element_state = self.0.borrow();
        let element_state = element_state
            .as_ref()
            .expect("measurement has not been performed");
        let bounds = element_state
            .bounds
            .expect("prepaint has not been performed");

        if position.y < bounds.top() {
            return Err(0);
        }

        let line_height = element_state.line_height;
        let mut line_origin = bounds.origin;
        let mut line_start_ix = 0;
        for line in &element_state.lines {
            let line_bottom = line_origin.y + line.size(line_height).height;
            if position.y > line_bottom {
                line_origin.y = line_bottom;
                line_start_ix += line.len() + 1;
            } else {
                let position_within_line = position - line_origin;
                match line.index_for_position(position_within_line, line_height) {
                    Ok(index_within_line) => return Ok(line_start_ix + index_within_line),
                    Err(index_within_line) => return Err(line_start_ix + index_within_line),
                }
            }
        }

        Err(line_start_ix.saturating_sub(1))
    }

    /// The character boundary closest to `position`.
    pub fn closest_index_for_position(&self, position: Point<Pixels>) -> usize {
        let element_state = self.0.borrow();
        let element_state = element_state
            .as_ref()
            .expect("measurement has not been performed");
        let mut origin = element_state
            .bounds
            .expect("prepaint has not been performed")
            .origin;
        if position.y < origin.y {
            return 0;
        }
        let line_height = element_state.line_height;
        let mut start = 0;
        for line in &element_state.lines {
            let bottom = origin.y + line.size(line_height).height;
            if position.y < bottom {
                let (Ok(index) | Err(index)) =
                    line.closest_index_for_position(position - origin, line_height);
                return start + index;
            }
            origin.y = bottom;
            start += line.len() + 1;
        }
        start.saturating_sub(1)
    }

    /// Get the pixel position for the given byte index.
    pub fn position_for_index(&self, index: usize) -> Option<Point<Pixels>> {
        let element_state = self.0.borrow();
        let element_state = element_state
            .as_ref()
            .expect("measurement has not been performed");
        let bounds = element_state
            .bounds
            .expect("prepaint has not been performed");
        let line_height = element_state.line_height;

        let mut line_origin = bounds.origin;
        let mut line_start_ix = 0;

        for line in &element_state.lines {
            let line_end_ix = line_start_ix + line.len();
            if index < line_start_ix {
                break;
            } else if index > line_end_ix {
                line_origin.y += line.size(line_height).height;
                line_start_ix = line_end_ix + 1;
                continue;
            } else {
                let ix_within_line = index - line_start_ix;
                return Some(line_origin + line.position_for_index(ix_within_line, line_height)?);
            }
        }

        None
    }

    /// The boxes a byte range covers, one per visual line. Spaces hanging at
    /// the end of a wrapped line are left out.
    pub fn range_bounds(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        let element_state = self.0.borrow();
        let element_state = element_state
            .as_ref()
            .expect("measurement has not been performed");
        let bounds = element_state
            .bounds
            .expect("prepaint has not been performed");
        let mut origin = bounds.origin;
        let line_height = element_state.line_height;
        let mut line_start = 0;
        let mut out = Vec::new();
        for line in &element_state.lines {
            let layout = &line.unwrapped_layout;
            let mut row_start = 0;
            let ends = line.wrap_boundaries().iter().map(|boundary| {
                layout.runs[boundary.run_ix].glyphs[boundary.glyph_ix].index
            });
            for row_end in ends.chain([line.len()]) {
                let start = range.start.saturating_sub(line_start).max(row_start);
                let end = range.end.saturating_sub(line_start).min(row_end);
                if start < end {
                    let end = start + line.text[start..end].trim_end_matches(' ').len();
                    let x = layout.x_for_index(start);
                    let width = layout.x_for_index(end) - x;
                    if width > px(0.) {
                        let row_x = layout.x_for_index(row_start);
                        let row_width = if row_end == line.len() {
                            layout.width
                        } else {
                            layout.x_for_index(row_end)
                        } - row_x;
                        let spare = bounds.size.width - row_width;
                        let left = x - row_x
                            + match element_state.align {
                                crate::TextAlign::Left => px(0.),
                                crate::TextAlign::Center => spare / 2.0,
                                crate::TextAlign::Right => spare,
                            };
                        out.push(Bounds {
                            origin: point(origin.x + left, origin.y),
                            size: size(width, line_height),
                        });
                    }
                }
                row_start = row_end;
                origin.y += line_height;
            }
            line_start += line.len() + 1;
        }
        out
    }

    /// Retrieve the layout for the line containing the given byte index.
    pub fn line_layout_for_index(&self, index: usize) -> Option<Arc<WrappedLineLayout>> {
        let element_state = self.0.borrow();
        let element_state = element_state
            .as_ref()
            .expect("measurement has not been performed");
        let bounds = element_state
            .bounds
            .expect("prepaint has not been performed");
        let line_height = element_state.line_height;

        let mut line_origin = bounds.origin;
        let mut line_start_ix = 0;

        for line in &element_state.lines {
            let line_end_ix = line_start_ix + line.len();
            if index < line_start_ix {
                break;
            } else if index > line_end_ix {
                line_origin.y += line.size(line_height).height;
                line_start_ix = line_end_ix + 1;
                continue;
            } else {
                return Some(line.layout.clone());
            }
        }

        None
    }

    /// The bounds of this layout.
    pub fn bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().as_ref().unwrap().bounds.unwrap()
    }

    /// The line height for this layout.
    pub fn line_height(&self) -> Pixels {
        self.0.borrow().as_ref().unwrap().line_height
    }

    /// The UTF-8 length of the underlying text.
    pub fn len(&self) -> usize {
        self.0.borrow().as_ref().unwrap().len
    }

    /// Bytes of the original text in a single laid-out line, excluding the
    /// truncation suffix. Read after prepaint chooses the final width.
    pub fn visible_prefix_len(&self, original: &str, suffix: &str) -> Option<usize> {
        let state = self.0.borrow();
        let [line] = state.as_ref()?.lines.as_slice() else { return None };
        let shown = line.text.as_ref();
        if shown == original {
            Some(shown.len())
        } else {
            shown.strip_suffix(suffix).filter(|prefix| original.starts_with(*prefix)).map(str::len)
        }
    }

    /// The text for this layout.
    pub fn text(&self) -> String {
        self.0
            .borrow()
            .as_ref()
            .unwrap()
            .lines
            .iter()
            .map(|s| s.text.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The text for this layout (with soft-wraps as newlines)
    pub fn wrapped_text(&self) -> String {
        let mut lines = Vec::new();
        for wrapped in self.0.borrow().as_ref().unwrap().lines.iter() {
            let mut seen = 0;
            for boundary in wrapped.layout.wrap_boundaries.iter() {
                let index = wrapped.layout.unwrapped_layout.runs[boundary.run_ix].glyphs
                    [boundary.glyph_ix]
                    .index;

                lines.push(wrapped.text[seen..index].to_string());
                seen = index;
            }
            lines.push(wrapped.text[seen..].to_string());
        }

        lines.join("\n")
    }
}

/// A text element that can be interacted with.
pub struct InteractiveText {
    element_id: ElementId,
    text: StyledText,
    click_listener:
        Option<Box<dyn Fn(&[Range<usize>], InteractiveTextClickEvent, &mut Window, &mut App)>>,
    hover_listener: Option<Box<dyn Fn(Option<usize>, MouseMoveEvent, &mut Window, &mut App)>>,
    tooltip_builder: Option<Rc<dyn Fn(usize, &mut Window, &mut App) -> Option<AnyView>>>,
    tooltip_id: Option<TooltipId>,
    clickable_ranges: Vec<Range<usize>>,
    click_slop: Pixels,
}

struct InteractiveTextClickEvent {
    mouse_down_index: usize,
    mouse_up_index: usize,
    /// The press and release select text rather than click.
    selects: bool,
}

#[doc(hidden)]
#[derive(Default)]
pub struct InteractiveTextState {
    mouse_down_index: Rc<Cell<Option<usize>>>,
    mouse_down_position: Rc<Cell<Point<Pixels>>>,
    hovered_index: Rc<Cell<Option<usize>>>,
    active_tooltip: Rc<RefCell<Option<ActiveTooltip>>>,
}

/// InteractiveTest is a wrapper around StyledText that adds mouse interactions.
impl InteractiveText {
    /// Creates a new InteractiveText from the given text.
    pub fn new(id: impl Into<ElementId>, text: StyledText) -> Self {
        Self {
            element_id: id.into(),
            text,
            click_listener: None,
            hover_listener: None,
            tooltip_builder: None,
            tooltip_id: None,
            clickable_ranges: Vec::new(),
            click_slop: px(4.),
        }
    }

    /// How far the pointer may move between press and release of a click.
    /// A finger moves more than a mouse.
    pub fn click_slop(mut self, slop: Pixels) -> Self {
        self.click_slop = slop;
        self
    }

    /// on_click is called when the user clicks on one of the given ranges, passing the index of
    /// the clicked range. Dragging, a repeated click and a shift-click select text and click nothing.
    pub fn on_click(
        mut self,
        ranges: Vec<Range<usize>>,
        listener: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click_listener = Some(Box::new(move |ranges, event, window, cx| {
            for (range_ix, range) in ranges.iter().enumerate() {
                if range.contains(&event.mouse_down_index) && range.contains(&event.mouse_up_index)
                {
                    if event.selects {
                        // Nor does what lies around the link take it.
                        cx.stop_propagation();
                    } else {
                        listener(range_ix, window, cx);
                    }
                }
            }
        }));
        self.clickable_ranges = ranges;
        self
    }

    /// on_hover is called when the mouse moves over a character within the text, passing the
    /// index of the hovered character, or None if the mouse leaves the text.
    pub fn on_hover(
        mut self,
        listener: impl Fn(Option<usize>, MouseMoveEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.hover_listener = Some(Box::new(listener));
        self
    }

    /// tooltip lets you specify a tooltip for a given character index in the string.
    pub fn tooltip(
        mut self,
        builder: impl Fn(usize, &mut Window, &mut App) -> Option<AnyView> + 'static,
    ) -> Self {
        self.tooltip_builder = Some(Rc::new(builder));
        self
    }
}

impl Element for InteractiveText {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.element_id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.text.request_layout(None, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        window.with_optional_element_state::<InteractiveTextState, _>(
            global_id,
            |interactive_state, window| {
                let mut interactive_state = interactive_state
                    .map(|interactive_state| interactive_state.unwrap_or_default());

                if let Some(interactive_state) = interactive_state.as_mut() {
                    if self.tooltip_builder.is_some() {
                        self.tooltip_id =
                            set_tooltip_on_window(&interactive_state.active_tooltip, window);
                    } else {
                        // If there is no longer a tooltip builder, remove the active tooltip.
                        interactive_state.active_tooltip.take();
                    }
                }

                self.text
                    .prepaint(None, inspector_id, bounds, state, window, cx);
                let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                (hitbox, interactive_state)
            },
        )
    }

    fn paint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let current_view = window.current_view();
        let text_layout = self.text.layout().clone();
        window.with_element_state::<InteractiveTextState, _>(
            global_id.unwrap(),
            |interactive_state, window| {
                let mut interactive_state = interactive_state.unwrap_or_default();
                if let Some(click_listener) = self.click_listener.take() {
                    // Keep range indices stable, without making the ellipsis
                    // or any omitted bytes part of a click target.
                    if let Some(TextOverflow::Truncate(suffix)) = window.text_style().text_overflow
                        && let Some(visible) = text_layout.visible_prefix_len(&self.text.text, &suffix)
                    {
                        for range in &mut self.clickable_ranges {
                            range.end = range.end.min(visible);
                        }
                    }
                    let mouse_position = window.mouse_position();
                    if let Ok(ix) = text_layout.index_for_position(mouse_position)
                        && self
                            .clickable_ranges
                            .iter()
                            .any(|range| range.contains(&ix))
                    {
                        window.set_cursor_style(crate::CursorStyle::PointingHand, hitbox)
                    }

                    let text_layout = text_layout.clone();
                    let mouse_down = interactive_state.mouse_down_index.clone();
                    let pressed_at = interactive_state.mouse_down_position.clone();
                    let click_slop = self.click_slop;
                    // A tap can press and release within one frame, so both are
                    // listened for at all times.
                    window.on_mouse_event({
                        let (hitbox, mouse_down) = (hitbox.clone(), mouse_down.clone());
                        let text_layout = text_layout.clone();
                        let pressed_at = pressed_at.clone();
                        move |event: &MouseDownEvent, phase, window, _| {
                            // The other buttons open menus.
                            if phase == DispatchPhase::Bubble
                                && event.button == MouseButton::Left
                                && hitbox.is_hovered(window)
                                && let Ok(mouse_down_index) =
                                    text_layout.index_for_position(event.position)
                            {
                                mouse_down.set(Some(mouse_down_index));
                                pressed_at.set(event.position);
                                window.refresh();
                            }
                        }
                    });
                    let hitbox = hitbox.clone();
                    let clickable_ranges = mem::take(&mut self.clickable_ranges);
                    window.on_mouse_event(
                        move |event: &MouseUpEvent, phase, window: &mut Window, cx| {
                            if phase == DispatchPhase::Bubble
                                && let Some(mouse_down_index) = mouse_down.take()
                            {
                                if hitbox.is_hovered(window)
                                    && let Ok(mouse_up_index) =
                                        text_layout.index_for_position(event.position)
                                {
                                    let moved = event.position - pressed_at.get();
                                    let selects = event.click_count > 1
                                        || event.modifiers.shift
                                        || f32::from(moved.x).hypot(f32::from(moved.y)) > f32::from(click_slop);
                                    click_listener(
                                        &clickable_ranges,
                                        InteractiveTextClickEvent {
                                            mouse_down_index,
                                            mouse_up_index,
                                            selects,
                                        },
                                        window,
                                        cx,
                                    )
                                }
                                window.refresh();
                            }
                        },
                    );
                }

                window.on_mouse_event({
                    let mut hover_listener = self.hover_listener.take();
                    let hitbox = hitbox.clone();
                    let text_layout = text_layout.clone();
                    let hovered_index = interactive_state.hovered_index.clone();
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && hitbox.is_hovered(window) {
                            let current = hovered_index.get();
                            let updated = text_layout.index_for_position(event.position).ok();
                            if current != updated {
                                hovered_index.set(updated);
                                if let Some(hover_listener) = hover_listener.as_ref() {
                                    hover_listener(updated, event.clone(), window, cx);
                                }
                                cx.notify(current_view);
                            }
                        }
                    }
                });

                if let Some(tooltip_builder) = self.tooltip_builder.clone() {
                    let active_tooltip = interactive_state.active_tooltip.clone();
                    let build_tooltip = Rc::new({
                        let tooltip_is_hoverable = false;
                        let text_layout = text_layout.clone();
                        move |window: &mut Window, cx: &mut App| {
                            text_layout
                                .index_for_position(window.mouse_position())
                                .ok()
                                .and_then(|position| tooltip_builder(position, window, cx))
                                .map(|view| (view, tooltip_is_hoverable))
                        }
                    });

                    // Use bounds instead of testing hitbox since this is called during prepaint.
                    let check_is_hovered_during_prepaint = Rc::new({
                        let source_bounds = hitbox.bounds;
                        let text_layout = text_layout.clone();
                        let pending_mouse_down = interactive_state.mouse_down_index.clone();
                        move |window: &Window| {
                            text_layout
                                .index_for_position(window.mouse_position())
                                .is_ok()
                                && source_bounds.contains(&window.mouse_position())
                                && pending_mouse_down.get().is_none()
                        }
                    });

                    let check_is_hovered = Rc::new({
                        let hitbox = hitbox.clone();
                        let text_layout = text_layout.clone();
                        let pending_mouse_down = interactive_state.mouse_down_index.clone();
                        move |window: &Window| {
                            text_layout
                                .index_for_position(window.mouse_position())
                                .is_ok()
                                && hitbox.is_hovered(window)
                                && pending_mouse_down.get().is_none()
                        }
                    });

                    register_tooltip_mouse_handlers(
                        &active_tooltip,
                        self.tooltip_id,
                        build_tooltip,
                        None,
                        check_is_hovered,
                        check_is_hovered_during_prepaint,
                        window,
                    );
                }

                self.text
                    .paint(None, inspector_id, bounds, &mut (), &mut (), window, cx);

                ((), interactive_state)
            },
        );
    }
}

impl IntoElement for InteractiveText {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    use crate::{
        Context, Modifiers, ParentElement, Render, Styled, TestAppContext, div, live, px,
    };
    use std::time::Duration;

    struct Label(f32, Rc<RefCell<Vec<TextLayout>>>);

    impl Render for Label {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let drawn = self.1.clone();
            let label = live("label", Duration::from_millis(400), move |_| {
                let text = StyledText::new("notes.md");
                drawn.borrow_mut().push(text.layout().clone());
                text
            });
            let row = div().w(px(self.0)).whitespace_nowrap().text_ellipsis();
            row.child(label)
        }
    }

    /// A fitting label must not lose its end to "…" between two frames.
    #[crate::test]
    fn a_live_label_is_truncated_as_in_its_frame(cx: &mut TestAppContext) {
        for (row, fits) in [(400., true), (50., false)] {
            let drawn = Rc::default();
            let (_, cx) = cx.add_window_view(|_, _| Label(row, Rc::clone(&drawn)));
            cx.update(|window, cx| {
                drawn.borrow_mut().clear();
                window.draw(cx).clear();
                std::thread::sleep(Duration::from_millis(30));
                window.draw_live_paints(cx).clear();
            });
            let layouts: Vec<_> = drawn
                .borrow()
                .iter()
                .map(|layout| {
                    let layout = layout.0.borrow();
                    let layout = layout.as_ref().unwrap();
                    (layout.truncate_width, layout.len == "notes.md".len())
                })
                .collect();
            assert_eq!(layouts, [(Some(px(row)), fits); 2]);
        }
    }

    /// A page with a limited width beside a sidebar, whose rows shorten a text
    /// before a switch.
    struct Rows(Rc<RefCell<Vec<TextLayout>>>, f32);

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use crate::{InteractiveElement, StatefulInteractiveElement};
            let column = || div().flex().flex_col();
            let text = StyledText::new("a description longer than its row".repeat(3));
            self.0.borrow_mut().push(text.layout().clone());
            let line = div().block().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(text);
            let row = div().flex().items_center().child(column().flex_1().min_w_0().child(line));
            let row = row.child(div().w(px(112.)).flex_none());
            let page = column().flex_none().w_full().max_w(px(960.)).child(column().child(column().child(row)));
            let body = InteractiveElement::id(column(), "body").flex_1().min_h_0().w_full().items_center();
            let body = column().flex_1().min_h_0().w_full().child(body.overflow_y_scroll().child(page));
            let root = column().items_center().size_full().child(body);
            let main = div().flex_1().min_w_0().h_full().child(div().size_full().child(root));
            div().w(px(self.1)).h(px(860.)).flex().child(div().w(px(200.)).flex_none()).child(main)
        }
    }

    #[crate::test]
    fn a_text_is_shortened_to_the_row_of_a_page_with_a_limited_width(cx: &mut TestAppContext) {
        for (window_width, room) in [(1100., 788.), (1200., 848.), (1300., 848.), (1600., 848.)] {
            let drawn = Rc::default();
            let (_, cx) = cx.add_window_view(|_, _| Rows(Rc::clone(&drawn), window_width));
            cx.update(|window, cx| window.draw(cx).clear());
            let layout = drawn.borrow().last().unwrap().clone();
            let layout = layout.0.borrow();
            let layout = layout.as_ref().unwrap();
            assert_eq!(layout.truncate_width, Some(px(room)), "in {window_width}");
            assert!(layout.lines[0].width() <= px(room), "in {window_width}");
        }
    }

    /// A row can try narrower widths before it knows its own.
    #[crate::test]
    fn a_title_that_fits_is_whole_after_a_narrower_trial(cx: &mut TestAppContext) {
        use crate::AvailableSpace::{Definite, MaxContent};
        let cx = cx.add_empty_window();
        let whole = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&whole);
        cx.draw(point(px(0.), px(0.)), size(px(600.), px(40.)), move |window, cx| {
            for room in [MaxContent, Definite(px(50.))] {
                let text = StyledText::new("Audit of the code in waves");
                let layout = text.layout().clone();
                let title = div().whitespace_nowrap().text_ellipsis().child(text);
                let mut title = title.into_any_element();
                title.layout_as_root(size(Definite(px(60.)), MaxContent), window, cx);
                title.layout_as_root(size(room, MaxContent), window, cx);
                title.prepaint_at(point(px(0.), px(0.)), window, cx);
                let layout = layout.0.borrow();
                seen.borrow_mut().push(layout.as_ref().unwrap().truncate_width.is_none());
            }
            div()
        });
        assert_eq!(*whole.borrow(), [true, false]);
    }

    /// The width a text asks for is that of all of it, also right after a
    /// narrower room shortened it.
    #[crate::test]
    fn a_shortened_text_still_asks_for_its_whole_width(cx: &mut TestAppContext) {
        use crate::AvailableSpace::{Definite, MaxContent};
        let cx = cx.add_empty_window();
        let widths = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&widths);
        cx.draw(point(px(0.), px(0.)), size(px(400.), px(40.)), move |window, cx| {
            let line = || div().whitespace_nowrap().text_ellipsis().child("a title that is cut").into_any_element();
            let mut line = [line(), line()];
            let mut measure = |ix: usize, room| {
                seen.borrow_mut().push(line[ix].layout_as_root(size(room, MaxContent), window, cx).width);
            };
            measure(0, MaxContent);
            measure(1, Definite(px(40.)));
            measure(1, MaxContent);
            div()
        });
        let widths = widths.borrow();
        assert!(widths[1] <= px(40.), "{widths:?}");
        assert_eq!(widths[2], widths[0]);
    }

    struct Link(Rc<Cell<usize>>);

    impl Render for Link {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = Rc::clone(&self.0);
            InteractiveText::new("link", StyledText::new("notes.md"))
                .on_click(vec![0.."notes.md".len()], move |_, _, _| clicks.set(clicks.get() + 1))
        }
    }

    /// A right click opens the link's menu, not the link.
    #[crate::test]
    fn only_the_left_button_clicks_a_link(cx: &mut TestAppContext) {
        let clicks = Rc::default();
        let (_, cx) = cx.add_window_view(|_, _| Link(Rc::clone(&clicks)));
        let at = point(px(4.), px(4.));
        for (button, expected) in [(MouseButton::Right, 0), (MouseButton::Left, 1)] {
            cx.simulate_mouse_down(at, button, Modifiers::default());
            cx.simulate_mouse_up(at, button, Modifiers::default());
            assert_eq!(clicks.get(), expected, "after {button:?}");
        }
    }
}
