//! Microphone capture for the voice-input trigger.

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};

    use cpal::Sample;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use dsh_experimental_client_ui_voice_input::units::u077a::{
        Recording, RecordingError, RecordingErrorKind, VoiceCaptureDevice,
    };

    const TARGET_RATE: f64 = 16_000.0;

    struct Native {
        _stream: cpal::Stream,
        receiver: mpsc::Receiver<Vec<f32>>,
    }

    pub struct MicShared {
        recording: RefCell<Recording>,
        native: RefCell<Option<Native>>,
        disposed: std::cell::Cell<bool>,
        interrupted: Arc<AtomicBool>,
        on_interrupt: RefCell<Option<Rc<dyn Fn()>>>,
    }

    #[derive(Default)]
    struct ResampleState {
        sum: f32,
        count: u32,
        phase: f64,
    }

    impl ResampleState {
        fn feed(&mut self, input: &[f32], ratio: f64, out: &mut Vec<f32>) {
            for &sample in input {
                self.sum += sample;
                self.count += 1;
                self.phase += 1.0;
                if self.phase >= ratio {
                    self.phase -= ratio;
                    out.push(self.sum / self.count as f32);
                    self.sum = 0.0;
                    self.count = 0;
                }
            }
        }
    }

    fn error(kind: RecordingErrorKind) -> RecordingError {
        RecordingError::new(kind)
    }

    fn stream_error_kind(message: impl std::fmt::Display) -> RecordingErrorKind {
        let text = message.to_string().to_lowercase();
        if text.contains("permission") || text.contains("authoriz") || text.contains("denied") {
            RecordingErrorKind::Permission
        } else {
            RecordingErrorKind::Unavailable
        }
    }

    fn mono(samples: &[f32], channels: usize) -> Vec<f32> {
        if channels <= 1 {
            return samples.to_vec();
        }
        samples
            .chunks(channels)
            .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
            .collect()
    }

    fn build_stream_for<T>(
        device: &cpal::Device,
        stream_config: &cpal::StreamConfig,
        ratio: f64,
        channels: usize,
        sender: mpsc::Sender<Vec<f32>>,
        interrupted: Arc<AtomicBool>,
    ) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        T: cpal::SizedSample,
        f32: cpal::FromSample<T>,
    {
        let mut resample = ResampleState::default();
        let mut data = move |input: &[T]| {
            let input = mono(
                &input.iter().map(|sample| f32::from_sample(*sample)).collect::<Vec<_>>(),
                channels,
            );
            let mut out = Vec::with_capacity(input.len() / ratio.max(1.0) as usize + 1);
            resample.feed(&input, ratio, &mut out);
            if !out.is_empty() {
                let _ = sender.send(out);
            }
        };
        device.build_input_stream(
            stream_config,
            move |input: &[T], _| data(input),
            move |_| {
                interrupted.store(true, Ordering::SeqCst);
            },
            None,
        )
    }

    fn build_stream(
        device: &cpal::Device,
        sender: mpsc::Sender<Vec<f32>>,
        interrupted: Arc<AtomicBool>,
    ) -> Result<cpal::Stream, RecordingErrorKind> {
        let config = device
            .default_input_config()
            .map_err(|_| RecordingErrorKind::Unavailable)?;
        let ratio = f64::from(config.sample_rate().0) / TARGET_RATE;
        let channels = usize::from(config.channels());
        let stream_config = config.config();
        let format = config.sample_format();
        let result = match format {
            cpal::SampleFormat::I8 => build_stream_for::<i8>(device, &stream_config, ratio, channels, sender, interrupted),
            cpal::SampleFormat::I16 => build_stream_for::<i16>(device, &stream_config, ratio, channels, sender, interrupted),
            cpal::SampleFormat::I32 => build_stream_for::<i32>(device, &stream_config, ratio, channels, sender, interrupted),
            cpal::SampleFormat::I64 => build_stream_for::<i64>(device, &stream_config, ratio, channels, sender, interrupted),
            cpal::SampleFormat::U8 => build_stream_for::<u8>(device, &stream_config, ratio, channels, sender, interrupted),
            cpal::SampleFormat::U16 => build_stream_for::<u16>(device, &stream_config, ratio, channels, sender, interrupted),
            cpal::SampleFormat::U32 => build_stream_for::<u32>(device, &stream_config, ratio, channels, sender, interrupted),
            cpal::SampleFormat::U64 => build_stream_for::<u64>(device, &stream_config, ratio, channels, sender, interrupted),
            cpal::SampleFormat::F32 => build_stream_for::<f32>(device, &stream_config, ratio, channels, sender, interrupted),
            cpal::SampleFormat::F64 => build_stream_for::<f64>(device, &stream_config, ratio, channels, sender, interrupted),
            _ => return Err(RecordingErrorKind::Unavailable),
        };
        result.map_err(stream_error_kind)
    }

    impl MicShared {
        pub fn start(
            self: &Rc<Self>,
            device_id: &str,
            on_interrupt: Rc<dyn Fn()>,
        ) -> impl Future<Output = Result<(), RecordingError>> + use<> {
            let (shared, device_id) = (self.clone(), device_id.to_owned());
            async move { shared.record(&device_id, on_interrupt) }
        }

        fn record(&self, device_id: &str, on_interrupt: Rc<dyn Fn()>) -> Result<(), RecordingError> {
            let host = cpal::default_host();
            let mut devices = host
                .input_devices()
                .map_err(|cause| error(stream_error_kind(cause)))?;
            let device = if device_id.is_empty() {
                host.default_input_device()
            } else {
                devices.find(|device| device.name().is_ok_and(|name| name == device_id))
            }
            .ok_or_else(|| error(RecordingErrorKind::DeviceMissing))?;
            if self.disposed.get() {
                return Err(error(RecordingErrorKind::Cancelled));
            }
            let label = device.name().unwrap_or_default();
            let (sender, receiver) = mpsc::channel();
            let stream = build_stream(&device, sender, self.interrupted.clone())
                .map_err(error)?;
            stream.play().map_err(|cause| error(stream_error_kind(cause)))?;
            *self.on_interrupt.borrow_mut() = Some(on_interrupt);
            *self.native.borrow_mut() = Some(Native { _stream: stream, receiver });
            self.recording.borrow_mut().set_device_info(label.clone(), label);
            self.recording.borrow_mut().start()
        }

        fn drain(&self) {
            let native = self.native.borrow();
            let Some(native) = native.as_ref() else {
                return;
            };
            while let Ok(samples) = native.receiver.try_recv() {
                self.recording.borrow_mut().push_samples(&samples);
            }
        }

        /// Read or trim the recording with everything heard so far in it.
        pub fn recording<R>(&self, run: impl FnOnce(&mut Recording) -> R) -> R {
            self.drain();
            run(&mut self.recording.borrow_mut())
        }

        fn interrupted(&self) {
            if self.interrupted.swap(false, Ordering::SeqCst)
                && let Some(callback) = self.on_interrupt.borrow_mut().take()
            {
                callback();
            }
        }

        pub fn level(&self) -> f32 {
            self.drain();
            self.interrupted();
            self.recording.borrow().amplitude()
        }

        pub fn release_preview(&self) {
            self.release();
        }

        fn release(&self) {
            self.disposed.set(true);
            self.native.borrow_mut().take();
            self.recording.borrow_mut().dispose();
        }
    }

    pub struct BrowserMic {
        shared: Rc<MicShared>,
    }

    impl BrowserMic {
        pub fn new(device_id: &str) -> (Self, Rc<MicShared>) {
            let shared = Rc::new(MicShared {
                recording: RefCell::new(Recording::new(device_id)),
                native: RefCell::new(None),
                disposed: std::cell::Cell::new(false),
                interrupted: Arc::new(AtomicBool::new(false)),
                on_interrupt: RefCell::new(None),
            });
            (Self { shared: shared.clone() }, shared)
        }
    }

    impl VoiceCaptureDevice for BrowserMic {
        fn start_capture(&mut self) -> Result<(), RecordingError> {
            Ok(())
        }

        fn stop_capture(&mut self, max_duration_seconds: f64) -> Result<Vec<u8>, RecordingError> {
            self.shared.drain();
            let result = self.shared.recording.borrow_mut().stop(max_duration_seconds);
            self.shared.release();
            result
        }

        fn amplitude(&self) -> f32 {
            self.shared.level()
        }

        fn dispose_capture(&mut self) {
            self.shared.release();
        }
    }
}

#[cfg(target_arch = "wasm32")]
#[path = "../platform/mic_web.rs"]
mod imp;

pub(crate) use imp::{BrowserMic, MicShared};
