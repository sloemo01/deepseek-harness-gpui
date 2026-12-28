//! Opt-in frame timing for comparing renderers: with `GPUI_FRAME_STATS=1`,
//! each window prints, every 240 drawn frames, the percentiles of the whole
//! frame (layout, paint and draw), of the renderer's draw call alone, and of
//! the frame without the wait for the display. `GPUI_FRAME_STATS=gpu` also
//! waits for the GPU in every frame, so that its work counts.

use std::time::{Duration, Instant};

const WINDOW: usize = 240;

pub(super) struct FrameStats {
    renderer: &'static str,
    frames: Vec<Duration>,
    draws: Vec<Duration>,
    works: Vec<Duration>,
    waited: Option<Duration>,
    pub(super) with_gpu: bool,
}

impl FrameStats {
    /// `None` unless `GPUI_FRAME_STATS` is `1` or `gpu`.
    pub(super) fn from_env(renderer: &'static str) -> Option<Self> {
        let value = std::env::var_os("GPUI_FRAME_STATS")?;
        (value == "1" || value == "gpu").then(|| Self {
            renderer,
            frames: Vec::with_capacity(WINDOW),
            draws: Vec::with_capacity(WINDOW),
            works: Vec::with_capacity(WINDOW),
            waited: None,
            with_gpu: value == "gpu",
        })
    }

    pub(super) fn record_draw(&mut self, started: Instant, waited: Duration) {
        self.draws.push(started.elapsed());
        self.waited = Some(waited);
    }

    /// Ends a frame callback; frames that drew nothing are not counted.
    pub(super) fn record_frame(&mut self, started: Instant) {
        let Some(waited) = self.waited.take() else {
            return;
        };
        let frame = started.elapsed();
        self.frames.push(frame);
        self.works.push(frame.saturating_sub(waited));
        if self.frames.len() < WINDOW {
            return;
        }
        let summary = |samples: &mut Vec<Duration>| {
            samples.sort_unstable();
            let at = |q: f64| {
                samples[((samples.len() - 1) as f64 * q).round() as usize].as_secs_f64() * 1000.0
            };
            let line = format!("p50 {:.2} p95 {:.2} max {:.2}", at(0.5), at(0.95), at(1.0));
            samples.clear();
            line
        };
        let frame = summary(&mut self.frames);
        let draw = summary(&mut self.draws);
        let work = summary(&mut self.works);
        eprintln!(
            "gpui frame stats: renderer={} frames={WINDOW} frame_ms {frame} draw_ms {draw} work_ms {work}",
            self.renderer
        );
    }
}
