//! Streamed PCM playback (oracle `player.ts`): each chunk starts exactly where the one before it ends.

use super::reader::Player;

/// Divisor that maps a signed 16-bit sample to -1..1.
const INT16_RANGE: f32 = 32_768.0;

fn samples(pcm: &[u8]) -> impl Iterator<Item = f32> + '_ {
    pcm.chunks_exact(2).map(|pair| f32::from(i16::from_le_bytes([pair[0], pair[1]])) / INT16_RANGE)
}

/// A player with no output: it plays nothing and holds nothing, so a reading ends as soon as its audio arrived.
struct Silent;

impl Player for Silent {
    fn enqueue(&mut self, _pcm: &[u8], _sample_rate: u32) {}

    fn buffered_seconds(&self) -> f64 {
        0.0
    }

    fn close(&mut self) {}
}

/// Linear resampling that carries its position across chunks, so chunk boundaries do not click.
#[derive(Default)]
pub(crate) struct Resampler {
    previous: Option<f32>,
    /// Position between `previous` and the next source sample, in source samples.
    phase: f64,
}

impl Resampler {
    /// Append `input` (at `from` Hz) to `output` at `to` Hz.
    pub(crate) fn push(&mut self, input: impl Iterator<Item = f32>, from: u32, to: u32, output: &mut impl Extend<f32>) {
        let step = f64::from(from) / f64::from(to);
        let mut produced = Vec::new();
        for sample in input {
            let Some(previous) = self.previous else {
                self.previous = Some(sample);
                produced.push(sample);
                self.phase = step;
                continue;
            };
            while self.phase < 1.0 {
                produced.push(previous + (sample - previous) * self.phase as f32);
                self.phase += step;
            }
            self.phase -= 1.0;
            self.previous = Some(sample);
        }
        output.extend(produced);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    use super::{Player, Resampler, Silent, samples};

    /// Mono samples at the device rate that the output callback has not played yet.
    type Queue = Arc<Mutex<VecDeque<f32>>>;

    pub(crate) struct NativePlayer {
        stream: Option<cpal::Stream>,
        queue: Queue,
        rate: u32,
        resampler: Resampler,
    }

    fn build<T>(device: &cpal::Device, config: &cpal::StreamConfig, queue: Queue) -> Result<cpal::Stream, String>
    where
        T: cpal::SizedSample + cpal::FromSample<f32>,
    {
        let channels = usize::from(config.channels);
        device
            .build_output_stream(
                config,
                move |data: &mut [T], _| {
                    let mut queue = queue.lock().expect("read-aloud queue poisoned");
                    for frame in data.chunks_mut(channels) {
                        // An empty queue plays silence and keeps the stream open for the next segment.
                        let value = T::from_sample(queue.pop_front().unwrap_or(0.0));
                        frame.fill(value);
                    }
                },
                |error| log::warn!("read aloud: audio output failed: {error}"),
                None,
            )
            .map_err(|error| error.to_string())
    }

    fn open() -> Result<NativePlayer, String> {
        let device = cpal::default_host().default_output_device().ok_or("no audio output device")?;
        let supported = device.default_output_config().map_err(|error| error.to_string())?;
        let config = supported.config();
        let queue: Queue = Arc::default();
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, queue.clone()),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, queue.clone()),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, queue.clone()),
            cpal::SampleFormat::I32 => build::<i32>(&device, &config, queue.clone()),
            other => Err(format!("unsupported output sample format {other:?}")),
        }?;
        stream.play().map_err(|error| error.to_string())?;
        Ok(NativePlayer { stream: Some(stream), queue, rate: config.sample_rate.0, resampler: Resampler::default() })
    }

    /// Open the default output; without one the reading plays silently and ends once its audio arrived.
    pub(crate) fn player() -> Box<dyn Player> {
        match open() {
            Ok(player) => Box::new(player),
            Err(error) => {
                log::warn!("read aloud: no audio output: {error}");
                Box::new(Silent)
            }
        }
    }

    impl Player for NativePlayer {
        fn enqueue(&mut self, pcm: &[u8], sample_rate: u32) {
            let mut resampled = Vec::new();
            self.resampler.push(samples(pcm), sample_rate, self.rate, &mut resampled);
            self.queue.lock().expect("read-aloud queue poisoned").extend(resampled);
        }

        fn buffered_seconds(&self) -> f64 {
            self.queue.lock().expect("read-aloud queue poisoned").len() as f64 / f64::from(self.rate)
        }

        fn close(&mut self) {
            self.queue.lock().expect("read-aloud queue poisoned").clear();
            self.stream = None;
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use web_sys::{AudioBufferSourceNode, AudioContext};

    use super::{Player, Silent, samples};

    /// Seconds between queuing a chunk and its earliest start, so the first samples are not cut.
    const LEAD_SECONDS: f64 = 0.03;

    pub(crate) struct WebPlayer {
        context: AudioContext,
        /// Queued sources with the context time each one ends at.
        playing: Vec<(AudioBufferSourceNode, f64)>,
        end: f64,
    }

    /// Open one audio output; called while the click is handled, so the browser lets it start.
    pub(crate) fn player() -> Box<dyn Player> {
        match AudioContext::new() {
            Ok(context) => Box::new(WebPlayer { context, playing: Vec::new(), end: 0.0 }),
            Err(error) => {
                log::warn!("read aloud: no audio output: {error:?}");
                Box::new(Silent)
            }
        }
    }

    impl Player for WebPlayer {
        fn enqueue(&mut self, pcm: &[u8], sample_rate: u32) {
            let mut channel: Vec<f32> = samples(pcm).collect();
            let Ok(length) = u32::try_from(channel.len()) else { return };
            if length == 0 {
                return;
            }
            let queued = (|| {
                let buffer = self.context.create_buffer(1, length, sample_rate as f32)?;
                buffer.copy_to_channel(&mut channel, 0)?;
                let source = self.context.create_buffer_source()?;
                source.set_buffer(Some(&buffer));
                source.connect_with_audio_node(&self.context.destination())?;
                let start = self.end.max(self.context.current_time() + LEAD_SECONDS);
                source.start_with_when(start)?;
                self.end = start + buffer.duration();
                Ok::<_, wasm_bindgen::JsValue>(source)
            })();
            match queued {
                Ok(source) => {
                    let now = self.context.current_time();
                    self.playing.retain(|(_, end)| *end > now);
                    self.playing.push((source, self.end));
                }
                Err(error) => log::warn!("read aloud: audio could not be queued: {error:?}"),
            }
        }

        fn buffered_seconds(&self) -> f64 {
            (self.end - self.context.current_time()).max(0.0)
        }

        fn close(&mut self) {
            for (source, _) in self.playing.drain(..) {
                #[allow(deprecated)]
                let _ = source.stop();
            }
            let _ = self.context.close();
        }
    }
}

pub(crate) use imp::player;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_its_position_across_chunks() {
        let mut whole = Resampler::default();
        let mut split = Resampler::default();
        let input: Vec<f32> = (0..240).map(|index| (index as f32 * 0.1).sin()).collect();
        let mut expected = Vec::new();
        whole.push(input.iter().copied(), 24_000, 48_000, &mut expected);
        let mut actual = Vec::new();
        split.push(input[..97].iter().copied(), 24_000, 48_000, &mut actual);
        split.push(input[97..].iter().copied(), 24_000, 48_000, &mut actual);
        assert_eq!(actual, expected);
        assert!((expected.len() as i64 - 480).abs() <= 2, "{}", expected.len());
        let mut down = Vec::new();
        Resampler::default().push(input.iter().copied(), 24_000, 16_000, &mut down);
        assert!((down.len() as i64 - 160).abs() <= 2, "{}", down.len());
    }

    #[test]
    fn pcm_decodes_little_endian_signed_samples() {
        let pcm = [0x00, 0x80, 0xff, 0x7f, 0x00, 0x00];
        let decoded: Vec<f32> = samples(&pcm).collect();
        assert_eq!(decoded, [-1.0, 32_767.0 / 32_768.0, 0.0]);
    }
}
