//! Floating-panel gesture and return-spring state machines, ported from
//! `components/FloatLayer.tsx`.
//!
//! The render layer owns event delivery and frame scheduling. This module owns
//! the oracle behavior: viewport projection, resistance and its inverse during
//! a press, click-versus-drag settlement, release velocity, and deterministic
//! spring advancement. A gesture or return never mutates the layout directly;
//! it returns the one intent to record.

use crate::units::u128b::types::{FloatRect, LayoutState, PaneId};
use crate::units::u128c::constraints::FLOAT_MIN_SIZE;
use crate::units::u128c::geometry::{
    FLOAT_RESISTANCE, FloatBounds, Size, bounded_resize, legal_float_rect, moved_rect,
    resisted_rect, resized_rect, unresisted_rect,
};
use crate::units::u128c::spring::{
    SPRING_DEADLINE_MS, SPRING_MAX_FRAME_MS, SPRING_MAX_VELOCITY, SPRING_STALL_MS, SpringAxis,
    launch_velocity, spring_settled, step_spring,
};
use crate::units::u128c::tree::{float_rect, get_pane};

/// Whether a floating panel is already where a raise would put it: focused and
/// on top.
pub fn raised(state: &LayoutState, pane_id: &PaneId) -> bool {
    state.active_pane_id == *pane_id && state.floats.last() == Some(pane_id)
}

/// Whether two rectangles agree in every coordinate, using JavaScript-style
/// exact equality as the oracle does.
pub fn same_rect(a: &FloatRect, b: &FloatRect) -> bool {
    a.x == b.x && a.y == b.y && a.width == b.width && a.height == b.height
}

/// The viewport region panels stay inside.
///
/// `caption_height` is the parsed `--dsh-windows-titlebar-height` value when
/// the host publishes one. Windows titlebar mode keeps a further 20px floor;
/// fullscreen drops the caption height but keeps that floor.
pub fn float_bounds(
    windows_titlebar: bool,
    fullscreen: bool,
    caption_height: Option<f64>,
    viewport_width: f64,
    viewport_height: f64,
) -> FloatBounds {
    let caption = if windows_titlebar && !fullscreen {
        caption_height
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
    } else {
        0.0
    };
    FloatBounds {
        top: if windows_titlebar {
            caption + 20.0
        } else {
            0.0
        },
        width: viewport_width,
        height: viewport_height,
    }
}

/// How much recent drawing history the release velocity is measured over.
pub const VELOCITY_WINDOW_MS: f64 = 100.0;

/// One drawn panel position and when it was drawn, in milliseconds and pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DrawnSample {
    /// Monotonic timestamp in milliseconds.
    pub t: f64,
    /// Drawn left edge.
    pub x: f64,
    /// Drawn top edge.
    pub y: f64,
}

/// Append a drawn position and drop samples more than `VELOCITY_WINDOW_MS`
/// older than it. Because old samples are evicted on every sample, retained
/// memory stays bounded over a gesture.
pub fn sample_drawn(samples: &mut Vec<DrawnSample>, t: f64, rect: &FloatRect) {
    samples.push(DrawnSample {
        t,
        x: rect.x,
        y: rect.y,
    });
    while samples
        .first()
        .is_some_and(|first| t - first.t > VELOCITY_WINDOW_MS)
    {
        samples.remove(0);
    }
}

/// Per-axis velocity in pixels per second.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Velocity {
    /// Horizontal velocity.
    pub x: f64,
    /// Vertical velocity.
    pub y: f64,
}

/// Drawn panel velocity over the kept samples, capped per axis. It follows
/// the drawn panel rather than the pointer, so speed stays continuous across
/// resistance at the edge.
pub fn release_velocity(samples: &[DrawnSample]) -> Velocity {
    let (Some(first), Some(last)) = (samples.first(), samples.last()) else {
        return Velocity { x: 0.0, y: 0.0 };
    };
    if last.t == first.t {
        return Velocity { x: 0.0, y: 0.0 };
    }
    let rate = |travel: f64| {
        (travel / (last.t - first.t) * 1000.0).clamp(-SPRING_MAX_VELOCITY, SPRING_MAX_VELOCITY)
    };
    Velocity {
        x: rate(last.x - first.x),
        y: rate(last.y - first.y),
    }
}

/// Move or resize.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FloatGestureMode {
    /// Drag by the panel grip.
    Move,
    /// Drag by the bottom-right corner.
    Resize,
}

