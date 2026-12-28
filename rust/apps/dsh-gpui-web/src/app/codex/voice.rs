//! Voice calls: the composer's button, what a call looks like while it runs,
//! and its settings (client-voice-call.jsx). The call itself runs in a
//! [`VoicePage`], which speaks in the commands and events of `voice_call.js`.
use super::{
    super::{Hero, motion},
    controls::{Choice, Ui},
    settings::{SAVE, rpc},
    t,
};
use crate::platform::VoicePage;
use dsh_client_ui_conversation::units::u119c::{VoiceButton, VoiceButtonState};
use dsh_ui_prelude::{
    ActiveTheme,
    hint::{Side, hint},
    icons::icon,
    morph::morph,
};
use futures::StreamExt as _;
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, IntoElement, SharedString, WeakEntity, Window, div, prelude::*, px,
    relative,
};
use serde_json::{Value, json};
use std::time::Duration;

const START: &str = "codexSubscription/voice.start";
const STOP: &str = "codexSubscription/voice.stop";
const STATUS: &str = "codexSubscription/voice.status";
const PLAYBACK: &str = "codexSubscription/voice.playback";
const CATALOG: &str = "codexSubscription/voice.catalog";
const PREVIEW: &str = "codexSubscription/voice.preview";
/// How often the host is asked for the spoken lines and the agent's work.
const ROUND: Duration = Duration::from_millis(900);
/// How long a problem shows.
const PROBLEM: Duration = Duration::from_secs(8);
/// The page must report within this time of being opened.
const OPENING: Duration = Duration::from_secs(10);
/// The falling tones of a call's end still need the page.
const CLOSING: Duration = Duration::from_millis(800);
const ORB: f32 = 120.;

/// VOICE_VOICES of settings-contract.js. The first nine have a sample.
const VOICES: [&str; 25] = [
    "cove", "juniper", "maple", "spruce", "ember", "vale", "breeze", "arbor", "sol", "aube", "bubbie", "haetsal",
    "hanul", "himari", "leher", "miko", "neer", "porto", "rindo", "rio", "rivage", "selva", "sonna", "tinta", "viola",
];
const SAMPLED: usize = 9;
const LANGUAGES: [(&str, &str); 10] = [
    ("auto", "voiceAuto"),
    ("zh", "voiceLang_zh"),
    ("en", "voiceLang_en"),
    ("ja", "voiceLang_ja"),
    ("ko", "voiceLang_ko"),
    ("es", "voiceLang_es"),
    ("fr", "voiceLang_fr"),
    ("de", "voiceLang_de"),
    ("pt", "voiceLang_pt"),
    ("ru", "voiceLang_ru"),
];

/// The text for why a call did not start (voice-problems.js).
fn call_problem(code: &str) -> &'static str {
    match code {
        "NotAllowedError" => "voiceMicBlocked",
        "NotFoundError" => "voiceMicMissing",
        "voice-insecure" => "voiceInsecure",
        "voice-no-microphone" => "voiceMicUnavailable",
        "voice-no-webrtc" | "voice-native-unavailable" => "voiceWebRTCUnavailable",
        _ => "voiceFailed",
    }
}

/// The text for why a sample did not play (voice-problems.js).
fn sample_problem(code: &str) -> &'static str {
    match code {
        "not-found" => "voiceNoSample",
        "voice-auth" => "voicePreviewSignIn",
        "voice-catalog" => "voiceCatalogFailed",
        "voice-download" => "voiceDownloadFailed",
        "playback" => "voicePlaybackFailed",
        _ => "voicePreviewFailed",
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Connecting,
    Live,
}

/// The page, with what it is to do once it listens.
struct Page {
    page: VoicePage,
    listening: bool,
    waiting: Vec<String>,
    run: u64,
}

impl Page {
    fn send(&mut self, command: &Value) {
        let command = command.to_string();
        if self.listening {
            self.page.send(&command);
        } else {
            self.waiting.push(command);
        }
    }
}

