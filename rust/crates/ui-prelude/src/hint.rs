//! Anchored tooltips matching the oracle `Tooltip`: the bubble hangs off one
//! side of its control after a per-control delay, flips when that side does not
//! fit, and leaves on press or pointer exit.
//!
//! Add a [`Hint`] as a child of the positioned control, and mount [`overlay`]
//! once at the window root. Without the overlay no bubble is drawn.
//!
//! The controls of one toolbar can share a bubble, see [`Hint::within`].

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_core::spring::Spring;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, BoxShadow, Instant, InteractiveElement, IntoElement,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, ParentElement, Pixels, Point, RenderOnce,
    SharedString, Size, Styled, Window, div, point, prelude::FluentBuilder, px,
};

use crate::{
    ActiveTheme,
    metrics::radius,
    morph::morph,
    surface::{From, opaque, reduced_motion, surface},
};

/// Preferred side of the anchor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// Smallest distance kept from the window edges.
const MARGIN: f32 = 12.0;
/// Anchor distance of top and bottom bubbles.
const GAP: f32 = 8.0;
/// What a bar shows around the controls of a group.
const GROUP_CLEARANCE: f32 = 4.0;
/// Anchor distance of left and right bubbles.
const SIDE_GAP: f32 = 10.0;
/// Width of a hover card, and its distance from the row and the window edges.
const CARD_WIDTH: f32 = 244.0;
const CARD_GAP: f32 = 8.0;
/// Hover time before a card appears, and how long after one closes the next
/// row's card appears at once.
const CARD_DELAY_MS: u64 = 500;
const CARD_WARM: Duration = Duration::from_millis(200);
/// How long a shared bubble waits for the pointer to reach the next control.
const LINGER: Duration = Duration::from_millis(140);
/// Seconds and bounce of a shared bubble on its way there.
const GLIDE: (f32, f32) = (0.44, 0.42);

/// Builds a hover card's content for each frame it is shown.
pub type CardContent = Rc<dyn Fn(&mut App) -> AnyElement>;

struct Hover {
    id: SharedString,
    title: Option<SharedString>,
    label: SharedString,
    keys: Vec<String>,
    side: Side,
    align_end: bool,
    max_width: Option<Pixels>,
    card: Option<CardContent>,
    group: Option<SharedString>,
    generation: u64,
    visible: bool,
    /// The pointer left the control, and the bubble waits for the next one.
    leaving: bool,
    /// A press hides the bubble until the pointer leaves the control.
    pressed: bool,
    /// The control's area in the last frame that built it.
    area: gpui::HitboxId,
}

#[derive(Default)]
struct Hints {
    hover: Option<Hover>,
    generation: u64,
    card_left: Option<Instant>,
    bubble: Option<(Bounds<Pixels>, f32)>,
    /// Where the bubble is in this frame, however faint.
    #[cfg(test)]
    placed: Option<Bounds<Pixels>>,
    glide: Option<Glide>,
}

/// Where the shared bubble of a group has its centre.
struct Glide {
    group: SharedString,
    x: Spring,
    y: Spring,
    last: Instant,
}

impl Glide {
    /// Move the bubble of `group` on to `centre`, from where `last` had it, and say
    /// whether it still moves. One that was not on screen starts there.
    fn toward(last: Option<Self>, group: &SharedString, centre: Point<Pixels>) -> (Self, bool) {
        let now = gpui::frame_now();
        let (x, y) = (f32::from(centre.x), f32::from(centre.y));
        let still = |value| Spring::from_duration(value, GLIDE.0, GLIDE.1);
        let mut glide = last
            .filter(|glide| glide.group == *group && !reduced_motion())
            .unwrap_or_else(|| Self { group: group.clone(), x: still(x), y: still(y), last: now });
        let seconds = now.saturating_duration_since(glide.last).as_secs_f32();
        glide.last = now;
        glide.x.set_target(x);
        glide.y.set_target(y);
        let (across, down) = (glide.x.step(seconds), glide.y.step(seconds));
        (glide, across || down)
    }

    fn centre(&self) -> Point<Pixels> {
        point(px(self.x.value()), px(self.y.value()))
    }
}

