//! Transcript bottom-follow, reading positions and scrollbar.
//!
//! The oracle `ScrollFollow` keeps the latest content in view until the reader
//! scrolls up, resumes within 25px of the floor, and restores the position a
//! reader left in each session.

use std::cell::Cell;
use std::rc::Rc;

use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ListOffset, ListState, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    StatefulInteractiveElement, Styled, Window, div, point, px,
};

use super::Hero;
use super::chat::ChatLine;

/// Distance from the floor that still counts as following.
const NEAR_FLOOR: f32 = 25.0;
/// Portion of the remaining distance covered per frame by the return glide.
const GLIDE: f32 = 0.22;
/// Rows remembered after the top one, more than a turn folds away as a rule.
const STAND_INS: usize = 64;
const BAR_WIDTH: f32 = 5.0;
const BAR_MIN: f32 = 24.0;

/// Follow intent of the open transcript.
pub(super) struct Follow {
    active: bool,
    /// The return button is easing toward the floor.
    gliding: bool,
    /// Position to restore once the chat's rows exist.
    restore: Option<Position>,
    /// Pointer grip inside the dragged thumb.
    drag: Rc<Cell<Option<Pixels>>>,
}

impl Default for Follow {
    fn default() -> Self {
        Self {
            active: true,
            gliding: false,
            restore: None,
            drag: Rc::default(),
        }
    }
}

/// Where a reader left a chat. Rows are numbered from the oldest one loaded,
/// so the place is known by its row's key.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Position {
    /// The top row and those after it, which stand in once it is folded away.
    rows: Vec<RowAnchor>,
    /// Of the first of `rows`.
    offset: Pixels,
}

#[derive(Clone, Debug, PartialEq)]
enum RowAnchor {
    Key(String),
    Summary(i64),
    // Prepending steps renumbers their render keys, but not their events.
    Step { seq: i64, rank: u8, call: Option<String> },
}

impl RowAnchor {
    fn read(line: &ChatLine) -> Option<Self> {
        match line {
            ChatLine::Step { member, .. } if member.step.seq > 0 => Some(Self::Step {
                seq: member.step.seq,
                rank: member.step.rank,
                call: member.step.call_id().map(str::to_owned),
            }),
            ChatLine::Summary { history_span: Some((_, last)), .. } => Some(Self::Summary(*last)),
            _ => line.key().map(|key| Self::Key(key.to_owned())),
        }
    }

    fn matches(&self, line: &ChatLine) -> bool {
        match self {
            Self::Key(key) => line.key() == Some(key),
            Self::Summary(seq) => matches!(line, ChatLine::Summary { history_span: Some((first, last)), .. }
                if (first..=last).contains(&seq)),
            Self::Step { seq, rank, call } => matches!(line, ChatLine::Step { member, .. }
                if member.step.seq == *seq && member.step.rank == *rank && member.step.call_id() == call.as_deref()),
        }
    }
}

impl Position {
    fn read(top: ListOffset, lines: &[ChatLine]) -> Option<Self> {
        let rest = lines.get(top.item_ix..)?;
        let rows: Vec<_> = rest.iter().filter_map(RowAnchor::read).take(STAND_INS).collect();
        let exact = rest.first()?.key().is_some();
        let offset = if exact { top.offset_in_item } else { px(0.0) };
        (!rows.is_empty()).then_some(Self { rows, offset })
    }

    pub(super) fn find(&self, lines: &[ChatLine]) -> Option<ListOffset> {
        self.rows.iter().enumerate().find_map(|(nth, row)| {
            let item_ix = lines.iter().position(|line| row.matches(line))?;
            let offset_in_item = if nth == 0 { self.offset } else { px(0.0) };
            Some(ListOffset { item_ix, offset_in_item })
        })
    }

    /// The row at the top, without substituting a later row.
    pub(super) fn exact(&self, lines: &[ChatLine]) -> Option<ListOffset> {
        let row = self.rows.first()?;
        let item_ix = lines.iter().position(|line| row.matches(line))?;
        Some(ListOffset { item_ix, offset_in_item: self.offset })
    }
}

impl Follow {
    /// Follow from now on, dropping any pending restore.
    pub(super) fn start(&mut self) {
        self.active = true;
        self.gliding = false;
        self.restore = None;
    }

    /// The reader or a jump owns the position.
    pub(super) fn release(&mut self) {
        self.active = false;
        self.gliding = false;
        self.restore = None;
    }

    pub(super) fn restoring(position: Option<Position>) -> Self {
        Self {
            active: position.is_none(),
            restore: position,
            ..Self::default()
        }
    }

    /// Position worth restoring: none while following.
    pub(super) fn position(&self, list: &ListState, lines: &[ChatLine]) -> Option<Position> {
        if self.active {
            return None;
        }
        self.restore.clone().or_else(|| Position::read(list.logical_scroll_top(), lines))
    }

    pub(super) fn is_following(&self) -> bool {
        self.active
    }
}

/// Pixels left below the viewport.
fn remaining(list: &ListState) -> f32 {
    let max = f32::from(list.max_offset_for_scrollbar().height);
    max + f32::from(list.scroll_px_offset_for_scrollbar().y)
}

