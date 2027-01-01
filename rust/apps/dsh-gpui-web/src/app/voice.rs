//! Optional voice input: the microphone trigger in the composer's activity
//! slot, the waveform beside it while recording, the words written into the
//! draft as they are spoken, and the setup prompt. The trigger exists only while the Host serves `speech/follow`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use dsh_experimental_client_ui_voice_input::units::u077a::{
    RecordingErrorKind, RemoteResult, SpeechCatalog, SpeechProviderLocation, SpeechReadiness, SpeechReadinessMirror, SpeechSelection, StreamedSpeech, StreamedWords, TokenSpan, Transcript,
    TranscriptionOutcome, TranscriptionRequest, VoiceCaptureDevice, VoiceDraftActions,
    VoiceFailure, VoiceInputEvent, VoiceInputRuntime, VoiceInputView, VoiceLocale, VoiceTriggerAction,
    VoiceUiPhase, RuntimeConversionOutcome, audio_base64, encode_wave, setup_needs_installation,
    setup_prompt_should_dismiss, speech_usable,
};
use dsh_client_ui_core::spring::Instant;
use dsh_ui_prelude::composer::{ComposerInput, Draft};
use gpui::{App, AppContext, Context, Entity, ParentElement, Styled, Window};
use serde_json::json;

use super::mic::{BrowserMic, MicShared};
use super::Hero;
use crate::transport::{self, Mux};

mod live;
mod wave;

use live::{Live, Round};
use wave::Caption;

pub(super) use wave::VoiceStage;

const SPEECH_FOLLOW: &str = "speech/follow";
/// Until a stream that failed is opened again.
pub(super) const FOLLOW_RETRY: std::time::Duration = std::time::Duration::from_secs(3);
/// The one animation tick while recording: it scrolls the waveform and, once
/// per [`wave::SAMPLE_INTERVAL`], samples the level and refreshes the row.
const TICK: Duration = Duration::from_millis(25);
/// How long the note that nothing was heard stays.
const EMPTY_NOTE: Duration = Duration::from_millis(2600);
/// How long the note stays that says why there is no recording.
const PROBLEM_NOTE: Duration = Duration::from_secs(8);

/// The voice-input dictionaries follow the client language, as the oracle's
/// registered namespace does; an unregistered language reads English.
pub(super) fn voice_locale(cx: &App) -> VoiceLocale {
    VoiceLocale::from_tag(cx.global::<dsh_ui_prelude::Catalog>().locale().code())
        .unwrap_or(VoiceLocale::En)
}

/// Voice-input state owned by the hero.
pub(super) struct Voice {
    readiness: SpeechReadinessMirror,
    runtime: VoiceInputRuntime,
    view: Entity<VoiceInputView>,
    /// Waveform between the cancel button and the microphone.
    stage: Entity<VoiceStage>,
    /// Draws the setup prompt over pages that hide the composer.
    dialog: Entity<VoiceInputView>,
    /// Startup handle of the capture device the runtime last created.
    current: Rc<RefCell<Option<Rc<MicShared>>>>,
    /// The dictation under way, with the session whose draft it writes.
    live: Option<(Option<String>, Live)>,
    /// Count of composer draft edits; a span from an older count is stale.
    edits: u64,
    /// The speech namespace is served, or was at the last launch.
    available: bool,
    /// The Host has served the speech namespace at least once.
    served: bool,
    /// The voice bundle was just enabled: offer setup once readiness arrives.
    prompt_on_catalog: bool,
    ticking: bool,
    expanded: bool,
    _mux: Option<Mux>,
    /// The voice bundle is on, as far as this client knows.
    followed: bool,
    /// Counts the streams opened, so that a retry ends with the one it is for.
    follows: u32,
    /// The Host refused `speech/follow`: the voice bundle is off there.
    refused: bool,
}

impl Voice {
    #[cfg(test)]
    pub(super) fn follows(&self) -> u32 {
        self.follows
    }

    /// Neither recording nor turning speech into text.
    pub(super) fn idle(&self) -> bool {
        self.runtime.controller().phase == VoiceUiPhase::Idle
    }

    pub(super) fn expanded(&self) -> bool {
        self.available && self.expanded
    }

    /// Re-check before each asynchronous submission, including after awaiting
    /// an earlier chunk. A cancellation must not send the rest of that round.
    fn can_submit(&self, generation: u64, phase: VoiceUiPhase) -> bool {
        let controller = self.runtime.controller();
        controller.phase == phase && controller.active().is_some_and(|active| {
            active.generation == generation && self.readiness.state().catalog.as_ref()
                .is_some_and(|catalog| local_route(catalog, &active.selection))
        })
    }

