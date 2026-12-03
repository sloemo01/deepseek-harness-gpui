use crate::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId,
    IntoElement, LayoutId, Pixels, Point, SharedString, TextLayout, Window,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ops::Range,
    rc::Rc,
};

/// A place in selectable text: the row, the text element's paint order in that
/// row, and a byte index into its text.
type Place = (usize, usize, usize);

/// Distance below which stacked texts belong to one paragraph block.
const BLOCK_GAP: f32 = 12.0;

/// A browser-like selection over the text drawn inside [`selectable_row`]
/// elements. Clones share one selection.
#[derive(Clone, Default)]
pub struct TextSelection(Rc<RefCell<Selection>>);

#[derive(Default)]
struct Selection {
    color: Hsla,
    /// Range the press covered; a drag extends from either end of it.
    anchor: Option<Range<Place>>,
    head: Range<Place>,
    unit: Unit,
    dragging: bool,
    /// Texts of the current frame in paint order.
    drawn: Vec<Fragment>,
    /// Texts drawn since the press, including those scrolled out of view.
    seen: BTreeMap<(usize, usize), Seen>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Unit {
    #[default]
    Character,
    Word,
    Line,
}

struct Fragment {
    key: (usize, usize),
    layout: TextLayout,
    visible: Bounds<Pixels>,
}

struct Seen {
    /// Text as laid out, with any truncation.
    shown: String,
    source: SharedString,
    /// Bounds relative to the row.
    bounds: Bounds<Pixels>,
    line_height: Pixels,
    table: bool,
}

impl TextSelection {
    /// Start a frame. Call while painting, before the rows.
    pub fn begin_frame(&self, color: Hsla) {
        let mut state = self.0.borrow_mut();
        state.color = color;
        state.drawn.clear();
    }

    /// Handle a press at `position`: one click places the anchor, two select a
    /// word and three a line. `extend` keeps the previous anchor.
    pub fn press(&self, position: Point<Pixels>, clicks: usize, extend: bool) {
        let mut state = self.0.borrow_mut();
        let Some(place) = state.place_at(position) else {
            state.forget();
            return;
        };
        if extend && state.anchor.is_some() {
            state.head = place..place;
        } else {
            state.forget();
            state.unit = match clicks {
                0 | 1 => Unit::Character,
                2 => Unit::Word,
                _ => Unit::Line,
            };
            let unit = state.expand(place);
            state.anchor = Some(unit.clone());
            state.head = unit;
        }
        state.dragging = true;
    }

    /// Extend a pressed selection to `position`.
    pub fn drag(&self, position: Point<Pixels>) {
        let mut state = self.0.borrow_mut();
        if state.dragging
            && let Some(place) = state.place_at(position)
        {
            state.head = state.expand(place);
        }
    }

    /// End the drag, keeping the selection.
    pub fn release(&self) {
        self.0.borrow_mut().dragging = false;
    }

    /// Whether the pointer is down on a selection.
    pub fn is_dragging(&self) -> bool {
        self.0.borrow().dragging
    }

    /// Drop the selection. Returns whether any text was selected.
    pub fn clear(&self) -> bool {
        let mut state = self.0.borrow_mut();
        let selected = state.range().is_some();
        state.forget();
        selected
    }

    /// Whether any text is selected.
    pub fn is_empty(&self) -> bool {
        self.0.borrow().range().is_none()
    }

    /// The selected text. Texts beside each other are joined by a space,
    /// stacked ones by a line break, and separate blocks by an empty line.
    /// Table cells are joined by tabs and table rows by line breaks.
    pub fn text(&self) -> Option<String> {
        let state = self.0.borrow();
        let range = state.range()?;
        let mut out = String::new();
        let mut previous: Option<(usize, &Seen)> = None;
        let first = (range.start.0, range.start.1);
        let last = (range.end.0, range.end.1);
        for (key, seen) in state.seen.range(first..=last) {
            let part = covered(&range, *key, seen.shown.len());
            let Some(text) = (if part == (0..seen.shown.len()) {
                Some(seen.source.as_str())
            } else {
                seen.shown.get(part)
            }) else {
                continue;
            };
            if text.is_empty() {
                continue;
            }
            if let Some((row, before)) = previous {
                let overlap = before.bounds.bottom().min(seen.bounds.bottom())
                    - before.bounds.top().max(seen.bounds.top());
                let gap = f32::from(seen.bounds.top() - before.bounds.bottom());
                out.push_str(if row != key.0 {
                    "\n\n"
                } else if overlap > seen.line_height.min(before.line_height) / 2.0 {
                    if before.table && seen.table {
                        "\t"
                    } else {
                        " "
                    }
                } else if gap.abs() < BLOCK_GAP || (before.table && seen.table) {
                    "\n"
                } else {
                    "\n\n"
                });
            }
            out.push_str(text);
            previous = Some((key.0, seen));
        }
        (!out.is_empty()).then_some(out)
    }