#[derive(Clone, Default, PartialEq)]
enum Sample {
    #[default]
    Idle,
    Loading,
    /// What the voice is said to sound like.
    Playing(String),
    Failed(&'static str),
}

#[derive(Default)]
pub(crate) struct Voice {
    /// Whether the composer has the button, as the host last said.
    pub(super) on: bool,
    page: Option<Page>,
    pages: u64,
    phase: Phase,
    /// Counts the calls; an event of an earlier one is stale.
    call: u64,
    /// The conversation of the call; empty while that is being created.
    session: String,
    mic_off: bool,
    sound_off: bool,
    mode: String,
    status: Value,
    /// The host has the call. From then on it ends when the host says so.
    joined: bool,
    problem: &'static str,
    sample: Sample,
    samples: u64,
    /// The voices with a sample, and the language they are for.
    offered: Option<(String, Vec<String>)>,
    catalog: String,
}

impl Voice {
    fn send(&mut self, command: &Value) {
        if let Some(page) = &mut self.page {
            page.send(command);
        }
    }

    fn working(&self) -> bool {
        self.status["working"] == true
    }

    /// What the call is doing, in words.
    fn doing(&self) -> &'static str {
        match self.phase {
            Phase::Live if self.working() => "voiceWorking",
            Phase::Live if self.mode == "speaking" => "voiceSpeaking",
            Phase::Live => "voiceListening",
            _ => "voiceConnecting",
        }
    }

    /// Take in what the host says about the call; whether the host ended it.
    fn heard(&mut self, status: Value) -> bool {
        let active = status["active"] == true;
        self.status = status;
        let ended = self.joined && !active;
        self.joined |= active;
        ended
    }
}

impl Hero {
    /// Show or hide the call button.
    pub(in crate::app) fn offer_voice(&mut self, on: bool) {
        if on {
            VoicePage::preload();
        }
        self.subscription.voice.on = on;
    }

    /// The composer's button, for the state of the call.
    pub(in crate::app) fn voice_button(&self, cx: &Context<Self>) -> Option<VoiceButton> {
        let voice = &self.subscription.voice;
        if self.embedded() || !voice.on && voice.phase == Phase::Idle {
            return None;
        }
        Some(VoiceButton {
            state: match voice.phase {
                Phase::Idle => VoiceButtonState::Idle,
                Phase::Connecting => VoiceButtonState::Connecting,
                Phase::Live => VoiceButtonState::Live,
            },
            label: t(cx, if voice.phase == Phase::Live { "voiceEnd" } else { "voiceStart" }).into(),
            note: (!voice.problem.is_empty()).then(|| t(cx, voice.problem).into()),
        })
    }

