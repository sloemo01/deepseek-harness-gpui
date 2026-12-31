//! Process rows of the transcript: tool and Think rows, and the groups that
//! collect them (`ChatGroupSeat`, `DisclosureRow`, `ReasoningRow`).
//!
//! An open group is one list row whose members scroll inside a capped box.
//! Its position and follow state are keyed here, because GPUI drops element
//! state when a transcript row scrolls out of view.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_tool::units::u127a::{FILE_TARGET_MOVE, FILE_TARGET_SEPARATOR, ToolRowFileTarget, ToolRowState};
use dsh_client_ui_trajectory::units::u136b::InspectTarget;
use dsh_ui_prelude::components::truncated;
use dsh_ui_prelude::metrics::motion::{EASE, EASE_IN, EASE_OUT, GLIDE as COMES, cubic_bezier};
use dsh_ui_prelude::morph::morph;
use dsh_ui_prelude::scrollbar::Scrollbar;
use dsh_ui_prelude::{ActiveTheme, Elevation, Localize, icon};
use gpui::{
    Animation, AnimationExt, AnyElement, App, ElementId, FontWeight, Hsla, InteractiveElement,
    InteractiveText, IntoElement, ParentElement, Pixels, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, WeakEntity, Window, canvas, div, fill, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder, px, size,
};

use super::Hero;
use super::activity::{self, LiveTitle, Notice, Step, StepKind};
use super::chat::{notice_summary, shimmer_text};
use super::object_menu::Object;
use super::live_mark::{Moves, live_mark};
use super::stream::{Disclosure, Heading, HeadingText, Previewed};
use super::think_mark::{self, think_mark};
use super::tool_call::{Link, View};
use super::work_gutter;

mod extent;

/// `.body`: `min(400px, 50vh)`.
const BODY_MAX: f32 = 400.0;
/// Added while a step with a picture is open, so the tallest one shows whole
/// under the rows before it.
const PICTURE_ROOM: f32 = 280.0;
/// Part of the remaining distance covered per frame while following.
const GLIDE: f32 = 0.22;
const FADE: f32 = 24.0;
/// The regular header height is shared by the drawing and the group estimate.
const HEADER_HEIGHT: f32 = 24.0;
/// A short group can draw directly, including unusual cards with no estimate.
const SMALL_GROUP: usize = 18;
const GROUP_OVERDRAW: f32 = 32.0;
pub(super) const ROW_GAP: f32 = 4.0;
pub(super) const GROUP_BODY_GAP: f32 = 8.0;
const FADE_MS: f64 = 100.0;
const FILE_SUMMARY_ELLIPSIS: &str = "…";

/// One process row and its disclosure state.
#[derive(Clone, PartialEq)]
pub(super) struct Member {
    pub(super) key: String,
    pub(super) step: Step,
    pub(super) expanded: bool,
    /// Nesting under dispatching tool calls.
    pub(super) depth: usize,
    pub(super) seat: Seat,
    /// Program gutters that pass beside this member.
    pub(super) guides: Vec<Guide>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Guide {
    key: SharedString,
    depth: usize,
    collapsible: bool,
}

/// Attach each displayed program to the following rows in its branch.
pub(super) fn assign_guides(members: &mut [Member]) {
    let mut guides: Vec<Guide> = Vec::new();
    for member in members {
        while guides.last().is_some_and(|guide| guide.depth >= member.depth) {
            guides.pop();
        }
        member.guides.clone_from(&guides);
        if let Seat::Program { collapsible, .. } = member.seat
            && member.expanded
        {
            guides.push(Guide { key: member.key.clone().into(), depth: member.depth, collapsible });
        }
    }
}

/// What a member draws for its step.
#[derive(Clone, PartialEq)]
pub(super) enum Seat {
    Row,
    /// `ProgramCallRow`: the header of a program call over its sub-calls.
    Program {
        sub_calls: Vec<String>,
        /// False in Verbose work details, which shows the row open.
        collapsible: bool,
    },
    /// The program call's own row, first under its open header.
    Own,
    /// The row that lists more of a program's sub-calls.
    Omitted {
        program: String,
        hidden: usize,
        total: usize,
    },
}

/// Content size preference applied to process rows.
#[derive(Clone, Copy)]
pub(super) struct Type<'a> {
    /// Header size, `--dsh-content-font-size`.
    pub(super) body: f32,
    /// The chat the rows belong to, which keeps their pictures.
    pub(super) session: Option<&'a str>,
}

impl Type<'_> {
    pub(super) fn delta(self) -> f32 {
        self.body - 14.0
    }

    /// `--dsh-content-font-size-secondary`.
    pub(super) fn secondary(self) -> f32 {
        self.body - if self.body <= 14.0 { 1.0 } else { 2.0 }
    }
}

#[derive(Default)]
struct Scroller {
    handle: ScrollHandle,
    bar: Scrollbar,
    /// Keep the newest row in view as the content grows.
    following: bool,
    /// Position and floor of the last frame; any other position is the reader's.
    seen: Option<(Pixels, Pixels)>,
    pinned: bool,
    initial_bottom: bool,
    column: f32,
    extent: extent::Extent,
    pictured: Option<bool>,
    anchor_before_layout: Option<Pixels>,
    /// `None` for a short group with all of its children mounted.
    mounted: Option<Range<usize>>,
}

impl Scroller {
    fn rebase_members(&mut self, before: &[Member], after: &[Member]) {
        self.pictured = None;
        let Some(mounted) = self.mounted.as_ref() else { return };
        let top = -self.handle.offset().y;
        let ix = self.extent.item_at(top);
        let inset = top - self.extent.edge(ix);
        let common = before.iter().zip(after).take_while(|(a, b)| a.key == b.key).count();
        self.extent.replace_tail(after.len(), common);
        // An offscreen collapse drops a previously measured body at once. In
        // sight it keeps the old extent until its disclosure animation is drawn.
        for (index, (a, b)) in before.iter().zip(after).take(common).enumerate() {
            if a.expanded && !b.expanded && !mounted.contains(&index) {
                self.extent.measure(index, self.extent.base(index));
            }
        }
        if self.following || self.initial_bottom || ix >= before.len() {
            return;
        }
        let anchor = if ix < common { ix } else {
            after[common..].iter().position(|member| member.key == before[ix].key)
                .map_or(common.min(after.len().saturating_sub(1)), |at| common + at)
        };
        let next = self.extent.edge(anchor) + inset;
        if (next - top).abs() > px(0.01) {
            self.handle.set_offset(point(self.handle.offset().x, -next.max(px(0.0))));
            self.pinned = true;
        }
    }

    fn mounted_at(&self, ix: usize) -> Option<usize> {
        if let Some(mounted) = &self.mounted {
            mounted.contains(&ix).then(|| ix - mounted.start + usize::from(mounted.start > 0))
        } else {
            Some(ix)
        }
    }

    fn bounds_for_item(&self, ix: usize) -> Option<gpui::Bounds<Pixels>> {
        if let Some(bounds) = self.mounted_at(ix).and_then(|ix| self.handle.bounds_for_item(ix)) {
            return Some(bounds);
        }
        let top = self.extent.edge(ix);
        let height = self.extent.edge(ix + 1) - top;
        let viewport = self.handle.bounds();
        (height > px(0.0)).then(|| gpui::Bounds::new(
            point(viewport.left(), viewport.top() + top), size(viewport.size.width, height),
        ))
    }

    fn mount(&mut self, count: usize, cap: Pixels, column: f32, typ: Type) -> (Range<usize>, Pixels, Pixels) {
        self.anchor_before_layout = None;
        let first = px(HEADER_HEIGHT + typ.delta());
        let keep = if self.column == column { count } else { 0 };
        self.extent.resize(count, keep, first + px(ROW_GAP), first);
        self.column = column;
        if count <= SMALL_GROUP {
            self.mounted = None;
            return (0..count, px(0.0), px(0.0));
        }
        let max = (self.extent.full() - cap).max(px(0.0));
        let top = if self.initial_bottom { max } else { (-self.handle.offset().y).clamp(px(0.0), max) };
        let margin = px(GROUP_OVERDRAW);
        let range = self.extent.intersecting(top - margin, top + cap + margin);
        let head = self.extent.edge(range.start);
        let tail = self.extent.full() - self.extent.edge(range.end);
        let manual = self.seen.is_some_and(|(seen, _)| (seen - top).abs() > px(0.5));
        let anchor = self.extent.item_at(top);
        if !self.initial_bottom && (!self.following || manual) && range.contains(&anchor) {
            let child = anchor - range.start + usize::from(range.start > 0);
            self.handle.anchor_item(child, top - self.extent.edge(anchor));
            if !manual {
                self.anchor_before_layout = Some(top);
            }
        }
        self.mounted = Some(range.clone());
        (range, head, tail)
    }

    /// Adopt the exact sizes of mounted children. Prepaint already anchored
    /// the offset to their new layout; do not mistake that adjustment for input.
    fn measure_mounted(&mut self) -> bool {
        self.initial_bottom = false;
        let Some(range) = self.mounted.clone() else { return false };
        if self.anchor_before_layout.take().is_some_and(|before| (before + self.handle.offset().y).abs() > px(0.01)) {
            self.pinned = true;
        }
        let mut changed = false;
        for (child, ix) in (usize::from(range.start > 0)..).zip(range) {
            if let Some(bounds) = self.handle.bounds_for_item(child) {
                changed |= self.extent.measure(ix, bounds.size.height).abs() > px(0.01);
            }
        }
        changed
    }

    /// `ScrollFollow.sample`: adopt the painted position, then glide toward
    /// the floor. Returns whether another frame is due.
    fn follow(&mut self) -> bool {
        let floor = self.handle.max_offset().height;
        let offset = self.handle.offset();
        let top = -offset.y;
        let left = floor - top;
        if std::mem::take(&mut self.pinned) {
            self.seen = Some((top, floor));
            return false;
        }
        match self.seen {
            Some((seen, _)) if (seen - top).abs() <= px(0.5) => {}
            // The reader aims at the floor on screen, which may have grown since.
            Some((_, seen_floor)) => self.following = floor.min(seen_floor) - top <= px(1.0),
            None => self.following = left <= px(1.0),
        }
        self.seen = Some((top, floor));
        if !self.following || left <= px(0.5) {
            return false;
        }
        let step = if left <= px(1.0) || super::motion::reduced() {
            left
        } else {
            (left * GLIDE).max(px(1.0))
        };
        self.handle.set_offset(point(offset.x, -(top + step)));
        self.seen = Some((top + step, floor));
        true
    }
}

thread_local! {
    static SCROLLERS: RefCell<HashMap<Rc<str>, Scroller>> = RefCell::default();
    static HOVERED: RefCell<Option<String>> = const { RefCell::new(None) };
    /// When the pointer last entered or left a row, for its glyph fade.
    static TURNED: RefCell<HashMap<String, f64>> = RefCell::default();
}

/// Forget the groups of the conversation being left.
pub(super) fn reset() {
    SCROLLERS.with_borrow_mut(HashMap::clear);
    super::live_mark::reset();
    work_gutter::reset();
}

#[cfg(test)]
pub(super) fn fixture_scroll_handle(key: &str) -> Option<ScrollHandle> {
    SCROLLERS.with_borrow(|all| all.get(key).map(|scroller| scroller.handle.clone()))
}

/// Preserve the inner reader when a transcript derivation appends, inserts or
/// removes members. This runs on a changed transcript, not each drawing frame.
pub(super) fn regroup(before: &[super::chat::ChatLine], after: &[super::chat::ChatLine]) {
    use super::chat::ChatLine;
    SCROLLERS.with_borrow_mut(|all| {
        if all.is_empty() { return; }
        for (ix, line) in after.iter().enumerate() {
            let ChatLine::Summary { key, expanded: true, members: next, .. } = line else { continue };
            let Some(scroller) = all.get_mut(key.as_str()) else { continue };
            let same = |line: &&ChatLine| line.key() == Some(key.as_str());
            if let Some(ChatLine::Summary { members: prev, .. }) = before.get(ix).filter(same).or_else(|| before.iter().find(same)) {
                scroller.rebase_members(prev, next);
            }
        }
    });
}