    /// The selected ends as a row and a byte index into its text, for content
    /// whose rows hold one text each.
    pub fn rows(&self) -> Option<Range<(usize, usize)>> {
        let range = self.0.borrow().range()?;
        Some((range.start.0, range.start.2)..(range.end.0, range.end.2))
    }
}

impl Selection {
    fn forget(&mut self) {
        self.anchor = None;
        self.dragging = false;
        self.seen.clear();
    }

    fn range(&self) -> Option<Range<Place>> {
        let anchor = self.anchor.as_ref()?;
        let range = anchor.start.min(self.head.start)..anchor.end.max(self.head.end);
        (range.start < range.end).then_some(range)
    }

    /// The character boundary closest to `position`, in the text closest to it.
    fn place_at(&self, position: Point<Pixels>) -> Option<Place> {
        let distance = |low: Pixels, high: Pixels, at: Pixels| {
            f32::from((low - at).max(at - high).max(Pixels::ZERO))
        };
        let fragment = self.drawn.iter().min_by(|a, b| {
            let measure = |fragment: &Fragment| {
                let bounds = fragment.visible;
                (
                    distance(bounds.top(), bounds.bottom(), position.y),
                    distance(bounds.left(), bounds.right(), position.x),
                )
            };
            let (a, b) = (measure(a), measure(b));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        })?;
        let index = fragment.layout.closest_index_for_position(position);
        Some((fragment.key.0, fragment.key.1, index))
    }