impl Hero {
    /// Adopt a wheel gesture over the transcript.
    pub(super) fn transcript_wheeled(
        &mut self,
        delta: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if delta == px(0.0) {
            return;
        }
        // A scrolled transcript moved the selection the Quote action is over.
        // What a finger has at a selection comes back once the scroll ends.
        if !dsh_ui_prelude::touch::is() {
            self.dismiss_quote_action(cx);
        }
        let before = (
            self.turn.rail.reader_scrolled,
            self.turn.follow.gliding,
            self.turn.follow.restore.is_some(),
            self.turn.follow.active,
        );
        self.turn.rail.reader_scrolled = true;
        self.turn.rail.older_failed = false;
        self.turn.follow.gliding = false;
        self.turn.follow.restore = None;
        let released_landing = std::mem::replace(&mut self.turn.rail.landing_room, px(0.0)) != px(0.0);
        if delta > px(0.0) {
            self.turn.follow.active = false;
            self.turn.rail.local_page_requested = true;
        }
        let changed = before
            != (
                self.turn.rail.reader_scrolled,
                self.turn.follow.gliding,
                self.turn.follow.restore.is_some(),
                self.turn.follow.active,
            );
        if changed || released_landing {
            cx.notify();
        }
        // The list applies the same event and repaints itself when it moves;
        // classify the position it lands on, and repaint only when that
        // changes follow state, so wheeling at a list end draws nothing.
        let up = delta > px(0.0);
        cx.on_next_frame(window, move |hero, window, cx| {
            let left = remaining(&hero.turn.list);
            let fits = f32::from(hero.turn.list.max_offset_for_scrollbar().height) <= 0.5;
            if !up && hero.turn.parked_reader() && left <= NEAR_FLOOR && hero.restore_local_for_reader() {
                cx.notify();
                return;
            }
            let local_history = hero.turn.transcript.dropped() || hero.turn.has_local_read_page();
            let active = (!up && left <= NEAR_FLOOR) || fits && (!up || !local_history);
            if active && !hero.turn.follow.active {
                hero.turn.follow.active = true;
                cx.notify();
            }
            if up {
                hero.load_older_near_top(false, window, cx);
            }
        });
    }

    /// Apply follow intent before the transcript lays out.
    pub(super) fn settle_transcript(&mut self, window: &Window) {
        if !self.turn.lines.borrow().is_empty()
            && self.turn.snapshot_ready
            && let Some(position) = self.turn.follow.restore.take()
        {
            match position.find(&self.turn.lines.borrow()) {
                Some(top) => self.turn.list.scroll_to(top),
                // Its history is not loaded any more.
                None => self.turn.follow.start(),
            }
        }
        if self.turn.follow.gliding {
            let left = remaining(&self.turn.list);
            if left <= 1.0 || super::motion::reduced() {
                self.turn.follow.start();
            } else {
                self.turn.list.scroll_by(px((left * GLIDE).max(1.0)));
                window.request_motion_frame();
            }
        }
        if self.turn.follow.active {
            self.turn.rail.landing_room = px(0.0);
            self.turn.resume_bounded_follow();
            // Past the end clamps to the floor once rows are measured.
            self.turn.list.scroll_to(ListOffset {
                item_ix: self.turn.lines.borrow().len(),
                offset_in_item: px(0.0),
            });
        }
    }

