//! Anchor-preserving tooltip state, placement arithmetic, and GPUI presentation.

use std::{cell::RefCell, rc::Rc, time::Duration};

use dsh_ui_prelude::{
    ActiveTheme, div,
    gpui::{
        self, Animation, AnimationExt, AnyElement, App, Bounds, Context, Display, Element,
        ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, MouseButton, Pixels,
        Position, Render, Style, Timer, Window, point, prelude::*, px, relative, size,
    },
    metrics::{motion, radius},
};

use crate::units::u131b::PrimitiveHostFacts;

/// Bubble placement relative to the anchor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TooltipSide {
    Left,
    #[default]
    Right,
    Bottom,
    Top,
}

impl TooltipSide {
    fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Bottom => Self::Top,
            Self::Top => Self::Bottom,
        }
    }

    fn horizontal(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// Horizontal anchor-edge alignment for vertical bubbles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TooltipAlign {
    #[default]
    Center,
    End,
}

/// Anchor edges in viewport coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TooltipAnchor {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipPlacementInput {
    pub anchor: TooltipAnchor,
    pub width: f32,
    pub height: f32,
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub side: TooltipSide,
    pub align: TooltipAlign,
    pub gap: f32,
}

/// Border-box coordinates and the selected side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipPlacement {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub side: TooltipSide,
    pub overflow: bool,
}

/// Deterministic placement from `tooltip-placement.ts`.
pub fn place_tooltip(input: TooltipPlacementInput) -> TooltipPlacement {
    let margin = 12.0;
    let max_width = (input.viewport_width - margin * 2.0).max(0.0);
    let max_height = (input.viewport_height - margin * 2.0).max(0.0);
    let width = input.width.min(max_width);
    let height = input.height.min(max_height);
    let clamp_x = |x: f32| (x.min(input.viewport_width - margin - width)).max(margin);
    let clamp_y = |y: f32| (y.min(input.viewport_height - margin - height)).max(margin);
    let anchor = input.anchor;
    let position = |side: TooltipSide| match side {
        TooltipSide::Right => (
            anchor.right + 10.0,
            clamp_y((anchor.top + anchor.bottom - height) / 2.0),
        ),
        TooltipSide::Left => (
            anchor.left - 10.0 - width,
            clamp_y((anchor.top + anchor.bottom - height) / 2.0),
        ),
        TooltipSide::Bottom => (
            clamp_x(if input.align == TooltipAlign::End {
                anchor.right - width
            } else {
                (anchor.left + anchor.right - width) / 2.0
            }),
            anchor.bottom + input.gap,
        ),
        TooltipSide::Top => (
            clamp_x(if input.align == TooltipAlign::End {
                anchor.right - width
            } else {
                (anchor.left + anchor.right - width) / 2.0
            }),
            anchor.top - input.gap - height,
        ),
    };
    let mut candidates = vec![input.side, input.side.opposite()];
    if input.side.horizontal() {
        candidates.extend([TooltipSide::Bottom, TooltipSide::Top]);
    } else {
        candidates.extend([TooltipSide::Right, TooltipSide::Left]);
    }
    for candidate in candidates {
        let (left, top) = position(candidate);
        if left >= margin
            && top >= margin
            && left + width <= input.viewport_width - margin
            && top + height <= input.viewport_height - margin
        {
            return TooltipPlacement {
                left,
                top,
                width,
                height,
                side: candidate,
                overflow: false,
            };
        }
    }
    let (left, top) = position(input.side);
    TooltipPlacement {
        left: clamp_x(left),
        top: clamp_y(top),
        width,
        height,
        side: input.side,
        overflow: true,
    }
}

/// Shared suppression state for nested tooltip owners. Descendant owners call
/// `set_active` on the ancestor channel; the owner reads its own descendant
/// channel while rendering, matching the React context provider/consumer split.
#[derive(Clone, Default)]
pub struct TooltipSuppression {
    active: Rc<RefCell<usize>>,
}