    /// The trigger view once the Host serves the speech namespace.
    pub(super) fn view(&self) -> Option<Entity<VoiceInputView>> {
        self.available.then(|| self.view.clone())
    }

    /// The setup-only view, for pages without the composer.
    pub(super) fn dialog_view(&self) -> Entity<VoiceInputView> {
        self.dialog.clone()
    }

    pub(super) fn note_draft_edit(&mut self) {
        self.edits += 1;
    }
}

/// Composer draft access for dictation, bound to the live editor entity.
struct ComposerDraft<'a> {
    editor: Entity<ComposerInput>,
    edits: u64,
    /// The dictation whose last words are to be inserted.
    last: Option<(&'a mut Live, Round)>,
    cx: &'a mut App,
}

impl VoiceDraftActions for ComposerDraft<'_> {
    fn capture_insertion(&mut self) -> TokenSpan {
        let range = self.editor.read(self.cx).draft().selection();
        TokenSpan {
            start: range.start,
            end: range.end,
            draft_rev: self.edits,
        }
    }

    fn insert_text(&mut self, text: &str, span: TokenSpan) -> bool {
        if let Some((live, round)) = &mut self.last {
            return write_live(live, round, text, "", &self.editor, self.cx);
        }
        if span.draft_rev != self.edits {
            return false;
        }
        let current = self.editor.read(self.cx).draft().text().to_owned();
        if span.start > span.end
            || span.end > current.len()
            || !current.is_char_boundary(span.start)
            || !current.is_char_boundary(span.end)
        {
            return false;
        }
        let merged = format!("{}{}{}", &current[..span.start], text, &current[span.end..]);
        let mut draft = Draft::new(&merged);
        draft.select_to(span.start + text.len(), false);
        self.editor
            .update(self.cx, |editor, cx| editor.set_draft(draft, cx));
        true
    }
}

/// Write a round's words into the draft; false when they came too late.
fn write_live(
    live: &mut Live,
    round: &Round,
    settled: &str,
    open: &str,
    editor: &Entity<ComposerInput>,
    cx: &mut App,
) -> bool {
    let (text, caret, composing) = {
        let draft = editor.read(cx).draft();
        (draft.text().to_owned(), draft.caret(), draft.is_composing())
    };
    if composing {
        live.failed(round);
        return false;
    }
    live.reconcile(&text, caret);
    if live.stale(round) {
        return false;
    }
    if let Some(write) = live.write(round, settled, open, caret) {
        // One undo step takes back the whole dictation.
        let mut draft = Draft::new(live.before());
        draft.select_all();
        draft.insert(&write.text);
        draft.select_to(write.caret, false);
        editor.update(cx, |editor, cx| {
            editor.set_draft(draft, cx);
            editor.fade_in(write.fresh, cx);
        });
    }
    true
}

/// Live recognition sends overlapping interim audio. Only a concrete local
/// registration can receive it, never a preference such as `auto`. Resolve the
/// captured id, not a later default, and refuse ambiguous registrations.
fn local_route(catalog: &SpeechCatalog, pinned: &SpeechSelection) -> bool {
    let id = pinned.provider_id.0.as_str();
    let mut matches = catalog.providers.iter().filter(|provider| provider.id == pinned.provider_id);
    !id.is_empty() && id != "auto"
        && matches.next().is_some_and(|provider| provider.location == SpeechProviderLocation::HostLocal)
        && matches.next().is_none()
}

/// The text of `samples`.
async fn heard(samples: &[f32], selection: &SpeechSelection) -> Result<String, String> {
    if samples.is_empty() {
        return Ok(String::new());
    }
    let request = TranscriptionRequest {
        audio_base64: audio_base64(&encode_wave(samples)),
        provider_id: Some(selection.provider_id.clone()),
        language: Some(selection.language.clone()),
    };
    transport::unary::<Transcript>("speech/transcribe", json!({ "request": request }))
        .await
        .map(|transcript| transcript.text)
        .map_err(|error| error.to_string())
}

/// Send `samples` of a stream and get its words; with `last`, all are final.
async fn streamed(
    stream: live::Stream,
    samples: &[f32],
    last: bool,
    selection: &SpeechSelection,
) -> Result<StreamedWords, String> {
    let audio_base64 = if samples.is_empty() { String::new() } else { audio_base64(&encode_wave(samples)) };
    let request = StreamedSpeech {
        stream: stream.name.to_string(),
        from: stream.from,
        start: stream.next,
        seen: stream.seen,
        last,
        audio_base64,
        provider_id: selection.provider_id.clone(),
        language: selection.language.clone(),
    };
    transport::unary("speech/hear", json!({ "request": request })).await.map_err(|error| error.to_string())
}