/// The rectangle the pointer travel asks for, before the viewport has its say.
pub fn dragged_rect(
    mode: FloatGestureMode,
    start: &FloatRect,
    origin_x: f64,
    origin_y: f64,
    x: f64,
    y: f64,
) -> FloatRect {
    let dx = x - origin_x;
    let dy = y - origin_y;
    match mode {
        FloatGestureMode::Move => moved_rect(start, dx, dy),
        FloatGestureMode::Resize => resized_rect(
            start,
            dx,
            dy,
            Size {
                width: FLOAT_MIN_SIZE.0,
                height: FLOAT_MIN_SIZE.1,
            },
        ),
    }
}

/// What a pointer position reaches: the exact drawn rectangle and the legal
/// rectangle a release records.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ReachedFloat {
    /// The rectangle to paint.
    pub drawn: FloatRect,
    /// The rectangle a release records.
    pub legal: FloatRect,
}

/// One floating-panel move or resize gesture.
pub struct FloatGesture {
    mode: FloatGestureMode,
    pane_id: PaneId,
    origin_x: f64,
    origin_y: f64,
    rect: FloatRect,
    bounds: FloatBounds,
    reduced_motion: bool,
    pressed: ReachedFloat,
    samples: Vec<DrawnSample>,
}

impl FloatGesture {
    /// Start from a press. `shown` is where the panel is drawn at that moment:
    /// either its projected committed rectangle or the position at which a
    /// running return was caught. A move without reduced motion starts from
    /// the inverse-resistance rectangle so zero pointer travel redraws `shown`.
    pub fn press(
        mode: FloatGestureMode,
        pane_id: PaneId,
        x: f64,
        y: f64,
        shown: FloatRect,
        bounds: FloatBounds,
        reduced_motion: bool,
        now_ms: f64,
    ) -> Self {
        let rect = if mode == FloatGestureMode::Move && !reduced_motion {
            unresisted_rect(&shown, &bounds)
        } else {
            shown
        };
        let mut gesture = Self {
            mode,
            pane_id,
            origin_x: x,
            origin_y: y,
            rect,
            bounds,
            reduced_motion,
            pressed: ReachedFloat {
                drawn: shown,
                legal: shown,
            },
            samples: Vec::new(),
        };
        let pressed = gesture.reached(x, y);
        gesture.pressed = pressed;
        sample_drawn(&mut gesture.samples, now_ms, &pressed.drawn);
        gesture
    }

    /// The rectangle to draw for a pointer position, and the legal one a
    /// release there records.
    pub fn reached(&self, x: f64, y: f64) -> ReachedFloat {
        let desired = dragged_rect(self.mode, &self.rect, self.origin_x, self.origin_y, x, y);
        if self.mode == FloatGestureMode::Resize {
            let resized = bounded_resize(
                &desired,
                &self.bounds,
                Size {
                    width: FLOAT_MIN_SIZE.0,
                    height: FLOAT_MIN_SIZE.1,
                },
            );
            let legal = legal_float_rect(&resized, &self.bounds);
            return ReachedFloat {
                drawn: if self.reduced_motion { legal } else { resized },
                legal,
            };
        }
        let legal = legal_float_rect(&desired, &self.bounds);
        ReachedFloat {
            drawn: if self.reduced_motion {
                legal
            } else {
                resisted_rect(&desired, &self.bounds)
            },
            legal,
        }
    }

    /// Follow a pointer and return the exact rectangle to paint.
    pub fn pointer_move(&mut self, x: f64, y: f64, now_ms: f64) -> FloatRect {
        let reached = self.reached(x, y);
        sample_drawn(&mut self.samples, now_ms, &reached.drawn);
        reached.drawn
    }

    /// Settle at release. The host records at most the returned intent; when
    /// `spring` is present it starts drawing the return after that commit.
    pub fn pointer_up(&mut self, x: f64, y: f64, now_ms: f64) -> FloatRelease {
        let reached = self.reached(x, y);
        sample_drawn(&mut self.samples, now_ms, &reached.drawn);
        let settlement = if same_rect(&reached.legal, &self.pressed.legal) {
            FloatSettlement::Raise {
                pane_id: self.pane_id.clone(),
            }
        } else {
            match self.mode {
                FloatGestureMode::Move => FloatSettlement::MoveFloat {
                    pane_id: self.pane_id.clone(),
                    x: reached.legal.x,
                    y: reached.legal.y,
                },
                FloatGestureMode::Resize => FloatSettlement::ResizeFloat {
                    pane_id: self.pane_id.clone(),
                    rect: reached.legal,
                },
            }
        };
        let spring = if same_rect(&reached.drawn, &reached.legal) {
            None
        } else {
            Some(FloatSpringStart {
                pane_id: self.pane_id.clone(),
                from: reached.drawn,
                target: reached.legal,
                velocity: release_velocity(&self.samples),
            })
        };
        FloatRelease { settlement, spring }
    }
}

