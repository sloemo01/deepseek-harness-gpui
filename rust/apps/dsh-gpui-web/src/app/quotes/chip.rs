//! Quote excerpt presentation: the width-capped inline chip with its full-text
//! hover card, and the mixed text flow of a sent user message.
//!
//! Port of `ui-primitives/src/QuotePreview.tsx` (both the inert sent form and
//! the composer form with a removal button) and of the
//! `conversation.user.text.node` renderer `QuotedUserText.tsx`.

use std::cell::RefCell;
use std::rc::Rc;

use dsh_session_message_quotes::units::u042b::{QUOTE_MARK_BOX, QuoteMark};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Localize, icon, locale::ns};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnchoredPositionMode, AnyElement, App, Bounds, Corner, InteractiveElement, IntoElement,
    ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window,
    ScrollHandle, anchored, canvas, deferred, div, point, px, relative,
};

use super::Hero;
use super::rule::Node;

/// `max-width: min(80%, 300px)` — the 300px leg of the chip width cap.
pub(super) const CHIP_MAX_WIDTH: f32 = 300.0;
/// `gap: 4px` between the mark and the excerpt.
const CHIP_GAP: f32 = 4.0;
/// The excerpt hover card's width cap.
const POPOVER_MAX_WIDTH: f32 = 300.0;
/// `ANCHOR_GAP`: distance between the chip and its hover card.
const POPOVER_GAP: f32 = 8.0;
/// The card's height cap; longer excerpts scroll inside it.
const POPOVER_MAX_HEIGHT: f32 = 300.0;
/// The card's scroll thumb: width and inset from the card's right edge.
const THUMB_WIDTH: f32 = 4.0;
const THUMB_INSET: f32 = 3.0;
/// `VIEWPORT_MARGIN`: the card's distance from the window edges.
const VIEWPORT_MARGIN: f32 = 8.0;
/// Room below the chip that keeps the card under it; with less, and more room
/// above, the card opens above (oracle `onTop` for a card of this height).
const POPOVER_BELOW_MIN: f32 = 160.0;

thread_local! {
    /// The chip whose hover card is open, so a later frame can close it.
    static HOVERED: RefCell<Option<SharedString>> = RefCell::default();
    /// The hovered chip's window bounds and the viewport height, from its
    /// last paint.
    static ANCHOR: RefCell<Option<Anchor>> = RefCell::default();
    /// The open card's scroll position, so its thumb follows the text.
    static CARD_SCROLL: ScrollHandle = ScrollHandle::new();
}

/// The scroll thumb's top and height inside a card `visible` tall showing
/// `content` of text scrolled `offset` down; `None` when nothing overflows.
pub(super) fn thumb(visible: f32, content: f32, offset: f32) -> Option<(f32, f32)> {
    if content <= visible + 0.5 || visible <= 0.0 {
        return None;
    }
    let height = (visible * visible / content).max(16.0).min(visible);
    let travel = visible - height;
    let ratio = (offset / (content - visible)).clamp(0.0, 1.0);
    Some((travel * ratio, height))
}

/// Where the open hover card sits, from the hovered chip's painted bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Anchor {
    left: f32,
    top: f32,
    bottom: f32,
    viewport: f32,
}

/// Record the hovered chip's bounds; true when they changed, so the card
/// placed from the previous frame is drawn again.
fn set_anchor(bounds: Bounds<Pixels>, viewport: f32) -> bool {
    let next = Anchor {
        left: bounds.left().into(),
        top: bounds.top().into(),
        bottom: bounds.bottom().into(),
        viewport,
    };
    ANCHOR.with(|anchor| anchor.borrow_mut().replace(next) != Some(next))
}

fn anchor() -> Option<Anchor> {
    ANCHOR.with(|anchor| *anchor.borrow())
}

/// The card's placement: below the chip with `POPOVER_GAP`, or above it when
/// the room below is short and the room above is larger (HoverCard inline
/// variant). Returns whether it opens above, its edge `y`, and its height cap.
pub(super) fn card_placement(anchor: Anchor) -> (bool, f32, f32) {
    let below_top = anchor.bottom + POPOVER_GAP;
    let below = (anchor.viewport - below_top - VIEWPORT_MARGIN).max(0.0);
    let above = (anchor.top - POPOVER_GAP - VIEWPORT_MARGIN).max(0.0);
    if below < POPOVER_BELOW_MIN && above > below {
        (true, anchor.top - POPOVER_GAP, above)
    } else {
        (false, below_top, below)
    }
}

