use crate::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId,
    IntoElement, LayoutId, Pixels, Point, ScrollHandle, SharedString, TextLayout, Window, point,
};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ops::Range,
    rc::Rc,
};

/// A place in selectable text: the row, an ordered fragment within that row,
/// and a byte index. Virtual members use their logical index in the high word.
type Place = (usize, u64, usize);
type FragmentKey = (usize, u64);
const MEMBER_END: u64 = (u32::MAX as u64) << 32;

fn member_order(index: usize) -> u64 {
    debug_assert!(index < (u32::MAX - 1) as usize);
    ((index as u64) + 1) << 32
}

fn member_index(order: u64) -> Option<usize> {
    (order >= member_order(0) && order < MEMBER_END).then(|| ((order >> 32) - 1) as usize)
}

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
    seen: BTreeMap<FragmentKey, Seen>,
    /// Only populated during a selection. Contiguous members share one range,
    /// including those that draw no selectable fragments.
    members: BTreeMap<usize, Members>,
    /// Whether the current frame left out selected text that is not in `seen`.
    lacking: bool,
    copy_waiting: bool,
}

#[derive(Default)]
struct Members {
    count: usize,
    seen: Vec<Range<usize>>,
}

impl Members {
    fn record(&mut self, index: usize) {
        let at = self.seen.partition_point(|range| range.end < index);
        if self.seen.get(at).is_some_and(|range| range.start <= index + 1) {
            let range = &mut self.seen[at];
            range.start = range.start.min(index);
            range.end = range.end.max(index + 1);
            if self.seen.get(at + 1).is_some_and(|next| next.start <= self.seen[at].end) {
                let next = self.seen.remove(at + 1);
                self.seen[at].end = self.seen[at].end.max(next.end);
            }
        } else {
            self.seen.insert(at, index..index + 1);
        }
    }

