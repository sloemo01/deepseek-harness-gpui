// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Cua AI, Inc.

//! The brightness of one window as it changes, up to 60 times a second, for
//! a caller in this process that compares it with input it sends. Start and
//! stop block; the callbacks run on a ScreenCaptureKit queue.

use super::live::admitted_plan;
use anyhow::{Context, Result};
use screencapturekit::cm::SCFrameStatus;
use screencapturekit::prelude::{
    CMSampleBuffer, CMSampleBufferExt, CMSampleBufferSCExt, CMTime, ErrorHandler, PixelFormat,
    SCStream, SCStreamConfiguration, SCStreamOutputType,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// One picture: rows from the top, one byte for each pixel.
pub struct Luma {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
    /// When the screen showed it.
    pub shown: Instant,
}

pub enum Seen {
    Picture(Luma),
    /// The window still looked like its last picture at this time.
    Same(Instant),
    /// No more pictures come.
    Ended,
}

/// The pictures come until this is dropped.
pub struct Frames(SCStream);

impl Drop for Frames {
    fn drop(&mut self) {
        let _ = self.0.stop_capture();
    }
}

/// Send the pictures of `window` of `pid` to `see`, one pixel for each point
/// of the window, or fewer when its longer side has more than `longest`.
pub fn watch(
    pid: u32,
    window: u32,
    longest: f64,
    see: impl Fn(Seen) + Send + Sync + 'static,
) -> Result<Frames> {
    objc2::rc::autoreleasepool(|_| start(pid, window, longest, Arc::new(see))).map(Frames)
}

fn start(
    pid: u32,
    window: u32,
    longest: f64,
    see: Arc<dyn Fn(Seen) + Send + Sync>,
) -> Result<SCStream> {
    let (plan, (width, height)) = admitted_plan(pid, window)?;
    crate::capture_consent::admit_by_picture(|| super::screenshot_window_image(window).map(drop))
        .context("window stream needs direct capture consent")?;
    let scale = (longest / width.max(height)).min(1.0);
    let side = |long: f64| (long * scale).round().max(1.0) as u32;
    let config = SCStreamConfiguration::new()
        .with_width(side(width))
        .with_height(side(height))
        .with_pixel_format(PixelFormat::YCbCr_420f)
        .with_queue_depth(4)
        .with_minimum_frame_interval(&CMTime::new(1, 60))
        .with_shows_cursor(false)
        .with_captures_audio(false)
        .with_captures_microphone(false);
    let failed = see.clone();
    let mut stream = SCStream::new_with_delegate(
        &plan.filter,
        &config,
        ErrorHandler::new(move |_| failed(Seen::Ended)),
    );
    stream
        .add_output_handler(
            move |sample: CMSampleBuffer, _: SCStreamOutputType| {
                let shown = sample.display_time().map_or_else(Instant::now, instant);
                match super::frame_status(&sample) {
                    Some(SCFrameStatus::Idle) => see(Seen::Same(shown)),
                    Some(SCFrameStatus::Stopped | SCFrameStatus::Suspended) => see(Seen::Ended),
                    Some(status) if status.has_content() => {
                        if let Some(picture) = brightness(&sample, shown) {
                            see(Seen::Picture(picture));
                        }
                    }
                    _ => {}
                }
            },
            SCStreamOutputType::Screen,
        )
        .context("window stream handler refused")?;
    stream
        .start_capture()
        .map_err(|e| anyhow::anyhow!("window stream start failed: {e}"))?;
    Ok(stream)
}

fn brightness(sample: &CMSampleBuffer, shown: Instant) -> Option<Luma> {
    let buffer = sample.image_buffer()?;
    let pixels = buffer.lock_read_only().ok()?;
    let (width, height) = (pixels.width_of_plane(0), pixels.height_of_plane(0));
    let mut data = Vec::with_capacity(width * height);
    for row in 0..height {
        data.extend_from_slice(pixels.plane_row(0, row)?.get(..width)?);
    }
    Some(Luma {
        width,
        height,
        data,
        shown,
    })
}

/// The time of a reading of the system's clock.
fn instant(ticks: u64) -> Instant {
    #[repr(C)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }
    extern "C" {
        fn mach_absolute_time() -> u64;
        fn mach_timebase_info(info: *mut Timebase) -> i32;
    }
    let mut base = Timebase { numer: 0, denom: 0 };
    // SAFETY: both only read the clock; `base` is a valid out parameter.
    let (read, now) = unsafe { (mach_timebase_info(&mut base), mach_absolute_time()) };
    let today = Instant::now();
    if read != 0 || base.denom == 0 {
        return today;
    }
    let long = |ticks: u64| {
        let nanos = u128::from(ticks) * u128::from(base.numer) / u128::from(base.denom);
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    };
    if ticks > now {
        today + long(ticks - now)
    } else {
        today.checked_sub(long(now - ticks)).unwrap_or(today)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_of_the_clock_is_the_time_it_was_read() {
        extern "C" {
            fn mach_absolute_time() -> u64;
        }
        let before = Instant::now();
        let ticks = unsafe { mach_absolute_time() };
        let after = Instant::now();
        std::thread::sleep(Duration::from_millis(30));
        let read = instant(ticks);
        let slack = Duration::from_millis(5);
        assert!(read + slack > before && read < after + slack);
    }
}
