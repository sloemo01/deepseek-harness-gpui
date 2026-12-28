//! Sound pieces played one after the other in the browser.

use web_sys::{AudioBufferSourceNode, AudioContext};

/// Seconds between queuing a piece and its earliest start, so the first samples are not cut.
const LEAD_SECONDS: f64 = 0.03;

pub(crate) struct AudioQueue {
    context: AudioContext,
    /// Queued sources with the context time each one ends at.
    playing: Vec<(AudioBufferSourceNode, f64)>,
    end: f64,
}

impl AudioQueue {
    /// Open one audio output. The browser lets it start only while a click is handled.
    pub(crate) fn open() -> Option<Self> {
        match AudioContext::new() {
            Ok(context) => Some(Self {
                context,
                playing: Vec::new(),
                end: 0.0,
            }),
            Err(error) => {
                log::warn!("no audio output: {error:?}");
                None
            }
        }
    }

    /// Play the samples of one channel, from -1 to 1, where the piece before them ends.
    pub(crate) fn push(&mut self, mut channel: Vec<f32>, sample_rate: u32) {
        let Ok(length) = u32::try_from(channel.len()) else {
            return;
        };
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
            Err(error) => log::warn!("audio could not be queued: {error:?}"),
        }
    }

    /// Seconds of sound that have not played yet.
    pub(crate) fn buffered_seconds(&self) -> f64 {
        (self.end - self.context.current_time()).max(0.0)
    }

    /// Stop all sound and close the output.
    pub(crate) fn close(&mut self) {
        for (source, _) in self.playing.drain(..) {
            #[allow(deprecated)]
            let _ = source.stop();
        }
        let _ = self.context.close();
    }
}