    pub(in crate::app) fn voice_clicked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let phase = self.subscription.voice.phase;
        match phase {
            Phase::Live => self.subscription.voice.send(&json!({ "op": "stop" })),
            Phase::Connecting => {}
            Phase::Idle if self.needs_secure_page(window, cx) => {}
            Phase::Idle => {
                // A dictation holds the microphone.
                self.voice_leave(window, cx);
                VoicePage::prime(true);
                self.yield_trigger(window, cx);
                let voice = &mut self.subscription.voice;
                *voice = Voice {
                    on: voice.on,
                    page: voice.page.take(),
                    pages: voice.pages,
                    call: voice.call + 1,
                    samples: voice.samples + 1,
                    offered: voice.offered.take(),
                    catalog: std::mem::take(&mut voice.catalog),
                    phase: Phase::Connecting,
                    ..Voice::default()
                };
                voice.send(&json!({ "op": "hush" }));
                // A call belongs to a conversation, which a new chat does not have yet.
                self.ensure_composer_session(window, cx);
                self.voice_ready(window, cx);
                if !self.turn.has_or_awaits_session() {
                    self.voice_homeless(window, cx);
                }
                self.sync_composer(window, cx);
                cx.notify();
            }
        }
    }

    /// Go on with a call that waited for its conversation.
    pub(in crate::app) fn voice_ready(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let voice = &self.subscription.voice;
        if voice.phase != Phase::Connecting || !voice.session.is_empty() {
            return;
        }
        let Some(session) = self.turn.session.clone() else { return };
        self.subscription.voice.session = session;
        if !self.open_voice_page(window, cx) {
            return self.voice_failed("voice-no-webrtc", window, cx);
        }
        let fill = cx.theme().palette.alias_button_info_hover;
        let part = |value: f32| (value * 255.).round();
        let accent = format!("rgb({}, {}, {})", part(fill.r), part(fill.g), part(fill.b));
        let voice = &mut self.subscription.voice;
        let start = json!({ "op": "start", "call": voice.call, "accent": accent, "reduce": motion::reduced() });
        voice.send(&start);
    }

    /// The conversation of a waiting call could not be created.
    pub(in crate::app) fn voice_homeless(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let voice = &self.subscription.voice;
        if voice.phase == Phase::Connecting && voice.session.is_empty() {
            self.voice_failed("", window, cx);
        }
    }

    /// Whether a voice call is under way or being set up.
    pub(in crate::app) fn in_voice_call(&self) -> bool {
        self.subscription.voice.phase != Phase::Idle
    }

    /// Another conversation opens, which ends the call of this one.
    pub(in crate::app) fn voice_hang_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.forget_microphone_notice(cx);
        let voice = &mut self.subscription.voice;
        voice.problem = "";
        if voice.phase != Phase::Idle {
            voice.send(&json!({ "op": "stop" }));
            self.voice_over(window, cx);
        }
    }

    /// Open the page unless it is open. False where there can be none.
    fn open_voice_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let voice = &mut self.subscription.voice;
        if voice.page.is_some() {
            return true;
        }
        let Some((page, mut events)) = VoicePage::open(cx) else { return false };
        voice.pages += 1;
        let run = voice.pages;
        voice.page = Some(Page { page, listening: false, waiting: vec![], run });
        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = events.next().await {
                let Ok(event) = serde_json::from_str::<Value>(&event) else { continue };
                let current = this.update_in(cx, |hero, window, cx| {
                    let current = hero.subscription.voice.page.as_ref().is_some_and(|page| page.run == run);
                    if current {
                        hero.voice_told(&event, window, cx);
                    }
                    current
                });
                if !current.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(OPENING).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                let voice = &mut hero.subscription.voice;
                if voice.page.as_ref().is_some_and(|page| page.run == run && !page.listening) {
                    voice.page = None;
                    if voice.phase != Phase::Idle {
                        hero.voice_failed("", window, cx);
                    } else if voice.sample == Sample::Loading {
                        voice.sample = Sample::Failed(sample_problem("playback"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        true
    }

    fn voice_told(&mut self, event: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let voice = &mut self.subscription.voice;
        let kind = event["type"].as_str().unwrap_or_default();
        match kind {
            "ready" => {
                if let Some(page) = &mut voice.page
                    && !std::mem::replace(&mut page.listening, true)
                {
                    for command in std::mem::take(&mut page.waiting) {
                        page.page.send(&command);
                    }
                }
            }
            "sample" => {
                if event["id"] != voice.samples {
                    return;
                }
                match event["state"].as_str() {
                    Some("ended") => voice.sample = Sample::Idle,
                    Some("failed") => voice.sample = Sample::Failed(sample_problem("playback")),
                    _ => return,
                }
                self.close_voice_page(window, cx);
                cx.notify();
            }
            _ if event["call"] != voice.call || voice.phase == Phase::Idle => {}
            "offer" => self.voice_offered(event["sdp"].clone(), window, cx),
            "live" => {
                voice.phase = Phase::Live;
                self.voice_follow(window, cx);
                self.sync_composer(window, cx);
                cx.notify();
            }
            "mode" => {
                voice.mode = event["mode"].as_str().unwrap_or_default().to_owned();
                cx.notify();
            }
            "playback" => {
                let payload = json!({ "sessionId": voice.session, "state": event["state"] });
                cx.spawn(async move |_, _| drop(rpc(PLAYBACK, payload).await)).detach();
            }
            "failed" => self.voice_failed(event["code"].as_str().unwrap_or_default(), window, cx),
            "ended" => self.voice_over(window, cx),
            _ => {}
        }
    }

    /// Have the host make the call that the page offers.
    fn voice_offered(&mut self, sdp: Value, window: &mut Window, cx: &mut Context<Self>) {
        let voice = &self.subscription.voice;
        let (call, session) = (voice.call, voice.session.clone());
        cx.spawn_in(window, async move |this, cx| {
            let made = rpc(START, json!({ "sessionId": session, "sdp": sdp })).await;
            let wanted = this.update(cx, |hero, _| {
                let voice = &mut hero.subscription.voice;
                let wanted = voice.call == call && voice.phase != Phase::Idle;
                if wanted {
                    voice.send(&match &made {
                        Ok(made) => json!({ "op": "answer", "call": call, "sdp": made["answer"] }),
                        Err(_) => json!({ "op": "refused", "call": call }),
                    });
                }
                wanted
            });
            // The call was given up while the host was making it.
            if made.is_ok() && !wanted.unwrap_or(false) {
                let _ = rpc(STOP, json!({ "sessionId": session })).await;
            }
        })
        .detach();
    }

    /// Read the spoken lines and the agent's work for as long as the call lasts.
    fn voice_follow(&self, window: &mut Window, cx: &mut Context<Self>) {
        let voice = &self.subscription.voice;
        let (call, session) = (voice.call, voice.session.clone());
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let status = rpc(STATUS, json!({ "sessionId": session })).await;
                let going = this.update(cx, |hero, cx| {
                    let voice = &mut hero.subscription.voice;
                    if voice.call != call || voice.phase != Phase::Live {
                        return false;
                    }
                    if let Ok(status) = status {
                        let told = json!({ "op": "status", "working": status["working"] == true, "closing": status["closing"] == true });
                        voice.send(&told);
                        // The host hung up, so this side closes too.
                        if voice.heard(status) {
                            voice.send(&json!({ "op": "stop" }));
                            return false;
                        }
                        cx.notify();
                    }
                    true
                });
                if !going.unwrap_or(false) {
                    return;
                }
                cx.background_executor().timer(ROUND).await;
            }
        })
        .detach();
    }

    fn voice_failed(&mut self, code: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.voice_over(window, cx);
        if code == "NotAllowedError" && self.microphone_refused(cx) {
            return;
        }
        let voice = &mut self.subscription.voice;
        voice.problem = call_problem(code);
        let call = voice.call;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PROBLEM).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                if hero.subscription.voice.call == call {
                    hero.forget_voice_problem(window, cx);
                }
            });
        })
        .detach();
        self.sync_composer(window, cx);
    }

    /// Take the note over the button away.
    pub(in crate::app) fn forget_voice_problem(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.subscription.voice.problem).is_empty() {
            self.sync_composer(window, cx);
            cx.notify();
        }
    }

    /// Any press takes the note away. No pointer leaves the button on a touch screen.
    pub(in crate::app) fn voice_problem_watch(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let owner = (!self.subscription.voice.problem.is_empty()).then(|| cx.weak_entity())?;
        let watch = gpui::canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |_: &gpui::MouseDownEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        let _ = owner.update(cx, |hero, cx| hero.forget_voice_problem(window, cx));
                    }
                });
            },
        );
        Some(watch.absolute().size_0().into_any_element())
    }

    /// The window's side of the call is over; the host's ends with it.
    fn voice_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        VoicePage::prime(false);
        let voice = &mut self.subscription.voice;
        voice.phase = Phase::Idle;
        let session = std::mem::take(&mut voice.session);
        if !session.is_empty() {
            cx.spawn(async move |_, _| drop(rpc(STOP, json!({ "sessionId": session })).await)).detach();
        }
        self.close_voice_page(window, cx);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Close the page once its last sound is over, unless it is used again.
    fn close_voice_page(&self, window: &mut Window, cx: &mut Context<Self>) {
        let voice = &self.subscription.voice;
        let (call, samples) = (voice.call, voice.samples);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(CLOSING).await;
            let _ = this.update(cx, |hero, cx| {
                let voice = &mut hero.subscription.voice;
                let idle = voice.phase == Phase::Idle && !matches!(voice.sample, Sample::Loading | Sample::Playing(_));
                if idle && (voice.call, voice.samples) == (call, samples) && voice.page.take().is_some() {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Switch the model's sound or the microphone of the call.
    fn voice_switch(&mut self, sound: bool, window: &mut Window, cx: &mut Context<Self>) {
        let voice = &mut self.subscription.voice;
        let off = if sound { &mut voice.sound_off } else { &mut voice.mic_off };
        *off = !*off;
        let on = !*off;
        voice.send(&json!({ "op": if sound { "sound" } else { "mic" }, "on": on }));
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Read which voices have a sample in the language of the answers.
    pub(super) fn load_voices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = &mut self.subscription;
        let on = s.prefs["voiceCall"] == "on";
        let shown = s.tab() == "more";
        let language = s.prefs["voiceLanguage"].as_str().unwrap_or("auto").to_owned();
        let voice = &mut s.voice;
        if !on {
            voice.offered = None;
            voice.catalog.clear();
            if voice.sample != Sample::Idle {
                voice.samples += 1;
                voice.sample = Sample::Idle;
                voice.send(&json!({ "op": "hush" }));
                self.close_voice_page(window, cx);
            }
            return;
        }
        if !shown || voice.catalog == language {
            return;
        }
        voice.catalog.clone_from(&language);
        voice.offered = None;
        cx.spawn(async move |this, cx| {
            let voices = rpc(CATALOG, json!({ "language": language })).await;
            let _ = this.update(cx, |hero, cx| {
                let voice = &mut hero.subscription.voice;
                if voice.catalog != language {
                    return;
                }
                match voices {
                    Ok(value) => {
                        let names = value["voices"].as_array().into_iter().flatten().filter_map(Value::as_str);
                        voice.offered = Some((language, names.map(str::to_owned).collect()));
                    }
                    // Every voice stays on offer; the next visit asks again.
                    Err(_) => voice.catalog.clear(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Play a short clip of the chosen voice.
    pub(super) fn play_voice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        VoicePage::unlock();
        let s = &mut self.subscription;
        let wanted = json!({ "voice": s.prefs["voiceVoice"], "language": s.prefs["voiceLanguage"] });
        let voice = &mut s.voice;
        voice.samples += 1;
        let run = voice.samples;
        voice.sample = Sample::Loading;
        voice.send(&json!({ "op": "hush" }));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let clip = super::settings::call(PREVIEW, wanted).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                if hero.subscription.voice.samples != run {
                    return;
                }
                let next = match clip {
                    Err(code) => Sample::Failed(sample_problem(&code)),
                    Ok(_) if !hero.open_voice_page(window, cx) => Sample::Failed(sample_problem("playback")),
                    Ok(clip) => {
                        let play = json!({ "op": "sample", "id": run, "audio": clip["audio"] });
                        hero.subscription.voice.send(&play);
                        let text = [&clip["description"], &clip["accent"]].into_iter().filter_map(Value::as_str);
                        Sample::Playing(text.filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" · "))
                    }
                };
                hero.subscription.voice.sample = next;
                cx.notify();
            });
        })
        .detach();
    }

    /// The settings were closed, or show another page.
    pub(in crate::app) fn hush_voice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let voice = &mut self.subscription.voice;
        if voice.sample != Sample::Idle {
            voice.samples += 1;
            voice.sample = Sample::Idle;
            voice.send(&json!({ "op": "hush" }));
            self.close_voice_page(window, cx);
        }
    }

    /// Keeps the page going; drawn after everything the page may show in.
    pub(in crate::app) fn voice_keeper(&self) -> Option<AnyElement> {
        self.subscription.voice.page.as_ref().map(|page| page.page.keep().into_any_element())
    }

    /// The switches of a live call.
    pub(in crate::app) fn voice_tools(&self, cx: &Context<Self>) -> Option<Tools> {
        let voice = &self.subscription.voice;
        let live = voice.phase == Phase::Live;
        live.then(|| Tools { owner: cx.weak_entity(), sound_off: voice.sound_off, mic_off: voice.mic_off })
    }

    /// What a call looks like while it runs: the last spoken lines, what DSH is
    /// doing, and the orb. It stands over a composer at the bottom of the page,
    /// and under one on the start page.
    pub(in crate::app) fn voice_stage(&self, above: bool, cx: &Context<Self>) -> Option<AnyElement> {
        let voice = &self.subscription.voice;
        if self.embedded() || voice.phase == Phase::Idle {
            return None;
        }
        let p = cx.theme().palette;
        let said = voice.status["lines"].as_array().map_or(&[][..], Vec::as_slice);
        let last = &said[said.len().saturating_sub(2)..];
        let first = said.len() - last.len();
        let lines = last.iter().enumerate().map(|(index, line)| {
            let text = line["text"].as_str().unwrap_or_default().to_owned();
            let faint = if index + 1 < last.len() { 0.45 } else { 1. };
            let row = div()
                .max_w_full()
                .text_center()
                .text_size(px(13.))
                .line_height(px(19.))
                .text_color(if line["role"] == "user" { p.alias_label_secondary } else { p.alias_label_primary })
                .line_clamp(2)
                .child(text);
            entering(SharedString::from(format!("codex-voice-line-{}", first + index)), row, faint)
        });
        let words = div().flex().flex_col().items_center().gap(px(2.)).w_full().children(lines);
        let doing = div()
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(p.alias_label_tertiary)
            .child(morph("codex-voice-doing", t(cx, voice.doing())));
        let orb = div()
            .relative()
            .flex_none()
            .size(px(ORB))
            .my(px(-14.))
            .child(dot(voice.phase == Phase::Connecting, p.alias_label_primary.into()))
            .children(voice.page.as_ref().map(|page| page.page.orb()));
        let stage = div()
            .flex()
            .map(|stage| if above { stage.flex_col() } else { stage.flex_col_reverse() })
            .items_center()
            .gap(px(6.))
            .w(relative(0.92))
            .max_w(px(560.))
            .children((!last.is_empty()).then_some(words))
            .child(doing)
            .child(orb);
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .map(|seat| {
                    if above { seat.bottom(relative(1.)).pb(px(16.)) } else { seat.top(relative(1.)).pt(px(22.)) }
                })
                .flex()
                .justify_center()
                .child(motion::mask("codex-voice-stage", stage))
                .into_any_element(),
        )
    }
}

/// The sound and microphone switches, in the place of the dictation button.
pub(in crate::app) struct Tools {
    owner: WeakEntity<Hero>,
    sound_off: bool,
    mic_off: bool,
}

impl Tools {
    pub(in crate::app) fn render(&self, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        let tool = |sound: bool, off: bool| {
            let (id, glyph, key) = match (sound, off) {
                (true, false) => ("codex-voice-sound", "voice-speaker", "voiceMuteSpeaker"),
                (true, true) => ("codex-voice-sound", "voice-speaker-off", "voiceUnmuteSpeaker"),
                (false, false) => ("codex-voice-mic", "voice-mic", "voiceMute"),
                (false, true) => ("codex-voice-mic", "voice-mic-off", "voiceUnmute"),
            };
            let owner = self.owner.clone();
            div()
                .id(id)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(28.))
                .rounded_full()
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_bg_module_platform))
                .on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |hero, cx| hero.voice_switch(sound, window, cx));
                })
                .child(icon(glyph).size(18.).color(if off { p.alias_label_tertiary } else { p.alias_label_secondary }))
                .child(hint(id, t(cx, key), Side::Top).delay(500))
        };
        let row = div().flex().flex_none().items_center().gap(px(2.));
        row.child(tool(true, self.sound_off)).child(tool(false, self.mic_off)).into_any_element()
    }
}

