// SPDX-License-Identifier: MIT
//! One gesture, one template, at most one in-flight observation. Capture never
//! blocks mouse-up. No screenshots are attached, encoded or retained here.
use super::super::px_frame::{self, PxFrameError, WindowPxFrame};
use super::motion::{Pace, Pixels, Point, Template, CROP, HALF};
use crate::{
    capture::{self, CapturedImage},
    input::mouse::DragControl,
    windows::{self, WindowBounds},
};
use cua_driver_core::protocol::ToolResult;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

#[derive(Clone)]
struct Target {
    pid: i32,
    wid: u32,
    bounds: WindowBounds,
    dimensions: (u32, u32),
    scale: usize,
    template: Template,
}

pub(super) struct Tracking {
    target: Target,
    in_gesture: Arc<()>,
    start: Point,
    deadline: Option<Instant>,
    pending: Option<mpsc::Receiver<Option<f64>>>,
    last: Option<(Instant, f64)>,
    samples: u8,
}

/// As in px_frame::resolve_window_px_frame, but use the raw capture directly
/// for dimensions and the seed. No PNG round-trip or extra reference frame.
pub(super) async fn resolve(
    pid: i32,
    wid: u32,
    from: Point,
    to: Point,
    duration: u64,
    steps: usize,
) -> Result<(WindowPxFrame, Option<Tracking>), ToolResult> {
    let task = tokio::task::spawn_blocking(move || {
        let missing = PxFrameError::WindowNotFound { window_id: wid };
        let window = windows::describe_window(wid)
            .filter(|w| w.pid == pid && w.bounds.width > 0. && w.bounds.height > 0.)
            .ok_or_else(|| missing.clone())?;
        let unavailable = |e: anyhow::Error| PxFrameError::CaptureUnavailable {
            window_id: wid,
            reason: e.to_string(),
        };
        let image = capture::screenshot_window_image(wid).map_err(unavailable)?;
        let (width, height) = image.dimensions().map_err(unavailable)?;
        let scale = px_frame::validate_capture_frame(wid, &window.bounds, width, height)?;
        if !windows::describe_window(wid).is_some_and(|w| w.pid == pid && w.bounds == window.bounds)
        {
            return Err(missing);
        }
        // A host that turned its performance changes off gets the plain path.
        let enabled = std::env::var_os("DSH_CU_PERFORMANCE").is_none_or(|value| value != "0");
        let tracking = match image {
            CapturedImage::Rgba(raw)
                if enabled && window.is_on_screen && window.layer == 0 && window.alpha > 0.0 =>
            {
                let pixels = Pixels {
                    data: &raw.rgba,
                    width: width as usize,
                    height: height as usize,
                    scale: scale as usize,
                };
                Template::new(pixels, from, to, duration, steps).map(|template| Tracking {
                    target: Target {
                        pid,
                        wid,
                        bounds: window.bounds.clone(),
                        dimensions: (width, height),
                        scale: scale as usize,
                        template,
                    },
                    start: (
                        window.bounds.x + from.0 / scale,
                        window.bounds.y + from.1 / scale,
                    ),
                    in_gesture: Arc::new(()),
                    deadline: None,
                    pending: None,
                    last: None,
                    samples: 0,
                })
            }
            _ => None,
        };
        Ok((
            WindowPxFrame {
                bounds: window.bounds,
                scale,
            },
            tracking,
        ))
    })
    .await;
    match task {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(err)) => Err(px_frame::refusal(&err)),
        Err(e) => Err(ToolResult::error(format!(
            "window frame lookup failed: {e}. Not dispatching."
        ))),
    }
}

impl Target {
    fn valid(&self) -> bool {
        windows::describe_window(self.wid).is_some_and(|w| {
            w.pid == self.pid
                && w.layer == 0
                && w.is_on_screen
                && w.bounds == self.bounds
                && w.alpha > 0.
        })
    }

