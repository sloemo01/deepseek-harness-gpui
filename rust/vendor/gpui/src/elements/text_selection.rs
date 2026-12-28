use crate::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId,
    IntoElement, LayoutId, Pixels, Point, SharedString, TextLayout, Window, point,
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
    /// From the pointer to the end it holds.
    grip: Point<Pixels>,
    /// Texts of the current frame in paint order.
    drawn: Vec<Fragment>,
    /// Texts drawn since the press, including those scrolled out of view.
    seen: BTreeMap<(usize, usize), Seen>,
    /// Whether the current frame left out selected text that is not in `seen`.
    lacking: bool,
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
    /// The painted text, for the bounds of a selected part of it.
    layout: TextLayout,
}

impl TextSelection {
    /// Start a frame. Call while painting, before the rows.
    pub fn begin_frame(&self, color: Hsla) {
        let mut state = self.0.borrow_mut();
        state.color = color;
        state.drawn.clear();
        state.lacking = false;
    }

    /// Handle a press at `position`: one click places the anchor, two select a
    /// word and three a line. `extend` keeps the previous anchor.
    pub fn press(&self, position: Point<Pixels>, clicks: usize, extend: bool) {
        let mut state = self.0.borrow_mut();
        state.grip = Point::default();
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
            && let Some(place) = state.place_at(position + state.grip)
        {
            state.head = state.expand(place);
        }
    }

    /// Where the selected text starts and ends, as places of a caret. Either is
    /// missing while the last frame did not draw it.
    pub fn ends(&self) -> [Option<Bounds<Pixels>>; 2] {
        let state = self.0.borrow();
        let Some(range) = state.range() else {
            return [None, None];
        };
        let caret = |place: Place, last: bool| {
            let fragment = state.drawn.iter().find(|fragment| fragment.key == (place.0, place.1))?;
            let part = covered(&range, fragment.key, fragment.layout.len());
            let pieces = fragment.layout.range_bounds(part);
            let piece = if last { pieces.last()? } else { pieces.first()? };
            let x = if last { piece.right() } else { piece.left() };
            let caret = Bounds::from_corners(point(x, piece.top()), point(x, piece.bottom()));
            let seen = fragment.visible;
            (caret.top() < seen.bottom() && caret.bottom() > seen.top()).then_some(caret)
        };
        [caret(range.start, false), caret(range.end, true)]
    }

    /// Whether the selection was made from its end to its start.
    pub fn is_backward(&self) -> bool {
        let state = self.0.borrow();
        state.anchor.as_ref().is_some_and(|anchor| state.head.start < anchor.start)
    }