impl Hints {
    fn take_hover(&mut self) -> Option<Hover> {
        let hover = self.hover.take()?;
        if hover.card.is_some() && hover.visible {
            self.card_left = Some(Instant::now());
        }
        Some(hover)
    }

    /// The pointer left the control. Returns whether the bubble is to go now, or
    /// the generation of a shared one that waits.
    fn leave(&mut self) -> Result<bool, u64> {
        if let Some(hover) = self.hover.as_mut().filter(|hover| hover.group.is_some() && hover.visible) {
            self.generation += 1;
            hover.generation = self.generation;
            hover.leaving = true;
            return Err(self.generation);
        }
        Ok(self.take_hover().is_some_and(|hover| hover.visible))
    }

    /// Whether the shared bubble of `group` is up.
    fn shows(&self, group: Option<&SharedString>) -> bool {
        group.is_some() && self.hover.as_ref().is_some_and(|hover| hover.visible && hover.group.as_ref() == group)
    }
}

thread_local! {
    static HINTS: RefCell<Hints> = RefCell::default();
}

/// Tooltip of the positioned element this is added to as a child.
#[derive(IntoElement)]
pub struct Hint {
    id: SharedString,
    title: Option<SharedString>,
    label: SharedString,
    keys: Vec<String>,
    side: Side,
    align_end: bool,
    max_width: Option<Pixels>,
    card: Option<CardContent>,
    group: Option<SharedString>,
    delay_ms: u64,
    dismiss_on_press: bool,
}

/// Tooltip on `side` of its parent, shown as soon as the pointer enters.
/// `id` must be unique among the hints in the window.
pub fn hint(id: impl Into<SharedString>, label: impl Into<SharedString>, side: Side) -> Hint {
    Hint {
        id: id.into(),
        title: None,
        label: label.into(),
        keys: Vec::new(),
        side,
        align_end: false,
        max_width: None,
        card: None,
        group: None,
        delay_ms: 0,
        dismiss_on_press: true,
    }
}

/// Oracle compact `HoverCard` of the positioned row this is added to as a
/// child, beside the row after half a second. Moving on to another such row
/// shows its card at once.
pub fn hover_card(
    id: impl Into<SharedString>,
    content: impl Fn(&mut App) -> AnyElement + 'static,
) -> Hint {
    Hint {
        card: Some(Rc::new(content)),
        delay_ms: CARD_DELAY_MS,
        ..hint(id, "", Side::Right)
    }
}

impl Hint {
    /// Hover time before the bubble appears.
    pub fn delay(mut self, ms: u64) -> Self {
        self.delay_ms = ms;
        self
    }

    /// Shortcut keycaps drawn after the label.
    pub fn keys(mut self, keys: Vec<String>) -> Self {
        self.keys = keys;
        self
    }

    /// Pin the bubble's right edge to the control's, on top and bottom sides.
    pub fn align_end(mut self) -> Self {
        self.align_end = true;
        self
    }

    /// Widest the bubble may grow; half the window when not set.
    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = Some(px(width));
        self
    }

    /// A heading drawn above the label, in medium weight.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Share one bubble with the other hints of `group`, such as those of a
    /// toolbar. When the pointer goes from one control to the next, the bubble
    /// glides along and its words turn into the next ones.
    pub fn within(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Keep the bubble up, relabelled, when the control is pressed.
    pub fn live(mut self) -> Self {
        self.dismiss_on_press = false;
        self
    }
}

impl RenderOnce for Hint {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        build(self)
    }
}