/// The one settled intent a floating gesture reports.
#[derive(Clone, PartialEq, Debug)]
pub enum FloatSettlement {
    /// A release in place: raise the panel unless it is already focused on top.
    Raise {
        /// The panel.
        pane_id: PaneId,
    },
    /// Net legal position of a move.
    MoveFloat {
        /// The panel.
        pane_id: PaneId,
        /// Legal left edge.
        x: f64,
        /// Legal top edge.
        y: f64,
    },
    /// Net legal rectangle of a resize.
    ResizeFloat {
        /// The panel.
        pane_id: PaneId,
        /// Legal rectangle.
        rect: FloatRect,
    },
}

/// A release outcome: one settlement plus the return animation needed because
/// resistance drew the panel outside its legal rectangle.
#[derive(Clone, PartialEq, Debug)]
pub struct FloatRelease {
    /// The gesture's one intent.
    pub settlement: FloatSettlement,
    /// Spring back from the drawn rectangle, when it differs from the legal one.
    pub spring: Option<FloatSpringStart>,
}

/// Inputs needed to start a panel's return inside the viewport.
#[derive(Clone, PartialEq, Debug)]
pub struct FloatSpringStart {
    /// The panel.
    pub pane_id: PaneId,
    /// Where it was drawn at release.
    pub from: FloatRect,
    /// The legal rectangle committed by the release.
    pub target: FloatRect,
    /// Release velocity measured over drawn positions.
    pub velocity: Velocity,
}

/// A panel springing back inside the viewport after a release past an edge.
/// The host schedules frames and supplies their monotonic timestamps.
pub struct FloatReturn {
    /// The returning panel.
    pub pane_id: PaneId,
    /// The committed target rectangle.
    pub target: FloatRect,
    /// Start timestamp in milliseconds.
    pub started: f64,
    x: SpringAxis,
    y: SpringAxis,
    last: f64,
}

/// One frame result.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FloatFrame {
    /// Keep animating and paint this rectangle.
    Continue(FloatRect),
    /// End the return and clear its preview. The committed layout is already
    /// the target when the gesture was recorded; a mismatch means undo, dock,
    /// close, or resize superseded it.
    Finish,
}

impl FloatReturn {
    /// Start a return from where the panel was drawn, never farther than the
    /// resistance reach outside its target.
    pub fn start(start: &FloatSpringStart, now_ms: f64) -> Self {
        let axis = |position: f64, goal: f64, speed: f64| SpringAxis {
            position,
            velocity: launch_velocity(position, goal, speed, FLOAT_RESISTANCE),
        };
        Self {
            pane_id: start.pane_id.clone(),
            target: start.target,
            started: now_ms,
            x: axis(start.from.x, start.target.x, start.velocity.x),
            y: axis(start.from.y, start.target.y, start.velocity.y),
            last: now_ms,
        }
    }

    /// The rectangle the return currently paints.
    pub fn rect(&self) -> FloatRect {
        FloatRect {
            x: self.x.position,
            y: self.y.position,
            ..self.target
        }
    }

    /// Advance one frame. `record_matches` must be the oracle check that the
    /// panel is still floating and its committed rectangle projects exactly to
    /// this return's target ([`return_record_matches`]).
    pub fn frame(&mut self, now_ms: f64, record_matches: bool) -> FloatFrame {
        let gap = now_ms - self.last;
        self.last = now_ms;
        if record_matches && gap <= SPRING_STALL_MS && now_ms - self.started < SPRING_DEADLINE_MS {
            let dt = gap.min(SPRING_MAX_FRAME_MS) / 1000.0;
            self.x = step_spring(&self.x, self.target.x, dt);
            self.y = step_spring(&self.y, self.target.y, dt);
            if !spring_settled(&self.x, self.target.x) || !spring_settled(&self.y, self.target.y) {
                return FloatFrame::Continue(self.rect());
            }
        }
        FloatFrame::Finish
    }
}

/// Whether a committed layout still records the exact target of a running
/// return. This is the check that makes undo, docking, closing, and viewport
/// changes end a return immediately.
pub fn return_record_matches(
    state: &LayoutState,
    pane_id: &PaneId,
    bounds: &FloatBounds,
    target: &FloatRect,
) -> bool {
    if !state.floats.contains(pane_id) {
        return false;
    }
    let Ok(pane) = get_pane(state, &pane_id.clone().into()) else {
        return false;
    };
    let Ok(rect) = float_rect(pane) else {
        return false;
    };
    same_rect(&legal_float_rect(&rect, bounds), target)
}