impl TooltipSuppression {
    pub fn set_active(&self, active: bool) {
        let mut count = self.active.borrow_mut();
        if active {
            *count += 1;
        } else {
            *count = count.saturating_sub(1);
        }
    }

    pub fn suppressed(&self) -> bool {
        *self.active.borrow() > 0
    }
}

/// Complete interaction state of one tooltip. Timer ownership lives in the host
/// view; transition decisions are platform-neutral and mirror `Tooltip.tsx`.
#[derive(Clone, Debug)]
pub struct TooltipModel {
    pub pinned: bool,
    pub visible: bool,
    pub disabled: bool,
    pub open_on_click: bool,
    pub suppressed: bool,
    hover_trigger: bool,
    focus_trigger: bool,
}

impl Default for TooltipModel {
    fn default() -> Self {
        Self {
            pinned: false,
            visible: false,
            disabled: false,
            open_on_click: false,
            suppressed: false,
            hover_trigger: false,
            focus_trigger: false,
        }
    }
}

impl TooltipModel {
    pub fn show(&mut self) -> bool {
        if self.disabled {
            return false;
        }
        self.visible = true;
        true
    }

    pub fn withdraw(&mut self) {
        self.pinned = false;
        self.visible = false;
    }

    pub fn hide(&mut self) {
        if !self.hover_trigger && !self.focus_trigger && !self.pinned {
            self.withdraw();
        }
    }

    pub fn dismiss(&mut self) {
        self.hover_trigger = false;
        self.focus_trigger = false;
        self.withdraw();
    }

    pub fn pointer_enter(&mut self, touch: bool, hover_capable: bool) -> bool {
        if touch || !hover_capable {
            return false;
        }
        self.hover_trigger = true;
        true
    }

    pub fn pointer_leave(&mut self) {
        self.hover_trigger = false;
        if !self.pinned {
            self.withdraw();
        }
    }

    pub fn pointer_down(&mut self, touch: bool) {
        if touch && !self.pinned {
            self.dismiss();
        }
    }

    /// Activating an ordinary action dismisses the bubble; open-on-click pins it instead.
    pub fn click(&mut self) {
        self.focus_trigger = false;
        if self.open_on_click && !self.disabled && !self.pinned {
            self.pinned = true;
            self.show();
        } else {
            self.withdraw();
        }
    }

    pub fn focus(&mut self, pointer_modality: bool) -> bool {
        if pointer_modality {
            return false;
        }
        self.focus_trigger = true;
        true
    }

    pub fn blur(&mut self) {
        self.focus_trigger = false;
        self.hide();
    }

    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
        if self.pinned && (disabled || !self.open_on_click) {
            self.pinned = false;
        }
        if disabled {
            self.hover_trigger = false;
            self.focus_trigger = false;
            self.visible = false;
        }
    }
}

/// Label text or a resolver evaluated only while visible.
#[derive(Clone)]
pub enum TooltipLabel {
    Text(String),
    Resolver(Rc<dyn Fn() -> String>),
}

impl TooltipLabel {
    pub fn resolve(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Resolver(resolve) => resolve(),
        }
    }
}

