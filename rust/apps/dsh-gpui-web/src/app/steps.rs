//! Process rows of the transcript: tool and Think rows, and the groups that
//! collect them (`ChatGroupSeat`, `DisclosureRow`, `ReasoningRow`).
//!
//! An open group is one list row whose members scroll inside a capped box.
//! Its position and follow state are keyed here, because GPUI drops element
//! state when a transcript row scrolls out of view.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use dsh_client_ui_tool::units::u127a::{FILE_TARGET_MOVE, FILE_TARGET_SEPARATOR, ToolRowState};
use dsh_ui_prelude::components::truncated;
use dsh_ui_prelude::scrollbar::Scrollbar;
use dsh_ui_prelude::{ActiveTheme, Elevation, Localize, icon};
use gpui::{
    Animation, AnimationExt, AnyElement, App, ElementId, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, Pixels, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, WeakEntity, Window, canvas, div, fill, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder, px, size,
};

use super::Hero;
use super::activity::{self, LiveTitle, Step, StepKind};
use super::chat::{notice_summary, shimmer_text};
use super::object_menu::Object;
use super::tool_call::{Link, View};

/// `.body`: `min(400px, 50vh)`.
const BODY_MAX: f32 = 400.0;
/// Part of the remaining distance covered per frame while following.
const GLIDE: f32 = 0.22;
const FADE: f32 = 24.0;
/// `PROCESS_TITLE_MINIMUM_MS`.
const TITLE_HOLD_MS: f64 = 150.0;
const ROW_GAP: f32 = 4.0;
const FADE_MS: f64 = 100.0;

/// One process row and its disclosure state.
#[derive(Clone, PartialEq)]
pub(super) struct Member {
    pub(super) key: String,
    pub(super) step: Step,
    pub(super) expanded: bool,
    /// Nesting under dispatching tool calls.
    pub(super) depth: usize,
}

/// Content size preference applied to process rows.
#[derive(Clone, Copy)]
pub(super) struct Type {
    /// Header size, `--dsh-content-font-size`.
    pub(super) body: f32,
}

impl Type {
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
}

