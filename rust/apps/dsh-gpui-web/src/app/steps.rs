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

/// `.body`: `min(400px, 50vh)`.
const BODY_MAX: f32 = 400.0;
/// Added while a step with a picture is open, so the tallest one shows whole
/// under the rows before it.
const PICTURE_ROOM: f32 = 280.0;
/// Part of the remaining distance covered per frame while following.
const GLIDE: f32 = 0.22;
const FADE: f32 = 24.0;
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

#[derive(Clone, Default)]
struct Scroller {
    handle: ScrollHandle,
    bar: Scrollbar,
    /// Keep the newest row in view as the content grows.
    following: bool,
    /// Position and floor of the last frame; any other position is the reader's.
    seen: Option<(Pixels, Pixels)>,
    pinned: bool,
}

impl Scroller {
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
    static SCROLLERS: RefCell<HashMap<String, Scroller>> = RefCell::default();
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

pub(super) fn near_members(key: &str, count: usize) -> std::ops::Range<usize> {
    SCROLLERS.with_borrow(|all| {
        let Some(scroller) = all.get(key) else { return 0..count.min(12) };
        let handle = &scroller.handle;
        let viewport = handle.bounds();
        let scroll = handle.offset().y;
        let mut seen = (0..count).filter(|ix| handle.bounds_for_item(*ix).is_some_and(|bounds| {
            bounds.bottom() + scroll >= viewport.top() - px(80.0)
                && bounds.top() + scroll <= viewport.bottom() + px(80.0)
        }));
        let Some(first) = seen.next() else { return 0..count.min(12) };
        first..seen.last().unwrap_or(first) + 1
    })
}

/// Keep a group's inner reader at the title when its body is closed below it.
pub(super) fn pin_member_header(key: &str, ix: usize, inset: Pixels, head_height: Pixels) -> bool {
    SCROLLERS.with_borrow_mut(|all| {
        let Some(scroller) = all.get_mut(key) else { return false };
        let handle = &scroller.handle;
        let Some(bounds) = handle.bounds_for_item(ix) else { return false };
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
        ..Scroller::default()
    };
    if running {
        scroller.handle.scroll_to_bottom();
    }
    SCROLLERS.with_borrow_mut(|all| all.insert(key.to_owned(), scroller));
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
    const RISE: f32 = 5.0;
    let super::stream::Previewed { text, before, share } = preview;
    let share = share * share * (3.0 - 2.0 * share);
    // The old line is gone before the new one is half there.
    let out = (1.0 - share * 1.6).max(0.0);
    div()
        .relative()
        .child(
            div()
                .relative()
                .top(px((1.0 - share) * RISE))
                .opacity(share)
                .child(maybe_shimmer(text, running, id, cx)),
        )
        .when(!before.is_empty() && out > 0.0, |line| {
            line.child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(-share * RISE))
                    .opacity(out)
                    .child(before),
            )
        })
        .into_any_element()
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
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            open(window, cx);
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
        .child(
            div()
                .id(SharedString::from(key.to_owned()))
                .flex()
                .items_center()
                .on_hover(track_hover(key))
                .h(px(24.0 + typ.delta()))
                .text_size(px(size))
                .line_height(px(24.0 + typ.delta()))
                .text_color(color)
                .cursor_pointer()
                .on_click(move |_, _, cx| {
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
        )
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
    let mut takes_over = None;
    let summary = match &rows {
        Some(rows) if thinking && !open => {
            let preview = rows.preview(key, summary, running);
            takes_over = (preview.share < 1.0).then(|| preview.clone());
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
        .h(px(24.0 + typ.delta()))
        .text_size(px(typ.secondary()))
        .line_height(px(24.0 + typ.delta()))
        .text_color(color)
        .when(expandable, |row| {
            let (key, hero) = (key.clone(), hero.clone());
            row.cursor_pointer().on_click(move |_, _, cx| {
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
                .child(maybe_shimmer(title, running, format!("{key}:title"), cx)),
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
                        .into_any_element(),
                    ]
                }),
        )
        .when(!summary.is_empty(), |row| {
            row.child(separator(cx)).child(if let Some(view) = &view {
                tool_summary(key, view, summary, running, color.into(), hero, cx)
            } else if step.streaming || takes_over.is_some() {
                faded_preview(match takes_over {
                    Some(preview) => taking_over(preview, running, format!("{key}:summary"), cx),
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
            row.children(tool_trailing(view, open || hot, cx))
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
        // An open group lays out even its far members. Keep the measured shape,
        // but let those cards' models go after layout.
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
        .h(px(24.0 + typ.delta()))
        .text_size(px(typ.secondary()))
        .line_height(px(24.0 + typ.delta()))
        .text_color(color)
        .when(toggles, |row| {
            let (key, hero) = (key.to_owned(), hero.clone());
            row.cursor_pointer().on_click(move |_, _, cx| {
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
        .child(title)
        .when_some(head.count, |row, count| {
            row.child(
                div()
                    .flex_none()
                    .ml(px(5.0))
                    .text_color(p.alias_label_caption)
                    .child(shimmer(format!("×{count}").into(), "count")),
            )
        })
        .when_some(head.description.clone(), |row, description| {
            row.child(separator(cx))
                .child(truncated(shimmer(description.into(), "summary")).flex_initial())
        })
        .when_some(detail, |row, detail| row.child(separator(cx)).child(detail))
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
        .h(px(24.0 + typ.delta()))
        .text_size(px(typ.secondary()))
        .line_height(px(24.0 + typ.delta()))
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
        .child(truncated(label))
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
            HeadingText { label, glyph: live.kind.glyph(), detail: live.detail.clone() }
        }
        None => {
            let label = done_title(group.kinds, cx);
            let glyph = group.kinds.first().map_or("sparkle", |kind| kind.glyph());
            HeadingText { label: label.into(), glyph, detail: SharedString::default() }
        }
    };
    let running = group.live.is_some();
    let rows = super::stream::of(hero, cx).unwrap_or_default();
    let Heading { id, text: HeadingText { label, glyph, detail }, due, swap } =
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
    let mark = if let Some((before, share)) = swap.filter(|_| !group.expanded && !hot) {
        let size = 14.0 + typ.delta();
        glyph_seat(typ)
            .child(glyph_layer(icon(before).size(size).color(color).into_any_element()).opacity(1.0 - share))
            .child(glyph_layer(work_mark(&id, glyph, running.into(), size * (0.8 + 0.2 * share), color.into())).opacity(share))
            .child(canvas(|_, _, _| {}, |_, _, window, _| window.request_frame_here()).absolute().inset_0())
            .into_any_element()
    } else {
        leading_live(&id, glyph, group.expanded, hot, true, running, color.into(), typ).into_any_element()
    };
    let title = truncated(maybe_shimmer(label.clone(), running, format!("{id}:shimmer"), cx));
    let title = if super::motion::reduced() {
        title.into_any_element()
    } else {
        morph(format!("{id}:label"), label).at_rest(title).into_any_element()
    };
    let header = div()
        .id(ElementId::from(id.clone()))
        .on_hover(track_hover(&id))
        .relative()
        .flex()
        .items_center()
        .max_w_full()
        .when(preview.is_some(), |row| row.w_full())
        .text_size(px(typ.body))
        .line_height(px(typ.body + 10.0))
        .text_color(color)
        .cursor_pointer()
        .on_click({
            let (key, hero, open) = (group.key.to_owned(), hero.clone(), group.expanded);
            move |_, _, cx| {
                if !open && disclosure != Disclosure::Closing {
                    opened(&key, running);
                }
                let key = key.clone();
                let _ = hero.update(cx, |hero, cx| hero.toggle_turn(key, cx));
            }
        })
        .child(mark)
        .child(div().min_w_0().overflow_hidden().child(title))
        .when_some(preview, |row, preview| {
            let Previewed { text, before, share } = preview;
            let separator = cx.t("chat", "message.turnProcess.separator");
            let separated = |text: SharedString| if text.is_empty() {
                text
            } else {
                format!("{separator}{text}").into()
            };
            let preview = Previewed { text: separated(text), before: separated(before), share };
            row.child(faded_preview(taking_over(preview, true, format!("{id}:detail"), cx), cx))
        })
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
        Disclosure::Closed => None,
    };
    div()
        .relative()
        .flex()
        .flex_col()
        .child(div().flex().child(header))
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
                &Group { key, kinds, live: live.as_ref(), expanded: *expanded, members },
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
    let scroller =
        SCROLLERS.with_borrow_mut(|all| all.entry(group.key.to_owned()).or_default().clone());
    let handle = scroller.handle.clone();
    let key = group.key.to_owned();
    let pictured = group.members.iter().any(|member| {
        member.expanded
            && member.step.call.as_ref().is_some_and(|call| {
                call.head(cx).pictured
            })
    });
    let cap = body_cap(viewport_height, pictured);
    let rows = super::stream::of(hero, cx).unwrap_or_default();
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
        .children(group.members.iter().enumerate().map(|(ix, member)| {
            let content = div()
                .when(ix > 0 && member.depth == 0, |seat| seat.pt(px(ROW_GAP)))
                .child(row(member, typ, hero, cx))
                .into_any_element();
            let content = if group.expanded { rows.seat(&member.key, content, column) } else { content };
            div().flex_none().child(content)
        }));
    let background = Hsla::from(theme.palette.alias_bg_base);
    let open = group.expanded;
    let fades = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            #[cfg(test)]
            heading_tests::DRAWN_BODY.set(true);
            let max = handle.max_offset().height;
            let top = -handle.offset().y;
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
            if top > px(1.0) {
                edge(bounds.top(), 180.0);
            }
            if top < max - px(1.0) {
                edge(bounds.bottom() - px(FADE), 0.0);
            }
            let moving = open
                && SCROLLERS.with_borrow_mut(|all| all.get_mut(&key).is_some_and(Scroller::follow));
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
    let bar = scroller
        .bar
        .always(
            &scroller.handle,
            theme.scrollbar_thumb(Elevation::L1, false),
            theme.scrollbar_thumb(Elevation::L1, true),
        )
        .right_0();
    let scroller = div()
        .relative()
        .child(body)
        .child(fades)
        .child(bar);
    work_gutter::body(div().pt(px(GROUP_BODY_GAP)).child(scroller), group.key, typ, true, open.then_some(hero), cx)
}