fn build(hint: Hint) -> AnyElement {
    let Hint {
        id,
        title,
        label,
        keys,
        side,
        align_end,
        max_width,
        card,
        group,
        delay_ms,
        dismiss_on_press,
    } = hint;
    let seen = (id.clone(), label.clone(), card.clone());
    gpui::canvas(
        move |bounds, window, _| {
            let hitbox = window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal);
            HINTS.with_borrow_mut(|hints| {
                if let Some(hover) = hints.hover.as_mut().filter(|hover| hover.id == seen.0) {
                    hover.area = hitbox.id;
                    hover.label = seen.1.clone();
                    hover.card = seen.2.clone();
                }
            });
            hitbox
        },
        move |_, hitbox, window, _| {
            let down_id = id.clone();
            window.on_mouse_event(move |_: &MouseDownEvent, phase, window, _| {
                if dismiss_on_press && phase == gpui::DispatchPhase::Capture {
                    HINTS.with_borrow_mut(|hints| {
                        if let Some(hover) =
                            hints.hover.as_mut().filter(|hover| hover.id == down_id)
                        {
                            hover.pressed = true;
                            if std::mem::take(&mut hover.visible) {
                                window.refresh();
                            }
                        }
                    });
                }
            });
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Capture {
                    return;
                }
                let over = hitbox.is_hovered(window);
                let mut delay_ms = delay_ms;
                let generation = HINTS.with_borrow_mut(|hints| {
                    let current = hints.hover.as_ref().is_some_and(|hover| hover.id == id && !hover.leaving);
                    if over == current {
                        return None;
                    }
                    if !over {
                        match hints.leave() {
                            Ok(true) => window.refresh(),
                            Ok(false) => {}
                            Err(generation) => leave_later(generation, window, cx),
                        }
                        return None;
                    }
                    if hints.shows(group.as_ref()) {
                        delay_ms = 0;
                    }
                    hints.take_hover();
                    if card.is_some()
                        && hints
                            .card_left
                            .is_some_and(|left| left.elapsed() < CARD_WARM)
                    {
                        delay_ms = 0;
                    }
                    hints.generation += 1;
                    hints.hover = Some(Hover {
                        id: id.clone(),
                        title: title.clone(),
                        label: label.clone(),
                        keys: keys.clone(),
                        side,
                        align_end,
                        max_width,
                        card: card.clone(),
                        group: group.clone(),
                        generation: hints.generation,
                        visible: delay_ms == 0,
                        leaving: false,
                        pressed: false,
                        area: hitbox.id,
                    });
                    Some(hints.generation)
                });
                match generation {
                    Some(_) if delay_ms == 0 => window.refresh(),
                    Some(generation) => reveal_later(generation, delay_ms, window, cx),
                    None => {}
                }
            });
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

fn reveal_later(generation: u64, delay_ms: u64, window: &Window, cx: &mut App) {
    let handle = window.window_handle();
    let timer = cx
        .background_executor()
        .timer(Duration::from_millis(delay_ms));
    cx.spawn(async move |cx| {
        timer.await;
        let shown = HINTS.with_borrow_mut(|hints| {
            hints
                .hover
                .as_mut()
                .filter(|hover| hover.generation == generation && !hover.pressed)
                .map(|hover| hover.visible = true)
                .is_some()
        });
        if shown {
            let _ = handle.update(cx, |_, window, _| window.refresh());
        }
    })
    .detach();
}

/// Close the shared bubble unless the pointer reached another control by then.
fn leave_later(generation: u64, window: &Window, cx: &mut App) {
    let handle = window.window_handle();
    let timer = cx.background_executor().timer(LINGER);
    cx.spawn(async move |cx| {
        timer.await;
        let left = HINTS.with_borrow_mut(|hints| {
            let left = hints.hover.as_ref().is_some_and(|hover| hover.leaving && hover.generation == generation);
            left && hints.take_hover().is_some()
        });
        if left {
            let _ = handle.update(cx, |_, window, _| window.refresh());
        }
    })
    .detach();
}

/// Where this frame's bubble is, once it hides what is under it. Native views cut
/// a hole for it, and a bubble that still fades in would show that hole. Known once
/// prepaint has finished.
pub fn bubble_bounds() -> Option<Bounds<Pixels>> {
    bubble_shape().map(|(bounds, _)| bounds)
}

/// [`bubble_bounds`] and the radius of the bubble's corners.
pub fn bubble_shape() -> Option<(Bounds<Pixels>, f32)> {
    HINTS.with_borrow(|hints| hints.bubble)
}