impl From<String> for TooltipLabel {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<&str> for TooltipLabel {
    fn from(value: &str) -> Self {
        Self::Text(value.into())
    }
}

/// Factory for anchor content. Factories are invoked per render because GPUI elements are not cloneable.
pub type TooltipElementFactory = Rc<dyn Fn() -> AnyElement>;

/// Anchored element that measures the bubble during prepaint and applies the
/// exact collision arithmetic in viewport coordinates.
struct ExactTooltipAnchored {
    child: AnyElement,
    side: TooltipSide,
    align: TooltipAlign,
    gap: f32,
}

impl ExactTooltipAnchored {
    fn new(child: impl IntoElement, side: TooltipSide, align: TooltipAlign, gap: f32) -> Self {
        Self {
            child: child.into_any_element(),
            side,
            align,
            gap,
        }
    }
}

impl IntoElement for ExactTooltipAnchored {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for ExactTooltipAnchored {
    type RequestLayoutState = LayoutId;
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
    ) -> (LayoutId, Self::RequestLayoutState) {
        let child = self.child.request_layout(window, cx);
        let style = Style {
            position: Position::Absolute,
            display: Display::Flex,
            size: size(relative(1.0).into(), relative(1.0).into()),
            ..Style::default()
        };
        (window.request_layout(style, [child], cx), child)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let child_bounds = window.layout_bounds(*child_layout);
        let viewport = window.viewport_size();
        let placement = place_tooltip(TooltipPlacementInput {
            anchor: TooltipAnchor {
                left: f32::from(bounds.origin.x),
                right: f32::from(bounds.origin.x + bounds.size.width),
                top: f32::from(bounds.origin.y),
                bottom: f32::from(bounds.origin.y + bounds.size.height),
            },
            width: f32::from(child_bounds.size.width),
            height: f32::from(child_bounds.size.height),
            viewport_width: f32::from(viewport.width),
            viewport_height: f32::from(viewport.height),
            side: self.side,
            align: self.align,
            gap: self.gap,
        });
        let desired = point(px(placement.left), px(placement.top));
        let offset = desired - bounds.origin;
        let offset = point(offset.x.round(), offset.y.round());
        window.with_element_offset(offset, |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

fn shortcut_keys(keys: &[String], cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let joined = keys.iter().any(|key| key == "+");
    let keycaps = keys
        .iter()
        .map(|key| {
            let base = div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .text_size(px(11.0))
                .line_height(px(14.0))
                .child(key.clone());
            if key == "+" {
                base.into_any_element()
            } else if joined {
                base.px(px(0.0)).into_any_element()
            } else {
                base.min_w(px(16.0))
                    .h(px(16.0))
                    .px(px(2.0))
                    .rounded(px(4.0))
                    .bg(p.alias_tooltip_key_bg)
                    .into_any_element()
            }
        })
        .collect::<Vec<_>>();
    let row = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(if joined { 2.0 } else { 3.0 }))
        .text_color(p.alias_tooltip_label)
        .whitespace_nowrap()
        .children(keycaps);
    if joined {
        row.h(px(16.0))
            .px(px(4.0))
            .rounded(px(4.0))
            .bg(p.alias_tooltip_key_bg)
            .into_any_element()
    } else {
        row.into_any_element()
    }
}

/// GPUI tooltip anchored to one child. The exact measurement/collision pass is
/// native; hosts can use [`TooltipModel`] methods directly when their anchor
/// already owns focus or outside-pointer integration.
pub struct TooltipView {
    anchor: TooltipElementFactory,
    pub model: TooltipModel,
    label: TooltipLabel,
    shortcut_keys: Vec<String>,
    side: TooltipSide,
    align: TooltipAlign,
    delay_ms: u64,
    focus_delay_ms: u64,
    gap: f32,
    portal: bool,
    max_width: Option<f32>,
    only_when_clipped: bool,
    clipped: Option<Rc<dyn Fn() -> bool>>,
    suppression: Option<TooltipSuppression>,
    descendants: TooltipSuppression,
    show_generation: u64,
    host: PrimitiveHostFacts,
}

impl TooltipView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        anchor: TooltipElementFactory,
        label: impl Into<TooltipLabel>,
        side: TooltipSide,
        align: TooltipAlign,
        delay_ms: u64,
        focus_delay_ms: u64,
        gap: f32,
        portal: bool,
        max_width: Option<f32>,
        open_on_click: bool,
        only_when_clipped: bool,
    ) -> Self {
        let mut model = TooltipModel::default();
        model.open_on_click = open_on_click;
        Self {
            anchor,
            model,
            label: label.into(),
            shortcut_keys: Vec::new(),
            side,
            align,
            delay_ms,
            focus_delay_ms,
            gap,
            portal,
            max_width,
            only_when_clipped,
            clipped: None,
            suppression: None,
            descendants: TooltipSuppression::default(),
            show_generation: 0,
            host: PrimitiveHostFacts::default(),
        }
    }

