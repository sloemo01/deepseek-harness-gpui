//! Optional voice input: the microphone trigger in the composer's activity
//! slot, the recording toolbar, transcription into the draft, and the setup
//! prompt. The trigger exists only while the Host serves `speech/follow`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use dsh_experimental_client_ui_voice_input::units::u077a::{
    RemoteResult, SpeechCatalog, SpeechReadinessMirror, TokenSpan, Transcript,
    TranscriptionOutcome, TranscriptionRequest, VoiceCaptureDevice, VoiceDraftActions,
    VoiceFailure, VoiceInputEvent, VoiceInputRuntime, VoiceInputView, VoiceLocale, VoiceTriggerAction,
    VoiceUiPhase, RuntimeConversionOutcome,
};
use dsh_ui_prelude::composer::Draft;
use gpui::{App, AppContext, Context, Entity, ParentElement, Styled, Window};
use serde_json::json;

use super::mic::{BrowserMic, MicShared};
use super::Hero;
use crate::transport::{self, Mux};

const SPEECH_FOLLOW: &str = "speech/follow";
const LOCALE: VoiceLocale = VoiceLocale::En;
const TICK: Duration = Duration::from_millis(50);

/// Voice-input state owned by the hero.
pub(super) struct Voice {
    readiness: SpeechReadinessMirror,
    runtime: VoiceInputRuntime,
    view: Entity<VoiceInputView>,
    /// Draws the setup prompt over pages that hide the composer.
    dialog: Entity<VoiceInputView>,
    /// Startup handle of the capture device the runtime last created.
    current: Rc<RefCell<Option<Rc<MicShared>>>>,
    /// Count of composer draft edits; a span from an older count is stale.
    edits: u64,
    /// The Host has served the speech namespace at least once.
    available: bool,
    /// The voice bundle was just enabled: offer setup once readiness arrives.
    prompt_on_catalog: bool,
    ticking: bool,
    expanded: bool,
    _mux: Option<Mux>,
}

impl Voice {
    pub(super) fn expanded(&self) -> bool {
        self.available && self.expanded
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
    editor: Entity<dsh_ui_prelude::composer::ComposerInput>,
    edits: u64,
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
        let presentation = runtime.presentation(readiness.state(), false, true, 0.0, LOCALE);
        let view = cx.new(|cx| {
            VoiceInputView::new(presentation, cx)
                .with_setup_details_bounds(crate::diagnostics::set_voice_setup_details_bounds)
        });
        cx.subscribe_in(&view, window, |this, _, event, window, cx| {
            this.voice_event(*event, window, cx);
        })
        .detach();
        let dialog_presentation = runtime.presentation(readiness.state(), false, true, 0.0, LOCALE);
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
            dialog,
            current,
            edits: 0,
            available: false,
            prompt_on_catalog: false,
            ticking: false,
            expanded: false,
            _mux: mux,
        }
    }

    /// Subscribe to `speech/follow`; the Host refuses it while the voice
    /// bundle is not selected, which leaves the trigger hidden.
    fn open_speech_follow(window: &mut Window, cx: &mut Context<Self>) -> Option<Mux> {
        let item_owner = cx.weak_entity();
        let error_owner = item_owner.clone();
        let item_window = window.to_async(cx);
        let error_app = cx.to_async();
        Mux::open(
            &[(SPEECH_FOLLOW, json!({}))],
            move |_, value| {
                let _ = item_window.clone().update(|window, cx| {
                    let _ = item_owner.update(cx, |this, cx| this.voice_catalog(value, window, cx));
                });
            },
            move |error| {
                let _ = error_owner.update(&mut error_app.clone(), |this, cx| {
                    this.voice.readiness.carrier_failed(error);
                    cx.notify();
                });
            },
        )
        .ok()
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
        if enabled {
            self.voice._mux = Self::open_speech_follow(window, cx);
        } else {
            self.voice._mux = None;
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
        let Ok(catalog) = serde_json::from_value::<SpeechCatalog>(value) else {
            return;
        };
        self.voice.readiness.accept_catalog(catalog);
        self.voice.available = true;
        let readiness = self.voice.readiness.state().clone();
        self.voice.runtime.controller_mut().readiness_changed(&readiness);
        if std::mem::take(&mut self.voice.prompt_on_catalog)
            && self.voice.runtime.controller().trigger_action(&readiness, false)
                == VoiceTriggerAction::OpenSetup
        {
            self.voice.runtime.controller_mut().open_setup();
        }
        self.voice_refresh(window, cx);
        self.sync_composer(window, cx);
    }

    fn voice_locked(&self) -> bool {
        self.turn.busy()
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
            .presentation(&readiness, locked, true, now, LOCALE);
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
        if self.voice.runtime.controller().phase == VoiceUiPhase::Recording {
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
                        this.voice_refresh(window, cx);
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
            VoiceInputEvent::Cancel => {
                self.voice.runtime.cancel();
            }
            VoiceInputEvent::Stop => self.voice_stop(window, cx),
            VoiceInputEvent::InsertPending => {
                self.with_draft(cx, |runtime, draft| runtime.insert_pending(draft));
            }
            VoiceInputEvent::DismissSetup => self.voice.runtime.controller_mut().dismiss_setup(),
            VoiceInputEvent::OpenSetupDetails => {
                self.voice.runtime.controller_mut().dismiss_setup();
                self.open_voice_setup_details(window, cx);
            }
        }
        self.voice_refresh(window, cx);
    }

    /// Escape cancels an active capture; returns whether it did.
    pub(super) fn voice_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let cancelled = self.voice.runtime.escape_pressed();
        if cancelled {
            self.voice_refresh(window, cx);
        }
        cancelled
    }

    /// Window deactivation discards a recording in progress.
    pub(super) fn voice_blurred(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice.runtime.window_blurred() {
            self.voice_refresh(window, cx);
        }
    }

    fn voice_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        let owner = cx.weak_entity();
        let interrupt_window = window.to_async(cx);
        let on_interrupt: Rc<dyn Fn()> = Rc::new(move || {
            let owner = owner.clone();
            let _ = interrupt_window.clone().update(|window, cx| {
                let _ = owner.update(cx, |this, cx| {
                    if this.voice.runtime.device_interrupted(generation, LOCALE) {
                        this.voice_refresh(window, cx);
                    }
                });
            });
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = shared.start(&super::voice_settings::stored_microphone().id, on_interrupt).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.voice
                    .runtime
                    .settle_capture_start(generation, result.map_err(VoiceFailure::from), LOCALE);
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
        let RuntimeConversionOutcome::Submit(request) = self.voice.runtime.finish_capture_now(LOCALE)
        else {
            return;
        };
        self.voice_refresh(window, cx);
        self.voice_transcribe(generation, request, window, cx);
    }

    fn voice_transcribe(
        &mut self,
        generation: u64,
        request: TranscriptionRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::unary::<Transcript>(
                "speech/transcribe",
                json!({ "request": request }),
            )
            .await;
            let result = match result {
                Ok(transcript) => RemoteResult::Ok(transcript),
                Err(error) => RemoteResult::Err(error),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let outcome = this.with_draft(cx, |runtime, draft| {
                    runtime.settle_transcription(generation, &result, draft, LOCALE)
                });
                if matches!(outcome, TranscriptionOutcome::Inserted) {
                    this.sync_composer(window, cx);
                }
                this.voice_refresh(window, cx);
            });
        })
        .detach();
    }
}