pub(super) fn near_members(key: &str, count: usize) -> std::ops::Range<usize> {
    SCROLLERS.with_borrow(|all| {
        let Some(scroller) = all.get(key) else { return 0..count.min(12) };
        let handle = &scroller.handle;
        let viewport = handle.bounds();
        let scroll = handle.offset().y;
        if scroller.mounted.is_some() {
            let near = scroller.extent.intersecting(-scroll - px(80.0), -scroll + viewport.size.height + px(80.0));
            return near.start.min(count)..near.end.min(count);
        }
        let mut seen = (0..count).filter(|ix| handle.bounds_for_item(*ix).is_some_and(|bounds| {
            bounds.bottom() + scroll >= viewport.top() - px(80.0)
                && bounds.top() + scroll <= viewport.bottom() + px(80.0)
        }));
        let Some(first) = seen.next() else { return 0..count.min(12) };
        first..seen.last().unwrap_or(first) + 1
    })
}

/// The group members built for the current picture.
pub(super) fn mounted_members(key: &str, count: usize) -> Range<usize> {
    SCROLLERS.with_borrow(|all| all.get(key).and_then(|scroller| scroller.mounted.clone()))
        .map_or(0..count, |range| range.start.min(count)..range.end.min(count))
}

/// Keep a group's inner reader at the title when its body is closed below it.
pub(super) fn pin_member_header(key: &str, ix: usize, inset: Pixels, head_height: Pixels) -> bool {
    SCROLLERS.with_borrow_mut(|all| {
        let Some(scroller) = all.get_mut(key) else { return false };
        let handle = &scroller.handle;
        let Some(bounds) = scroller.bounds_for_item(ix) else { return false };
        let offset = handle.offset();
        let top = handle.bounds().top();
        let head = bounds.top() + inset;
        if head + offset.y + head_height > top {
            return false;
        }
        handle.set_offset(point(offset.x, top - head));
        scroller.pinned = true;
        scroller.following = false;
        true
    })
}

/// Place a group the reader just opened: a running one at its newest row.
pub(super) fn opened(key: &str, running: bool) {
    let scroller = Scroller {
        seen: (!running).then_some((px(0.0), px(0.0))),
        initial_bottom: running,
        ..Scroller::default()
    };
    if running {
        scroller.handle.scroll_to_bottom();
    }
    SCROLLERS.with_borrow_mut(|all| all.insert(Rc::from(key), scroller));
}

fn glyph_seat(typ: Type) -> gpui::Div {
    div().relative().flex().flex_none().items_center().justify_center()
        .size(px(16.0 + typ.delta())).mr(px(6.0))
}

fn glyph_layer(mark: AnyElement) -> gpui::Div {
    div().absolute().inset_0().flex().items_center().justify_center().child(mark)
}

fn work_mark(key: &str, glyph: &'static str, moves: Moves, size: f32, color: Hsla) -> AnyElement {
    if moves == Moves::Running && glyph == think_mark::GLYPH {
        think_mark(SharedString::from(format!("{key}:think")), size, color).into_any_element()
    } else {
        live_mark(key, glyph, moves, size, color).into_any_element()
    }
}

/// Glyph seat: the glyph fades into a chevron while an expandable row is
/// hovered, and an open row keeps its chevron.
pub(super) fn leading(
    key: &str,
    glyph: &'static str,
    open: bool,
    hot: bool,
    expandable: bool,
    color: Hsla,
    typ: Type,
) -> impl IntoElement {
    leading_live(key, glyph, open, hot, expandable, false, color, typ)
}

/// [`leading`] whose glyph moves as `moves` says.
#[allow(clippy::too_many_arguments)]
pub(super) fn leading_live(
    key: &str,
    glyph: &'static str,
    open: bool,
    hot: bool,
    expandable: bool,
    moves: impl Into<Moves>,
    color: Hsla,
    typ: Type,
) -> impl IntoElement {
    let moves = moves.into();
    let size = 14.0 + typ.delta();
    let mark = |glyph| work_mark(key, glyph, moves, size, color);
    let seat = glyph_seat(typ);
    if open || !expandable {
        let glyph = if open { "chevron-up-outline" } else { glyph };
        return seat.child(mark(glyph));
    }
    let turned = TURNED.with_borrow(|turned| turned.get(key).copied());
    let fading = turned.is_some_and(|at| crate::platform::date_now() - at < FADE_MS);
    if !fading || super::motion::reduced() {
        let glyph = if hot { "chevron-down-outline" } else { glyph };
        return seat.child(mark(glyph));
    }
    let fade = |glyph: &'static str, shown: bool| {
        glyph_layer(mark(glyph))
            .with_animation(
                SharedString::from(format!("{key}:{glyph}:{}", turned.unwrap_or_default())),
                Animation::new(Duration::from_millis(FADE_MS as u64)),
                move |glyph, t| glyph.opacity(if shown { t } else { 1.0 - t }),
            )
    };
    seat.child(fade(glyph, !hot))
        .child(fade("chevron-down-outline", hot))
}

pub(super) fn hot(key: &str) -> bool {
    HOVERED.with_borrow(|hovered| hovered.as_deref() == Some(key))
}

/// Text runs take their color at layout, so the row hover is tracked here
/// rather than through a hover style.
pub(super) fn track_hover(key: &str) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    let key = key.to_owned();
    move |hovering, window, _| {
        let changed = HOVERED.with_borrow_mut(|hovered| {
            let ours = hovered.as_deref() == Some(key.as_str());
            if *hovering == ours {
                return false;
            }
            let left = std::mem::replace(hovered, hovering.then(|| key.clone()));
            let now = crate::platform::date_now();
            TURNED.with_borrow_mut(|turned| {
                turned.retain(|_, at| now - *at < FADE_MS);
                turned.extend(left.into_iter().chain([key.clone()]).map(|key| (key, now)));
            });
            true
        });
        if changed {
            window.refresh();
        }
    }
}

fn maybe_shimmer(text: SharedString, running: bool, id: String, cx: &App) -> AnyElement {
    if running {
        shimmer_text(
            text,
            cx.theme().palette.alias_label_shimmer.into(),
            id.into(),
            false,
        )
    } else {
        text.into_any_element()
    }
}

/// A preview line that rises into the place of the one before it.
fn taking_over(
    preview: super::stream::Previewed,
    running: bool,
    id: String,
    cx: &App,
) -> AnyElement {
    let super::stream::Previewed { text, before, share } = preview;
    let (out, into) = crossfade(share);
    div()
        .relative()
        .child(div().opacity(into).child(maybe_shimmer(text, running, id, cx)))
        .when(!before.is_empty() && out > 0.0, |line| {
            line.child(div().absolute().left_0().top_0().opacity(out).child(before))
        })
        .into_any_element()
}

/// Characters of a thought that are drawn. The row fades out before the last.
const THOUGHT_CHARS: usize = 240;

/// The newest line of a thought in a row of its own. One like it takes the
/// letters over that both share, and another one moves up in its place. The
/// line of a closed group keeps [`taking_over`].
fn thought(preview: super::stream::Previewed, running: bool, id: String, cx: &App) -> AnyElement {
    let super::stream::Previewed { mut text, before, share } = preview;
    if let Some((end, _)) = text.char_indices().nth(THOUGHT_CHARS) {
        text = text[..end].to_owned().into();
    }
    let rest = maybe_shimmer(text.clone(), running, format!("{id}:light"), cx);
    let line = morph(id, text).rising().at_rest(rest);
    let light = super::chat::shimmer_light(cx.theme().palette.alias_label_shimmer.into());
    let line = if running { line.lit(light) } else { line };
    #[cfg(test)]
    let line = div().debug_selector(|| "work-thought".into()).child(line);
    div()
        // The first line has no letters to take over.
        .opacity(if before.is_empty() { crossfade(share).1 } else { 1.0 })
        .child(line)
        .into_any_element()
}

/// Opacity of the line that goes and of the one that comes in its place, a
/// little later and more slowly.
fn crossfade(share: f32) -> (f32, f32) {
    (1.0 - cubic_bezier(EASE, share / 0.54), cubic_bezier(EASE, (share - 0.125) / 0.875))
}

/// A one-line preview that fades out only where it reaches the right edge.
fn faded_preview(text: AnyElement, cx: &App) -> gpui::Div {
    let background = Hsla::from(cx.theme().palette.alias_bg_base);
    div().relative().flex_1().flex().min_w_0().overflow_hidden().whitespace_nowrap()
        .child(div().flex_none().child(text))
        .child(div().absolute().right_0().top_0().bottom_0().w(px(48.0)).bg(linear_gradient(
            90.0,
            linear_color_stop(background.alpha(0.0), 0.0),
            linear_color_stop(background, 1.0),
        )))
}

/// A summary that opens what it names, over the oracle's dotted underline.
pub(super) fn link(
    id: String,
    text: AnyElement,
    color: Hsla,
    object: Object,
    open: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .relative()
        .min_w_0()
        .flex_initial()
        .cursor_pointer()
        .text_color(color)
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            let repeated = matches!(event, gpui::ClickEvent::Mouse(click) if click.up.click_count > 1);
            if !repeated && !super::selection::dragged(event) {
                open(window, cx);
            }
        })
        .on_mouse_down(
            gpui::MouseButton::Right,
            super::object_menu::trigger(object),
        )
        .child(text)
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let pixel = px(1.0);
                    let mut x = bounds.left();
                    while x + pixel <= bounds.right() {
                        let dot = gpui::Bounds::new(point(x, bounds.top()), size(pixel, pixel));
                        window.paint_quad(fill(dot, color));
                        x += pixel * 2.0;
                    }
                },
            )
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(3.0))
            .h(px(1.0)),
        )
        .into_any_element()
}

/// Each path keeps its own action; the separators, move sources and ellipsis do not.
fn file_summary(
    key: &str,
    targets: &[ToolRowFileTarget],
    color: Hsla,
    open: impl Fn(&str, &mut Window, &mut App) + 'static,
    menu: impl Fn(&str, &gpui::MouseDownEvent, &mut App) + 'static,
) -> AnyElement {
    let mut line = String::new();
    let mut links = Vec::<(Range<usize>, String)>::new();
    for (index, target) in targets.iter().enumerate() {
        if index > 0 {
            line.push_str(FILE_TARGET_SEPARATOR);
        }
        if let Some(old) = &target.from {
            line.push_str(old);
            line.push_str(FILE_TARGET_MOVE);
        }
        let start = line.len();
        line.push_str(&target.label);
        if let Some(path) = &target.file_path {
            links.push((start..line.len(), path.clone()));
        }
    }

    let source = SharedString::from(line);
    let text = gpui::StyledText::new(source.clone());
    let layout = text.layout().clone();
    let ranges: Vec<_> = links.iter().map(|(range, _)| range.clone()).collect();
    #[cfg(test)]
    file_summary_tests::observe(&layout, &source, ranges.clone());
    if links.is_empty() {
        return truncated(text).flex_initial().into_any_element();
    }
    let links = Rc::new(links);
    let click_targets = links.clone();
    let menu_layout = layout.clone();
    let menu_source = source.clone();
    let text = InteractiveText::new(SharedString::from(format!("{key}:paths")), text)
        .click_slop(super::selection::click_slop())
        .on_click(ranges.clone(), move |index, window, cx| {
            if let Some((_, path)) = click_targets.get(index) {
                cx.stop_propagation();
                open(path, window, cx);
            }
        });
    truncated(text)
        .debug_selector(|| "tool-file-summary".into())
        .relative()
        .flex_initial()
        .on_mouse_down(gpui::MouseButton::Right, move |event, _, cx| {
            if let Ok(index) = menu_layout.index_for_position(event.position)
                && menu_layout.visible_prefix_len(&menu_source, FILE_SUMMARY_ELLIPSIS).is_some_and(|end| index < end)
                && let Some((_, path)) = links.iter().find(|(range, _)| range.contains(&index))
            {
                menu(path, event, cx);
            }
        })
        .child(canvas(|_, _, _| {}, move |bounds, _, window, _| {
            let Some(visible) = layout.visible_prefix_len(&source, FILE_SUMMARY_ELLIPSIS) else { return };
            let pixel = px(1.0);
            for range in &ranges {
                for span in layout.range_bounds(range.start..range.end.min(visible)) {
                    let y = span.bottom() - px(4.0);
                    let mut x = span.left().max(bounds.left());
                    let right = span.right().min(bounds.right());
                    while x + pixel <= right {
                        window.paint_quad(fill(gpui::Bounds::new(point(x, y), size(pixel, pixel)), color));
                        x += pixel * 2.0;
                    }
                }
            }
        }).absolute().size_full())
        .into_any_element()
}

