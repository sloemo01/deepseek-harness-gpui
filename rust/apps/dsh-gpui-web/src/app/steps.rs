//! Process rows of the transcript: tool and Think rows, and the groups that
//! collect them (`ChatGroupSeat`, `DisclosureRow`, `ReasoningRow`).
//!
//! An open group is one list row whose members scroll inside a capped box.
//! Its position and follow state are keyed here, because GPUI drops element
//! state when a transcript row scrolls out of view.

use std::cell::RefCell;
use std::collections::HashMap;

use dsh_ui_prelude::components::truncated;
use dsh_ui_prelude::scrollbar::Scrollbar;
use dsh_ui_prelude::{ActiveTheme, Elevation, Localize, icon};
use gpui::{
    AnyElement, App, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, canvas,
    div, fill, linear_color_stop, linear_gradient, point, prelude::FluentBuilder, px, size,
};

use super::Hero;
use super::activity::{self, LiveTitle, Step, StepKind};
use super::chat::{notice_summary, shimmer_text};

/// `.body`: `min(400px, 50vh)`.
const BODY_MAX: f32 = 400.0;
const FADE: f32 = 24.0;
/// `PROCESS_TITLE_MINIMUM_MS`.
const TITLE_HOLD_MS: f64 = 150.0;
const ROW_GAP: f32 = 4.0;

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
    fn delta(self) -> f32 {
        self.body - 14.0
    }

    /// `--dsh-content-font-size-secondary`.
    fn secondary(self) -> f32 {
        self.body - if self.body <= 14.0 { 1.0 } else { 2.0 }
    }
}

#[derive(Clone, Default)]
struct Scroller {
    handle: ScrollHandle,
    bar: Scrollbar,
    /// Keep the newest row in view while the group runs.
    following: bool,
}

thread_local! {
    static SCROLLERS: RefCell<HashMap<String, Scroller>> = RefCell::default();
    static HOVERED: RefCell<Option<String>> = const { RefCell::new(None) };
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
        following: running,
        ..Scroller::default()
    };
    SCROLLERS.with_borrow_mut(|all| all.insert(key.to_owned(), scroller));
}

/// The title on screen: each one stays at least [`TITLE_HOLD_MS`].
fn held_title(key: &str, next: &LiveTitle) -> LiveTitle {
    let now = js_sys::Date::now();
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

/// Glyph seat: a chevron while the row is hovered or open.
fn leading(glyph: &'static str, open: bool, hot: bool, color: Hsla, typ: Type) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.0 + typ.delta()))
        .mr(px(6.0))
        .child(
            icon(if open {
                "chevron-up-outline"
            } else if hot {
                "chevron-down-outline"
            } else {
                glyph
            })
            .size(14.0 + typ.delta())
            .color(color),
        )
}

fn hot(key: &str) -> bool {
    HOVERED.with_borrow(|hovered| hovered.as_deref() == Some(key))
}

/// Text runs take their color at layout, so the row hover is tracked here
/// rather than through a hover style.
fn track_hover(key: &str) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    let key = key.to_owned();
    move |hovering, window, _| {
        let changed = HOVERED.with_borrow_mut(|hovered| {
            let ours = hovered.as_deref() == Some(key.as_str());
            if *hovering == ours {
                return false;
            }
            *hovered = hovering.then(|| key.clone());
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

/// `DisclosureRow` with a Think or tool body below it when open.
pub(super) fn row(member: &Member, typ: Type, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let Member {
        key,
        step,
        expanded,
        depth,
    } = member;
    let title = match activity::row_title(step) {
        Some((ns, title)) => cx.t(ns, title),
        None => step.tool.clone().unwrap_or_default(),
    };
    let (glyph, summary) = match &step.notice {
        Some(notice) => (notice.glyph(), notice_summary(notice, cx)),
        None if step.kind == StepKind::Questions && step.awaiting_result => {
            (step.kind.glyph(), cx.t("conversation", "ask.waiting"))
        }
        None => (step.kind.glyph(), step.summary.clone()),
    };
    let thinking = step.kind == StepKind::Thinking;
    let running = step.awaiting_result || step.streaming;
    let expandable = step.detail.is_some() && !step.preparing;
    let open = *expanded && expandable;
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
        .child(leading(glyph, open, hot && expandable, color.into(), typ))
        .child(
            div()
                .flex_none()
                .child(maybe_shimmer(title, running, format!("{key}:title"), cx)),
        )
        .when(!summary.is_empty(), |row| {
            row.child(
                div()
                    .flex_none()
                    .size(px(2.0))
                    .mx(px(8.0))
                    .rounded_full()
                    .bg(p.alias_label_caption),
            )
            .child(if step.streaming {
                let background = Hsla::from(p.alias_bg_base);
                div()
                    .relative()
                    .flex_1()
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
                let file = matches!(
                    step.kind,
                    StepKind::Read | StepKind::ReadImage | StepKind::Edit | StepKind::Write
                ) && !step.error;
                truncated(summary)
                    .flex_initial()
                    .when(file, |text| text.underline())
                    .when(step.error, |text| {
                        text.text_color(p.alias_state_error_primary)
                    })
                    .into_any_element()
            })
        })
        .when_some(step.diff.filter(|_| !step.error), |row, diff| {
            let stat = |text: String, color: gpui::Rgba| {
                div()
                    .when(open || hot, |stat| stat.text_color(color))
                    .child(text)
            };
            row.child(
                div()
                    .flex_none()
                    .ml(px(4.0))
                    .child(format!("{}KB", diff.bytes.div_ceil(1024).max(1))),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(6.0))
                    .ml(px(10.0))
                    .font_family(cx.theme().typography.code_family.clone())
                    .text_size(px(11.0))
                    .child(stat(
                        format!("+{}", diff.added),
                        p.alias_state_success_primary,
                    ))
                    .child(stat(
                        format!("−{}", diff.deleted),
                        p.alias_state_error_primary,
                    )),
            )
        });
    let body = step.detail.clone().filter(|_| open).map(|detail| {
        let text = div()
            .pl(px(22.0 + typ.delta()))
            .py(px(4.0))
            .min_w_0()
            .whitespace_normal();
        if thinking {
            text.text_size(px(typ.secondary()))
                .line_height(px(typ.secondary() + 7.0))
                .text_color(p.alias_label_tertiary)
                .child(super::md::render_compact(&detail, key, cx))
        } else {
            text.font_family(cx.theme().typography.code_family.clone())
                .text_size(px(11.0))
                .line_height(px(16.0))
                .text_color(if step.error {
                    p.alias_state_error_primary
                } else {
                    p.alias_label_secondary
                })
                .child(detail)
        }
    });
    let row = div().flex().flex_col().child(header).children(body);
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
        .child(leading(glyph, group.expanded, hot, color.into(), typ))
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
    if scroller.following && group.live.is_some() {
        scroller.handle.scroll_to_bottom();
    }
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
            let handle = handle.clone();
            move |event, window, cx| {
                let delta = event.delta.pixel_delta(window.line_height()).y;
                let max = handle.max_offset().height;
                let offset = handle.offset();
                let next = (offset.y + delta).clamp(-max, px(0.0));
                if next == offset.y {
                    // At the edge the wheel moves the transcript.
                    return;
                }
                handle.set_offset(point(offset.x, next));
                SCROLLERS.with_borrow_mut(|all| {
                    if let Some(scroller) = all.get_mut(&key) {
                        scroller.following = next <= -max + px(1.0);
                    }
                });
                window.refresh();
                cx.stop_propagation();
            }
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