/// Whether the recognizer of `selection` hears a dictation piece by piece.
fn streams(readiness: &SpeechReadiness, selection: &SpeechSelection) -> bool {
    readiness.catalog.as_ref().is_some_and(|catalog| {
        catalog.providers.iter().any(|provider| provider.id == selection.provider_id && provider.streams)
    })
}

impl Hero {
    pub(super) fn new_voice(window: &mut Window, cx: &mut Context<Self>) -> Voice {
        let current: Rc<RefCell<Option<Rc<MicShared>>>> = Rc::default();
        let slot = current.clone();
        let runtime = VoiceInputRuntime::new(move || {
            let (device, shared) = BrowserMic::new(&super::voice_settings::stored_microphone().id);
            *slot.borrow_mut() = Some(shared);
            Box::new(device) as Box<dyn VoiceCaptureDevice>
        });
        let mut readiness = SpeechReadinessMirror::new();
        readiness.carrier_failed("speech is not served");
        let mut runtime = runtime;
        let locale = voice_locale(cx);
        let presentation = runtime.presentation(readiness.state(), false, true, 0.0, locale);
        let stage = cx.new(|_| VoiceStage::default());
        let waveform = stage.clone();
        let view = cx.new(|cx| {
            VoiceInputView::new(presentation, cx)
                .with_hosted_waveform(waveform)
                .with_setup_details_bounds(crate::diagnostics::set_voice_setup_details_bounds)
        });
        cx.subscribe_in(&view, window, |this, _, event, window, cx| {
            this.voice_event(*event, window, cx);
        })
        .detach();
        let dialog_presentation = runtime.presentation(readiness.state(), false, true, 0.0, locale);
        let dialog = cx.new(|cx| {
            VoiceInputView::new_dialog_only(dialog_presentation, cx)
                .with_setup_details_bounds(crate::diagnostics::set_voice_setup_details_bounds)
        });
        cx.subscribe_in(&dialog, window, |this, _, event, window, cx| {
            this.voice_event(*event, window, cx);
        })
        .detach();
        let mux = Self::open_speech_follow(window, cx);
        Voice {
            readiness,
            runtime,
            view,
            stage,
            dialog,
            current,
            live: None,
            edits: 0,
            available: false,
            served: false,
            prompt_on_catalog: false,
            ticking: false,
            expanded: false,
            _mux: mux,
            followed: true,
            follows: 0,
            refused: false,
        }
    }

    /// Subscribe to `speech/follow`; the Host refuses it while the voice
    /// bundle is not selected, which leaves the trigger hidden.
    fn open_speech_follow(window: &mut Window, cx: &mut Context<Self>) -> Option<Mux> {
        let item_owner = cx.weak_entity();
        let error_owner = item_owner.clone();
        let item_window = window.to_async(cx);
        let error_window = item_window.clone();
        Mux::open(
            &[(SPEECH_FOLLOW, json!({}))],
            move |_, value| {
                let _ = item_window.clone().update(|window, cx| {
                    let _ = item_owner.update(cx, |this, cx| this.voice_catalog(value, window, cx));
                });
            },
            move |error| {
                log::warn!("speech/follow failed: {error}");
                let _ = error_window.clone().update(|window, cx| {
                    let _ = error_owner.update(cx, |this, cx| {
                        this.voice.refused = super::auto_resume::unavailable(&error);
                        if !this.voice.refused {
                            this.follow_speech_later(window, cx);
                        }
                        this.voice.readiness.carrier_failed(error);
                        if this.voice.available && !this.voice.served {
                            this.voice.available = false;
                            this.sync_composer(window, cx);
                            this.save_sidebar_snapshot(cx);
                        }
                        cx.notify();
                    });
                });
            },
        )
        .ok()
    }