    /// Oracle `toBottom` control, shown while the reader is away from the floor.
    pub(super) fn to_bottom_button(
        &self,
        content_width: f32,
        column: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.turn.follow.active || self.turn.follow.gliding
            || remaining(&self.turn.list) <= 1.0 && !self.turn.parked_reader()
        {
            return None;
        }
        let theme = cx.theme();
        let p = theme.palette;
        let right = ((column - super::composer::scroll_gutter() - content_width) / 2.0).max(32.0)
            + super::composer::scroll_gutter();
        Some(
            div()
                .id("transcript-to-bottom")
                .debug_selector(|| "transcript-to-bottom".into())
                .absolute()
                .bottom(px(16.0))
                .right(px(right))
                .flex()
                .items_center()
                .justify_center()
                .size(px(34.0))
                .rounded_full()
                .occlude()
                .cursor_pointer()
                .bg(p.alias_button_floating_fill)
                .hover(|button| button.bg(p.alias_button_floating_hover))
                .shadow(theme.elevation_panel(p.alias_border_l3))
                .child(
                    icon("chevron-down-outline")
                        .size(16.0)
                        .color(p.alias_label_primary),
                )
                .on_click(cx.listener(|hero, _, _, cx| {
                    hero.turn.follow.restore = None;
                    hero.turn.follow.gliding = true;
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    /// The scroll body's 5px bar. The oracle scrollport includes the composer,
    /// so the track runs to the window's bottom edge.
    pub(super) fn transcript_scrollbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let list = self.turn.list.clone();
        let drag = self.turn.follow.drag.clone();
        let hero = cx.weak_entity();
        gpui::canvas(
            |bounds, window, _| {
                window.insert_hitbox(bounds, gpui::HitboxBehavior::BlockMouseExceptScroll)
            },
            move |track, hitbox, window, _| {
                let viewport = f32::from(list.viewport_bounds().size.height);
                let max = f32::from(list.max_offset_for_scrollbar().height);
                if max <= 0.5 || viewport <= 0.0 {
                    return;
                }
                let height = f32::from(track.size.height);
                let thumb = (height * height / (height + max)).clamp(BAR_MIN.min(height), height);
                let offset = -f32::from(list.scroll_px_offset_for_scrollbar().y);
                let top = track.top() + px((height - thumb) * (offset / max).clamp(0.0, 1.0));
                let bounds = gpui::Bounds::new(
                    point(track.left(), top),
                    gpui::size(track.size.width, px(thumb)),
                );
                let held = drag.get().is_some();
                let hovered = held
                    || (hitbox.is_hovered(window) && bounds.contains(&window.mouse_position()));
                window.paint_quad(
                    gpui::fill(
                        bounds,
                        if hovered {
                            p.alias_scrollbar_hover_l1
                        } else {
                            p.alias_scrollbar_bg_l1
                        },
                    )
                    .corner_radii(px(BAR_WIDTH / 2.0)),
                );

                let scroll_to = move |list: &ListState, pointer: Pixels, grip: Pixels| {
                    let travel = (height - thumb).max(1.0);
                    let at = (f32::from(pointer - grip - track.top()) / travel).clamp(0.0, 1.0);
                    let now = -f32::from(list.scroll_px_offset_for_scrollbar().y);
                    list.scroll_by(px(at * max - now));
                    at >= 1.0
                };
                window.on_mouse_event({
                    let (drag, list, hero, hitbox) =
                        (drag.clone(), list.clone(), hero.clone(), hitbox.clone());
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != gpui::DispatchPhase::Bubble
                            || event.button != MouseButton::Left
                            || !hitbox.is_hovered(window)
                        {
                            return;
                        }
                        let grip = if bounds.contains(&event.position) {
                            event.position.y - bounds.top()
                        } else {
                            px(thumb / 2.0)
                        };
                        drag.set(Some(grip));
                        scroll_to(&list, event.position.y, grip);
                        let _ = hero.update(cx, |hero, cx| {
                            hero.turn.follow.release();
                            hero.turn.rail.landing_room = px(0.0);
                            hero.turn.rail.reader_scrolled = true;
                            hero.turn.rail.local_page_requested = true;
                            cx.notify();
                        });
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event({
                    let (drag, list, hero) = (drag.clone(), list.clone(), hero.clone());
                    move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == gpui::DispatchPhase::Capture
                            && let Some(grip) = drag.get()
                        {
                            let floor = scroll_to(&list, event.position.y, grip);
                            let _ = hero.update(cx, |hero, cx| {
                                hero.turn.follow.active = floor;
                                hero.turn.rail.local_page_requested = !floor;
                                cx.notify();
                            });
                        }
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, _, window, _| {
                    if drag.take().is_some() {
                        window.refresh();
                    }
                });
            },
        )
        .absolute()
        .top(px(super::chat::HEADER_HEIGHT))
        .bottom_0()
        .right(px(2.0))
        .w(px(BAR_WIDTH))
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_found_again_by_its_row() {
        let rows = |keys: &[&str]| -> Vec<ChatLine> {
            keys.iter().map(|key| ChatLine::Inherited { key: (*key).to_owned() }).collect()
        };
        let top = |item_ix, offset: f32| ListOffset { item_ix, offset_in_item: px(offset) };
        let place = Position::read(top(1, 12.0), &rows(&["a", "b", "c"])).unwrap();
        let found = |keys: &[&str]| {
            place.find(&rows(keys)).map(|top| (top.item_ix, top.offset_in_item))
        };
        // Older rows were loaded above, or fewer than before.
        assert_eq!(found(&["x", "y", "a", "b", "c"]), Some((3, px(12.0))));
        assert_eq!(found(&["b", "c"]), Some((0, px(12.0))));
        // Its row was folded away: the next one stands in.
        assert_eq!(found(&["a", "c", "d"]), Some((1, px(0.0))));
        assert_eq!(found(&["d"]), None);
        assert_eq!(Position::read(top(3, 0.0), &rows(&["a"])), None);
    }

    #[test]
    fn prepending_earlier_work_anchors_the_same_group_not_its_ordinal() {
        let summary = |key: &str, first, last| ChatLine::Summary {
            key: key.to_owned(), history_span: Some((first, last)), top: 0.0, kinds: Vec::new(),
            live: None, expanded: false, members: Vec::new(),
        };
        let old = [summary("turn:7:step:0:group", 100, 115)];
        let position = Position::read(ListOffset { item_ix: 0, offset_in_item: px(9.0) }, &old).unwrap();
        let new = [summary("turn:7:step:0:group", 70, 75), summary("turn:7:step:16:group", 90, 115)];
        let restored = position.find(&new).unwrap();
        assert_eq!(restored.item_ix, 1);
        assert_eq!(restored.offset_in_item, px(9.0));
    }
}