/// Paints the visible bubble above everything else in the window.
pub fn overlay() -> AnyElement {
    gpui::deferred(
        gpui::canvas(
            move |_, window, cx| {
                let glide = HINTS.with_borrow_mut(|hints| {
                    hints.bubble = None;
                    #[cfg(test)]
                    hints.placed.take();
                    hints.glide.take()
                });
                let (id, group, title, label, keys, side, align_end, max_width, card, anchor) = HINTS
                    .with_borrow_mut(|hints| {
                        let hover = hints.hover.as_ref().filter(|hover| hover.visible)?;
                        // Nowhere once the control scrolled or rendered away. A
                        // still frame shows the control without building it.
                        let anchor = window.hitbox_bounds(hover.area)?;
                        Some((
                            hover.id.clone(),
                            hover.group.clone(),
                            hover.title.clone(),
                            hover.label.clone(),
                            hover.keys.clone(),
                            hover.side,
                            hover.align_end,
                            hover.max_width,
                            hover.card.clone(),
                            anchor,
                        ))
                    })?;
                let viewport = window.viewport_size();
                let widest = viewport.width * 0.5;
                let max_width = max_width.map_or(widest, |width| width.min(widest));
                let is_card = card.is_some();
                let (key, mut bubble) = match card {
                    Some(content) => (format!("hover-card-{id}"), card_surface(&id, content(cx), cx)),
                    None => {
                        // One key for the group: it is the same bubble at each control.
                        let id = group.clone().unwrap_or(id);
                        (format!("hint-{id}"), bubble(id, title, label, keys, max_width, cx))
                    }
                };
                let size = bubble.layout_as_root(AvailableSpace::min_size(), window, cx);
                let mut origin = if is_card {
                    place_card(anchor, size, viewport)
                } else {
                    // The controls of a group sit inside a bar; its edge stays clear.
                    let anchor = if group.is_some() { anchor.dilate(px(GROUP_CLEARANCE)) } else { anchor };
                    place(anchor, size, viewport, side, align_end)
                };
                if let Some(group) = group {
                    let half = point(size.width / 2.0, size.height / 2.0);
                    let (glide, moving) = Glide::toward(glide, &group, origin + half);
                    origin = glide.centre() - half;
                    HINTS.with_borrow_mut(|hints| hints.glide = Some(glide));
                    if moving {
                        window.request_motion_frame();
                    }
                }
                let corner = if is_card { radius::LG } else { radius::SM };
                // As large as the last frame painted it.
                let shape = opaque(key, window).map(|scale| {
                    let edge = point(size.width * (1.0 - scale) / 2.0, size.height * (1.0 - scale) / 2.0);
                    (Bounds::new(origin + edge, size.map(|side| side * scale)), corner)
                });
                HINTS.with_borrow_mut(|hints| {
                    hints.bubble = shape;
                    #[cfg(test)]
                    hints.placed.replace(Bounds::new(origin, size));
                });
                bubble.prepaint_at(origin, window, cx);
                Some(bubble)
            },
            |_, bubble, window, cx| {
                clear_on_exit(window);
                if let Some(mut bubble) = bubble {
                    bubble.paint(window, cx);
                }
            },
        )
        .absolute()
        .size_0(),
    )
    .with_priority(100)
    .into_any_element()
}