    /// Open `speech/follow` again: it ends with the connection it came over.
    pub(super) fn follow_speech_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice.followed {
            self.voice.follows += 1;
            self.voice._mux = Self::open_speech_follow(window, cx);
        }
    }

    /// Try once more after the Host refused the stream because its bundle was off.
    pub(super) fn voice_may_be_served(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice.refused {
            self.voice.refused = false;
            self.follow_speech_again(window, cx);
        }
    }

    fn follow_speech_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let follows = self.voice.follows;
        cx.spawn_in(window, async move |hero, cx| {
            cx.background_executor().timer(FOLLOW_RETRY).await;
            let _ = hero.update_in(cx, |hero, window, cx| {
                if hero.voice.follows == follows {
                    hero.follow_speech_again(window, cx);
                }
            });
        })
        .detach();
    }

    /// The voice bundle changed live: enabling re-subscribes and offers setup
    /// when recognition is not ready; disabling hides the trigger.
    pub(super) fn voice_bundle_changed(
        &mut self,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.voice.available = false;
        self.voice.prompt_on_catalog = enabled;
        self.voice.follows += 1;
        self.voice.followed = enabled;
        if enabled {
            self.voice._mux = Self::open_speech_follow(window, cx);
        } else {
            self.voice._mux = None;
            self.voice_leave(window, cx);
            self.voice.readiness.carrier_failed("speech is not served");
            self.voice.runtime.controller_mut().dismiss_setup();
        }
        self.voice_refresh(window, cx);
        self.sync_composer(window, cx);
    }

    /// The activation prompt over a page that does not show the composer.
    pub(super) fn voice_setup_over_page(&self) -> Option<gpui::AnyElement> {
        (self.pages.active.is_some() && self.voice.runtime.controller().setup_open)
            .then(|| {
                gpui::IntoElement::into_any_element(
                    dsh_ui_prelude::div()
                        .absolute()
                        .inset_0()
                        .child(self.voice.dialog.clone()),
                )
            })
    }

    fn voice_catalog(&mut self, value: serde_json::Value, window: &mut Window, cx: &mut Context<Self>) {
        let catalog = match serde_json::from_value::<SpeechCatalog>(value) {
            Ok(catalog) => catalog,
            Err(error) => {
                log::warn!("speech/follow sent a catalog this client cannot read: {error}");
                return;
            }
        };
        // A changed default cannot redirect an active recording. If its
        // original provider disappears or changes location, end it instead.
        if self.voice.runtime.controller().active().is_some_and(|active| {
            !local_route(&catalog, &active.selection)
        }) {
            self.voice_leave(window, cx);
        }
        self.voice.readiness.accept_catalog(catalog);
        self.voice.available = true;
        self.voice.served = true;
        let readiness = self.voice.readiness.state().clone();
        self.voice.runtime.controller_mut().readiness_changed(&readiness);
        // The activation prompt opens only for a selected local provider that
        // still needs preparing, and closes itself once the reported phase
        // resolves without needing setup; a readiness that is not connected
        // yet keeps the offer pending (`VoiceSetupPrompt.tsx:19-26`).
        if self.voice.prompt_on_catalog {
            if setup_needs_installation(&readiness) {
                self.voice.runtime.controller_mut().open_setup();
            } else if setup_prompt_should_dismiss(&readiness) {
                self.voice.prompt_on_catalog = false;
                self.voice.runtime.controller_mut().dismiss_setup();
            }
        }
        self.voice_refresh(window, cx);
        self.sync_composer(window, cx);
        self.save_sidebar_snapshot(cx);
    }

    /// The speech catalog for the next launch, while the Host serves it.
    pub(super) fn cached_speech(&self) -> Option<serde_json::Value> {
        let catalog = self.voice.readiness.state().catalog.as_ref()?;
        self.voice.available.then(|| serde_json::to_value(catalog).ok())?
    }

    /// Offer dictation as the last launch did, until the Host answers. A
    /// recording made before then waits for the Host to be transcribed.
    pub(super) fn voice_from_cache(&mut self, value: &serde_json::Value, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice.served {
            return;
        }
        let Ok(catalog) = serde_json::from_value::<SpeechCatalog>(value.clone()) else {
            return;
        };
        self.voice.readiness.accept_catalog(catalog);
        self.voice.available = true;
        self.voice_refresh(window, cx);
    }

    fn voice_locked(&self) -> bool {
        let readiness = self.voice.readiness.state();
        // Keep setup guidance available for unprepared providers. A ready
        // cloud provider is not consent to send audio from this local client.
        self.turn.busy() || (speech_usable(readiness) && readiness.catalog.as_ref()
            .is_some_and(|catalog| !local_route(catalog, &catalog.selection)))
    }

    /// Rebuild the presentation and re-lay out the composer when the
    /// expanded state changes.
    pub(super) fn voice_refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let locked = self.voice_locked();
        let readiness = self.voice.readiness.state().clone();
        let now = crate::platform::date_now();
        let presentation = self
            .voice
            .runtime
            .presentation(&readiness, locked, true, now, voice_locale(cx));
        let for_dialog = presentation.clone();
        self.voice
            .view
            .update(cx, |view, cx| view.replace_presentation(presentation, cx));
        self.voice
            .dialog
            .update(cx, |view, cx| view.replace_presentation(for_dialog, cx));
        let expanded = self.voice.runtime.controller().expanded();
        if expanded != self.voice.expanded {
            self.voice.expanded = expanded;
            self.sync_composer(window, cx);
        }
        let phase = self.voice.runtime.controller().phase;
        let caption = match phase {
            VoiceUiPhase::Transcribing => Some((
                Caption::Working,
                dsh_experimental_client_ui_voice_input::units::u077a::locale::translate(
                    voice_locale(cx),
                    "transcribingShort",
                    &[],
                ),
            )),
            VoiceUiPhase::Feedback => {
                Some((Caption::Note, self.voice.runtime.controller().message.clone()))
            }
            _ => None,
        };
        if self
            .voice
            .stage
            .update(cx, |stage, cx| {
                let changed = stage.set_caption(caption);
                if changed {
                    cx.notify();
                }
                changed
            })
        {
            self.composer.update(cx, |_, cx| cx.notify());
        }
        let recording = phase == VoiceUiPhase::Recording;
        if recording != self.voice.stage.read(cx).live() {
            self.voice.stage.update(cx, |stage, cx| {
                if recording {
                    stage.begin();
                } else {
                    stage.end();
                }
                cx.notify();
            });
        }
        if recording {
            self.start_voice_ticker(window, cx);
        }
        cx.notify();
    }

    fn start_voice_ticker(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.voice.ticking {
            return;
        }
        self.voice.ticking = true;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let keep = this
                    .update_in(cx, |this, window, cx| {
                        let recording =
                            this.voice.runtime.controller().phase == VoiceUiPhase::Recording;
                        if !recording {
                            this.voice.ticking = false;
                            return false;
                        }
                        let now = Instant::now();
                        let mut due = false;
                        while this.voice.stage.read(cx).sample_due(now) {
                            due = true;
                            let level = this
                                .voice
                                .runtime
                                .capture()
                                .map_or(0.0, |capture| capture.amplitude());
                            this.voice
                                .stage
                                .update(cx, |stage, _| stage.push(level, now));
                        }
                        if due {
                            this.voice_refresh(window, cx);
                            this.voice_listen(window, cx);
                        }
                        this.voice.stage.update(cx, |_, cx| cx.notify());
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn with_draft<R>(
        &mut self,
        cx: &mut Context<Self>,
        run: impl FnOnce(&mut VoiceInputRuntime, &mut ComposerDraft<'_>) -> R,
    ) -> R {
        let mut draft = ComposerDraft {
            editor: self.composer.read(cx).editor(),
            edits: self.voice.edits,
            last: None,
            cx,
        };
        run(&mut self.voice.runtime, &mut draft)
    }

    pub(super) fn voice_event(
        &mut self,
        event: VoiceInputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            VoiceInputEvent::Trigger | VoiceInputEvent::Retry if self.needs_secure_page(window, cx) => return,
            VoiceInputEvent::Trigger | VoiceInputEvent::Retry => {
                let locked = self.voice_locked();
                let readiness = self.voice.readiness.state().clone();
                match self
                    .voice
                    .runtime
                    .controller()
                    .trigger_action(&readiness, locked)
                {
                    VoiceTriggerAction::Disabled => {}
                    VoiceTriggerAction::OpenSetup => {
                        self.voice.runtime.controller_mut().open_setup();
                    }
                    VoiceTriggerAction::StartRecording => self.voice_start(window, cx),
                }
            }
            VoiceInputEvent::Cancel => self.voice_discard(cx),
            VoiceInputEvent::Stop => self.voice_stop(window, cx),
            VoiceInputEvent::InsertPending => {
                self.with_draft(cx, |runtime, draft| runtime.insert_pending(draft));
            }
            // Ending the offer the same way the slot owner does: dismissing
            // or leaving for the details closes the activation entry, not the
            // bundle (`PluginManagerPage.tsx:1919-1923`).
            VoiceInputEvent::DismissSetup => {
                self.voice.prompt_on_catalog = false;
                self.voice.runtime.controller_mut().dismiss_setup();
            }
            VoiceInputEvent::OpenSetupDetails => {
                self.voice.prompt_on_catalog = false;
                self.voice.runtime.controller_mut().dismiss_setup();
                self.open_voice_setup_details(window, cx);
            }
        }
        self.voice_refresh(window, cx);
    }

    /// Escape cancels an active capture; returns whether it did.
    pub(super) fn voice_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let active = self.voice.runtime.controller().active().is_some();
        if active {
            self.voice_discard(cx);
            self.voice_refresh(window, cx);
        }
        active
    }

    /// Window deactivation ends a recording: what was said stays, and one
    /// without a word is discarded.
    pub(super) fn voice_blurred(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice.runtime.controller().phase == VoiceUiPhase::Recording
            && self.voice.live.as_ref().is_some_and(|(_, live)| live.heard())
        {
            self.voice_stop(window, cx);
        } else if self.voice.runtime.window_blurred() {
            self.voice.live = None;
            self.voice_refresh(window, cx);
        }
    }

    /// Cancel the dictation. While it is under way its words leave the draft.
    fn voice_discard(&mut self, cx: &mut Context<Self>) {
        let active = self.voice.runtime.controller().active().is_some();
        self.voice.runtime.cancel();
        let Some((session, live)) = self.voice.live.take() else {
            return;
        };
        if active
            && live.heard()
            && session == self.turn.session
            && let Some(original) = live.original()
        {
            let draft = Draft::new(original);
            let editor = self.composer.read(cx).editor();
            if editor.read(cx).draft().text() == live.shown() {
                editor.update(cx, |editor, cx| editor.set_draft(draft, cx));
            }
        }
    }

    /// End the dictation with the draft as it stands: it is being sent, or
    /// another chat opens.
    pub(super) fn voice_leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.voice.live = None;
        if self.voice.runtime.controller().active().is_some() {
            self.voice.runtime.cancel();
            self.voice_refresh(window, cx);
        }
    }

    /// Transcribe what was said since the last settled phrase, once enough of
    /// it is new. A recognizer with streams gets only the new part.
    fn voice_listen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(active) = self.voice.runtime.controller().active().cloned() else {
            return;
        };
        let Some(mic) = self.voice.current.borrow().clone() else {
            return;
        };
        let streams = streams(self.voice.readiness.state(), &active.selection);
        let Some((session, live)) = &mut self.voice.live else {
            return;
        };
        if *session != self.turn.session || !live.due(mic.recording(|audio| audio.recorded())) {
            return;
        }
        let from = live.from();
        let tail = mic.recording(|audio| {
            audio.forget(from);
            audio.samples_from(from).to_vec()
        });
        if streams {
            let Some((round, stream)) = live.piece(&tail) else {
                return;
            };
            cx.spawn_in(window, async move |this, cx| {
                let answer = streamed(stream, &tail[stream.next - from..], false, &active.selection).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    let current = this.voice.runtime.controller().active().map(|now| now.generation);
                    let Some((session, live)) = &mut this.voice.live else {
                        return;
                    };
                    if current != Some(active.generation) || *session != this.turn.session {
                        return;
                    }
                    let Ok(words) = answer else {
                        live.broken(&round);
                        return;
                    };
                    let round = Live::answered(round, words.count, words.from);
                    let editor = this.composer.read(cx).editor();
                    if write_live(live, &round, &words.settled, &words.open, &editor, cx) {
                        this.sync_composer(window, cx);
                    }
                });
            })
            .detach();
            return;
        }
        let Some(round) = live.round(&tail) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let part = |range: &Option<std::ops::Range<usize>>| {
                range.as_ref().map_or(&[][..], |range| &tail[range.start - from..range.end - from])
            };
            let still_recording = |hero: &mut Hero, _: &mut Context<Hero>| {
                hero.voice.can_submit(active.generation, VoiceUiPhase::Recording)
            };
            if !this.update(cx, still_recording).unwrap_or(false) {
                return;
            }
            let settled = heard(part(&round.settle), &active.selection).await;
            if !this.update(cx, still_recording).unwrap_or(false) {
                return;
            }
            let open = heard(part(&round.open), &active.selection).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let current = this.voice.runtime.controller().active().map(|now| now.generation);
                let Some((session, live)) = &mut this.voice.live else {
                    return;
                };
                if current != Some(active.generation) || *session != this.turn.session {
                    return;
                }
                match (settled, open) {
                    (Ok(settled), Ok(open)) => {
                        let editor = this.composer.read(cx).editor();
                        if write_live(live, &round, &settled, &open, &editor, cx) {
                            this.sync_composer(window, cx);
                        }
                    }
                    // The last round reports a failure that stays.
                    _ => live.failed(&round),
                }
            });
        })
        .detach();
    }

    /// Give the composer back once the note is read that nothing was heard, or
    /// why there is no recording. Text that waits to be inserted stays.
    fn voice_note_passes(&self, window: &mut Window, cx: &mut Context<Self>) {
        let controller = self.voice.runtime.controller();
        let empty = dsh_experimental_client_ui_voice_input::units::u077a::locale::translate(
            voice_locale(cx),
            "empty",
            &[],
        );
        if controller.phase != VoiceUiPhase::Feedback || !controller.pending_text.is_empty() {
            return;
        }
        let hold = if controller.message == empty { EMPTY_NOTE } else { PROBLEM_NOTE };
        let generation = controller.generation();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(hold).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let controller = this.voice.runtime.controller();
                if controller.phase == VoiceUiPhase::Feedback && controller.generation() == generation {
                    this.voice.runtime.cancel();
                    this.voice_refresh(window, cx);
                }
            });
        })
        .detach();
    }

    fn voice_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.yield_trigger(window, cx);
        let readiness = self.voice.readiness.state().clone();
        let Some(catalog) = readiness.catalog.clone() else {
            return;
        };
        let locked = self.voice_locked();
        let connected = readiness.connected;
        let Some(generation) = self.with_draft(cx, |runtime, draft| {
            runtime.begin(&catalog, connected, locked, draft)
        }) else {
            return;
        };
        let Some(shared) = self.voice.current.borrow().clone() else {
            return;
        };
        self.voice.stage.update(cx, |stage, _| stage.prepare());
        let editor = self.composer.read(cx).editor();
        let draft = editor.read(cx).draft();
        let live = Live::new(draft.text(), draft.selection());
        self.voice.live = Some((self.turn.session.clone(), live));
        let owner = cx.weak_entity();
        let interrupt_window = window.to_async(cx);
        let locale = voice_locale(cx);
        let on_interrupt: Rc<dyn Fn()> = Rc::new(move || {
            let owner = owner.clone();
            let _ = interrupt_window.clone().update(|window, cx| {
                let _ = owner.update(cx, |this, cx| {
                    if this.voice.runtime.device_interrupted(generation, locale) {
                        this.voice_refresh(window, cx);
                    }
                });
            });
        });
        let started = shared.start(&super::voice_settings::stored_microphone().id, on_interrupt);
        cx.spawn_in(window, async move |this, cx| {
            let result = started.await;
            let refused = result.as_ref().is_err_and(|error| error.kind == RecordingErrorKind::Permission);
            let _ = this.update_in(cx, |this, window, cx| {
                let settled = this
                    .voice
                    .runtime
                    .settle_capture_start(generation, result.map_err(VoiceFailure::from), locale);
                // The row of a note has one line, which the way there does not fit in.
                if settled && refused && this.microphone_refused(cx) {
                    this.voice.runtime.cancel();
                }
                this.voice_note_passes(window, cx);
                this.voice_refresh(window, cx);
            });
        })
        .detach();
    }

    fn voice_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(generation) = self
            .voice
            .runtime
            .controller()
            .active()
            .map(|active| active.generation)
        else {
            return;
        };
        // Only what is not settled yet is still to be transcribed.
        let mut ending = None;
        let mic = self.voice.current.borrow().clone();
        if let (Some((_, live)), Some(mic)) = (&mut self.voice.live, mic) {
            live.interrupt();
            let from = live.from();
            let silent = mic.recording(|audio| {
                audio.forget(from);
                live::silent(audio.samples_from(from))
            });
            if silent && live.heard() {
                self.voice_leave(window, cx);
                return;
            }
            ending = live
                .stream()
                .map(|stream| (stream, mic.recording(|audio| audio.samples_from(stream.next).to_vec())));
        }
        let RuntimeConversionOutcome::Submit(request) =
            self.voice.runtime.finish_capture_now(voice_locale(cx))
        else {
            self.voice_note_passes(window, cx);
            return;
        };
        self.voice_refresh(window, cx);
        self.voice_transcribe(generation, request, ending, window, cx);
    }

    fn voice_transcribe(
        &mut self,
        generation: u64,
        request: TranscriptionRequest,
        ending: Option<(live::Stream, Vec<f32>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let last = self.voice.live.as_ref().map(|(_, live)| live.last());
        let selection = self.voice.runtime.controller().active().map(|active| active.selection.clone());
        cx.spawn_in(window, async move |this, cx| {
            if !this.update(cx, |this, _| {
                this.voice.can_submit(generation, VoiceUiPhase::Transcribing)
            }).unwrap_or(false) {
                return;
            }
            let ended = match ending.zip(selection) {
                Some(((stream, samples), selection)) => streamed(stream, &samples, true, &selection).await.ok(),
                None => None,
            };
            let result = match ended {
                Some(words) => {
                    RemoteResult::Ok(Transcript { text: words.settled, audio_seconds: 0.0, inference_seconds: 0.0 })
                }
                // Without a stream, or when it is gone, the rest is heard in one go.
                None => match transport::unary::<Transcript>("speech/transcribe", json!({ "request": request })).await {
                    Ok(transcript) => RemoteResult::Ok(transcript),
                    Err(error) => RemoteResult::Err(error),
                },
            };
            let _ = this.update_in(cx, |this, window, cx| {
                // Read the language before `with_draft` lends the context to
                // the draft editor.
                let locale = voice_locale(cx);
                // A cancelled upload may finish after a new capture starts.
                // Never take the new live draft for a stale response.
                if this.voice.runtime.controller().active().map(|active| active.generation) != Some(generation) {
                    return;
                }
                let mut live = this.voice.live.take();
                if live.as_ref().is_some_and(|(session, _)| *session != this.turn.session) {
                    this.voice.runtime.cancel();
                }
                let heard = live.as_ref().is_some_and(|(_, live)| live.heard());
                let mut draft = ComposerDraft {
                    editor: this.composer.read(cx).editor(),
                    edits: this.voice.edits,
                    last: live.as_mut().map(|(_, live)| live).zip(last),
                    cx,
                };
                let outcome =
                    this.voice.runtime.settle_transcription(generation, &result, &mut draft, locale);
                match outcome {
                    TranscriptionOutcome::Inserted => this.sync_composer(window, cx),
                    // The words before the last pause are all there is.
                    TranscriptionOutcome::Empty if heard => {
                        this.voice.runtime.cancel();
                    }
                    TranscriptionOutcome::Empty => this.voice_note_passes(window, cx),
                    _ => {}
                }
                this.voice_refresh(window, cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod route_tests {
    use super::*;
    use dsh_experimental_client_ui_voice_input::units::u077a::{ConversionOutcome, VoiceInputController};

    fn catalog() -> SpeechCatalog {
        serde_json::from_value(json!({
            "providers": [
                {"id":"local", "name":"Local", "location":"host-local", "languages":["auto", "ja"],
                 "preparation":{"phase":"ready"}},
                {"id":"cloud", "name":"Cloud", "location":"cloud", "languages":["auto"],
                 "preparation":{"phase":"ready"}}
            ],
            "selection":{"mode":"auto", "providerId":"local", "language":"ja"},
            "maxAudioBytes":128, "maxDurationSeconds":10
        })).unwrap()
    }

    #[test]
    fn changing_auto_selection_never_redirects_the_captured_provider_or_language() {
        let mut catalog = catalog();
        assert!(local_route(&catalog, &catalog.selection));
        // Only the pure state machine; no runtime, device factory or transport.
        let mut controller = VoiceInputController::new();
        let captured = controller.start(&catalog, true, false, TokenSpan {
            start: 0, end: 0, draft_rev: 0,
        }).unwrap();
        catalog.selection.provider_id = "cloud".into();
        catalog.selection.language = "auto".into();
        assert!(!local_route(&catalog, &catalog.selection));
        assert!(local_route(&catalog, &captured.selection));
        assert!(controller.recording_started(captured.generation));
        assert_eq!(controller.finish(), Some(captured.generation));
        let ConversionOutcome::Submit(request) = controller.conversion_finished(
            captured.generation, &[], VoiceLocale::En,
        ) else { panic!("expected a pinned transcription request") };
        assert_eq!(request.provider_id, Some("local".into()));
        assert_eq!(request.language.as_deref(), Some("ja"));
    }

    #[test]
    fn live_audio_rejects_withdrawn_replaced_ambiguous_and_unresolved_routes() {
        let mut catalog = catalog();
        let local = catalog.providers.remove(0);
        assert!(!local_route(&catalog, &catalog.selection));
        catalog.providers[0].id = local.id.clone();
        assert!(!local_route(&catalog, &catalog.selection));
        catalog.providers.insert(0, local);
        assert!(!local_route(&catalog, &catalog.selection));
        catalog.providers[0].id = "auto".into();
        catalog.selection.provider_id = "auto".into();
        assert!(!local_route(&catalog, &catalog.selection));
    }
}