    /// Supply the platform's reduced-motion preference. The browser oracle
    /// removes `tooltip-in` entirely under `prefers-reduced-motion: reduce`.
    pub fn reduced_motion(mut self, reduced_motion: bool) -> Self {
        self.host.reduced_motion = reduced_motion;
        self
    }

    /// Supply all host-resolved interaction facts in one propagation seam.
    /// Reduced motion controls `tooltip-in`, `any_hover` reproduces the
    /// `(any-hover: hover)` media guard, and the wide pointer-modality fact is
    /// available to focus forwarding without conflating it with focus rings.
    pub fn host_facts(mut self, host: PrimitiveHostFacts) -> Self {
        self.host = host;
        self
    }

    pub fn with_shortcut_keys(mut self, keys: impl Into<Vec<String>>) -> Self {
        self.shortcut_keys = keys.into();
        self
    }

    pub fn with_clipped_probe(mut self, probe: Rc<dyn Fn() -> bool>) -> Self {
        self.clipped = Some(probe);
        self
    }

    /// Attach the ancestor suppression channel. Nested anchors receive
    /// [`Self::descendant_suppression`], never this inbound channel; consuming
    /// the inbound channel here would suppress the bubble by its own visibility.
    pub fn with_suppression(mut self, suppression: TooltipSuppression) -> Self {
        self.suppression = Some(suppression);
        self
    }

    /// The channel nested tooltip owners announce through while this owner is
    /// visible. Clone it into the child owner's `with_suppression`.
    pub fn descendant_suppression(&self) -> TooltipSuppression {
        self.descendants.clone()
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.cancel_show();
        let was_visible = self.model.visible;
        self.model.set_disabled(disabled);
        self.sync_announcement(was_visible);
        cx.notify();
    }

    pub fn focus(&mut self, pointer_modality: bool, cx: &mut Context<Self>) {
        if self.model.focus(pointer_modality) {
            self.schedule_show(self.focus_delay_ms, cx);
        }
    }

    /// Focus entry using the host-propagated wide input modality. This is not
    /// derived from `dsh_ui_prelude::InputModality`, whose narrower value is
    /// the focus-ring publication described in `input-modality.ts`.
    pub fn focus_from_host(&mut self, cx: &mut Context<Self>) {
        self.focus(self.host.pointer_input_modality, cx);
    }

    pub fn blur(&mut self, cx: &mut Context<Self>) {
        self.cancel_show();
        let was_visible = self.model.visible;
        self.model.blur();
        self.sync_announcement(was_visible);
        cx.notify();
    }

    pub fn escape_or_tab(&mut self, cx: &mut Context<Self>) -> bool {
        if !(self.model.open_on_click && self.model.visible) {
            return false;
        }
        self.cancel_show();
        let was_visible = self.model.visible;
        self.model.dismiss();
        self.sync_announcement(was_visible);
        cx.notify();
        true
    }

    fn cancel_show(&mut self) {
        self.show_generation = self.show_generation.wrapping_add(1);
    }

    fn announce(&self, active: bool) {
        if let Some(suppression) = &self.suppression {
            suppression.set_active(active);
        }
    }

    /// Balance ancestor notification with visibility transitions. Every exit
    /// path — pointer leave, ordinary click, disable, blur, Escape/Tab, and
    /// unmount — must withdraw the descendant suppression it raised; otherwise
    /// the enclosing tooltip remains suppressed forever.
    fn sync_announcement(&self, was_visible: bool) {
        match (was_visible, self.model.visible) {
            (false, true) => self.announce(true),
            (true, false) => self.announce(false),
            _ => {}
        }
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        if self.model.disabled {
            return;
        }
        if self.only_when_clipped && !self.clipped.as_ref().is_some_and(|probe| probe()) {
            return;
        }
        let was_visible = self.model.visible;
        if self.model.show() {
            self.sync_announcement(was_visible);
            cx.notify();
        }
    }

