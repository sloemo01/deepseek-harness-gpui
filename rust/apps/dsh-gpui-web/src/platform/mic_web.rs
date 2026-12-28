//! Browser microphone capture for the voice-input trigger.
//!
//! `getUserMedia` feeds an `AudioContext`. An `AnalyserNode` measures the live
//! input level and a `ScriptProcessorNode` delivers PCM that is resampled to
//! 16 kHz mono and accumulated in the shared [`Recording`], whose `stop`
//! produces the canonical PCM16 WAV the Host accepts.

use std::cell::RefCell;
use std::rc::Rc;

use dsh_experimental_client_ui_voice_input::units::u077a::{
    Recording, RecordingError, RecordingErrorKind, VoiceCaptureDevice, rms_amplitude,
};
use js_sys::{Array, Object, Reflect};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AnalyserNode, AudioContext, AudioProcessingEvent, MediaStream, MediaStreamConstraints,
    ScriptProcessorNode,
};

const TARGET_RATE: f64 = 16_000.0;
const ANALYSER_FFT: u32 = 256;
const PROCESSOR_FRAMES: u32 = 4096;

/// Browser resources of one acquisition. Dropping releases nothing; call
/// [`Browser::release`].
struct Browser {
    stream: MediaStream,
    context: AudioContext,
    analyser: AnalyserNode,
    processor: ScriptProcessorNode,
    _onaudio: Closure<dyn FnMut(AudioProcessingEvent)>,
    _onended: Closure<dyn FnMut(JsValue)>,
}

impl Browser {
    fn release(&self) {
        self.processor.set_onaudioprocess(None);
        let tracks = self.stream.get_tracks();
        for index in 0..tracks.length() {
            if let Ok(track) = tracks.get(index).dyn_into::<web_sys::MediaStreamTrack>() {
                track.set_onended(None);
                track.stop();
            }
        }
        let _ = self.processor.disconnect();
        let _ = self.context.close();
    }
}

/// State shared by the capture device handle and its async startup.
pub struct MicShared {
    recording: RefCell<Recording>,
    browser: RefCell<Option<Browser>>,
    disposed: std::cell::Cell<bool>,
    /// Fractional source position carried between audio callbacks.
    resample: RefCell<ResampleState>,
}

#[derive(Default)]
struct ResampleState {
    sum: f32,
    count: u32,
    phase: f64,
}

impl ResampleState {
    /// Average source frames into 16 kHz output frames.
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

/// Let `context` run. Its answer may never come, so nothing waits for it.
fn wake(context: &AudioContext) {
    if let Ok(woken) = context.resume() {
        wasm_bindgen_futures::spawn_local(async move { drop(JsFuture::from(woken).await) });
    }
}

/// Ask the browser for the microphone and for sound.
fn ask(device_id: &str) -> Result<(js_sys::Promise, AudioContext), RecordingError> {
    let unavailable = |_| error(RecordingErrorKind::Unavailable);
    let window = web_sys::window().ok_or_else(|| error(RecordingErrorKind::Unavailable))?;
    let devices = window.navigator().media_devices().map_err(unavailable)?;
    let audio = Object::new();
    for key in ["echoCancellation", "noiseSuppression"] {
        let _ = Reflect::set(&audio, &JsValue::from_str(key), &JsValue::TRUE);
    }
    if !device_id.is_empty() {
        let exact = Object::new();
        let _ = Reflect::set(&exact, &"exact".into(), &JsValue::from_str(device_id));
        let _ = Reflect::set(&audio, &"deviceId".into(), &exact);
    }
    let constraints = MediaStreamConstraints::new();
    constraints.set_audio(&audio);
    constraints.set_video(&JsValue::FALSE);
    let context = AudioContext::new().map_err(unavailable)?;
    wake(&context);
    match devices.get_user_media_with_constraints(&constraints) {
        Ok(stream) => Ok((stream, context)),
        Err(reason) => {
            let _ = context.close();
            Err(unavailable(reason))
        }
    }
}

/// Map a `getUserMedia` rejection to the oracle's structured kinds.
fn acquisition_error(reason: &JsValue) -> RecordingError {
    let name = Reflect::get(reason, &JsValue::from_str("name"))
        .ok()
        .and_then(|name| name.as_string());
    match name.as_deref() {
        Some("NotAllowedError" | "SecurityError") => error(RecordingErrorKind::Permission),
        Some("NotFoundError" | "OverconstrainedError") => error(RecordingErrorKind::DeviceMissing),
        _ => error(RecordingErrorKind::Unavailable),
    }
}

impl MicShared {
    /// Acquire the microphone and begin accumulating samples. `on_interrupt`
    /// runs when the browser ends the input track. The browser is asked before
    /// this returns, so a caller that handles a tap still is in it: Safari on a
    /// phone gives the microphone and sound only then.
    pub fn start(
        self: &Rc<Self>,
        device_id: &str,
        on_interrupt: Rc<dyn Fn()>,
    ) -> impl Future<Output = Result<(), RecordingError>> + use<> {
        let asked = ask(device_id);
        let shared = self.clone();
        async move {
            let (stream, context) = asked?;
            let started = shared.record(stream, &context, on_interrupt).await;
            if started.is_err() {
                let _ = context.close();
            }
            started
        }
    }

