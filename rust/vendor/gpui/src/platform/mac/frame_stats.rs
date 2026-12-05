//! Opt-in frame timing for comparing renderers: with `GPUI_FRAME_STATS=1`,
//! each window prints, every 240 drawn frames, the percentiles of the whole
//! frame (layout, paint and draw) and of the renderer's draw call alone.

use std::time::{Duration, Instant};

const WINDOW: usize = 240;

pub(super) struct FrameStats {
    renderer: &'static str,
    frames: Vec<Duration>,
    draws: Vec<Duration>,
    drawn: bool,
}

impl FrameStats {
    /// `None` unless `GPUI_FRAME_STATS=1`.
    pub(super) fn from_env(renderer: &'static str) -> Option<Self> {
        (std::env::var_os("GPUI_FRAME_STATS").is_some_and(|value| value == "1")).then(|| Self {
            renderer,
            frames: Vec::with_capacity(WINDOW),
            draws: Vec::with_capacity(WINDOW),
            drawn: false,
        })
    }

    pub(super) fn record_draw(&mut self, started: Instant) {
        self.draws.push(started.elapsed());
        self.drawn = true;
    }

    /// Ends a frame callback; frames that drew nothing are not counted.
    pub(super) fn record_frame(&mut self, started: Instant) {
        if !std::mem::take(&mut self.drawn) {
            return;
        }
        self.frames.push(started.elapsed());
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
        eprintln!(
            "gpui frame stats: renderer={} frames={WINDOW} frame_ms {frame} draw_ms {draw}",
            self.renderer
        );
    }
}