/// `row` rising into place over 280 ms, up to an opacity of `shown`.
fn entering(id: SharedString, row: gpui::Div, shown: f32) -> AnyElement {
    if motion::reduced() {
        return row.opacity(shown).into_any_element();
    }
    let ease = |t: f32| 1. - (1. - t).powi(3);
    row.relative()
        .with_animation(id, Animation::new(Duration::from_millis(280)).with_easing(ease), move |row, t| {
            row.top(px(8. * (1. - t))).opacity(t * shown)
        })
        .into_any_element()
}

/// The pulsing dot of a call that connects. It swells and fades into the orb.
fn dot(connecting: bool, color: gpui::Hsla) -> AnyElement {
    let drawn = |side: f32| {
        div()
            .absolute()
            .left(px((ORB - side) / 2.))
            .top(px((ORB - side) / 2.))
            .size(px(side))
            .rounded_full()
            .bg(color)
    };
    let still = motion::reduced();
    match connecting {
        true if still => drawn(50.).into_any_element(),
        true => drawn(50.)
            .with_animation("codex-voice-dot", Animation::new(Duration::from_millis(1100)).repeat(), |dot, t| {
                dot.opacity(1. - 0.45 * (1. - (t * std::f32::consts::TAU).cos()) / 2.)
            })
            .into_any_element(),
        false if still => div().into_any_element(),
        false => div()
            .absolute()
            .rounded_full()
            .bg(color)
            .with_animation("codex-voice-dot-gone", Animation::new(Duration::from_millis(500)), |dot, t| {
                let side = 50. * (1. + 0.8 * (1. - (1. - t).powi(3)));
                dot.left(px((ORB - side) / 2.))
                    .top(px((ORB - side) / 2.))
                    .size(px(side))
                    .opacity((1. - t / 0.7).max(0.))
            })
            .into_any_element(),
    }
}