/// Summary of a tool row, with its links.
fn tool_summary(
    key: &str,
    view: &View,
    summary: SharedString,
    running: bool,
    color: Hsla,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let open = |path: &str, line: Option<u64>| {
        let (hero, path) = (hero.clone(), path.to_owned());
        move |window: &mut Window, cx: &mut App| {
            let path = path.clone();
            let _ = hero.update(cx, |hero, cx| {
                hero.open_workspace_file(path, line, window, cx);
            });
        }
    };
    let text = |text: SharedString| {
        if running {
            truncated(maybe_shimmer(text, true, format!("{key}:summary"), cx)).into_any_element()
        } else {
            let styled = gpui::StyledText::new(text.clone());
            #[cfg(test)]
            file_summary_tests::observe(styled.layout(), &text, vec![0..text.len()]);
            truncated(styled).into_any_element()
        }
    };
    match &view.link {
        Link::File { path, line } => link(
            format!("{key}:file"),
            text(summary),
            color,
            Object::File(path.clone()),
            open(path, *line),
        ),
        Link::Url(url) => {
            let url = url.clone();
            let object = Object::Url(url.clone());
            link(
                format!("{key}:url"),
                text(summary),
                color,
                object,
                move |_, _| {
                    super::account::open_url(&url);
                },
            )
        }
        Link::Files(targets) if view.state == ToolRowState::Ok && !running => {
            let hero = hero.clone();
            file_summary(key, targets, color, move |path, window, cx| {
                let _ = hero.update(cx, |hero, cx| hero.open_workspace_file(path.to_owned(), None, window, cx));
            }, |path, event, cx| super::object_menu::open(Object::File(path.to_owned()), event, cx))
        }
        Link::Files(_) => truncated(maybe_shimmer(summary, running, format!("{key}:summary"), cx))
            .debug_selector(|| "tool-file-summary".into())
            .flex_initial()
            .into_any_element(),
        Link::None => truncated(maybe_shimmer(
            summary,
            running,
            format!("{key}:summary"),
            cx,
        ))
        .flex_initial()
        .when(
            view.exit.is_none() && view.state == ToolRowState::Error,
            |text| text.text_color(p.alias_state_error_primary),
        )
        .when(view.state == ToolRowState::Stopped, |text| {
            text.text_color(p.alias_state_warn_label)
        })
        .into_any_element(),
    }
}

/// Exit badge, size and changed-line counts after a tool row's summary.
fn tool_trailing(view: &View, lit: bool, cx: &App) -> Vec<AnyElement> {
    let p = cx.theme().palette;
    let mut out = Vec::new();
    if let Some(exit) = &view.exit {
        out.push(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(5.0))
                .ml(px(8.0))
                .px(px(8.0))
                .py(px(1.0))
                .rounded_full()
                .bg(p.alias_bg_module_platform)
                .text_size(px(11.0))
                .line_height(px(17.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_secondary)
                .child(
                    div()
                        .size(px(4.0))
                        .rounded_full()
                        .bg(p.alias_state_error_primary),
                )
                .child(exit.clone())
                .into_any_element(),
        );
    }
    if let Some(suffix) = &view.suffix {
        out.push(
            div()
                .flex_none()
                .ml(px(4.0))
                .whitespace_nowrap()
                .debug_selector(|| "tool-summary-size".into())
                .child(suffix.clone())
                .into_any_element(),
        );
    }
    let paths = matches!(&view.link, Link::Files(_));
    if view.totals.is_some() || paths {
        let count = |text: String, color: gpui::Rgba| {
            div().when(lit, |count| count.text_color(color)).child(text)
        };
        out.push(
            div()
                .flex()
                .flex_none()
                .gap(px(6.0))
                .ml(px(10.0))
                .debug_selector(|| "tool-summary-counts".into())
                .font_family(cx.theme().typography.code_family.clone())
                .text_size(px(11.0))
                // Leave room for the usual totals before they arrive. Larger
                // counts may still take their natural width.
                .when(paths, |seat| seat.min_w(px(76.0)))
                .when_some(view.totals, |seat, (added, removed)| seat
                    .child(count(format!("+{added}"), p.alias_state_success_primary))
                    .child(count(format!("\u{2212}{removed}"), p.alias_state_error_primary)))
                .into_any_element(),
        );
    }
    out
}

/// The dot between a row's title and its details.
fn separator(cx: &App) -> AnyElement {
    div()
        .flex_none()
        .size(px(2.0))
        .mx(px(8.0))
        .rounded_full()
        .bg(cx.theme().palette.alias_label_caption)
        .into_any_element()
}

/// A retiring body does not reserve space or keep its old hit targets.
pub(super) fn disclosure_body(body: impl IntoElement, mode: Disclosure) -> AnyElement {
    if mode == Disclosure::Closing {
        div().absolute().top(gpui::relative(1.0)).left_0().right_0()
            .child(gpui::unselectable(body))
            .child(div().absolute().inset_0().occlude())
            .into_any_element()
    } else {
        body.into_any_element()
    }
}

/// `ModelRetryItem`: the attempt, its countdown, and why the last one failed.
#[allow(clippy::too_many_arguments)]
pub(super) fn retry(
    key: &str,
    notice: &Notice,
    open: bool,
    grouped: bool,
    failure: [gpui::StyledText; 2],
    typ: Type,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let Notice::Retry {
        retry,
        max,
        delay_ms,
        code,
        deadline_ms,
        started,
        cancelled,
        in_flight,
        failed,
        turn,
        step,
        ..
    } = notice
    else {
        return div().into_any_element();
    };
    let p = cx.theme().palette;
    let waiting = !*started && !*cancelled;
    // One retrying state from the delay through the request, so the label
    // does not flip between two attempts.
    let retrying = waiting || *in_flight;
    let label = cx.t(
        "chat",
        if retrying {
            "message.retry.active"
        } else if *cancelled {
            "message.retry.cancelled"
        } else {
            "message.retry.started"
        },
    );
    let left = if waiting {
        *deadline_ms as f64 - crate::platform::date_now()
    } else {
        *delay_ms
    };
    let seconds = ((left / 1000.0).ceil() as i64).max(1).to_string();
    let maximum = max.map_or_else(|| "∞".to_owned(), |max| max.to_string());
    let title = cx.t_with(
        "chat",
        "message.retry.title",
        &[
            ("label", label.as_ref()),
            ("retry", &retry.to_string()),
            ("maximum", &maximum),
        ],
    );
    let glyph = if code == "EMPTY_RESPONSE" {
        "warning-outline"
    } else if *failed {
        "wifi-off-outline"
    } else {
        "wifi-outline"
    };
    let hot = hot(key);
    let color = if hot {
        p.alias_label_secondary
    } else {
        p.alias_label_tertiary
    };
    let size = if grouped { typ.body } else { typ.secondary() };
    let group = SharedString::from(format!("{key}:retry-scope"));
    let toggle = (key.to_owned(), hero.clone());
    let disclosure = super::stream::of(hero, cx).unwrap_or_default().disclosure(key, open);
    div()
        .group(group.clone())
        .relative()
        .flex()
        .flex_col()
        .child(gpui::unselectable(
            div()
                .id(SharedString::from(key.to_owned()))
                .flex()
                .items_center()
                .on_hover(track_hover(key))
                .h(px(HEADER_HEIGHT + typ.delta()))
                .text_size(px(size))
                .line_height(px(HEADER_HEIGHT + typ.delta()))
                .text_color(color)
                .cursor_pointer()
                .on_click(move |event, _, cx| {
                    if super::selection::dragged(event) {
                        return;
                    }
                    let (key, hero) = toggle.clone();
                    let _ = hero.update(cx, |hero, cx| hero.toggle_turn(key, cx));
                })
                .child(leading_live(key, glyph, open, hot, true, retrying, color.into(), typ))
                .child(div().min_w_0().child(maybe_shimmer(
                    title,
                    retrying,
                    format!("{key}:title"),
                    cx,
                )))
                .when(!open, |row| {
                    row.child(separator(cx)).child(
                        div()
                            .flex_none()
                            .text_color(p.alias_label_tertiary)
                            .child(cx.t_with(
                                "chat",
                                "message.retry.countdown",
                                &[("seconds", &seconds)],
                            )),
                    )
                }),
        ))
        .when(disclosure != Disclosure::Closed, |column| {
            let label = cx.t("chat", "message.retry.inspect");
            let body = div().flex().flex_col()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .mt(px(2.0))
                        .text_size(px(typ.secondary()))
                        .line_height(px(typ.secondary() + 5.0))
                        .text_color(p.alias_label_tertiary)
                        .children(failure.map(|line| div().w_full().min_w_0().child(line))),
                )
                .child(super::tool_cards::inspect_pill(
                    key,
                    group,
                    InspectTarget::Request {
                        turn: *turn,
                        step: *step,
                    },
                    label,
                    hero,
                    cx,
                ));
            let body = work_gutter::body(body, key, typ, true, open.then_some(hero), cx);
            column.child(disclosure_body(body, disclosure))
        })
        .into_any_element()
}

/// A step's row, or a plugin's own view of the call it made.
pub(super) fn row(member: &Member, typ: Type, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    let call = member.step.call.as_ref().filter(|call| {
        matches!(member.seat, Seat::Row | Seat::Own) && super::plugin_bridge::takes_tool_call(typ.session, call.name())
    });
    let row = stock_row(member, typ, hero, cx);
    let row = match call {
        Some(call) if call.access() == super::tool_call::ResultAccess::Present => {
            super::plugin_bridge::tool_call(&call.for_plugin(&member.key), row)
        }
        Some(call) if call.access() == super::tool_call::ResultAccess::Evicted => {
            div().relative().child(row).child(super::history::fetch_when_visible(call, hero)).into_any_element()
        }
        None => row,
        _ => row,
    };
    nest(row, member, typ, hero, cx)
}