    fn expand(&self, place: Place) -> Range<Place> {
        let text = self
            .drawn
            .iter()
            .find(|fragment| fragment.key == (place.0, place.1))
            .map(|fragment| fragment.layout.text())
            .unwrap_or_default();
        let range = match self.unit {
            Unit::Character => place.2..place.2,
            Unit::Word => word_at(&text, place.2),
            Unit::Line => line_at(&text, place.2),
        };
        (place.0, place.1, range.start)..(place.0, place.1, range.end)
    }
}

impl Seen {
    fn new(layout: &TextLayout, source: SharedString, scope: &TextScope) -> Self {
        let mut bounds = layout.bounds();
        bounds.origin = bounds.origin - scope.origin;
        Self {
            shown: layout.text(),
            source,
            bounds,
            line_height: layout.line_height(),
            table: scope.table,
        }
    }
}

/// Bytes of a text that `range` covers.
fn covered(range: &Range<Place>, key: (usize, usize), len: usize) -> Range<usize> {
    let at = |place: Place| match (place.0, place.1).cmp(&key) {
        std::cmp::Ordering::Less => 0,
        std::cmp::Ordering::Equal => place.2.min(len),
        std::cmp::Ordering::Greater => len,
    };
    at(range.start)..at(range.end)
}

fn word_at(text: &str, index: usize) -> Range<usize> {
    #[derive(PartialEq)]
    enum Kind {
        Word,
        Space,
        Other,
    }
    let kind = |c: char| match c {
        '\'' | '’' | '_' => Kind::Word,
        '\n' => Kind::Other,
        c if c.is_alphanumeric() => Kind::Word,
        c if c.is_whitespace() => Kind::Space,
        _ => Kind::Other,
    };
    let Some((before, after)) = text.split_at_checked(index) else {
        return index..index;
    };
    let next = after.chars().next().filter(|c| *c != '\n');
    let Some(at) = next.or_else(|| before.chars().next_back()) else {
        return index..index;
    };
    let wanted = kind(at);
    if wanted == Kind::Other {
        return match next {
            Some(c) => index..index + c.len_utf8(),
            None => index - at.len_utf8()..index,
        };
    }
    let run = |c: &char| kind(*c) == wanted;
    let start: usize = before
        .chars()
        .rev()
        .take_while(run)
        .map(char::len_utf8)
        .sum();
    let end: usize = after.chars().take_while(run).map(char::len_utf8).sum();
    index - start..index + end
}

fn line_at(text: &str, index: usize) -> Range<usize> {
    let Some((before, after)) = text.split_at_checked(index) else {
        return index..index;
    };
    before.rfind('\n').map_or(0, |at| at + 1)..after.find('\n').map_or(text.len(), |at| index + at)
}

/// The row whose texts are being painted.
#[derive(Clone)]
pub(crate) struct TextScope {
    selection: TextSelection,
    row: usize,
    origin: Point<Pixels>,
    next: Rc<Cell<usize>>,
    table: bool,
}

impl TextScope {
    /// Add a painted text to its row and return the selected bytes.
    pub(crate) fn add(
        &self,
        layout: &TextLayout,
        source: &str,
        mask: Bounds<Pixels>,
    ) -> Option<(Range<usize>, Hsla)> {
        let key = (self.row, self.next.replace(self.next.get() + 1));
        let mut state = self.selection.0.borrow_mut();
        let visible = layout.bounds().intersect(&mask);
        if visible.size.width > Pixels::ZERO && visible.size.height > Pixels::ZERO {
            state.drawn.push(Fragment {
                key,
                layout: layout.clone(),
                visible,
            });
        }
        state.anchor.as_ref()?;
        let source = SharedString::from(source.to_owned());
        state.seen.insert(key, Seen::new(layout, source, self));
        let range = covered(&state.range()?, key, layout.len());
        (!range.is_empty()).then_some((range, state.color))
    }
}

/// An element that decides how the text inside it can be selected.
pub struct SelectableRow {
    cover: Cover,
    child: AnyElement,
}

enum Cover {
    Row(TextSelection, usize),
    Table,
    Nothing,
}

/// Let `selection` cover the text inside `child`. `row` orders the rows.
pub fn selectable_row(
    selection: &TextSelection,
    row: usize,
    child: impl IntoElement,
) -> SelectableRow {
    SelectableRow {
        cover: Cover::Row(selection.clone(), row),
        child: child.into_any_element(),
    }
}

/// Leave the text inside `child` out of the selection around it.
pub fn unselectable(child: impl IntoElement) -> SelectableRow {
    SelectableRow {
        cover: Cover::Nothing,
        child: child.into_any_element(),
    }
}

/// Copy the texts inside `child` as the cells of a table.
pub fn selectable_table(child: impl IntoElement) -> SelectableRow {
    SelectableRow {
        cover: Cover::Table,
        child: child.into_any_element(),
    }
}

impl SelectableRow {
    fn scope(&self, bounds: Bounds<Pixels>, window: &Window) -> Option<TextScope> {
        match &self.cover {
            Cover::Row(selection, row) => Some(TextScope {
                selection: selection.clone(),
                row: *row,
                origin: bounds.origin,
                next: Rc::default(),
                table: false,
            }),
            Cover::Table => window.text_scope.clone().map(|scope| TextScope {
                table: true,
                ..scope
            }),
            Cover::Nothing => None,
        }
    }
}

impl Element for SelectableRow {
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
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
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
        let scope = self.scope(bounds, window);
        let outer = std::mem::replace(&mut window.text_scope, scope);
        self.child.prepaint(window, cx);
        window.text_scope = outer;
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let scope = self.scope(bounds, window);
        let outer = std::mem::replace(&mut window.text_scope, scope.clone());
        self.child.paint(window, cx);
        window.text_scope = outer;
        if let (Some(scope), Cover::Row(..)) = (scope, &self.cover) {
            let drawn = (scope.row, scope.next.get());
            let mut state = scope.selection.0.borrow_mut();
            state
                .seen
                .retain(|key, _| key.0 != drawn.0 || key.1 < drawn.1);
        }
    }
}

impl IntoElement for SelectableRow {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_lines_around_an_index() {
        let text = "let don't = a_b;\nnext";
        assert_eq!(&text[word_at(text, 5)], "don't");
        assert_eq!(&text[word_at(text, 9)], " ");
        assert_eq!(&text[word_at(text, 13)], "a_b");
        assert_eq!(&text[word_at(text, 15)], ";");
        assert_eq!(&text[word_at(text, text.len())], "next");
        assert_eq!(&text[line_at(text, 4)], "let don't = a_b;");
        assert_eq!(&text[line_at(text, text.len())], "next");
        assert_eq!(word_at("", 0), 0..0);
    }

    #[test]
    fn a_range_covers_whole_texts_between_its_ends() {
        let range = (1, 2, 3)..(2, 0, 4);
        assert_eq!(covered(&range, (1, 1), 9), 9..9);
        assert_eq!(covered(&range, (1, 2), 9), 3..9);
        assert_eq!(covered(&range, (1, 3), 9), 0..9);
        assert_eq!(covered(&range, (2, 0), 9), 0..4);
        assert_eq!(covered(&range, (2, 1), 9), 0..0);
    }
}