fn hovered(id: &SharedString) -> bool {
    HOVERED.with_borrow(|hovered| hovered.as_ref() == Some(id))
}

fn set_hovered(id: SharedString, over: bool) {
    HOVERED.with_borrow_mut(|hovered| {
        if over {
            if hovered.as_ref() != Some(&id) {
                // A newly hovered chip waits for its own bounds and opens
                // its card scrolled to the top.
                ANCHOR.with(|anchor| anchor.borrow_mut().take());
                CARD_SCROLL.with(|scroll| scroll.set_offset(point(px(0.0), px(0.0))));
            }
            *hovered = Some(id);
        } else if hovered.as_ref() == Some(&id) {
            *hovered = None;
            ANCHOR.with(|anchor| anchor.borrow_mut().take());
        }
    });
}

/// Collapse whitespace for the single inline line: every run, line breaks
/// included, becomes one space, as the oracle's `white-space: nowrap` renders.
pub(super) fn collapse_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending = false;
    for c in text.chars() {
        if c.is_whitespace() {
            pending = !out.is_empty();
        } else {
            if pending {
                out.push(' ');
                pending = false;
            }
            out.push(c);
        }
    }
    out
}

/// The inert sent-quote excerpt and the removable composer chip.
pub(super) struct QuoteChip<'a> {
    pub(super) id: SharedString,
    pub(super) text: &'a str,
    /// Short name shown in place of the text; the card keeps the text.
    pub(super) label: Option<&'a str>,
    /// `Some` for a composer chip: removing it drops the owning quote.
    pub(super) removal: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