/// `DisclosureRow` with a Think or tool body below it when open.
fn stock_row(member: &Member, typ: Type, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let Member {
        key,
        step,
        expanded,
        seat,
        ..
    } = member;
    match seat {
        Seat::Program {
            sub_calls,
            collapsible,
        } => {
            if let Some(call) = &step.call {
                let row = program_row(
                    key,
                    call,
                    sub_calls,
                    *expanded,
                    *collapsible,
                    typ,
                    hero,
                    cx,
                );
                return row;
            }
        }
        Seat::Omitted {
            program,
            hidden,
            total,
        } => return omission_row(key, program, *hidden, *total, typ, hero, cx),
        Seat::Row | Seat::Own => {}
    }
    if let Some(card) = step
        .call
        .as_ref()
        .and_then(|call| super::cordis_cards::card(key, call, *expanded, typ, hero, cx))
    {
        return card;
    }
    if let Some(row) = step
        .call
        .as_ref()
        .and_then(|call| super::codex::image_row::row(key, call, *expanded, typ, hero, cx))
    {
        return row;
    }
    let view = step.call.as_ref().map(|call| call.head(cx));
    let context = step.context.as_ref().map(|context| context.head(cx));
    let expandable = match (&view, &context) {
        (Some(view), _) => view.expandable,
        (None, Some(context)) => context.expandable,
        (None, None) => step.detail.is_some(),
    };
    let open = *expanded && expandable;
    let (title, glyph, summary) = match (&view, &step.notice) {
        (Some(view), _) => (
            view.title.clone(),
            view.glyph,
            view.open_summary
                .clone()
                .filter(|_| open)
                .unwrap_or_else(|| view.summary.clone()),
        ),
        (None, Some(notice)) => {
            let (ns, title) = notice.title();
            (cx.t(ns, title), notice.glyph(), notice_summary(notice, cx))
        }
        (None, None) if let Some(context) = &context => (
            context.title.clone(),
            context.glyph,
            SharedString::default(),
        ),
        (None, None) => {
            let title = match activity::row_title(step) {
                Some((ns, title)) => cx.t(ns, title),
                None => step.tool.clone().unwrap_or_default(),
            };
            (title, step.kind.glyph(), step.summary.clone())
        }
    };
    let thinking = step.kind == StepKind::Thinking;
    let running = step.awaiting_result || step.streaming;
    // An open Think row shows its whole text below instead of a preview.
    let summary = if thinking && open {
        SharedString::default()
    } else {
        summary
    };
    let rows = super::stream::of(hero, cx);
    let mut newest = None;
    let summary = match &rows {
        Some(rows) if thinking && !open => {
            let preview = rows.preview(key, summary, running);
            newest = (running || preview.share < 1.0).then(|| preview.clone());
            preview.text
        }
        Some(rows) => rows.line(key, "summary", summary, running),
        None => summary,
    };
    let moves = if step.context.is_some() || step.notice.is_some() {
        on_arrival(key, hero, cx)
    } else {
        running.into()
    };
    let hot = hot(key);
    let color = if hot {
        p.alias_label_secondary
    } else {
        p.alias_label_tertiary
    };
    let header = div()
        .id(SharedString::from(key.clone()))
        .flex()
        .items_center()
        .overflow_hidden()
        .on_hover(track_hover(key))
        .h(px(HEADER_HEIGHT + typ.delta()))
        .text_size(px(typ.secondary()))
        .line_height(px(HEADER_HEIGHT + typ.delta()))
        .text_color(color)
        .when(expandable, |row| {
            let (key, hero) = (key.clone(), hero.clone());
            row.cursor_pointer().on_click(move |event, _, cx| {
                if super::selection::dragged(event) {
                    return;
                }
                let key = key.clone();
                let _ = hero.update(cx, |hero, cx| hero.toggle_turn(key, cx));
            })
        })
        .child(leading_live(
            key,
            glyph,
            open,
            hot,
            expandable,
            moves,
            color.into(),
            typ,
        ))
        .child(
            div()
                .flex_none()
                .when(view.as_ref().is_some_and(|view| view.strong_title), |row| {
                    row.font_weight(FontWeight::MEDIUM)
                })
                .child(gpui::unselectable(maybe_shimmer(title, running, format!("{key}:title"), cx))),
        )
        .children(
            context
                .iter()
                .flat_map(|context| context.details.iter().enumerate())
                .flat_map(|(ix, detail)| {
                    // Only the account after the producer's name gives way.
                    let detail = truncated(detail.clone());
                    [
                        separator(cx),
                        if ix == 0 {
                            detail.flex_none()
                        } else {
                            detail.flex_initial()
                        }
                        .text_color(p.alias_label_tertiary)
                        .map(gpui::unselectable)
                        .into_any_element(),
                    ]
                }),
        )
        .when(!summary.is_empty(), |row| {
            row.child(separator(cx)).child(if let Some(view) = &view {
                tool_summary(key, view, summary, running, color.into(), hero, cx)
            } else if step.streaming || newest.is_some() {
                faded_preview(match newest {
                    Some(preview) => thought(preview, running, format!("{key}:summary"), cx),
                    None => maybe_shimmer(summary, true, format!("{key}:summary"), cx),
                }, cx)
                    .into_any_element()
            } else {
                truncated(summary)
                    .flex_initial()
                    .when(step.error, |text| {
                        text.text_color(p.alias_state_error_primary)
                    })
                    .into_any_element()
            })
        })
        .when_some(view.as_ref(), |row, view| {
            row.children(tool_trailing(view, open || hot, cx).into_iter().map(gpui::unselectable))
        });
    let group = SharedString::from(format!("{key}:call"));
    let disclosure = rows.as_ref().map_or(Disclosure::Closed, |rows| rows.disclosure(key, open));
    let mut own_frame = false;
    let body = if disclosure == Disclosure::Closed {
        if let Some(call) = &step.call {
            call.release_body();
            if let Some(rows) = &rows {
                rows.release_tool_body(key);
            }
        }
        None
    } else if let Some(call) = &step.call && call.access() != super::tool_call::ResultAccess::Present {
        Some(super::history::unavailable_body(key, call, hero, cx))
    } else if let Some(call) = &step.call {
        let body_view = call.view(cx);
        own_frame = matches!(body_view.body, Some(super::tool_call::Body::Ask(_) | super::tool_call::Body::Diff { .. }));
        let body = super::tool_cards::body(key, group.clone(), &body_view, call.call_id(), typ, hero, cx);
        if let Some(rows) = &rows {
            rows.keep_tool_body(key, call);
        }
        body
    } else if let Some(context) = &step.context {
        Some(context.body(key, 22.0 + typ.delta(), cx))
    } else {
        step.detail.as_ref().map(|detail| {
            let pace = rows.as_ref().and_then(|rows| rows.document(key, "detail", detail, running));
            // The experimental CoT client replaces the reasoning body with the
            // translation toolbar and the translated or original Markdown.
            let body = if thinking {
                super::cot_translation::body(key, detail, running, pace.as_ref(), hero, cx)
            } else {
                super::md::render_compact(detail, key, !running, pace.as_ref(), cx)
            };
            div()
                .pl(px(22.0 + typ.delta()))
                .py(px(4.0))
                .min_w_0()
                .whitespace_normal()
                .text_size(px(typ.secondary()))
                .line_height(px(typ.secondary() + 7.0))
                .text_color(p.alias_label_tertiary)
                .child(body)
                .into_any_element()
        })
    };
    let body = body.map(|body| if own_frame {
        body
    } else {
        work_gutter::body(body, key, typ, view.is_some(), open.then_some(hero), cx)
    });
    let body = body.map(|body| {
        let Some(rows) = rows.filter(|_| view.is_some() && disclosure == Disclosure::Open) else { return body };
        let key = key.to_owned();
        // The group may itself be beyond the outer viewport. Keep a mounted
        // card's measured shape but release its model when no longer near it.
        div().relative().child(body).child(canvas(|_, _, _| {}, move |bounds, _, window, _| {
            let sight = window.sight();
            if bounds.bottom() < sight.top() - sight.size.height || bounds.top() > sight.bottom() + sight.size.height {
                rows.release_tool_body(&key);
            }
        }).absolute().inset_0()).into_any_element()
    });
    let row = div().group(group).relative().flex().flex_col();
    let row = row.when_some(step.call.as_ref().filter(|call| {
        open && call.access() == super::tool_call::ResultAccess::Evicted
    }), |row, call| row.child(super::history::fetch_when_visible(call, hero)));
    let row = match body {
        // Think text is uncapped; its header stays reachable.
        Some(body) if thinking && open => row.child(super::sticky::sticky(
            header.bg(p.alias_bg_base).block_mouse_except_scroll(),
            body,
        )),
        body => row.child(header).children(body.map(|body| disclosure_body(body, disclosure))),
    };
    row.into_any_element()
}

/// `ProgramCallRow`: what a program's sub-calls do, their count, its
/// description and a failed or stopped state.
#[allow(clippy::too_many_arguments)]
fn program_row(
    key: &str,
    call: &super::tool_call::ToolCall,
    sub_calls: &[String],
    expanded: bool,
    collapsible: bool,
    typ: Type,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    use super::program_call::{Detail, Title, program_head};
    let p = cx.theme().palette;
    let (state, description, denial) = call.program_parts(cx);
    let names: Vec<&str> = sub_calls.iter().map(String::as_str).collect();
    let head = program_head(state, &description, denial, &names);
    let open = expanded && head.expandable;
    let toggles = head.expandable && collapsible;
    let hot = hot(key);
    let color = if hot {
        p.alias_label_secondary
    } else {
        p.alias_label_tertiary
    };
    let locale = cx.global::<dsh_ui_prelude::Catalog>().locale().code();
    let shimmer = |text: SharedString, id: &str| {
        maybe_shimmer(text, head.running, format!("{key}:{id}"), cx)
    };
    let title = match &head.title {
        Title::Generic => div()
            .flex_none()
            .child(shimmer(cx.t("conversation", "tool.title.generic"), "title")),
        Title::Activity(activity) => div().flex_none().child(shimmer(
            super::program_call::copy(locale, activity.title_key()).into(),
            "title",
        )),
        Title::Description(text) => truncated(shimmer(text.clone().into(), "title"))
            .flex_initial()
            .text_size(px(typ.secondary())),
    };
    let detail = head.detail.as_ref().map(|detail| {
        let (text, tone) = match detail {
            Detail::Failed => (cx.t("conversation", "row.failed"), p.alias_state_error_primary),
            Detail::Denied(text) => (text.clone().into(), p.alias_state_error_primary),
            Detail::Stopped => (cx.t("conversation", "row.stopped"), p.alias_state_warn_label),
        };
        div()
            .flex_none()
            .whitespace_nowrap()
            .text_color(tone)
            .child(shimmer(text, "detail"))
    });
    div()
        .id(SharedString::from(key.to_owned()))
        .flex()
        .items_center()
        .overflow_hidden()
        .on_hover(track_hover(key))
        .h(px(HEADER_HEIGHT + typ.delta()))
        .text_size(px(typ.secondary()))
        .line_height(px(HEADER_HEIGHT + typ.delta()))
        .text_color(color)
        .when(toggles, |row| {
            let (key, hero) = (key.to_owned(), hero.clone());
            row.cursor_pointer().on_click(move |event, _, cx| {
                if super::selection::dragged(event) {
                    return;
                }
                let key = key.clone();
                let _ = hero.update(cx, |hero, cx| hero.toggle_turn(key, cx));
            })
        })
        .child(leading_live(
            key,
            head.glyph,
            open && toggles,
            hot,
            toggles,
            head.running,
            color.into(),
            typ,
        ))
        .child(gpui::unselectable(title))
        .when_some(head.count, |row, count| {
            row.child(gpui::unselectable(
                div()
                    .flex_none()
                    .ml(px(5.0))
                    .text_color(p.alias_label_caption)
                    .child(shimmer(format!("×{count}").into(), "count")),
            ))
        })
        .when_some(head.description.clone(), |row, description| {
            row.child(separator(cx))
                .child(truncated(shimmer(description.into(), "summary")).flex_initial())
        })
        .when_some(detail, |row, detail| row.child(separator(cx)).child(gpui::unselectable(detail)))
        .into_any_element()
}

/// The omission row under a program's first sub-calls; pressing it lists
/// twice as many.
fn omission_row(
    key: &str,
    program: &str,
    hidden: usize,
    total: usize,
    typ: Type,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let locale = cx.global::<dsh_ui_prelude::Catalog>().locale().code();
    let label = super::program_call::copy(locale, "row.subCallsOmitted")
        .replace("{count}", &hidden.to_string());
    let hot = hot(key);
    let color = if hot {
        p.alias_label_secondary
    } else {
        p.alias_label_tertiary
    };
    let program = program.to_owned();
    let owner = hero.clone();
    div()
        .id(SharedString::from(key.to_owned()))
        .flex()
        .items_center()
        .h(px(HEADER_HEIGHT + typ.delta()))
        .text_size(px(typ.secondary()))
        .line_height(px(HEADER_HEIGHT + typ.delta()))
        .text_color(color)
        .rounded(px(dsh_ui_prelude::metrics::radius::SM))
        .cursor_pointer()
        .on_hover(track_hover(key))
        .on_click(move |_, _, cx| {
            let _ = owner.update(cx, |hero, cx| hero.reveal_program(&program, total, cx));
        })
        .child(leading_live(
            key,
            "ellipsis-outline",
            false,
            false,
            false,
            on_arrival(key, hero, cx),
            color.into(),
            typ,
        ))
        .child(gpui::unselectable(truncated(label)))
        .into_any_element()
}

/// How the glyph of the row `key` moves, which never runs.
pub(super) fn on_arrival(key: &str, hero: &WeakEntity<Hero>, cx: &App) -> Moves {
    Moves::on_arrival(super::stream::of(hero, cx).and_then(|rows| rows.came(key)))
}