fn card_surface(id: &SharedString, content: AnyElement, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let shadow = |alpha, y, blur| BoxShadow {
        color: gpui::black().opacity(alpha),
        offset: point(px(0.0), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
    };
    let card = div()
        .w(px(CARD_WIDTH))
        .px(px(16.0))
        .py(px(12.0))
        .rounded(px(radius::LG))
        .bg(p.alias_hovercard_bg)
        .shadow(vec![
            shadow(0.2, 0.0, 1.0),
            shadow(0.02, 0.0, 4.0),
            shadow(0.08, 12.0, 32.0),
        ])
        .font_family(cx.theme().typography.text_family.clone())
        .child(content);
    surface(format!("hover-card-{id}"), From::Offset(-6.0, 0.0), card).into_any_element()
}

/// Beside the row's end edge, else its start edge, with the tops level; a card
/// that would pass the window's bottom is held at its margin.
fn place_card(anchor: Bounds<Pixels>, size: Size<Pixels>, viewport: Size<Pixels>) -> Point<Pixels> {
    let gap = px(CARD_GAP);
    let y = anchor
        .top()
        .min(viewport.height - gap - size.height)
        .max(px(0.0));
    let end = anchor.right() + gap;
    let start = anchor.left() - gap - size.width;
    if end + size.width <= viewport.width - gap {
        point(end, y)
    } else if start >= gap {
        point(start, y)
    } else {
        let x = anchor.left().min(viewport.width - gap - size.width);
        let below = anchor.bottom() + gap;
        if below + size.height <= viewport.height - gap {
            point(x, below)
        } else {
            point(x, (anchor.top() - gap - size.height).max(gap))
        }
    }
}

fn bubble(
    id: SharedString,
    title: Option<SharedString>,
    label: SharedString,
    keys: Vec<String>,
    max_width: Pixels,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let body = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .max_w(max_width)
        .pl(px(7.0))
        .pr(px(if keys.is_empty() { 7.0 } else { 5.0 }))
        .py(px(3.0))
        .rounded(px(radius::SM))
        .bg(p.alias_tooltip_bg)
        .text_color(p.alias_tooltip_label)
        .font_family(cx.theme().typography.text_family.clone())
        .text_size(px(13.0))
        .line_height(px(20.0))
        .when(title.is_some(), |body| body.py(px(6.0)).px(px(9.0)))
        .child(match title {
            Some(title) => div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                .child(div().opacity(0.78).child(label))
                .into_any_element(),
            None => div().min_w_0().child(morph(format!("hint-label-{id}"), label)).into_any_element(),
        })
        .when(!keys.is_empty(), |body| body.child(keycaps(keys, cx)));
    surface(format!("hint-{id}"), From::Center, body).into_any_element()
}

/// Oracle `ShortcutKeys` tooltip variant; a plus-separated combination shares
/// one cap.
fn keycaps(keys: Vec<String>, cx: &App) -> gpui::Div {
    let bg: gpui::Hsla = cx.theme().palette.alias_tooltip_bg.into();
    let cap = bg.blend(gpui::white().opacity(0.18));
    let joined = keys.iter().any(|key| key == "+");
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.0))
        .text_size(px(11.0))
        .line_height(px(14.0))
        .when(joined, |row| {
            row.h(px(16.0)).px(px(4.0)).rounded(px(4.0)).bg(cap)
        })
        .children(keys.into_iter().map(|key| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .when(!joined, |key| {
                    key.min_w(px(16.0))
                        .h(px(16.0))
                        .px(px(2.0))
                        .rounded(px(4.0))
                        .bg(cap)
                })
                .child(key)
        }))
}

/// Oracle `ShortcutKeys` plain variant: unboxed keys in the tertiary ink.
pub fn shortcut_keys(keys: Vec<String>, cx: &App) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(3.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .text_size(px(12.0))
        .line_height(px(16.0))
        .children(keys)
}

/// Oracle `placeTooltip`: the requested side, its opposite, then the
/// perpendicular sides; otherwise the requested side bounded by the window.
fn place(
    anchor: Bounds<Pixels>,
    size: Size<Pixels>,
    viewport: Size<Pixels>,
    side: Side,
    align_end: bool,
) -> Point<Pixels> {
    let margin = px(MARGIN);
    let clamp = |value: Pixels, extent: Pixels, limit: Pixels| {
        value.min(limit - margin - extent).max(margin)
    };
    let x = clamp(
        if align_end {
            anchor.right() - size.width
        } else {
            anchor.center().x - size.width / 2.0
        },
        size.width,
        viewport.width,
    );
    let y = clamp(
        anchor.center().y - size.height / 2.0,
        size.height,
        viewport.height,
    );
    let at = |side| match side {
        Side::Top => point(x, anchor.top() - px(GAP) - size.height),
        Side::Bottom => point(x, anchor.bottom() + px(GAP)),
        Side::Left => point(anchor.left() - px(SIDE_GAP) - size.width, y),
        Side::Right => point(anchor.right() + px(SIDE_GAP), y),
    };
    let order = match side {
        Side::Top => [Side::Top, Side::Bottom, Side::Right, Side::Left],
        Side::Bottom => [Side::Bottom, Side::Top, Side::Right, Side::Left],
        Side::Left => [Side::Left, Side::Right, Side::Bottom, Side::Top],
        Side::Right => [Side::Right, Side::Left, Side::Bottom, Side::Top],
    };
    let fits = |origin: &Point<Pixels>| {
        origin.x >= margin
            && origin.y >= margin
            && origin.x + size.width <= viewport.width - margin
            && origin.y + size.height <= viewport.height - margin
    };
    order.into_iter().map(at).find(fits).unwrap_or_else(|| {
        let origin = at(side);
        point(
            clamp(origin.x, size.width, viewport.width),
            clamp(origin.y, size.height, viewport.height),
        )
    })
}