/// Stateful coordination of floating-panel gestures and at most one return
/// spring. This is the platform-neutral part of `useFloatGestures`: one live
/// preview, bounds refreshed at press/resize, catch-up behavior when a panel
/// is pressed mid-return, and projection of stored rectangles into the viewport.
pub struct FloatLayerGestures {
    bounds: FloatBounds,
    preview: Option<(PaneId, FloatRect)>,
    settling: Option<FloatReturn>,
}

impl FloatLayerGestures {
    /// Start with the current viewport bounds.
    pub fn new(bounds: FloatBounds) -> Self {
        Self {
            bounds,
            preview: None,
            settling: None,
        }
    }

    /// The bounds gestures currently read.
    pub fn bounds(&self) -> FloatBounds {
        self.bounds
    }

    /// The live gesture or return preview.
    pub fn preview(&self) -> Option<(&PaneId, FloatRect)> {
        self.preview
            .as_ref()
            .map(|(pane_id, rect)| (pane_id, *rect))
    }

    /// The running return, while one exists.
    pub fn settling(&self) -> Option<&FloatReturn> {
        self.settling.as_ref()
    }

    /// Whether a panel already needs no raise intent: focused and topmost.
    pub fn raised(state: &LayoutState, pane_id: &PaneId) -> bool {
        raised(state, pane_id)
    }

    /// Stop a running return where it is; reports whether one was running.
    pub fn cancel_settling(&mut self) -> bool {
        self.settling.take().is_some()
    }

    /// Window resize behavior: cancel a running return and clear its preview,
    /// then re-read bounds. Stored rectangles continue to project through the
    /// new bounds without recording anything.
    pub fn resize_viewport(&mut self, bounds: FloatBounds) {
        if self.cancel_settling() {
            self.preview = None;
        }
        self.bounds = bounds;
    }

    /// Where a panel draws: its gesture/return preview, otherwise its stored
    /// rectangle projected into the current viewport.
    pub fn rect_of(&self, pane_id: &PaneId, stored: &FloatRect) -> FloatRect {
        match &self.preview {
            Some((preview_pane, rect)) if preview_pane == pane_id => *rect,
            _ => legal_float_rect(stored, &self.bounds),
        }
    }

    /// Begin a move or resize from a press on the grip or corner. A press on
    /// the returning panel picks it up exactly where drawn; a press on another
    /// panel ends the old return at its target. `shown_record` is the panel's
    /// committed rectangle.
    #[expect(
        clippy::too_many_arguments,
        reason = "the press inputs are the oracle contract"
    )]
    pub fn press(
        &mut self,
        mode: FloatGestureMode,
        pane_id: PaneId,
        x: f64,
        y: f64,
        shown_record: FloatRect,
        bounds: FloatBounds,
        reduced_motion: bool,
        now_ms: f64,
    ) -> FloatGesture {
        let drawn = if self
            .settling
            .as_ref()
            .is_some_and(|running| running.pane_id == pane_id)
        {
            self.preview
                .as_ref()
                .and_then(|(preview_pane, rect)| (preview_pane == &pane_id).then_some(*rect))
        } else {
            None
        };
        if self.cancel_settling() && drawn.is_none() {
            self.preview = None;
        }
        self.bounds = bounds;
        let shown = drawn.unwrap_or_else(|| legal_float_rect(&shown_record, &self.bounds));
        FloatGesture::press(
            mode,
            pane_id,
            x,
            y,
            shown,
            self.bounds,
            reduced_motion,
            now_ms,
        )
    }

    /// Publish a gesture frame.
    pub fn gesture_preview(&mut self, pane_id: PaneId, rect: FloatRect) {
        self.preview = Some((pane_id, rect));
    }

    /// Complete a release with the ordering the pointer owner pins: the drag
    /// preview clears first, then a needed return publishes its initial frame.
    pub fn complete_release(&mut self, release: &FloatRelease, now_ms: f64) {
        self.preview = None;
        if let Some(start) = &release.spring {
            let running = FloatReturn::start(start, now_ms);
            self.preview = Some((start.pane_id.clone(), start.from));
            self.settling = Some(running);
        }
    }

    /// Advance the running return by one host-scheduled frame. Returns the
    /// frame to paint, or `None` when the return ended and its preview cleared.
    pub fn frame(&mut self, now_ms: f64, state: &LayoutState) -> Option<FloatRect> {
        let bounds = self.bounds;
        let Some(running) = &mut self.settling else {
            return None;
        };
        let matches = return_record_matches(state, &running.pane_id, &bounds, &running.target);
        match running.frame(now_ms, matches) {
            FloatFrame::Continue(rect) => {
                let pane_id = running.pane_id.clone();
                self.preview = Some((pane_id, rect));
                Some(rect)
            }
            FloatFrame::Finish => {
                self.settling = None;
                self.preview = None;
                None
            }
        }
    }
}