/// A row under `depth` dispatching calls, behind their guide line.
fn nest(row: AnyElement, member: &Member, typ: Type, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    let depth = member.depth;
    if depth == 0 {
        return row;
    }
    if !member.guides.is_empty() {
        let inset = work_gutter::width(typ);
        return div().relative().pl(inset * depth as f32).pt(px(ROW_GAP)).child(row)
            .children(member.guides.iter().map(|guide| work_gutter::segment(
                &guide.key, &member.key, inset * guide.depth as f32, typ, guide.collapsible.then_some(hero), cx,
            )))
            .into_any_element();
    }
    // Nested rows carry their gap inside the guide border, so the line stays
    // continuous from row to row.
    div()
        .ml(px(22.0 * depth as f32))
        .pl(px(8.0))
        .pt(px(ROW_GAP))
        .border_l(dsh_ui_prelude::components::hairline())
        .border_color(cx.theme().palette.alias_border_l2)
        .child(row)
        .into_any_element()
}

/// Everything a group row draws.
pub(super) struct Group<'a> {
    pub(super) key: &'a str,
    /// Ranked finished activities; a running group shows `live` instead.
    pub(super) kinds: &'a [StepKind],
    pub(super) live: Option<&'a LiveTitle>,
    pub(super) expanded: bool,
    pub(super) members: &'a [Member],
    pub(super) selection_row: Option<usize>,
}

/// `processTitle`: what a group's finished work was.
fn done_title(kinds: &[StepKind], cx: &App) -> String {
    let locale = cx.global::<dsh_ui_prelude::Catalog>().locale().code();
    let labels: Vec<String> = kinds
        .iter()
        .map(|kind| match kind {
            StepKind::Computer => super::computer_use::group_title(locale, true).to_owned(),
            kind => cx.t("chat", &kind.done_label_key()).to_string(),
        })
        .collect();
    activity::compose_labels(&labels, |key, args| {
        cx.t_with("chat", key, args).to_string()
    })
}

/// `ChatGroupSeat`: the group's title, then its members in a capped scroller.
pub(super) fn group(
    group: &Group<'_>,
    typ: Type,
    viewport_height: Pixels,
    column: f32,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let locale = cx.global::<dsh_ui_prelude::Catalog>().locale().code();
    let next = match group.live {
        Some(live) => {
            let label = if live.kind == StepKind::Computer {
                super::computer_use::group_title(locale, false).into()
            } else if live
                .done
                .first()
                .is_some_and(|kind| !matches!(kind, StepKind::Context | StepKind::Thinking))
            {
                let title = done_title(&live.done, cx);
                cx.t_with(
                    "chat",
                    "message.stepProcess.thinkingNext",
                    &[("title", &title)],
                )
            } else {
                cx.t("chat", &live.kind.live_label_key(live.preparing))
            };
            let pausing = live.preparing
                || matches!(live.kind, StepKind::Thinking | StepKind::Context | StepKind::Notice | StepKind::SystemPrompt);
            HeadingText { label, glyph: live.kind.glyph(), detail: live.detail.clone(), pausing }
        }
        None => {
            let label = done_title(group.kinds, cx);
            let glyph = group.kinds.first().map_or("sparkle", |kind| kind.glyph());
            HeadingText { label: label.into(), glyph, detail: SharedString::default(), pausing: false }
        }
    };
    let running = group.live.is_some();
    let rows = super::stream::of(hero, cx).unwrap_or_default();
    let Heading { id, text: HeadingText { label, glyph, detail, .. }, due, swap, before, .. } =
        rows.heading(group.key, next, running);
    let disclosure = rows.disclosure(group.key, group.expanded);
    let preview = running.then(|| rows.preview(group.key, detail, true))
        .filter(|p| !p.text.is_empty() || !p.before.is_empty());
    let hot = hot(&id);
    let color = if hot {
        p.alias_label_secondary
    } else {
        p.alias_label_tertiary
    };
    let mark = if let Some((before, spent)) = swap.filter(|_| !group.expanded && !hot) {
        let size = 14.0 + typ.delta();
        let out = cubic_bezier(EASE_OUT, spent / 0.24);
        let into = cubic_bezier(COMES, (spent - 0.08) / 0.42);
        glyph_seat(typ)
            .child(glyph_layer(icon(before).size(size * (1.0 - 0.3 * out)).color(color).into_any_element()).opacity(1.0 - out))
            .child(glyph_layer(work_mark(&id, glyph, running.into(), size * (0.7 + 0.3 * into), color.into())).opacity(into))
            .child(canvas(|_, _, _| {}, |_, _, window, _| window.request_frame_here()).absolute().inset_0())
            .into_any_element()
    } else {
        leading_live(&id, glyph, group.expanded, hot, true, running, color.into(), typ).into_any_element()
    };
    let title = truncated(maybe_shimmer(label.clone(), running, format!("{id}:shimmer"), cx));
    let title = if super::motion::reduced() {
        title.into_any_element()
    } else {
        // The titles of a running group change by words, and the finished one
        // takes the letters of the last over.
        let title = morph(format!("{id}:label"), label).at_rest(title);
        if running {
            title.by_words(super::chat::shimmer_light(p.alias_label_shimmer.into())).into_any_element()
        } else {
            title.into_any_element()
        }
    };
    let separator = cx.t("chat", "message.turnProcess.separator");
    let separated = |text: SharedString| if text.is_empty() {
        text
    } else {
        format!("{separator}{text}").into()
    };
    // A longer title that leaves needs the room of the whole row.
    let full = preview.is_some() || before.is_some();
    // The detail goes where it stood and comes where the new title ends.
    let (out, into) = before.as_ref().map_or((0.0, 1.0), |(_, spent)| {
        (1.0 - cubic_bezier(EASE_IN, spent / 0.24), cubic_bezier(EASE_OUT, (spent - 0.11) / 0.42))
    });
    let line = div()
        .relative()
        .flex()
        .items_center()
        .min_w_0()
        .when(full, |line| line.flex_1())
        .child(
            div()
                .flex()
                .items_center()
                .min_w_0()
                .when(full, |line| line.flex_1())
                // Words that go may stand to the right of a shorter new title.
                .child(div().min_w_0().when(!running, |title| title.overflow_hidden()).child(title))
                .when_some(preview, |row, preview| {
                    let Previewed { text, before, share } = preview;
                    let preview = Previewed { text: separated(text), before: separated(before), share };
                    let detail = faded_preview(taking_over(preview, true, format!("{id}:detail"), cx), cx).opacity(into);
                    #[cfg(test)]
                    let detail = detail.debug_selector(|| "work-group-detail".into());
                    row.child(detail)
                }),
        )
        .when_some(before, |line, (before, _)| {
            line.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(div().flex_none().opacity(0.0).child(before.label))
                    .child(faded_preview(div().child(separated(before.detail)).into_any_element(), cx).opacity(out)),
            )
            .child(canvas(|_, _, _| {}, |_, _, window, _| window.request_frame_here()).absolute().inset_0())
        });
    let header = div()
        .id(ElementId::from(id.clone()))
        .on_hover(track_hover(&id))
        .relative()
        .flex()
        .items_center()
        .max_w_full()
        .when(full, |row| row.w_full())
        .text_size(px(typ.body))
        .line_height(px(typ.body + 10.0))
        .text_color(color)
        .cursor_pointer()
        .on_click({
            let (key, hero, open) = (group.key.to_owned(), hero.clone(), group.expanded);
            move |event, _, cx| {
                if super::selection::dragged(event) {
                    return;
                }
                if !open && disclosure != Disclosure::Closing {
                    opened(&key, running);
                }
                let key = key.clone();
                let _ = hero.update(cx, |hero, cx| hero.toggle_turn(key, cx));
            }
        })
        .child(mark)
        .child(line)
        .when_some(due, |row, due| {
            // Rebuild the heading when the hold ends, even without a stream
            // update or an animated glyph asking for another frame.
            row.child(canvas(|_, _, _| {}, move |_, _, window, _| {
                window.paint_live(due, |_| {}, Rc::new(|_, _, _| None));
            }).absolute().inset_0())
        })
        .when(group.kinds == [StepKind::Context], |row| {
            row.child(
                canvas(
                    |bounds, _, _| bounds,
                    |_, bounds, _, _| crate::diagnostics::set_injected_context_bounds(bounds),
                )
                .absolute()
                .inset_0(),
            )
        });
    #[cfg(test)]
    let header = header.debug_selector(|| "work-group-heading".into());
    let closing = rows.closing_members(group.key);
    let body = match disclosure {
        Disclosure::Open => Some(scroll_box(group, typ, viewport_height, column, hero, cx)),
        Disclosure::Closing => closing.as_deref().map(|members| {
            let group = Group { members, ..*group };
            let body = scroll_box(&group, typ, viewport_height, column, hero, cx);
            disclosure_body(body, disclosure)
        }),
        Disclosure::Closed => {
            SCROLLERS.with_borrow_mut(|all| all.remove(group.key));
            None
        }
    };
    div()
        .relative()
        .flex()
        .flex_col()
        .child(gpui::unselectable(div().flex().child(header)))
        .children(body)
        .into_any_element()
}

#[cfg(test)]
#[path = "steps/file_summary_tests.rs"]
mod file_summary_tests;

#[cfg(test)]
pub(super) use file_summary_tests::observe as observe_path_ink;

#[cfg(test)]
mod heading_tests {
    use super::*;
    use super::super::{chat::ChatLine, stream::Change};
    use gpui::{AppContext, Context, Entity, Render, TestAppContext};

    thread_local! {
        pub(super) static DRAWN_BODY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        pub(super) static MEMBER_PASSES: std::cell::Cell<Option<[usize; 3]>> = const { std::cell::Cell::new(None) };
        pub(super) static EDGES: std::cell::Cell<Option<[bool; 2]>> = const { std::cell::Cell::new(None) };
    }

    pub(super) fn count_member(phase: usize) {
        if let Some(mut count) = MEMBER_PASSES.get() {
            count[phase] += 1;
            MEMBER_PASSES.set(Some(count));
        }
    }

    struct Work {
        hero: Entity<Hero>,
        line: ChatLine,
    }