    fn schedule_show(&mut self, delay_ms: u64, cx: &mut Context<Self>) {
        self.cancel_show();
        if delay_ms == 0 {
            self.show(cx);
            return;
        }
        self.show_generation = self.show_generation.wrapping_add(1);
        let generation = self.show_generation;
        cx.spawn(async move |view, cx| {
            Timer::after(Duration::from_millis(delay_ms)).await;
            let _ = view.update(cx, |this, cx| {
                if this.show_generation == generation {
                    this.show(cx);
                }
            });
        })
        .detach();
    }

    fn withdraw(&mut self, cx: &mut Context<Self>) {
        let was_visible = self.model.visible;
        self.model.withdraw();
        self.sync_announcement(was_visible);
        cx.notify();
    }
}

impl Drop for TooltipView {
    fn drop(&mut self) {
        if self.model.visible {
            self.announce(false);
        }
    }
}

impl Render for TooltipView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let suppressed = self.descendants.suppressed() || self.model.suppressed;
        let visible = self.model.visible && !self.model.disabled && !suppressed;
        let mut root = div()
            .id("tooltip-anchor")
            .relative()
            .child((self.anchor)())
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if *hovered {
                    let any_hover = this.host.any_hover;
                    if this.model.pointer_enter(false, any_hover) {
                        let delay = this.delay_ms;
                        this.schedule_show(delay, cx);
                    }
                } else {
                    this.cancel_show();
                    let was_visible = this.model.visible;
                    this.model.pointer_leave();
                    this.sync_announcement(was_visible);
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.model.pointer_down(false);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.cancel_show();
                let was_visible = this.model.visible;
                this.model.click();
                this.sync_announcement(was_visible);
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                if matches!(key, "escape" | "tab") && this.escape_or_tab(cx) && key == "escape" {
                    // Tab dismisses the pinned explanation but keeps its native
                    // traversal; Escape alone is consumed in the oracle.
                    cx.stop_propagation();
                }
            }));

        if visible {
            let p = cx.theme().palette;
            let viewport_width = f32::from(window.viewport_size().width);
            let viewport_cap = (viewport_width - 24.0).max(0.0);
            let max_width = self
                .max_width
                .map_or((viewport_width * 0.5).min(viewport_cap), |width| {
                    width.min(viewport_cap)
                });
            let resolved = self.label.resolve();
            let has_label = !resolved.is_empty();
            let mut bubble = div()
                .id("tooltip-bubble")
                .flex()
                .items_center()
                .gap(px(8.0))
                .max_w(px(max_width))
                .max_h(px(
                    (f32::from(window.viewport_size().height) - 24.0).max(0.0)
                ))
                .px(px(if self.shortcut_keys.is_empty() || has_label {
                    7.0
                } else {
                    3.0
                }))
                .py(px(3.0))
                .when(!self.shortcut_keys.is_empty() && has_label, |element| {
                    element.pr(px(5.0))
                })
                .rounded(px(radius::SM))
                .bg(p.alias_tooltip_bg)
                .text_color(p.alias_tooltip_label)
                .text_size(px(13.0))
                .line_height(px(20.0))
                .whitespace_normal();
            if has_label {
                bubble = bubble.child(div().min_w_0().child(resolved));
            }
            if !self.shortcut_keys.is_empty() {
                bubble = bubble.child(shortcut_keys(&self.shortcut_keys, cx));
            }
            bubble = if self.model.pinned {
                bubble.overflow_y_scroll()
            } else {
                // Unpinned bubbles are pointer-transparent in the browser, so
                // their overflow is clipped rather than user-scrollable.
                bubble.overflow_hidden()
            };
            let bubble = if self.host.reduced_motion {
                bubble.into_any_element()
            } else {
                bubble
                    .with_animation(
                        ElementId::Name("tooltip-in".into()),
                        Animation::new(Duration::from_millis(150))
                            // `Tooltip.module.css` uses `var(--ds-ease-in-out)`
                            // (cubic-bezier(0.4, 0, 0.2, 1)), not the CSS keyword.
                            .with_easing(motion::ease_in_out),
                        |bubble, delta| bubble.opacity(delta),
                    )
                    .into_any_element()
            };
            let anchored = ExactTooltipAnchored::new(bubble, self.side, self.align, self.gap);
            let element = if self.portal {
                gpui::deferred(anchored).into_any_element()
            } else {
                anchored.into_any_element()
            };
            root = root.child(element);
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(side: TooltipSide) -> TooltipPlacementInput {
        TooltipPlacementInput {
            anchor: TooltipAnchor {
                left: 100.0,
                right: 120.0,
                top: 100.0,
                bottom: 120.0,
            },
            width: 80.0,
            height: 30.0,
            viewport_width: 300.0,
            viewport_height: 240.0,
            side,
            align: TooltipAlign::Center,
            gap: 8.0,
        }
    }

    #[test]
    fn placement_prefers_requested_side_and_flips() {
        let right = place_tooltip(input(TooltipSide::Right));
        assert_eq!(right.side, TooltipSide::Right);
        assert_eq!(right.left, 130.0);
        assert_eq!(right.top, 95.0);
        let mut left_input = input(TooltipSide::Left);
        left_input.anchor.left = 20.0;
        left_input.anchor.right = 40.0;
        let flipped = place_tooltip(left_input);
        assert_eq!(flipped.side, TooltipSide::Right);
        assert!(!flipped.overflow);
    }

    #[test]
    fn model_has_independent_hover_and_focus_triggers() {
        let mut model = TooltipModel::default();
        assert!(model.pointer_enter(false, true));
        assert!(model.focus(false));
        assert!(model.show());
        model.pointer_leave();
        assert!(!model.visible);
        // The web component withdraws on pointer leave even when focus remains;
        // blur independently uses the two-trigger hide path.
        model.show();
        model.blur();
        assert!(!model.visible);
    }

    #[test]
    fn open_on_click_pins_and_disable_drops() {
        let mut model = TooltipModel {
            open_on_click: true,
            ..TooltipModel::default()
        };
        model.click();
        assert!(model.pinned);
        assert!(model.visible);
        model.set_disabled(true);
        assert!(!model.pinned);
        assert!(!model.visible);
    }

    #[test]
    fn tiny_viewport_fallback_stays_at_the_viewport_margin() {
        let tiny = TooltipPlacementInput {
            viewport_width: 30.0,
            viewport_height: 30.0,
            width: 80.0,
            height: 30.0,
            ..input(TooltipSide::Right)
        };
        let placement = place_tooltip(tiny);
        assert!(placement.overflow);
        assert_eq!(placement.left, 12.0);
        assert_eq!(placement.top, 12.0);
    }

    #[test]
    fn suppression_channels_are_directional_and_balanced() {
        let ancestor = TooltipSuppression::default();
        let owner = TooltipView::new(
            Rc::new(|| div().into_any_element()),
            "label",
            TooltipSide::Right,
            TooltipAlign::Center,
            0,
            0,
            8.0,
            false,
            None,
            false,
            false,
        )
        .with_suppression(ancestor.clone());
        let descendant_channel = owner.descendant_suppression();
        descendant_channel.set_active(true);
        assert!(descendant_channel.suppressed());
        assert!(!ancestor.suppressed());
        descendant_channel.set_active(false);
        assert!(!descendant_channel.suppressed());
    }

    #[test]
    fn suppression_count_tracks_overlapping_descendants() {
        let channel = TooltipSuppression::default();
        channel.set_active(true);
        channel.set_active(true);
        assert!(channel.suppressed());
        channel.set_active(false);
        assert!(channel.suppressed());
        channel.set_active(false);
        assert!(!channel.suppressed());
    }
}