    fn missing(&self, mut range: Range<usize>, skip: Range<usize>, limit: usize) -> Vec<usize> {
        let mut out = Vec::new();
        while range.start < range.end && out.len() < limit {
            if skip.contains(&range.start) {
                range.start = skip.end;
                continue;
            }
            let next = self.seen.partition_point(|seen| seen.end <= range.start);
            if let Some(seen) = self.seen.get(next).filter(|seen| seen.contains(&range.start)) {
                range.start = seen.end;
            } else {
                out.push(range.start);
                range.start += 1;
            }
        }
        out
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Unit {
    #[default]
    Character,
    Word,
    Line,
}

struct Fragment {
    key: FragmentKey,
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
    /// Bytes of a label at the start of the text, which are never selected.
    label: usize,
    /// See [`crate::StyledText::stands_for`].
    stands: Option<Rc<[(Range<usize>, SharedString)]>>,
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
            state.copy_waiting = false;
        } else {
            state.forget();
            // Beside no text, as on a label, there is no word to take.
            let level = state.drawn.iter().any(|fragment| {
                fragment.key == (place.0, place.1)
                    && (fragment.visible.top()..=fragment.visible.bottom()).contains(&position.y)
            });
            state.unit = match clicks {
                _ if !level => Unit::Character,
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
            let next = state.expand(place);
            if next != state.head {
                state.copy_waiting = false;
                state.head = next;
            }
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
        state.copy_waiting = false;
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
        state.members = std::mem::take(&mut state.members).into_iter()
            .filter_map(|(row, members)| Some((to(row)?, members))).collect();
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

    /// Names of selected virtual members to collect, excluding the mounted
    /// range (which will paint normally). At most `limit` names are returned.
    pub fn missing_members(&self, row: usize, count: usize, mounted: Range<usize>, limit: usize) -> Vec<usize> {
        let state = self.0.borrow();
        let Some(range) = state.range().and_then(|range| member_range(&range, row, count)) else {
            return Vec::new();
        };
        match state.members.get(&row) {
            Some(members) => members.missing(range, mounted, limit),
            None => Members::default().missing(range, mounted, limit),
        }
    }

    /// Whether copying now would omit one or more selected virtual members.
    pub fn missing_member_text(&self) -> bool {
        let state = self.0.borrow();
        state.range().is_some_and(|range| state.missing_members(&range))
    }

    /// Defer copying until the current virtual selection has been collected.
    /// Returns false when there is no member work left to wait for.
    pub fn defer_member_copy(&self) -> bool {
        let mut state = self.0.borrow_mut();
        state.copy_waiting = state.range().is_some_and(|range| state.missing_members(&range));
        state.copy_waiting
    }

    /// Whether the caller should finish a previously deferred copy now.
    pub fn member_copy_ready(&self) -> bool {
        let state = self.0.borrow();
        state.copy_waiting && state.range().is_some_and(|range| !state.missing_members(&range))
    }

    /// Return a completed deferred copy once, without copying a changed range.
    pub fn take_member_copy(&self) -> Option<String> {
        if !self.member_copy_ready() { return None; }
        self.0.borrow_mut().copy_waiting = false;
        self.text()
    }

    /// The logical member sequence changes at `first`. Keep the selection if
    /// both ends are before the change, and discard stale captured fragments.
    pub fn invalidate_members(&self, row: usize, first: usize) {
        let mut state = self.0.borrow_mut();
        let start = member_order(first);
        if state.anchor.as_ref().is_some_and(|anchor| {
            [anchor.start, anchor.end, state.head.start, state.head.end].into_iter()
                .any(|place| place.0 == row && (start..MEMBER_END).contains(&place.1))
        }) {
            state.forget();
            return;
        }
        state.seen.retain(|&(at, order), _| at != row || !(start..MEMBER_END).contains(&order));
        if let Some(members) = state.members.get_mut(&row) {
            members.seen.retain(|range| range.start < first);
            if let Some(last) = members.seen.last_mut() {
                last.end = last.end.min(first);
            }
        }
    }

    /// The selected text. Texts beside each other are joined by a space,
    /// stacked ones by a line break, and separate blocks by an empty line.
    /// Table cells are joined by tabs and table rows by line breaks.
    pub fn text(&self) -> Option<String> {
        let state = self.0.borrow();
        let range = state.range()?;
        if state.missing_members(&range) {
            return None;
        }
        let mut out = String::new();
        let mut previous: Option<(usize, &Seen)> = None;
        let first = (range.start.0, range.start.1);
        let last = (range.end.0, range.end.1);
        for (key, seen) in state.seen.range(first..=last) {
            let part = seen.without_label(covered(&range, *key, seen.shown.len()));
            let Some(text) = (if seen.stands.is_some() {
                Some(seen.standing(part))
            } else if part == (0..seen.shown.len()) {
                Some(Cow::Borrowed(seen.source.as_str()))
            } else {
                seen.shown.get(part).map(Cow::Borrowed)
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
            out.push_str(&text);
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
        if state.missing_members(&range) {
            return Vec::new();
        }
        let mut rows: Vec<SelectedRow> = Vec::new();
        let mut previous = None;
        for (key, seen) in state
            .seen
            .range((range.start.0, range.start.1)..=(range.end.0, range.end.1))
        {
            let covered = seen.without_label(covered(&range, *key, seen.shown.len()));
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
            let text = seen.standing(covered).trim_end_matches('\n').to_owned();
            match rows.last_mut() {
                Some(row) if row.row == key.0 => {
                    row.after = after;
                    if text.is_empty() {
                        row.bounds = row.bounds.union(&bounds);
                        continue;
                    }
                    if !row.text.is_empty() {
                        // Virtual fragments may have been captured at different
                        // scroll offsets. Their logical bounds remain comparable.
                        let (before, next) = if state.members.contains_key(&key.0) {
                            (previous.unwrap_or(seen.bounds), seen.bounds)
                        } else { (row.bounds, bounds) };
                        let overlap = before.bottom().min(next.bottom()) - before.top().max(next.top());
                        let gap = f32::from(next.top() - before.bottom());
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
            previous = Some(seen.bounds);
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
        self.members.clear();
        self.copy_waiting = false;
    }

    fn missing_members(&self, range: &Range<Place>) -> bool {
        self.members.range(range.start.0..=range.end.0).any(|(&row, members)| {
            member_range(range, row, members.count).is_some_and(|wanted| {
                let at = members.seen.partition_point(|part| part.end <= wanted.start);
                !members.seen.get(at).is_some_and(|part| part.start <= wanted.start && part.end >= wanted.end)
            })
        })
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

fn member_range(range: &Range<Place>, row: usize, count: usize) -> Option<Range<usize>> {
    if row < range.start.0 || row > range.end.0 {
        return None;
    }
    let start = if row == range.start.0 {
        if range.start.1 >= MEMBER_END { count } else { member_index(range.start.1).unwrap_or(0) }
    } else { 0 };
    let end = if row == range.end.0 {
        if range.end.1 < member_order(0) { 0 }
        else { member_index(range.end.1).map_or(count, |last| last + 1).min(count) }
    } else { count };
    (start < end).then_some(start..end)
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
            label: scope.label,
            stands: scope.stands.clone(),
            layout: layout.clone(),
        }
    }

    /// The text of `range`, with what stands for a part of it taken whole.
    fn standing(&self, range: Range<usize>) -> Cow<'_, str> {
        let Some(stands) = &self.stands else {
            return Cow::Borrowed(&self.shown[range]);
        };
        let mut out = String::new();
        let mut at = range.start;
        for (drawn, meant) in stands.iter() {
            if drawn.end <= range.start || drawn.start >= range.end {
                continue;
            }
            out.push_str(&self.shown[at..drawn.start.max(at)]);
            out.push_str(meant);
            at = drawn.end;
        }
        out.push_str(&self.shown[at.min(range.end)..range.end]);
        Cow::Owned(out)
    }

    /// What `range` covers of the text after its label.
    fn without_label(&self, range: Range<usize>) -> Range<usize> {
        let label = self.label.min(self.shown.len());
        range.start.max(label)..range.end.max(label)
    }
}

/// Bytes of a text that `range` covers.
fn covered(range: &Range<Place>, key: FragmentKey, len: usize) -> Range<usize> {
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
    next: Rc<Cell<u64>>,
    table: bool,
    collect: bool,
    /// See [`crate::StyledText::unselectable_prefix`]; set for one text at a time.
    pub(crate) label: usize,
    /// Set like `label`.
    pub(crate) stands: Option<Rc<[(Range<usize>, SharedString)]>>,
}

impl TextScope {
    /// Whether the last frame left out selected text that was never drawn.
    pub(crate) fn lacks_text(&self) -> bool {
        self.collect || self.selection.0.borrow().lacking
    }

    /// Texts of this row so far.
    pub(crate) fn texts(&self) -> usize {
        self.next.get() as u32 as usize
    }

    /// Leave the places of `texts` texts that are not drawn. Returns whether
    /// they have to be, because the selection covers text it does not know.
    pub(crate) fn pass(&self, texts: usize) -> bool {
        let first = self.next.replace(self.next.get() + texts as u64);
        let mut state = self.selection.0.borrow_mut();
        let Some(range) = state.range() else {
            return false;
        };
        let (start, end) = ((range.start.0, range.start.1), (range.end.0, range.end.1));
        let lacking = (first..first + texts as u64)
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
        let mut range = covered(&state.range()?, key, layout.len());
        range.start = range.start.max(self.label.min(range.end));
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
    Member { index: usize, count: usize, scroll: Option<ScrollHandle> },
    Table,
    Nothing,
}

/// Give a virtual member a stable fragment order within the enclosing row.
/// Wrap one contiguous run of members per row; `index` is the logical index,
/// not the member's index in the mounted children. With `scroll`, captures
/// use the member's position in the contents, not its position in the viewport.
/// Without it the member is already at its logical position and will collect
/// nested deferred texts under the caller's empty clip.
pub fn selectable_member(index: usize, count: usize, scroll: Option<&ScrollHandle>, child: impl IntoElement) -> SelectableRow {
    SelectableRow { cover: Cover::Member { index, count, scroll: scroll.cloned() }, child: child.into_any_element() }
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
                collect: false,
                label: 0,
                stands: None,
            }),
            Cover::Member { index, scroll, .. } => window.text_scope.clone().map(|scope| {
                scope.next.set(scope.next.get().max(MEMBER_END));
                let origin = scope.origin + scroll.as_ref().map_or(Point::default(), ScrollHandle::offset);
                TextScope { next: Rc::new(Cell::new(member_order(*index))), origin, collect: scroll.is_none(), ..scope }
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
        if let Some(scope) = scope {
            let mut state = scope.selection.0.borrow_mut();
            let next = scope.next.get();
            match &self.cover {
                Cover::Row(..) => {
                    if next < MEMBER_END {
                        state.members.remove(&scope.row);
                    }
                    forget_after(&mut state.seen, scope.row, next, None);
                }
                Cover::Member { index, count, .. } if state.anchor.is_some() => {
                    let members = state.members.entry(scope.row).or_default();
                    members.count = *count;
                    members.record(*index);
                    forget_after(&mut state.seen, scope.row, next, Some(member_order(index + 1)));
                }
                _ => {}
            }
        }
    }
}

fn forget_after(seen: &mut BTreeMap<FragmentKey, Seen>, row: usize, next: u64, end: Option<u64>) {
    let range = (row, next)..=(row, end.map_or(u64::MAX, |end| end - 1));
    while let Some(key) = seen.range(range.clone()).next().map(|(&key, _)| key) {
        seen.remove(&key);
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