/// Forget the hovered control when the pointer leaves the window. A finger that
/// lifts moves it to a place outside, by when a tap can have taken the control
/// away with its own listener.
fn clear_on_exit(window: &mut Window) {
    fn forget(window: &mut Window) {
        if HINTS
            .with_borrow_mut(|hints| hints.take_hover())
            .is_some_and(|hover| hover.visible)
        {
            window.refresh();
        }
    }
    window.on_mouse_event(|_: &MouseExitEvent, _, window, _| forget(window));
    window.on_mouse_event(|event: &MouseMoveEvent, _, window, _| {
        if event.position.x < px(0.0) || event.position.y < px(0.0) {
            forget(window);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    fn placed() -> Option<Bounds<Pixels>> {
        HINTS.with_borrow(|hints| hints.placed)
    }

    fn anchor(x: f32, y: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(28.0), px(28.0)))
    }

    #[test]
    fn bubble_centres_on_its_side() {
        let view = size(px(800.0), px(600.0));
        let bubble = size(px(60.0), px(26.0));
        assert_eq!(
            place(anchor(400.0, 300.0), bubble, view, Side::Top, false),
            point(px(384.0), px(266.0))
        );
        assert_eq!(
            place(anchor(400.0, 300.0), bubble, view, Side::Right, false),
            point(px(438.0), px(301.0))
        );
    }

    #[test]
    fn cards_sit_beside_their_row() {
        let view = size(px(800.0), px(600.0));
        let card = size(px(244.0), px(100.0));
        let row = |x, y| Bounds::new(point(px(x), px(y)), size(px(200.0), px(28.0)));
        assert_eq!(
            place_card(row(100.0, 50.0), card, view),
            point(px(308.0), px(50.0))
        );
        assert_eq!(
            place_card(row(590.0, 50.0), card, view),
            point(px(338.0), px(50.0))
        );
        assert_eq!(
            place_card(row(590.0, 550.0), card, view),
            point(px(338.0), px(492.0))
        );
    }

    #[test]
    fn end_alignment_pins_the_right_edges() {
        let view = size(px(800.0), px(600.0));
        let bubble = size(px(60.0), px(26.0));
        assert_eq!(
            place(anchor(400.0, 300.0), bubble, view, Side::Bottom, true),
            point(px(368.0), px(336.0))
        );
    }

    #[test]
    fn bubble_flips_and_stays_inside_the_window() {
        let view = size(px(800.0), px(600.0));
        let bubble = size(px(60.0), px(26.0));
        assert_eq!(
            place(anchor(400.0, 10.0), bubble, view, Side::Top, false).y,
            px(46.0)
        );
        assert_eq!(
            place(anchor(770.0, 300.0), bubble, view, Side::Bottom, false).x,
            px(728.0)
        );
    }

    /// A button in a kept part, below which something moves on its own.
    struct Page {
        built: std::rc::Rc<std::cell::Cell<usize>>,
    }

    impl gpui::Render for Page {
        fn render(&mut self, window: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let part = (!window.keeps("part", 1)).then(|| {
                self.built.set(self.built.get() + 1);
                let button = div().relative().size(px(28.0)).child(hint("help", "What it means", Side::Bottom));
                div().size_full().pl(px(200.0)).pt(px(100.0)).child(button).into_any_element()
            });
            div().size_full().child(gpui::kept("part", 1, part)).child(overlay())
        }
    }

    #[gpui::test]
    fn a_bubble_stays_while_its_part_is_shown_again(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::Theme::init(cx, crate::Appearance::Dark));
        let built = std::rc::Rc::new(std::cell::Cell::new(0));
        let (page, cx) = cx.add_window_view(|_, _| Page { built: built.clone() });
        cx.simulate_mouse_move(point(px(210.0), px(110.0)), None, gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(placed().is_some());
        let before = built.get();
        let mut still = 0;
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(5));
            cx.update(|window, cx| {
                window.only_moves(|_| page.update(cx, |_, cx| cx.notify()));
                window.draw(cx).clear();
                still += usize::from(window.still());
            });
            assert!(placed().is_some(), "the bubble went away under the pointer");
        }
        assert_eq!((still, built.get()), (12, before), "the frames showed the part again");
        cx.simulate_mouse_move(point(px(400.0), px(300.0)), None, gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(placed().is_none());
    }

    /// Two buttons of a toolbar with a gap between them.
    struct Tools;

    impl gpui::Render for Tools {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let tool = |id: &'static str, label: &'static str| {
                div().relative().size(px(32.0)).child(hint(id, label, Side::Top).within("tools").live())
            };
            let tools = div().flex().gap(px(40.0)).child(tool("pause", "Pause")).child(tool("copy", "Copy as Markdown"));
            div().size_full().pl(px(300.0)).pt(px(200.0)).child(tools).child(overlay())
        }
    }

    #[gpui::test]
    fn a_shared_bubble_glides_to_the_next_control(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::Theme::init(cx, crate::Appearance::Dark));
        let (page, cx) = cx.add_window_view(|_, _| Tools);
        let start = gpui::Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let draw = |cx: &mut gpui::VisualTestContext, ms: u64| {
            gpui::at_test_frame(at(ms), || {
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear();
                });
            });
            placed().map(|bounds| f32::from(bounds.center().x))
        };
        let go = |cx: &mut gpui::VisualTestContext, x: f32| {
            cx.simulate_mouse_move(point(px(x), px(216.0)), None, gpui::Modifiers::default());
        };
        draw(cx, 0);
        go(cx, 316.0);
        assert_eq!(draw(cx, 10), Some(316.0), "the first one is there at once");
        assert_eq!(bubble_shape(), None, "a native view keeps covering it while it fades in");
        // The gap between the two keeps it up.
        go(cx, 350.0);
        assert_eq!(draw(cx, 20), Some(316.0));
        go(cx, 388.0);
        let mut last = draw(cx, 28).expect("the bubble stays up");
        assert!(last < 330.0, "it starts from the first control: {last}");
        let mut furthest: f32 = 0.0;
        for frame in 1..=90 {
            let next = draw(cx, 28 + 8 * frame).expect("the bubble stays up");
            assert!((next - last).abs() < 14.0, "it jumps from {last} to {next}");
            furthest = furthest.max(next);
            last = next;
        }
        assert!((last - 388.0).abs() < 0.1, "it stops at {last}");
        assert!((390.0..402.0).contains(&furthest), "it goes a little past its place: {furthest}");
        go(cx, 500.0);
        assert!(draw(cx, 800).is_some(), "it waits for the next control");
        cx.executor().advance_clock(LINGER);
        cx.run_until_parked();
        assert_eq!(draw(cx, 1000), None);
        drop(page);
    }

    /// A button that its own click takes away, such as one that opens a page.
    struct Leaves {
        shown: bool,
    }

    impl gpui::Render for Leaves {
        fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
            use gpui::StatefulInteractiveElement as _;
            let button = self.shown.then(|| {
                div()
                    .id("leaves")
                    .relative()
                    .size(px(28.0))
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.shown = false;
                        cx.notify();
                    }))
                    .child(hint("leaves", "Copy", Side::Bottom).live())
            });
            div().size_full().pl(px(200.0)).pt(px(100.0)).children(button).child(overlay())
        }
    }

    #[gpui::test]
    fn a_tap_that_takes_the_button_away_leaves_no_bubble(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::Theme::init(cx, crate::Appearance::Dark));
        let (page, cx) = cx.add_window_view(|_, _| Leaves { shown: true });
        let at = point(px(210.0), px(110.0));
        cx.simulate_mouse_move(at, None, gpui::Modifiers::default());
        assert!(placed().is_some());
        cx.simulate_click(at, gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(!page.read_with(cx, |page, _| page.shown));
        // What the browser's window sends once the finger has lifted.
        cx.simulate_mouse_move(point(px(-1.0), px(-1.0)), None, gpui::Modifiers::default());
        page.update(cx, |page, cx| {
            page.shown = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(placed().is_none(), "the bubble came back with the button");
    }
}