/// Render one quote preview: the mark (or its removal button), the one-line
/// ellipsized excerpt, and the full text in a hover card that opens at once.
pub(super) fn quote_chip(chip: QuoteChip<'_>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    let font_size = theme.typography.content_font_size;
    let line_height = 20.0 + theme.typography.delta();
    let mark_color = p.alias_state_business_primary;
    let id = chip.id.clone();
    let finger = dsh_ui_prelude::touch::is();
    let show_close = chip.removal.is_some() && (finger || hovered(&id));

    let affordance: AnyElement = match (&chip.removal, show_close) {
        (Some(remove), close) => {
            let remove = remove.clone();
            div()
                .id(SharedString::from(format!("quote-remove:{id}")))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(QUOTE_MARK_BOX))
                .hit_slop(dsh_ui_prelude::touch::slop(QUOTE_MARK_BOX), dsh_ui_prelude::touch::slop(QUOTE_MARK_BOX))
                .rounded(px(QUOTE_MARK_BOX / 2.0))
                .cursor_pointer()
                .child(if close {
                    icon("close-outline")
                        .size(12.0)
                        .color(mark_color)
                        .into_any_element()
                } else {
                    QuoteMark::new().color(mark_color).into_any_element()
                })
                .on_click(move |_event, window, cx| {
                    if finger {
                        // The chip under it opens its card with a tap.
                        cx.stop_propagation();
                    }
                    remove(window, cx);
                })
                .into_any_element()
        }
        (None, _) => div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(QUOTE_MARK_BOX))
            .child(QuoteMark::new().color(mark_color))
            .into_any_element(),
    };

    let entry = div()
        .flex()
        .items_center()
        .gap(px(CHIP_GAP))
        .min_w_0()
        .max_w(px(CHIP_MAX_WIDTH));
    let entry = entry.child(affordance).child(
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(SharedString::from(collapse_inline(chip.label.unwrap_or(chip.text)))),
    );

    let mut root = div()
        .id(SharedString::from(format!("quote:{id}")))
        .debug_selector({
            let id = id.clone();
            move || id.to_string()
        })
        // `display: inline-flex; align-items: baseline`, cap `min(80%, 300px)`.
        .max_w(relative(0.8))
        .flex()
        .min_w_0()
        .font_family(theme.typography.text_family.clone())
        .text_size(px(font_size))
        .line_height(px(line_height))
        .text_color(mark_color)
        .map(|chip| {
            let id = id.clone();
            if !finger {
                return chip.on_hover(move |over: &bool, window, _cx| {
                    set_hovered(id.clone(), *over);
                    window.refresh();
                });
            }
            // A tap opens the card, and the next one anywhere closes it.
            let tapped = id.clone();
            chip.on_click(move |_, window, _cx| {
                set_hovered(tapped.clone(), !hovered(&tapped));
                window.refresh();
            })
            .on_mouse_down_out(move |_, window, _cx| {
                if hovered(&id) {
                    set_hovered(id.clone(), false);
                    window.refresh();
                }
            })
        })
        .child(entry)
        .child({
            let id = id.clone();
            canvas(
                move |bounds, window, _cx| {
                    if hovered(&id) && set_anchor(bounds, window.viewport_size().height.into()) {
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        });
    if hovered(&id)
        && let Some(anchor) = anchor()
    {
        root = root.child(popover(chip.text, anchor, cx));
    }
    root.into_any_element()
}

/// The excerpt's full text in the shared hover-card chrome; it opens whether
/// or not the inline line is clipped, so mounting a quote reads no layout.
fn popover(text: &str, anchor: Anchor, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    let (above, edge, room) = card_placement(anchor);
    let max_height = room.min(POPOVER_MAX_HEIGHT);
    let scroll = CARD_SCROLL.with(Clone::clone);
    let body = div()
        .id("quote-hover-card-body")
        .max_h(px(max_height))
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .child(
            div()
                .px(px(10.0))
                .py(px(8.0))
                .text_size(px(14.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_primary)
                .whitespace_normal()
                .child(SharedString::from(text.to_owned())),
        );
    let visible: f32 = scroll.bounds().size.height.into();
    let overflow: f32 = scroll.max_offset().height.into();
    let offset: f32 = (-scroll.offset().y).into();
    let thumb = thumb(visible, visible + overflow, offset).map(|(top, height)| {
        div()
            .absolute()
            .top(px(top))
            .right(px(THUMB_INSET))
            .w(px(THUMB_WIDTH))
            .h(px(height))
            .rounded(px(THUMB_WIDTH / 2.0))
            .bg(p.alias_scrollbar_bg_l2)
    });
    deferred(
        anchored()
            .position_mode(AnchoredPositionMode::Window)
            .anchor(if above { Corner::BottomLeft } else { Corner::TopLeft })
            .position(point(px(anchor.left), px(edge)))
            .snap_to_window_with_margin(px(VIEWPORT_MARGIN))
            .child(
                crate::app::motion::menu("quote-hover-card", div()
                    .id("quote-hover-card")
                    .relative()
                    .max_w(px(POPOVER_MAX_WIDTH))
                    .max_h(px(max_height))
                    .min_w_0()
                    .overflow_hidden()
                    .rounded(px(radius::LG))
                    .cover_platform_views()
                    .bg(p.alias_hovercard_bg)
                    .shadow(theme.elevation_panel(p.alias_border_l3))
                    // The body scrolls first (its listener runs before this
                    // one); the wheel then stops here so the transcript under
                    // the card stays put.
                    .on_scroll_wheel(|_, window, cx| {
                        cx.stop_propagation();
                        window.refresh();
                    })
                    .child(body)
                    .children(thumb)),
            ),
    )
    .with_priority(1)
    .into_any_element()
}

/// The composer's chips: one removable preview per quote, in draft order.
pub(super) fn composer_chips(
    texts: Vec<(String, Option<String>)>,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Vec<AnyElement> {
    texts
        .into_iter()
        .enumerate()
        .map(|(index, (text, label))| {
            let hero = hero.clone();
            let removal: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_window, cx| {
                let _ = hero.update(cx, |hero, cx| {
                    hero.remove_quote(index, cx);
                });
            });
            quote_chip(
                QuoteChip {
                    id: SharedString::from(format!("composer-quote-{index}")),
                    text: &text,
                    label: label.as_deref(),
                    removal: Some(removal),
                },
                cx,
            )
        })
        .collect()
}

/// Quote ranges take precedence; plugin references precede ordinary file links.
/// Only the draft chip opens details. Sent chips are inert, as in PluginReference.
pub(super) fn references(
    text: &str,
    session: Option<&str>,
    id: &str,
    open: super::super::md::OpenPath,
    cx: &App,
) -> AnyElement {
    use dsh_client_ui_core::composer::plugin::next_mention;
    use dsh_client_ui_plugin_manager::units::u151b::artwork::{artwork, Artwork};
    use dsh_client_ui_primitives::units::u146c::atoms::{tag, TagTone};
    use super::super::md::render_user;

    let mut next = next_mention(text, 0);
    if next.is_none() {
        return render_user(text, session, id, open, cx);
    }
    let mut flow = div().flex().flex_wrap().items_baseline().w_full().min_w_0();
    let mut at = 0;
    while let Some((range, _, label)) = next {
        if range.start > at {
            flow = flow.child(render_user(&text[at..range.start], session,
                &format!("{id}:p{at}"), open.clone(), cx));
        }
        let content = div().flex().items_center().gap(px(4.0))
            .child(artwork(Artwork::Default, 14.0)).child(SharedString::from(label));
        flow = flow.child(tag(TagTone::Neutral, content, cx));
        at = range.end;
        next = next_mention(text, at);
    }
    if at < text.len() {
        flow = flow.child(render_user(&text[at..], session, &format!("{id}:p{at}"), open, cx));
    }
    flow.into_any_element()
}

/// A sent message's text with quote runs rendered as inert excerpts.
///
/// Consecutive plain runs are rendered by the Markdown user-text renderer, so
/// mentions and file references keep working around the quotes.
pub(super) fn user_text(
    text: &str,
    nodes: &[Node],
    session: Option<&str>,
    id: &str,
    open: super::super::md::OpenPath,
    cx: &App,
) -> AnyElement {
    let line_height = cx.theme().typography.content_font_size + 6.0;
    let mut flow = div().flex().flex_wrap().items_baseline().w_full().min_w_0();
    for (index, node) in nodes.iter().enumerate() {
        match node {
            Node::Text { start, end } => {
                let slice = &text[*start..*end];
                if slice.trim().is_empty() {
                    continue;
                }
                let chunk = format!("{id}:q{index}");
                flow = flow.child(
                    div()
                        .min_w_0()
                        .child(references(slice, session, &chunk, open.clone(), cx)),
                );
            }
            Node::Quote { text: excerpt, .. } => {
                flow = flow.child(quote_chip(
                    QuoteChip {
                        id: SharedString::from(format!("sent-quote-{id}-{index}")),
                        text: excerpt,
                        label: None,
                        removal: None,
                    },
                    cx,
                ));
            }
            Node::Separator { breaks, .. } => {
                if *breaks == 0 {
                    // One blank line beside a quote reads as a space.
                    flow = flow.child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .child(SharedString::from(" ")),
                    );
                } else {
                    for step in 0..*breaks {
                        flow = flow.child(if step == 0 {
                            // A full-width zero-height row breaks the line.
                            div().w_full().h(px(0.0))
                        } else {
                            div().w_full().h(px(line_height))
                        });
                    }
                }
            }
        }
    }
    flow.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_width_cap_matches_the_oracle_css() {
        assert_eq!(CHIP_MAX_WIDTH, 300.0);
    }

    #[test]
    fn hover_card_opens_below_with_room_and_above_near_the_bottom() {
        let mid = Anchor { left: 10.0, top: 100.0, bottom: 120.0, viewport: 800.0 };
        assert_eq!(card_placement(mid), (false, 128.0, 664.0));
        // A composer chip near the window bottom: the card sits 8px above it.
        let low = Anchor { left: 10.0, top: 700.0, bottom: 720.0, viewport: 800.0 };
        assert_eq!(card_placement(low), (true, 692.0, 684.0));
    }

    #[test]
    fn card_thumb_tracks_the_scroll_and_hides_without_overflow() {
        assert_eq!(thumb(300.0, 280.0, 0.0), None);
        assert_eq!(thumb(300.0, 600.0, 0.0), Some((0.0, 150.0)));
        assert_eq!(thumb(300.0, 600.0, 300.0), Some((150.0, 150.0)));
    }

    #[test]
    fn inline_excerpt_collapses_every_whitespace_run() {
        assert_eq!(collapse_inline("a\nb"), "a b");
        assert_eq!(collapse_inline("a \n\t  b"), "a b");
        assert_eq!(collapse_inline("  lead"), "lead");
        assert_eq!(collapse_inline("trail  "), "trail");
        assert_eq!(collapse_inline(""), "");
        assert_eq!(collapse_inline("世界\n\n你好"), "世界 你好");
    }
}