    impl Render for Work {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let rows = self.hero.read(cx).turn.moving_rows.clone();
            rows.begin_frame();
            let ChatLine::Summary { key, kinds, live, expanded, members, .. } = &self.line else {
                unreachable!();
            };
            let width = f32::from(window.viewport_size().width);
            let body = group(
                &Group { key, kinds, live: live.as_ref(), expanded: *expanded, members, selection_row: None },
                Type { body: 14.0, session: Some("test-work") },
                px(300.0),
                width,
                &self.hero.downgrade(),
                cx,
            );
            rows.seat_following(key, body, width, *expanded && rows.children_moving(members))
        }
    }

    fn line(key: &str, live: Option<LiveTitle>, kinds: Vec<StepKind>) -> ChatLine {
        ChatLine::Summary {
            key: key.into(), history_span: None, top: 0.0, kinds, live, expanded: false, members: Vec::new(),
        }
    }

    fn init(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
    }

    #[gpui::test]
    fn saving_the_turn_morphs_the_group_heading_without_a_jump(cx: &mut TestAppContext) {
        init(cx);
        dsh_ui_prelude::surface::set_reduced_motion(|| false);
        let (view, cx) = cx.add_window_view(|window, cx| Work {
            hero: cx.new(|cx| Hero::new(window, cx)),
            line: line("turn:7:step:0:group", Some(LiveTitle {
                kind: StepKind::Thinking, preparing: false, detail: "".into(), done: Vec::new(),
            }), Vec::new()),
        });
        let width = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            });
            cx.debug_bounds("work-group-heading").expect("the group heading").size.width
        };
        let before = width(cx);
        view.update(cx, |view, cx| {
            let next = line("saved:step:0:group", None, vec![StepKind::Read, StepKind::Search, StepKind::Edit]);
            view.hero.read(cx).turn.moving_rows.update(
                std::slice::from_ref(&view.line), std::slice::from_ref(&next), Change::Arrived,
            );
            view.line = next;
            cx.notify();
        });
        let first = width(cx);
        view.update(cx, |view, cx| {
            view.line = line("unseen:step:0:group", None, vec![StepKind::Read, StepKind::Search, StepKind::Edit]);
            cx.notify();
        });
        let settled = width(cx);
        dsh_ui_prelude::surface::set_reduced_motion(super::super::motion::reduced);
        assert!(settled > before + px(16.0), "different titles: {before:?}, {settled:?}");
        assert!(first < settled - px(8.0), "the new width must not jump: {before:?}, {first:?}, {settled:?}");
    }

    #[gpui::test]
    fn a_new_title_of_a_working_group_puts_its_detail_in_place_at_once(cx: &mut TestAppContext) {
        init(cx);
        dsh_ui_prelude::surface::set_reduced_motion(|| false);
        let live = |kind, detail: &'static str| line("turn:7:step:0:group", Some(LiveTitle {
            kind, preparing: false, detail: detail.into(), done: Vec::new(),
        }), Vec::new());
        let (view, cx) = cx.add_window_view(|window, cx| Work {
            hero: cx.new(|cx| Hero::new(window, cx)),
            line: line("turn:7:step:9:group", None, vec![StepKind::Read]),
        });
        // The window has drawn at a time of its own, so the group comes now.
        let start = gpui::Instant::now();
        view.update(cx, |view, _| view.line = live(StepKind::Read, "/work/a.txt"));
        let left = |ms: u64, cx: &mut gpui::VisualTestContext| {
            gpui::at_test_frame(start + std::time::Duration::from_millis(ms), || {
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear();
                });
            });
            cx.debug_bounds("work-group-detail").expect("the detail").origin.x
        };
        let reading = left(0, cx);
        // Frames follow each other, or the group counts as scrolled out.
        view.update(cx, |view, cx| {
            view.line = live(StepKind::Commands, "cargo test");
            cx.notify();
        });
        let places: Vec<_> = (1..=100).map(|frame| left(frame * 16, cx)).collect();
        dsh_ui_prelude::surface::set_reduced_motion(super::super::motion::reduced);
        let running = *places.last().unwrap();
        assert!((running - reading).abs() > px(4.0), "the titles differ in width");
        assert!(places.iter().all(|place| *place == reading || *place == running), "no place between: {places:?}");
        assert_eq!(places.iter().filter(|place| **place == reading).count(), 62, "the first title stays a second");
    }

    #[gpui::test]
    fn a_think_row_takes_letters_over_and_the_line_of_a_closed_group_does_not(cx: &mut TestAppContext) {
        init(cx);
        dsh_ui_prelude::surface::set_reduced_motion(|| false);
        let group = |thought: &str, expanded| ChatLine::Summary {
            key: "turn:7:step:0:group".to_owned(), history_span: None, top: 0.0, kinds: Vec::new(), expanded,
            live: Some(LiveTitle {
                kind: StepKind::Thinking, preparing: false, detail: thought.to_owned().into(), done: Vec::new(),
            }),
            members: vec![Member {
                key: "turn:7:step:0:think".to_owned(), step: Step::live_reasoning(&format!("{thought}\nMore")).unwrap(),
                expanded: false, depth: 0, seat: Seat::Row, guides: Vec::new(),
            }],
        };
        let (view, cx) = cx.add_window_view(|window, cx| Work {
            hero: cx.new(|cx| Hero::new(window, cx)),
            line: line("turn:7:step:9:group", None, vec![StepKind::Read]),
        });
        let start = gpui::Instant::now();
        let width = |frame: u64, cx: &mut gpui::VisualTestContext| {
            gpui::at_test_frame(start + std::time::Duration::from_millis(frame * 16), || {
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear();
                });
            });
            cx.debug_bounds("work-thought").map(|line| line.size.width)
        };
        // A notified view would draw at a time of its own.
        view.update(cx, |view, _| view.line = group("Reading the file", false));
        assert!((0..40).all(|frame| width(frame, cx).is_none()), "a closed group shows its own line");
        view.update(cx, |view, _| view.line = group("Reading the file", true));
        let short = (40..120).map(|frame| width(frame, cx)).last().flatten().expect("a thought");
        view.update(cx, |view, _| view.line = group("Reading the whole file once more from its start", true));
        let widths: Vec<_> = (120..320).filter_map(|frame| width(frame, cx)).collect();
        let long = *widths.last().unwrap();
        assert!(long > short * 2.0, "{short:?} {long:?}");
        let between = widths.iter().filter(|width| **width > short + px(1.0) && **width < long - px(1.0)).count();
        assert!((5..30).contains(&between), "the line grows for as long as its letters move: {between}");
        view.update(cx, |view, _| view.line = group("Now for something else", true));
        let widths: Vec<_> = (320..520).filter_map(|frame| width(frame, cx)).collect();
        let at_once = widths.iter().filter(|width| **width != long && **width != *widths.last().unwrap()).count();
        assert!(at_once <= 1, "another line comes in whole: {widths:?}");
        dsh_ui_prelude::surface::set_reduced_motion(super::super::motion::reduced);
    }

    fn open_line(key: &str, count: usize) -> ChatLine {
        ChatLine::Summary {
            key: key.to_owned(), history_span: None, top: 0.0, kinds: vec![StepKind::Read], live: None, expanded: true,
            members: (0..count).map(|ix| Member {
                key: format!("{key}:{ix}"), step: Step::new(StepKind::Read),
                expanded: false, depth: 0, seat: Seat::Row, guides: Vec::new(),
            }).collect(),
        }
    }

    #[gpui::test]
    fn closed_tool_rows_hold_no_card_lines_and_release_them_after_collapse(cx: &mut TestAppContext) {
        use super::super::tool_call::{Settled, ToolCall};
        use serde_json::json;

        init(cx);
        let key = "lazy-cards:group";
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut line = open_line(key, 300);
            let ChatLine::Summary { members, .. } = &mut line else { unreachable!() };
            let content = json!([{"type":"text", "text":"<path>/work/a.txt</path>\n<type>file</type>\n<content>\nfirst\nsecond\n</content>"}]);
            let meta = json!({"path":"/work/a.txt", "offset":1, "totalLines":2,
                "lines":[{"number":1,"text":"first"},{"number":2,"text":"second"}]});
            for member in members {
                member.step.call = Some(ToolCall::started(&member.key, "read", r#"{"file_path":"a.txt"}"#, None, None)
                    .settled(Settled { content: Some(&content), is_error: false, error: None,
                        meta: Some(&meta), seq: 2, time: 2, previous_todos: None }));
            }
            Work { hero: cx.new(|cx| Hero::new(window, cx)), line }
        });
        let draw = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            });
            view.read_with(cx, |view, _| {
                let ChatLine::Summary { members, .. } = &view.line else { unreachable!() };
                members.iter().map(|member| member.step.call.as_ref().unwrap().retained_card_lines()).sum::<usize>()
            })
        };
        let toggle = |cx: &mut gpui::VisualTestContext, expanded| {
            view.update(cx, |view, cx| {
                let ChatLine::Summary { members, .. } = &mut view.line else { unreachable!() };
                members[0].expanded = expanded;
                cx.notify();
            });
        };
        assert_eq!(draw(cx), 0, "300 painted closed headers should not keep any read lines");
        toggle(cx, true);
        assert_eq!(draw(cx), 2, "only the opened read card keeps its lines");
        let handle = SCROLLERS.with_borrow(|all| all[key].handle.clone());
        let settled_height = |cx: &mut gpui::VisualTestContext| {
            let until = gpui::Instant::now() + Duration::from_secs(5);
            loop {
                draw(cx);
                let moving = view.read_with(cx, |view, cx| {
                    let ChatLine::Summary { members, .. } = &view.line else { unreachable!() };
                    view.hero.read(cx).turn.moving_rows.children_moving(&members[..1])
                });
                if !moving {
                    return handle.bounds_for_item(0).unwrap().size.height;
                }
                assert!(gpui::Instant::now() < until, "the read did not settle");
                std::thread::yield_now();
            }
        };
        let height = settled_height(cx);
        handle.set_offset(point(px(0.0), -handle.max_offset().height));
        assert_eq!(draw(cx), 0, "an open card far outside the viewport releases its model");
        handle.set_offset(point(px(0.0), px(0.0)));
        assert_eq!(draw(cx), 2, "returning to the row restores its read card");
        assert_eq!(settled_height(cx), height, "rebuilding preserves the open height");
        toggle(cx, false);
        assert_eq!(draw(cx), 2, "the body remains during collapse");
        let until = gpui::Instant::now() + Duration::from_secs(5);
        while draw(cx) != 0 {
            assert!(gpui::Instant::now() < until, "the closed card did not release its lines");
            std::thread::yield_now();
        }
        SCROLLERS.with_borrow_mut(|all| all.remove(key));
    }

    #[gpui::test]
    fn an_open_group_reserves_the_full_gutter_before_its_members(cx: &mut TestAppContext) {
        init(cx);
        let key = "gutter-test:group";
        let (_, cx) = cx.add_window_view(|window, cx| Work {
            hero: cx.new(|cx| Hero::new(window, cx)), line: open_line(key, 1),
        });
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
        let heading = cx.debug_bounds("work-group-heading").unwrap();
        let index = SCROLLERS.with_borrow(|all| all[key].handle.bounds_for_item(0).unwrap());
        assert_eq!(index.left() - heading.left(), px(22.0));
        SCROLLERS.with_borrow_mut(|all| all.remove(key));
    }

    #[gpui::test]
    fn a_gutter_inside_a_group_pins_a_thinking_header_after_scrolling_five_thousand_pixels(cx: &mut TestAppContext) {
        init(cx);
        let key = "pin-thinking:group";
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut line = open_line(key, 20);
            let ChatLine::Summary { members, .. } = &mut line else { unreachable!() };
            members[1].step = Step::new(StepKind::Thinking);
            members[1].step.detail = Some("Fixture reasoning line.\n\n".repeat(320).into());
            members[1].expanded = true;
            let member = members[1].key.clone();
            Work {
                hero: cx.new(|cx| {
                    let mut hero = Hero::new(window, cx);
                    hero.turn.expanded.extend([key.to_owned(), member]);
                    *hero.turn.lines.borrow_mut() = vec![line.clone()];
                    hero
                }),
                line,
            }
        });
        let draw = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
        draw(cx);
        let handle = SCROLLERS.with_borrow(|all| all[key].handle.clone());
        assert!(handle.max_offset().height > px(5_000.0));
        handle.set_offset(point(px(0.0), px(-5_000.0)));
        draw(cx);
        let box_bounds = handle.bounds();
        cx.simulate_click(point(box_bounds.left() + px(19.0), box_bounds.top() + px(80.0)), gpui::Modifiers::default());
        view.update(cx, |view, cx| {
            let ChatLine::Summary { members, .. } = &mut view.line else { unreachable!() };
            let hero = view.hero.read(cx);
            assert!(!hero.turn.expanded.contains(&members[1].key), "the thinking gutter closes its row");
            assert!(hero.turn.expanded.contains(key), "the group stays open");
            members[1].expanded = false;
            cx.notify();
        });
        draw(cx);
        let head = handle.bounds_for_item(1).unwrap().top() + px(ROW_GAP) + handle.offset().y;
        assert!((head - handle.bounds().top()).abs() <= px(1.0));

        cx.simulate_click(point(box_bounds.left() - px(4.0), box_bounds.top() + px(80.0)), gpui::Modifiers::default());
        view.read_with(cx, |view, cx| assert!(!view.hero.read(cx).turn.expanded.contains(key)));
        SCROLLERS.with_borrow_mut(|all| all.remove(key));
    }

    #[gpui::test]
    fn tool_and_inner_program_gutters_close_only_their_own_rows(cx: &mut TestAppContext) {
        use super::super::tool_call::{Settled, ToolCall};

        init(cx);
        let key = "tool-and-program:group";
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut line = open_line(key, 3);
            let ChatLine::Summary { members, .. } = &mut line else { unreachable!() };
            for (ix, member) in members.iter_mut().enumerate() {
                member.depth = ix;
                member.expanded = true;
                if ix < 2 {
                    member.seat = Seat::Program { sub_calls: vec!["tool".into()], collapsible: true };
                    member.step.call = Some(ToolCall::started(&member.key, "run_code", "{}", None, None));
                } else {
                    let output = serde_json::json!([{"type": "text", "text": "Fixture output"}]);
                    member.step.call = Some(ToolCall::started(&member.key, "fixture_tool", "{}", None, None).settled(
                        Settled { content: Some(&output), is_error: false, error: None, meta: None,
                            seq: 0, time: 0, previous_todos: None },
                    ));
                }
            }
            assign_guides(members);
            let expanded: Vec<_> = members.iter().map(|member| member.key.clone()).chain([key.to_owned()]).collect();
            Work {
                hero: cx.new(|cx| {
                    let mut hero = Hero::new(window, cx);
                    hero.turn.expanded.extend(expanded);
                    *hero.turn.lines.borrow_mut() = vec![line.clone()];
                    hero
                }),
                line,
            }
        });
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
        let handle = SCROLLERS.with_borrow(|all| all[key].handle.clone());
        let (x, y) = (handle.bounds().left(), handle.bounds_for_item(2).unwrap().top());
        let click = |cx: &mut gpui::VisualTestContext, left, top| cx.simulate_click(
            point(x + px(left), y + px(top)), gpui::Modifiers::default(),
        );
        let open = |cx: &mut gpui::VisualTestContext, ix| view.read_with(cx, |view, cx| {
            view.hero.read(cx).turn.expanded.contains(&format!("{key}:{ix}"))
        });
        click(cx, 60.0, 35.0);
        assert!(!open(cx, 2) && open(cx, 1) && open(cx, 0));
        click(cx, 40.0, 12.0);
        assert!(!open(cx, 1) && open(cx, 0));
        SCROLLERS.with_borrow_mut(|all| all.remove(key));
    }

    #[gpui::test]
    fn a_thousand_closed_rows_draw_no_gutter_and_need_no_frames(cx: &mut TestAppContext) {
        struct Closed(Entity<Hero>);
        impl Render for Closed {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let ChatLine::Summary { members, .. } = open_line("closed", 1_000) else { unreachable!() };
                let rows = self.0.read(cx).turn.moving_rows.clone();
                rows.begin_frame();
                let hero = self.0.downgrade();
                let typ = Type { body: 14.0, session: None };
                div().flex().flex_col().children(members.iter().map(|member| {
                    rows.seat(&member.key, row(member, typ, &hero, cx), 500.0)
                }))
            }
        }
        init(cx);
        let (_, cx) = cx.add_window_view(|window, cx| Closed(cx.new(|cx| Hero::new(window, cx))));
        let marks = cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
            window.fresh_marks()
        });
        assert_eq!(marks, 0);
        assert!(cx.debug_bounds("work-collapse-gutter").is_none());
    }

    #[gpui::test]
    fn open_group_builds_only_members_near_the_viewport(cx: &mut TestAppContext) {
        use crate::stack_segment::measurement::{current, measured};

        init(cx);
        let (view, cx) = cx.add_window_view(|window, cx| Work {
            hero: cx.new(|cx| Hero::new(window, cx)), line: open_line("baseline", 0),
        });
        let mut cases = Vec::new();
        let mut counted = None;
        for n in [30, 250, 2_000] {
            let key = format!("counted-{n}:group");
            let mut passes = [[0; 3]; 3];
            let mut bytes = [0; 4];
            let mut range = 0..0;
            let measure = measured(|| {
                opened(&key, false);
                view.update(cx, |view, cx| {
                    view.line = open_line(&key, n);
                    cx.notify();
                });
                let paint = |cx: &mut gpui::VisualTestContext| {
                    MEMBER_PASSES.set(Some([0; 3]));
                    cx.update(|window, cx| {
                        window.refresh();
                        window.draw(cx).clear();
                    });
                    MEMBER_PASSES.replace(None).unwrap()
                };
                passes[0] = paint(cx);
                assert_eq!(EDGES.get(), Some([false, true]));
                bytes[0] = current().retained;
                let handle = SCROLLERS.with_borrow(|all| all[key.as_str()].handle.clone());
                handle.set_offset(point(px(0.0), -handle.max_offset().height / 2.0));
                passes[1] = paint(cx);
                assert_eq!(EDGES.get(), Some([true, true]));
                bytes[1] = current().retained;
                handle.set_offset(point(px(0.0), -handle.max_offset().height));
                passes[2] = paint(cx);
                assert_eq!(EDGES.get(), Some([true, false]));
                bytes[2] = current().retained;
                range = near_members(&key, n);
                drop(handle);
                view.update(cx, |view, cx| {
                    view.line = line("baseline", None, vec![StepKind::Read]);
                    cx.notify();
                });
                SCROLLERS.with_borrow_mut(|all| all.remove(key.as_str()));
                paint(cx);
                paint(cx);
                bytes[3] = current().retained;
            });
            eprintln!("open members={n} passes={passes:?} retained={bytes:?} peak={} bottom={range:?}", measure.peak);
            cases.push((n, passes));
            counted = Some(range);
        }
        assert_eq!(counted.unwrap().end, 2_000);
        assert!(cases.iter().all(|(_, passes)| passes.iter().all(|pass| pass.iter().all(|count| *count <= 32))),
            "an open group's work grows with offscreen members: {cases:?}");
    }

    #[gpui::test]
    fn a_group_selection_copies_members_skipped_by_a_scroll_jump(cx: &mut TestAppContext) {
        struct Selecting(Work);

        impl Render for Selecting {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let Work { hero, line } = &self.0;
                let selection = hero.read(cx).turn.selection.clone();
                let ChatLine::Summary { key, members, kinds, .. } = line else { unreachable!() };
                let width = f32::from(window.viewport_size().width);
                let body = group(
                    &Group { key, kinds, live: None, expanded: true, members, selection_row: Some(3) },
                    Type { body: 14.0, session: Some("test-work") }, px(300.0), width, &hero.downgrade(), cx,
                );
                let start = selection.clone();
                div().relative().child(canvas(|_, _, _| (), move |_, (), _, _| {
                    start.begin_frame(gpui::Hsla::default());
                }).absolute().inset_0()).child(gpui::selectable_row(&selection, 3, body))
            }
        }

        init(cx);
        let key = "copy-virtual:group";
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut line = open_line(key, 70);
            let ChatLine::Summary { members, .. } = &mut line else { unreachable!() };
            for (ix, member) in members.iter_mut().enumerate() {
                member.step.summary = format!("marker-{ix:02}-猫").into();
            }
            Selecting(Work { hero: cx.new(|cx| Hero::new(window, cx)), line })
        });
        let selection = view.read_with(cx, |view, cx| view.0.hero.read(cx).turn.selection.clone());
        let draw = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
        let target = |ix: usize, end: bool| SCROLLERS.with_borrow(|all| {
            let scroller = &all[key];
            let bounds = scroller.bounds_for_item(ix).unwrap();
            point(if end { bounds.right() - px(2.0) } else { bounds.left() + px(18.0) },
                bounds.center().y + scroller.handle.offset().y)
        });
        draw(cx);
        selection.press(target(1, false), 1, false);
        selection.release();
        draw(cx);
        SCROLLERS.with_borrow(|all| {
            let handle = &all[key].handle;
            handle.set_offset(point(px(0.0), -handle.max_offset().height));
        });
        draw(cx);
        selection.press(target(68, true), 1, true);
        selection.release();
        assert!(selection.missing_member_text());
        assert!(selection.text().is_none(), "copy cannot expose a partial range");
        assert!(selection.defer_member_copy());
        assert!(!selection.member_copy_ready());
        for _ in 0..8 {
            draw(cx);
        }
        let text = selection.text().expect("complete virtual member selection");
        assert_eq!(selection.take_member_copy().as_deref(), Some(text.as_str()));
        assert!(selection.take_member_copy().is_none());
        let mut from = 0;
        for ix in 2..68 {
            let marker = format!("marker-{ix:02}-猫");
            from += text[from..].find(&marker).unwrap_or_else(|| panic!("missing or reordered {marker} in {text:?}")) + marker.len();
            assert_eq!(text.matches(&marker).count(), 1);
        }
        let selected = selection.selected_rows();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].row, 3, "quotes still address the transcript row");
        assert!(!text.contains("\n\n"), "the scroll jump does not insert paragraph breaks: {text:?}");
        assert_eq!(selected[0].text, text, "quotes preserve the same row separators");
        SCROLLERS.with_borrow_mut(|all| all.remove(key));
    }

    #[gpui::test]
    fn an_open_group_follows_ten_arriving_members_without_backtracking(cx: &mut TestAppContext) {
        init(cx);
        let key = "arrival-test:group";
        opened(key, true);
        let (view, cx) = cx.add_window_view(|window, cx| Work {
            hero: cx.new(|cx| Hero::new(window, cx)), line: open_line(key, 1),
        });
        let draw = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
            SCROLLERS.with_borrow(|all| {
                let handle = &all[key].handle;
                (-handle.offset().y, handle.max_offset().height)
            })
        });
        let (mut top, _) = draw(cx);
        view.update(cx, |view, cx| {
            let next = open_line(key, 11);
            view.hero.read(cx).turn.moving_rows.update(
                std::slice::from_ref(&view.line), std::slice::from_ref(&next), Change::Arrived,
            );
            view.line = next;
            cx.notify();
        });
        let until = gpui::Instant::now() + Duration::from_secs(5);
        loop {
            let (next, floor) = draw(cx);
            assert!(next >= top, "the box scrolled back: {top:?} → {next:?}");
            top = next;
            if floor >= px(145.0) && floor - top <= px(1.0) {
                break;
            }
            assert!(gpui::Instant::now() < until, "did not reach the newest row: {top:?} of {floor:?}");
            std::thread::yield_now();
        }
        SCROLLERS.with_borrow_mut(|all| all.remove(key));
    }

    #[gpui::test]
    fn a_virtual_group_follows_new_members_until_the_reader_scrolls_up(cx: &mut TestAppContext) {
        init(cx);
        let key = "virtual-arrival:group";
        opened(key, true);
        let (view, cx) = cx.add_window_view(|window, cx| Work {
            hero: cx.new(|cx| Hero::new(window, cx)), line: open_line(key, 250),
        });
        let draw = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
            SCROLLERS.with_borrow(|all| {
                let scroller = &all[key];
                (-scroller.handle.offset().y, scroller.handle.max_offset().height, scroller.following)
            })
        });
        let append = |cx: &mut gpui::VisualTestContext, count| view.update(cx, |view, cx| {
            let next = open_line(key, count);
            view.hero.read(cx).turn.moving_rows.update(
                std::slice::from_ref(&view.line), std::slice::from_ref(&next), Change::Arrived,
            );
            view.line = next;
            cx.notify();
        });
        let (start, floor, following) = draw(cx);
        assert_eq!(start, floor);
        assert!(following && near_members(key, 250).contains(&249));
        append(cx, 260);
        let t = gpui::Instant::now();
        for frame in 0..36 {
            gpui::at_test_frame(t + Duration::from_millis(16 * frame), || draw(cx));
        }
        let (top, floor, following) = draw(cx);
        assert!(top > start && (top - floor).abs() <= px(1.0));
        assert!(following && near_members(key, 260).contains(&259));
        let reader = top - px(200.0);
        SCROLLERS.with_borrow(|all| all[key].handle.set_offset(point(px(0.0), -reader)));
        let (top, _, following) = draw(cx);
        assert_eq!(top, reader);
        assert!(!following);
        append(cx, 271);
        assert_eq!(draw(cx).0, reader);
        SCROLLERS.with_borrow_mut(|all| all.remove(key));
    }

    #[gpui::test]
    fn a_far_member_can_be_pinned_and_survives_an_insertion_above_it(cx: &mut TestAppContext) {
        init(cx);
        let key = "virtual-pin:group";
        let (view, cx) = cx.add_window_view(|window, cx| Work {
            hero: cx.new(|cx| Hero::new(window, cx)), line: open_line(key, 250),
        });
        let draw = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
        draw(cx);
        SCROLLERS.with_borrow(|all| {
            let handle = &all[key].handle;
            handle.set_offset(point(px(0.0), -handle.max_offset().height));
        });
        draw(cx);
        assert!(!mounted_members(key, 250).contains(&100));
        assert!(pin_member_header(key, 100, px(ROW_GAP), px(HEADER_HEIGHT)));
        draw(cx);
        let location = |index| SCROLLERS.with_borrow(|all| {
            let scroller = &all[key];
            scroller.bounds_for_item(index).unwrap().top() + px(ROW_GAP)
                + scroller.handle.offset().y - scroller.handle.bounds().top()
        });
        assert!(location(100).abs() < px(0.5));
        view.update(cx, |view, cx| {
            let mut next = view.line.clone();
            let ChatLine::Summary { members, .. } = &mut next else { unreachable!() };
            let mut insertion = members[0].clone();
            insertion.key.push_str(":inserted");
            members.insert(6, insertion);
            view.hero.read(cx).turn.moving_rows.update(
                std::slice::from_ref(&view.line), std::slice::from_ref(&next), Change::Placed,
            );
            view.line = next;
            cx.notify();
        });
        draw(cx);
        assert!(location(101).abs() < px(0.5));
        SCROLLERS.with_borrow_mut(|all| all.remove(key));
    }

    #[gpui::test]
    fn a_growing_body_above_the_reader_keeps_their_row_in_place_each_frame(cx: &mut TestAppContext) {
        init(cx);
        let key = "virtual-grow:group";
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut line = open_line(key, 210);
            let ChatLine::Summary { members, .. } = &mut line else { unreachable!() };
            members[99].step = Step::new(StepKind::Thinking);
            members[99].step.detail = Some("Paragraph above the reader.\n\n".repeat(40).into());
            Work { hero: cx.new(|cx| Hero::new(window, cx)), line }
        });
        let draw = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
        draw(cx);
        SCROLLERS.with_borrow(|all| {
            let scroller = &all[key];
            scroller.handle.set_offset(point(px(0.0), -scroller.extent.edge(100)));
        });
        draw(cx);
        let geometry = || SCROLLERS.with_borrow(|all| {
            let scroller = &all[key];
            let anchor = scroller.bounds_for_item(100).unwrap();
            let above = scroller.bounds_for_item(99).unwrap();
            (anchor.top() + scroller.handle.offset().y - scroller.handle.bounds().top(), above.size.height)
        });
        let (first, old_height) = geometry();
        view.update(cx, |view, cx| {
            let mut next = view.line.clone();
            let ChatLine::Summary { members, .. } = &mut next else { unreachable!() };
            members[99].expanded = true;
            view.hero.read(cx).turn.moving_rows.update(
                std::slice::from_ref(&view.line), std::slice::from_ref(&next), Change::Toggled,
            );
            view.line = next;
            cx.notify();
        });
        let start = gpui::Instant::now();
        for frame in 0..45 {
            gpui::at_test_frame(start + Duration::from_millis(frame * 16), || draw(cx));
            let (anchor, _) = geometry();
            assert!((anchor - first).abs() < px(0.5), "the reader moved on frame {frame}: {anchor:?}");
        }
        assert!(geometry().1 > old_height + px(20.0), "the expanded height must be represented");
        SCROLLERS.with_borrow_mut(|all| all.remove(key));
    }

    #[gpui::test]
    fn an_open_group_draws_retiring_content_until_its_height_settles(cx: &mut TestAppContext) {
        init(cx);
        let key = "closing-test:group";
        let (view, cx) = cx.add_window_view(|window, cx| Work {
            hero: cx.new(|cx| Hero::new(window, cx)), line: open_line(key, 16),
        });
        let draw = |cx: &mut gpui::VisualTestContext| {
            DRAWN_BODY.set(false);
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            });
            DRAWN_BODY.get()
        };
        let toggle = |expanded: bool, cx: &mut gpui::VisualTestContext| {
            view.update(cx, |view, cx| {
                let mut next = open_line(key, 16);
                if !expanded {
                    let ChatLine::Summary { expanded, members, .. } = &mut next else { unreachable!() };
                    *expanded = false;
                    members.clear();
                }
                view.hero.read(cx).turn.moving_rows.update(
                    std::slice::from_ref(&view.line), std::slice::from_ref(&next), Change::Toggled,
                );
                view.line = next;
                cx.notify();
            });
        };
        assert!(draw(cx));
        toggle(false, cx);
        assert!(draw(cx), "the body must remain during the collapse");
        toggle(true, cx);
        assert!(draw(cx), "reopening from a collapse still draws the body");
        toggle(false, cx);
        let until = gpui::Instant::now() + Duration::from_secs(5);
        while draw(cx) {
            assert!(gpui::Instant::now() < until, "retired content was not dropped");
            std::thread::yield_now();
        }
        assert!(!draw(cx));
        SCROLLERS.with_borrow_mut(|all| all.remove(key));
    }
}