    async fn record(
        self: &Rc<Self>,
        stream: js_sys::Promise,
        context: &AudioContext,
        on_interrupt: Rc<dyn Fn()>,
    ) -> Result<(), RecordingError> {
        let stream: MediaStream = JsFuture::from(stream)
            .await
            .map_err(|reason| acquisition_error(&reason))?
            .dyn_into()
            .map_err(|_| error(RecordingErrorKind::Unavailable))?;
        if self.disposed.get() {
            for index in 0..stream.get_tracks().length() {
                if let Ok(track) = stream.get_tracks().get(index).dyn_into::<web_sys::MediaStreamTrack>() {
                    track.stop();
                }
            }
            return Err(error(RecordingErrorKind::Cancelled));
        }
        wake(context);
        let browser = match self.build(stream.clone(), context.clone(), on_interrupt) {
            Ok(browser) => browser,
            Err(kind) => {
                let tracks: Array = stream.get_tracks();
                for index in 0..tracks.length() {
                    if let Ok(track) = tracks.get(index).dyn_into::<web_sys::MediaStreamTrack>() {
                        track.stop();
                    }
                }
                return Err(error(kind));
            }
        };
        if let Some(track) = stream
            .get_audio_tracks()
            .get(0)
            .dyn_into::<web_sys::MediaStreamTrack>()
            .ok()
        {
            let group = Reflect::get(&track.get_settings(), &"groupId".into())
                .ok()
                .and_then(|value| value.as_string())
                .unwrap_or_default();
            self.recording.borrow_mut().set_device_info(track.label(), group);
        }
        *self.browser.borrow_mut() = Some(browser);
        self.recording.borrow_mut().start()
    }

    fn build(
        self: &Rc<Self>,
        stream: MediaStream,
        context: AudioContext,
        on_interrupt: Rc<dyn Fn()>,
    ) -> Result<Browser, RecordingErrorKind> {
        let unavailable = |_| RecordingErrorKind::Unavailable;
        let analyser = context.create_analyser().map_err(unavailable)?;
        analyser.set_fft_size(ANALYSER_FFT);
        let source = context
            .create_media_stream_source(&stream)
            .map_err(unavailable)?;
        source.connect_with_audio_node(&analyser).map_err(unavailable)?;
        let processor = context
            .create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(
                PROCESSOR_FRAMES,
                1,
                1,
            )
            .map_err(unavailable)?;
        source.connect_with_audio_node(&processor).map_err(unavailable)?;
        processor
            .connect_with_audio_node(&context.destination())
            .map_err(unavailable)?;
        let ratio = f64::from(context.sample_rate()) / TARGET_RATE;
        let shared = Rc::downgrade(self);
        let onaudio = Closure::<dyn FnMut(AudioProcessingEvent)>::new(
            move |event: AudioProcessingEvent| {
                let Some(shared) = shared.upgrade() else {
                    return;
                };
                let Ok(buffer) = event.input_buffer() else {
                    return;
                };
                let Ok(channel) = buffer.get_channel_data(0) else {
                    return;
                };
                let mut out = Vec::with_capacity(channel.len() / ratio.max(1.0) as usize + 1);
                shared.resample.borrow_mut().feed(&channel, ratio, &mut out);
                shared.recording.borrow_mut().push_samples(&out);
            },
        );
        processor.set_onaudioprocess(Some(onaudio.as_ref().unchecked_ref()));
        let onended = Closure::<dyn FnMut(JsValue)>::new(move |_| on_interrupt());
        for index in 0..stream.get_tracks().length() {
            if let Ok(track) = stream.get_tracks().get(index).dyn_into::<web_sys::MediaStreamTrack>() {
                track.set_onended(Some(onended.as_ref().unchecked_ref()));
            }
        }
        Ok(Browser {
            stream,
            context,
            analyser,
            processor,
            _onaudio: onaudio,
            _onended: onended,
        })
    }

    /// Measured RMS input level from the analyser.
    pub fn level(&self) -> f32 {
        let browser = self.browser.borrow();
        let Some(browser) = browser.as_ref() else {
            return 0.0;
        };
        let mut frame = [0.0_f32; ANALYSER_FFT as usize];
        browser.analyser.get_float_time_domain_data(&mut frame);
        rms_amplitude(&frame)
    }

    /// Read or trim the recording with everything heard so far in it.
    pub fn recording<R>(&self, run: impl FnOnce(&mut Recording) -> R) -> R {
        run(&mut self.recording.borrow_mut())
    }

    /// Release a preview acquisition.
    pub fn release_preview(&self) {
        self.release();
    }

    fn release(&self) {
        self.disposed.set(true);
        if let Some(browser) = self.browser.borrow_mut().take() {
            browser.release();
        }
        self.recording.borrow_mut().dispose();
    }
}

/// Capture device handed to the voice runtime; the shared half is also
/// reachable by the owner for asynchronous startup.
pub struct BrowserMic {
    shared: Rc<MicShared>,
}

impl BrowserMic {
    /// Create an idle device and its shared startup handle.
    pub fn new(device_id: &str) -> (Self, Rc<MicShared>) {
        let shared = Rc::new(MicShared {
            recording: RefCell::new(Recording::new(device_id)),
            browser: RefCell::new(None),
            disposed: std::cell::Cell::new(false),
            resample: RefCell::default(),
        });
        (
            Self {
                shared: shared.clone(),
            },
            shared,
        )
    }
}

impl VoiceCaptureDevice for BrowserMic {
    fn start_capture(&mut self) -> Result<(), RecordingError> {
        // Startup is asynchronous and driven through `MicShared::start`.
        Ok(())
    }

    fn stop_capture(&mut self, max_duration_seconds: f64) -> Result<Vec<u8>, RecordingError> {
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