    fn sample(&self, point: Point, expected: f64, active: impl Fn() -> bool) -> Option<f64> {
        let scale = self.scale;
        let side = CROP * scale;
        let start =
            |p: f64| ((p * scale as f64).round() as usize).checked_sub(HALF as usize * scale);
        let x = start(point.0 - self.bounds.x)?;
        let y = start(point.1 - self.bounds.y)?;
        if x.saturating_add(side) > self.dimensions.0 as usize
            || y.saturating_add(side) > self.dimensions.1 as usize
            || !active()
            || crate::session::screen_locked()
            || !crate::permissions::status::screen_recording_granted()
            || crate::capture_consent::capture_blocked_reason().is_some()
            || !self.valid()
            || windows::window_on_current_space_by_id(self.wid) != Some(true)
            || !active()
        {
            return None;
        }
        let patch = capture::drag_patch(self.wid, self.pid, self.dimensions, (x, y), side)?;
        if !active() || !self.valid() {
            return None;
        }
        self.template.locate(
            Pixels {
                data: &patch.rgba,
                width: side,
                height: side,
                scale,
            },
            expected,
        )
    }
}

/// Dropping the async caller signals its spawn_blocking worker, including
/// when the future was aborted/polled to cancellation by the host.
pub(super) struct CancelOnDrop(Arc<AtomicBool>, String);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
        crate::cursor::overlay::send_command(
            std::mem::take(&mut self.1),
            cursor_overlay::OverlayCommand::SetPressed(false),
        );
    }
}

pub(super) struct Controller {
    stopped: Arc<AtomicBool>,
    tracking: Option<Tracking>,
    pace: Pace,
    window: (i32, u32),
}

impl Controller {
    pub fn new(
        tracking: Option<Tracking>,
        cursor_key: String,
        window: (i32, u32),
    ) -> (CancelOnDrop, Self) {
        let stopped = Arc::new(AtomicBool::new(false));
        (
            CancelOnDrop(stopped.clone(), cursor_key),
            Self {
                stopped,
                tracking,
                pace: Pace::default(),
                window,
            },
        )
    }

    fn update(&mut self, point: Point) -> Option<u64> {
        if self.cancelled() {
            return None;
        }
        let tracker = self.tracking.as_mut()?;
        let now = Instant::now();
        let deadline = *tracker
            .deadline
            .get_or_insert(now + Duration::from_millis(1450));
        if now >= deadline {
            return None;
        }
        let mut settle = 0;
        if let Some(rx) = &tracker.pending {
            let (when, expected) = tracker.last?;
            match rx.try_recv() {
                Ok(found) => {
                    settle = self
                        .pace
                        .observe(expected, found, when.elapsed().as_millis())?
                }
                Err(mpsc::TryRecvError::Empty) if when.elapsed().as_millis() <= 85 => {
                    return Some(0)
                }
                _ => return None,
            }
            tracker.pending = None;
        }
        let expected = (point.0 - tracker.start.0).hypot(point.1 - tracker.start.1);
        let previous = tracker.last.map(|(t, p)| (t.elapsed().as_millis(), p));
        if !tracker
            .target
            .template
            .due(tracker.samples, expected, previous)
        {
            return Some(settle);
        }
        // One global permit, never queued. Even a stalled OS capture can't
        // pile up full frames across cancelled or overlapping requests.
        static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
        let Ok(permit) = SLOT.try_acquire() else {
            return Some(settle);
        };
        let target = tracker.target.clone();
        let stopped = self.stopped.clone();
        let in_gesture = Arc::downgrade(&tracker.in_gesture);
        let (tx, rx) = mpsc::sync_channel(1);
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let active = || {
                in_gesture.strong_count() > 0
                    && !stopped.load(Ordering::Acquire)
                    && now.elapsed().as_millis() <= 85
                    && Instant::now() < deadline
            };
            let _ = tx.send(target.sample(point, expected, active));
        });
        tracker.samples += 1;
        tracker.pending = Some(rx);
        tracker.last = Some((now, expected));
        Some(settle)
    }
}

impl DragControl for Controller {
    fn cancelled(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
    fn drop_is_covered(&self, point: Point) -> bool {
        crate::windows::covered_by_other_app(self.window.0, self.window.1, point.0, point.1)
    }
    fn end_tracking(&mut self) {
        self.tracking = None;
    }
    fn settle_ms(&mut self, point: Point) -> u64 {
        if let Some(delay) = self.update(point) {
            return delay;
        }
        self.tracking = None;
        0
    }
}