/// The voices with a sample, and the others.
fn sorted(offered: Option<&[String]>) -> (Vec<&'static str>, Vec<&'static str>) {
    let listed = |index: usize, name: &str| match offered {
        Some(offered) => offered.iter().any(|voice| voice == name),
        None => index < SAMPLED,
    };
    let (first, rest): (Vec<_>, Vec<_>) =
        VOICES.iter().enumerate().partition(|(index, name)| listed(*index, name));
    let names = |list: Vec<(usize, &&'static str)>| list.into_iter().map(|(_, name)| *name).collect();
    (names(first), names(rest))
}

/// On or off, the voice with a sample to listen to, and the answer language.
pub(super) fn card(ui: &Ui) -> AnyElement {
    let voice = &ui.s.voice;
    let on = ui.on("voiceCall");
    let switch = ui.toggle("voice-call", on, true, |next| json!({ "voiceCall": if next { "on" } else { "off" } }));
    let help = format!("{} {}", ui.t("voiceHint"), ui.t("voicePreviewHint"));
    let note = ui.t(if on { "state_voice_on" } else { "state_voice_off" });
    let copy = ui.copy("voice-call", ui.t("voiceTitle"), true, Some(&help), Some(note.into()));
    let mut rows = vec![ui.row(copy, switch)];
    if on {
        let saved = |field: &str, usual: &str| ui.s.prefs[field].as_str().unwrap_or(usual).to_owned();
        let (chosen, language) = (saved("voiceVoice", "cove"), saved("voiceLanguage", "auto"));
        let choice = |name: &'static str| Choice {
            label: name.into(),
            selected: name == chosen,
            method: SAVE,
            payload: json!({ "patch": { "voiceVoice": name } }),
            ..Default::default()
        };
        let offered = voice.offered.as_ref().filter(|(of, _)| *of == language).map(|(_, names)| names.as_slice());
        let (listed, others) = sorted(offered);
        let mut voices: Vec<Choice> = listed.into_iter().map(choice).collect();
        if !others.is_empty() {
            if let Some(last) = voices.last_mut() {
                last.divided = true;
            }
            voices.push(Choice { label: ui.t("voiceMore").into(), disabled: true, ..Default::default() });
            voices.extend(others.into_iter().map(choice));
        }
        let loading = voice.sample == Sample::Loading;
        let listen = ui.plain(
            "voice-listen",
            ui.t(if loading { "voiceLoading" } else { "voicePlay" }),
            !loading,
            |hero, window, cx| hero.play_voice(window, cx),
            ui.owner.clone(),
        );
        let remark = match &voice.sample {
            Sample::Playing(text) if !text.is_empty() => Some(text.clone()),
            Sample::Failed(key) => Some(ui.t(key).to_owned()),
            _ => None,
        };
        let menu = div().flex().flex_none().items_center().gap(px(8.)).child(listen).child(
            ui.dropdown("voice-voice", &chosen, voices),
        );
        rows.push(ui.row(ui.copy("voice-voice", ui.t("voiceVoice"), false, None, remark), menu));
        let spoken = LANGUAGES.iter().find(|(code, _)| *code == language).map_or("", |(_, key)| ui.t(key));
        let languages = LANGUAGES
            .iter()
            .map(|&(code, key)| Choice {
                label: ui.t(key).into(),
                selected: code == language,
                method: SAVE,
                payload: json!({ "patch": { "voiceLanguage": code } }),
                ..Default::default()
            })
            .collect();
        let menu = ui.dropdown("voice-language", spoken, languages);
        rows.push(ui.row(ui.copy("voice-language", ui.t("voiceLanguage"), false, None, None), menu));
    }
    ui.card(None, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// voice-problems.test.mjs
    #[test]
    fn a_problem_has_a_text_of_its_own() {
        assert_eq!(call_problem("NotAllowedError"), "voiceMicBlocked");
        assert_eq!(call_problem("NotFoundError"), "voiceMicMissing");
        assert_eq!(call_problem("voice-insecure"), "voiceInsecure");
        assert_eq!(call_problem("voice-no-microphone"), "voiceMicUnavailable");
        assert_eq!(call_problem("voice-no-webrtc"), "voiceWebRTCUnavailable");
        assert_eq!(call_problem("private server text"), "voiceFailed");
        assert_eq!(sample_problem("not-found"), "voiceNoSample");
        assert_eq!(sample_problem("voice-auth"), "voicePreviewSignIn");
        assert_eq!(sample_problem("voice-catalog"), "voiceCatalogFailed");
        assert_eq!(sample_problem("voice-download"), "voiceDownloadFailed");
        assert_eq!(sample_problem("playback"), "voicePlaybackFailed");
        assert_eq!(sample_problem("private server text"), "voicePreviewFailed");
    }

    #[test]
    fn a_call_ends_here_only_once_the_host_had_it() {
        let mut voice = Voice { phase: Phase::Live, ..Voice::default() };
        assert!(!voice.heard(json!({ "active": false })));
        assert!(!voice.heard(json!({ "active": true, "working": true })));
        assert_eq!(voice.doing(), "voiceWorking");
        voice.mode = "speaking".into();
        assert!(!voice.heard(json!({ "active": true, "working": false })));
        assert_eq!(voice.doing(), "voiceSpeaking");
        assert!(voice.heard(json!({ "active": false })));
        voice.phase = Phase::Connecting;
        assert_eq!(voice.doing(), "voiceConnecting");
    }

    #[test]
    fn voices_with_a_sample_come_first() {
        let (first, rest) = sorted(None);
        assert_eq!((first.len(), rest.len()), (SAMPLED, VOICES.len() - SAMPLED));
        let offered = ["viola".to_owned(), "cove".to_owned(), "unknown".to_owned()];
        let (first, rest) = sorted(Some(&offered));
        assert_eq!(first, ["cove", "viola"]);
        assert_eq!(rest.len(), VOICES.len() - 2);
    }

    /// Why a call did not start is said once: no pointer leaves the button on a
    /// touch screen, so the note must go by itself.
    #[gpui::test]
    fn a_problem_goes_by_itself_with_a_press_and_with_the_page(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, point, size};
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        cx.simulate_resize(size(px(900.), px(700.)));
        cx.run_until_parked();
        let shown = |cx: &mut gpui::VisualTestContext| {
            chat.update(cx, |chat, cx| chat.voice_button(cx).is_some_and(|button| button.note.is_some()))
        };
        let fail = |cx: &mut gpui::VisualTestContext, code: &str| {
            chat.update_in(cx, |chat, window, cx| {
                chat.offer_voice(true);
                chat.voice_failed(code, window, cx);
            });
            cx.run_until_parked();
        };
        for code in ["voice-insecure", "voice-no-webrtc", "NotAllowedError"] {
            fail(cx, code);
            assert!(shown(cx), "{code}");
            cx.executor().advance_clock(PROBLEM);
            cx.run_until_parked();
            assert!(!shown(cx), "{code} stays");
        }
        fail(cx, "voice-insecure");
        cx.simulate_click(point(px(450.), px(20.)), Modifiers::default());
        assert!(!shown(cx), "a press elsewhere");
        fail(cx, "voice-insecure");
        chat.update_in(cx, |chat, window, cx| {
            chat.open_panel(crate::app::pages::Panel::Trash, window, cx);
        });
        assert!(!shown(cx), "another page");
    }
}