/// The height a group's rows may take before they scroll.
fn body_cap(viewport_height: Pixels, pictured: bool) -> Pixels {
    if pictured {
        px(BODY_MAX + PICTURE_ROOM).min(viewport_height * 0.75)
    } else {
        px(BODY_MAX).min(viewport_height / 2.0)
    }
}

fn scroll_box(
    group: &Group<'_>,
    typ: Type,
    viewport_height: Pixels,
    column: f32,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let (key, handle, bar, cap, previous, range, head, tail) = SCROLLERS.with_borrow_mut(|all| {
        let key = all.get_key_value(group.key).map_or_else(|| Rc::from(group.key), |(key, _)| key.clone());
        let scroller = all.entry(key.clone()).or_default();
        let pictured = *scroller.pictured.get_or_insert_with(|| group.members.iter().any(|member| {
            member.expanded && member.step.call.as_ref().is_some_and(|call| call.head(cx).pictured)
        }));
        let cap = body_cap(viewport_height, pictured);
        let previous = scroller.mounted.clone();
        let (range, head, tail) = scroller.mount(group.members.len(), cap, column, typ);
        (key, scroller.handle.clone(), scroller.bar.clone(), cap, previous, range, head, tail)
    });
    let spacer = |height: Pixels| div().flex_none().h(height);
    let rows = super::stream::of(hero, cx).unwrap_or_default();
    let selection = group.selection_row.and_then(|ix| {
        let owner = hero.upgrade()?;
        let selection = &owner.read(cx).turn.selection;
        (selection.is_dragging() || !selection.is_empty()).then(|| (selection.clone(), ix))
    });
    let member_count = group.members.len();
    for ix in previous.into_iter().flatten().filter(|ix| !range.contains(ix)) {
        if let Some(member) = group.members.get(ix) {
            rows.release_tool_body(&member.key);
        }
    }
    let body = div()
        .id(SharedString::from(format!("{}:body", group.key)))
        .flex()
        .flex_col()
        .max_h(cap)
        // The gutter is reserved whether or not the bar shows.
        .pr(px(5.0))
        .overflow_hidden()
        .track_scroll(&handle)
        .on_scroll_wheel({
            let (key, handle) = (key.clone(), handle.clone());
            move |event, window, cx| super::wheel::scroll(&key, &handle, event, window, cx)
        })
        .when(range.start > 0, |body| body.child(spacer(head)))
        .children(range.clone().map(|ix| {
            let member = &group.members[ix];
            #[cfg(test)]
            heading_tests::count_member(0);
            let content = div()
                .when(ix > 0 && member.depth == 0, |seat| seat.pt(px(ROW_GAP)))
                .child(row(member, typ, hero, cx))
                .into_any_element();
            let content = if group.expanded { rows.seat(&member.key, content, column) } else { content };
            let content = if group.selection_row.is_some() {
                gpui::selectable_member(ix, member_count, Some(&handle), content).into_any_element()
            } else { content };
            #[cfg(test)]
            if heading_tests::MEMBER_PASSES.get().is_some() {
                return div().relative().flex_none().child(content).child(canvas(
                    |_, _, _| heading_tests::count_member(1),
                    |_, (), _, _| heading_tests::count_member(2),
                ).absolute().inset_0());
            }
            div().flex_none().child(content)
        }))
        .when(range.end < group.members.len(), |body| body.child(spacer(tail)));
    // Keep ordinary scroll/render work bounded even after a large Shift-click.
    // Paint only the missing part of the selection in an empty clip. Members
    // that have already been seen do not retain a second body or text cache.
    let had_selection_gap = selection.as_ref().is_some_and(|(selection, _)| selection.missing_member_text());
    let backfill = selection.as_ref().and_then(|(selection, row_ix)| {
        const MEMBERS_PER_FRAME: usize = 12;
        let missing = selection.missing_members(*row_ix, member_count, range.clone(), MEMBERS_PER_FRAME);
        if missing.is_empty() { return None; }
        Some(div().absolute().top_0().left_0().right(px(5.0)).h(px(0.0)).overflow_hidden()
            .children(missing.into_iter().map(|ix| {
                let y = SCROLLERS.with_borrow(|all| all[&key].extent.edge(ix));
                let member = &group.members[ix];
                let content = gpui::selectable_member(ix, member_count, None, div()
                    .when(ix > 0 && member.depth == 0, |seat| seat.pt(px(ROW_GAP)))
                    .child(row(member, typ, hero, cx)));
                let release = rows.clone();
                let member_key = member.key.clone();
                div().absolute().top(y).left_0().w_full().child(content).child(canvas(
                    |_, _, _| (), move |_, (), _, _| release.release_tool_body(&member_key),
                ).absolute().inset_0())
            })))
    });
    let selection_owner = hero.clone();
    let more_selection = selection.map(|(selection, row)| canvas(|_, _, _| (), move |_, (), window, _| {
        // A dragged head may change in the selection layer's paint, after this
        // frame chose its members. Queue one more render if it crossed a gap.
        if !selection.missing_members(row, member_count, 0..0, 1).is_empty() {
            window.request_frame_here();
        } else if selection.member_copy_ready()
            || had_selection_gap && !selection.is_dragging() && !selection.missing_member_text()
        {
            let selection = selection.clone();
            let owner = selection_owner.clone();
            window.on_next_frame(move |window, cx| {
                if let Some(text) = selection.take_member_copy() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(super::md::without_padding(&text)));
                }
                if had_selection_gap {
                    let _ = owner.update(cx, |hero, cx| hero.selection_changed(window, cx));
                }
            });
        }
    }).absolute().inset_0());
    let background = Hsla::from(theme.palette.alias_bg_base);
    let open = group.expanded;
    let fade_handle = handle.clone();
    let fades = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            #[cfg(test)]
            heading_tests::DRAWN_BODY.set(true);
            let max = fade_handle.max_offset().height;
            let top = -fade_handle.offset().y;
            let edges = [top > px(1.0), top < max - px(1.0)];
            #[cfg(test)]
            heading_tests::EDGES.set(Some(edges));
            let clear = background.alpha(0.0);
            let mut edge = |y: Pixels, angle: f32| {
                let strip =
                    gpui::Bounds::new(point(bounds.left(), y), size(bounds.size.width, px(FADE)));
                window.paint_quad(fill(
                    strip,
                    linear_gradient(
                        angle,
                        linear_color_stop(background, 0.0),
                        linear_color_stop(clear, 1.0),
                    ),
                ));
            };
            if edges[0] {
                edge(bounds.top(), 180.0);
            }
            if edges[1] {
                edge(bounds.bottom() - px(FADE), 0.0);
            }
            let moving = SCROLLERS.with_borrow_mut(|all| all.get_mut(&key).is_some_and(|scroller| {
                let measured = scroller.measure_mounted();
                (open && scroller.follow()) || measured
            }));
            if moving {
                window.request_frame_here();
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .bottom_0()
    .right(px(5.0));
    let bar = bar
        .always(
            &handle,
            theme.scrollbar_thumb(Elevation::L1, false),
            theme.scrollbar_thumb(Elevation::L1, true),
        )
        .right_0();
    let scroller = div()
        .relative()
        .child(body)
        .child(fades)
        .children(backfill)
        .children(more_selection)
        .child(bar);
    work_gutter::body(div().pt(px(GROUP_BODY_GAP)).child(scroller), group.key, typ, true, open.then_some(hero), cx)
}