impl Scroller {
    /// `ScrollFollow.sample`: adopt the painted position, then glide toward
    /// the floor. Returns whether another frame is due.
    fn follow(&mut self) -> bool {
        let floor = self.handle.max_offset().height;
        let offset = self.handle.offset();
        let top = -offset.y;
        let left = floor - top;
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
    static TITLES: RefCell<HashMap<String, (LiveTitle, f64)>> = RefCell::default();
}

/// Forget the groups of the conversation being left.
pub(super) fn reset() {
    SCROLLERS.with_borrow_mut(HashMap::clear);
    TITLES.with_borrow_mut(HashMap::clear);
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

/// The title on screen: each one stays at least [`TITLE_HOLD_MS`].
fn held_title(key: &str, next: &LiveTitle) -> LiveTitle {
    let now = crate::platform::date_now();
    TITLES.with_borrow_mut(|titles| match titles.get_mut(key) {
        Some((shown, since)) => {
            if shown != next && now - *since >= TITLE_HOLD_MS {
                *shown = next.clone();
                *since = now;
            }
            shown.clone()
        }
        None => {
            titles.insert(key.to_owned(), (next.clone(), now));
            next.clone()
        }
    })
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
    let size = 14.0 + typ.delta();
    let seat = div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.0 + typ.delta()))
        .mr(px(6.0));
    if open || !expandable {
        let glyph = if open { "chevron-up-outline" } else { glyph };
        return seat.child(icon(glyph).size(size).color(color));
    }
    let turned = TURNED.with_borrow(|turned| turned.get(key).copied());
    let fading = turned.is_some_and(|at| crate::platform::date_now() - at < FADE_MS);
    if !fading || super::motion::reduced() {
        let glyph = if hot { "chevron-down-outline" } else { glyph };
        return seat.child(icon(glyph).size(size).color(color));
    }
    let fade = |glyph: &'static str, shown: bool| {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(icon(glyph).size(size).color(color))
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

/// A summary that opens what it names, over the oracle's dotted underline.
fn link(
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
        truncated(maybe_shimmer(text, running, format!("{key}:summary"), cx)).into_any_element()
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
        Link::Files(targets) => div()
            .flex()
            .min_w_0()
            .flex_initial()
            .overflow_hidden()
            .whitespace_nowrap()
            .children(targets.iter().enumerate().flat_map(|(ix, target)| {
                let mut before = String::new();
                if ix > 0 {
                    before.push_str(FILE_TARGET_SEPARATOR);
                }
                if let Some(from) = &target.from {
                    before.push_str(from);
                    before.push_str(FILE_TARGET_MOVE);
                }
                let label = SharedString::from(target.label.clone());
                let name = match &target.file_path {
                    None => label.into_any_element(),
                    Some(path) => link(
                        format!("{key}:file:{ix}"),
                        label.into_any_element(),
                        color,
                        Object::File(path.clone()),
                        open(path, None),
                    ),
                };
                [div().flex_none().child(before).into_any_element(), name]
            }))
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
                .child(suffix.clone())
                .into_any_element(),
        );
    }
    if let Some((added, removed)) = view.totals {
        let count = |text: String, color: gpui::Rgba| {
            div().when(lit, |count| count.text_color(color)).child(text)
        };
        out.push(
            div()
                .flex()
                .flex_none()
                .gap(px(6.0))
                .ml(px(10.0))
                .font_family(cx.theme().typography.code_family.clone())
                .text_size(px(11.0))
                .child(count(format!("+{added}"), p.alias_state_success_primary))
                .child(count(
                    format!("\u{2212}{removed}"),
                    p.alias_state_error_primary,
                ))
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

/// `DisclosureRow` with a Think or tool body below it when open.
pub(super) fn row(member: &Member, typ: Type, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let Member {
        key,
        step,
        expanded,
        depth,
    } = member;
    let view = step.call.as_ref().map(|call| call.view(cx));
    let context = step.context.as_ref().map(|context| context.head(cx));
    let expandable = match (&view, &context) {
        (Some(view), _) => view.body.is_some(),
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
        .child(leading(
            key,
            glyph,
            open,
            hot,
            expandable,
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
            } else if step.streaming {
                let background = Hsla::from(p.alias_bg_base);
                div()
                    .relative()
                    .flex_initial()
                    .flex()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(div().flex_none().child(maybe_shimmer(
                        summary,
                        true,
                        format!("{key}:summary"),
                        cx,
                    )))
                    .child(
                        div()
                            .absolute()
                            .right_0()
                            .top_0()
                            .bottom_0()
                            .w(px(48.0))
                            .bg(linear_gradient(
                                90.0,
                                linear_color_stop(background.alpha(0.0), 0.0),
                                linear_color_stop(background, 1.0),
                            )),
                    )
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
    let body = if !open {
        None
    } else if let Some(view) = &view {
        let call_id = step.call.as_ref().map_or("", |call| call.call_id());
        super::tool_cards::body(key, group.clone(), view, call_id, typ.body, hero, cx)
    } else if let Some(context) = &step.context {
        Some(context.body(key, 22.0 + typ.delta(), cx))
    } else {
        step.detail.as_ref().map(|detail| {
            div()
                .pl(px(22.0 + typ.delta()))
                .py(px(4.0))
                .min_w_0()
                .whitespace_normal()
                .text_size(px(typ.secondary()))
                .line_height(px(typ.secondary() + 7.0))
                .text_color(p.alias_label_tertiary)
                .child(super::md::render_compact(detail, key, cx))
                .into_any_element()
        })
    };
    let row = div().group(group).flex().flex_col();
    let row = match body {
        // Think text is uncapped; its header stays reachable.
        Some(body) if thinking => row.child(super::sticky::sticky(
            header.bg(p.alias_bg_base).block_mouse_except_scroll(),
            body,
        )),
        body => row.child(header).children(body),
    };
    if *depth == 0 {
        return row.into_any_element();
    }
    // Nested rows carry their gap inside the guide border, so the line stays
    // continuous from row to row.
    div()
        .ml(px(22.0 * *depth as f32))
        .pl(px(8.0))
        .pt(px(ROW_GAP))
        .border_l(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l2)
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

/// `ChatGroupSeat`: the group's title, then its members in a capped scroller.
pub(super) fn group(
    group: &Group<'_>,
    typ: Type,
    viewport_height: Pixels,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let (glyph, label) = match group.live {
        Some(live) => {
            let live = held_title(group.key, live);
            let label = cx.t("chat", &live.kind.live_label_key(live.preparing));
            let label = if live.detail.is_empty() {
                label
            } else {
                let separator = cx.t("chat", "message.turnProcess.separator");
                format!("{label}{separator}{}", live.detail).into()
            };
            (live.kind.glyph(), label)
        }
        None => {
            let labels: Vec<String> = group
                .kinds
                .iter()
                .map(|kind| cx.t("chat", &kind.done_label_key()).to_string())
                .collect();
            let label = activity::compose_labels(&labels, |key, args| {
                cx.t_with("chat", key, args).to_string()
            });
            let glyph = group.kinds.first().map_or("sparkle", |kind| kind.glyph());
            (glyph, label.into())
        }
    };
    let running = group.live.is_some();
    let hot = hot(group.key);
    let color = if hot {
        p.alias_label_secondary
    } else {
        p.alias_label_tertiary
    };
    let header = div()
        .id(ElementId::from(SharedString::from(group.key.to_owned())))
        .on_hover(track_hover(group.key))
        .relative()
        .flex()
        .items_center()
        .max_w_full()
        .when(group.expanded, |row| row.pb(px(8.0)))
        .text_size(px(typ.body))
        .line_height(px(typ.body + 10.0))
        .text_color(color)
        .cursor_pointer()
        .on_click({
            let (key, hero, open) = (group.key.to_owned(), hero.clone(), group.expanded);
            move |_, _, cx| {
                if !open {
                    opened(&key, running);
                }
                let key = key.clone();
                let _ = hero.update(cx, |hero, cx| hero.toggle_turn(key, cx));
            }
        })
        .child(leading(
            group.key,
            glyph,
            group.expanded,
            hot,
            true,
            color.into(),
            typ,
        ))
        .child(if running {
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(maybe_shimmer(
                    label,
                    true,
                    format!("{}:title", group.key),
                    cx,
                ))
                .into_any_element()
        } else {
            truncated(label).into_any_element()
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
    div()
        .flex()
        .flex_col()
        .child(div().flex().child(header))
        .when(group.expanded, |column| {
            column.child(scroll_box(group, typ, viewport_height, hero, cx))
        })
        .into_any_element()
}

fn scroll_box(
    group: &Group<'_>,
    typ: Type,
    viewport_height: Pixels,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let scroller =
        SCROLLERS.with_borrow_mut(|all| all.entry(group.key.to_owned()).or_default().clone());
    let handle = scroller.handle.clone();
    let key = group.key.to_owned();
    let cap = px(BODY_MAX).min(viewport_height / 2.0);
    let content = div()
        .flex()
        .flex_col()
        .children(group.members.iter().enumerate().map(|(ix, member)| {
            div()
                .flex_none()
                .when(ix > 0 && member.depth == 0, |seat| seat.mt(px(ROW_GAP)))
                .child(row(member, typ, hero, cx))
        }));
    let body = div()
        .id(SharedString::from(format!("{}:body", group.key)))
        .max_h(cap)
        // The gutter is reserved whether or not the bar shows.
        .pr(px(5.0))
        .overflow_hidden()
        .track_scroll(&handle)
        .on_scroll_wheel({
            let (key, handle) = (key.clone(), handle.clone());
            move |event, window, cx| super::wheel::scroll(&key, &handle, event, window, cx)
        })
        .child(content);
    let background = Hsla::from(theme.palette.alias_bg_base);
    let fades = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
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
            let moving =
                SCROLLERS.with_borrow_mut(|all| all.get_mut(&key).is_some_and(Scroller::follow));
            if moving {
                window.request_animation_frame();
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
    div()
        .relative()
        .child(body)
        .child(fades)
        .child(bar)
        .into_any_element()
}