    /// Take the first or the `last` end with a pointer at `position`; the other
    /// one stays where it is.
    pub fn take_end(&self, last: bool, position: Point<Pixels>) {
        let Some(caret) = self.ends()[usize::from(last)] else {
            return;
        };
        let mut state = self.0.borrow_mut();
        let Some(range) = state.range() else {
            return;
        };
        let (held, rests) = if last { (range.end, range.start) } else { (range.start, range.end) };
        state.anchor = Some(rests..rests);
        state.head = held..held;
        state.unit = Unit::Character;
        state.grip = caret.center() - position;
        state.dragging = true;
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

    /// The first and last row the press and the pointer are on.
    pub fn held_rows(&self) -> Option<(usize, usize)> {
        let state = self.0.borrow();
        let anchor = state.anchor.as_ref()?;
        Some((anchor.start.0.min(state.head.start.0), anchor.end.0.max(state.head.end.0)))
    }

    /// Follow rows whose numbers changed: `to` names each row's new number, in
    /// the same order, or none for a row that is gone. The selection goes with
    /// the row it starts or ends in.
    pub fn move_rows(&self, to: impl Fn(usize) -> Option<usize>) {
        let mut state = self.0.borrow_mut();
        let state = &mut *state;
        let place = |place: Place| Some((to(place.0)?, place.1, place.2));
        let range = |range: &Range<Place>| Some(place(range.start)?..place(range.end)?);
        if let Some(anchor) = state.anchor.take() {
            match range(&anchor).zip(range(&state.head)) {
                Some((anchor, head)) => (state.anchor, state.head) = (Some(anchor), head),
                None => state.forget(),
            }
        }
        state.seen = std::mem::take(&mut state.seen)
            .into_iter()
            .filter_map(|(key, seen)| Some(((to(key.0)?, key.1), seen)))
            .collect();
        state.drawn.retain_mut(|fragment| match to(fragment.key.0) {
            Some(row) => {
                fragment.key.0 = row;
                true
            }
            None => false,
        });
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

    /// The selection split per selectable row, in paint order: the covered
    /// text of each row and the window bounds of the covered characters.
    pub fn selected_rows(&self) -> Vec<SelectedRow> {
        let state = self.0.borrow();
        let Some(range) = state.range() else {
            return Vec::new();
        };
        let mut rows: Vec<SelectedRow> = Vec::new();
        for (key, seen) in state
            .seen
            .range((range.start.0, range.start.1)..=(range.end.0, range.end.1))
        {
            let covered = covered(&range, *key, seen.shown.len());
            if covered.is_empty() {
                continue;
            }
            let Some(bounds) = seen
                .layout
                .range_bounds(covered.clone())
                .into_iter()
                .reduce(|all, piece| all.union(&piece))
            else {
                continue;
            };
            let after: String = seen.shown[covered.end..].chars().take(AROUND).collect();
            let before = seen.shown[..covered.start].char_indices().rev().take(AROUND).last();
            let before = before.map_or("", |(at, _)| &seen.shown[at..covered.start]).to_owned();
            let text = seen.shown[covered].trim_end_matches('\n').to_owned();
            match rows.last_mut() {
                Some(row) if row.row == key.0 => {
                    row.after = after;
                    if text.is_empty() {
                        row.bounds = row.bounds.union(&bounds);
                        continue;
                    }
                    if !row.text.is_empty() {
                        let overlap = row.bounds.bottom().min(bounds.bottom())
                            - row.bounds.top().max(bounds.top());
                        let gap = f32::from(bounds.top() - row.bounds.bottom());
                        row.text.push_str(if overlap > seen.line_height / 2.0 {
                            " "
                        } else if gap.abs() < BLOCK_GAP {
                            "\n"
                        } else {
                            "\n\n"
                        });
                    }
                    row.text.push_str(&text);
                    row.bounds = row.bounds.union(&bounds);
                }
                _ => rows.push(SelectedRow {
                    row: key.0,
                    text,
                    bounds,
                    before,
                    after,
                }),
            }
        }
        rows
    }

    /// The selected ends as a row and a byte index into its text, for content
    /// whose rows hold one text each.
    pub fn rows(&self) -> Option<Range<(usize, usize)>> {
        let range = self.0.borrow().range()?;
        Some((range.start.0, range.start.2)..(range.end.0, range.end.2))
    }
}

/// One selectable row's share of a selection.
pub struct SelectedRow {
    /// The row number passed to [`selectable_row`].
    pub row: usize,
    /// The covered text of that row, with stacked texts joined like [`TextSelection::text`].
    pub text: String,
    /// Window bounds of the covered characters.
    pub bounds: Bounds<Pixels>,
    /// What the first covered text shows right before the selection.
    pub before: String,
    /// What the last covered text shows right after the selection.
    pub after: String,
}

/// Characters of [`SelectedRow::before`] and [`SelectedRow::after`].
const AROUND: usize = 200;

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
            layout: layout.clone(),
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
    /// Whether the last frame left out selected text that was never drawn.
    pub(crate) fn lacks_text(&self) -> bool {
        self.selection.0.borrow().lacking
    }

    /// Texts of this row so far.
    pub(crate) fn texts(&self) -> usize {
        self.next.get()
    }

    /// Leave the places of `texts` texts that are not drawn. Returns whether
    /// they have to be, because the selection covers text it does not know.
    pub(crate) fn pass(&self, texts: usize) -> bool {
        let first = self.next.replace(self.next.get() + texts);
        let mut state = self.selection.0.borrow_mut();
        let Some(range) = state.range() else {
            return false;
        };
        let (start, end) = ((range.start.0, range.start.1), (range.end.0, range.end.1));
        let lacking = (first..first + texts)
            .map(|text| (self.row, text))
            .any(|key| (start..=end).contains(&key) && !state.seen.contains_key(&key));
        state.lacking |= lacking;
        lacking
    }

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
    fn a_selection_goes_with_its_rows() {
        let selection = TextSelection::default();
        assert_eq!(selection.held_rows(), None);
        {
            let mut state = selection.0.borrow_mut();
            state.anchor = Some((2, 0, 1)..(2, 0, 4));
            state.head = (4, 1, 0)..(4, 1, 3);
        }
        assert_eq!(selection.held_rows(), Some((2, 4)));
        selection.move_rows(|row| Some(row + 10));
        assert_eq!(selection.held_rows(), Some((12, 14)));
        assert_eq!(selection.0.borrow().head, (14, 1, 0)..(14, 1, 3));
        // The row it started in is gone.
        selection.move_rows(|row| (row != 12).then_some(row));
        assert_eq!(selection.held_rows(), None);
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
