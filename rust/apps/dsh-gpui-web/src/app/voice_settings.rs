//! Voice-input configuration card shown in the voice bundle's details on the
//! Plugins page: speech setup (download source, prepare, cancel, progress),
//! recognition language, and the input device with a live level meter.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use dsh_experimental_client_ui_voice_input::units::u077a::{
    EnumeratedMicrophone, MICROPHONE_PREFERENCE_KEY, MicrophoneChoice, MicrophoneDevice,
    PreparationCommand, SpeechCatalog, SpeechReadinessMirror, VoiceLocale, can_cancel_preparation,
    input_level_active_bars, microphone_display_name, preparation_card_presentation,
    reconcile_microphones, translate, visible_microphone_choices, voice_preferences_presentation,
};
use dsh_experimental_client_ui_voice_input::units::u077a::preparation::VoicePreparationController;
use dsh_ui_prelude::ActiveTheme;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use js_sys::Array;
use serde_json::json;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use super::mic::{BrowserMic, MicShared};
use crate::transport::{self, Mux};

pub(super) const BUNDLE: &str = "@deepseek-ai/dsh-experimental-voice-input-bundle";
const LOCALE: VoiceLocale = VoiceLocale::En;
const METER_BARS: usize = 12;
const TICK: Duration = Duration::from_millis(80);

/// The stored microphone preference, or the system input.
pub(super) fn stored_microphone() -> MicrophoneDevice {
    let value = web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(MICROPHONE_PREFERENCE_KEY).ok().flatten())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    match value {
        Some(value)
            if dsh_experimental_client_ui_voice_input::units::u077a::valid_persisted_microphone(
                &value,
            ) =>
        {
            MicrophoneDevice {
                id: value["id"].as_str().unwrap_or_default().to_owned(),
                label: value["label"].as_str().unwrap_or_default().to_owned(),
            }
        }
        _ => MicrophoneDevice::default(),
    }
}

fn store_microphone(device: &MicrophoneDevice) {
    if let Some(storage) =
        web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let text = json!({"id": device.id, "label": device.label}).to_string();
        let stored = storage.set_item(MICROPHONE_PREFERENCE_KEY, &text);
        if stored.is_err() {
            log::warn!("microphone preference was not stored");
        }
    }
}

pub(super) struct VoiceSettingsCard {
    readiness: SpeechReadinessMirror,
    prep: VoicePreparationController,
    selected: MicrophoneDevice,
    choices: Vec<MicrophoneChoice>,
    preview: Option<Rc<MicShared>>,
    preview_error: Option<String>,
    level: Rc<RefCell<f32>>,
    last_paint: f64,
    ticking: bool,
    saving: bool,
    _mux: Option<Mux>,
}

impl VoiceSettingsCard {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let owner = cx.weak_entity();
        let error_owner = owner.clone();
        let item_window = window.to_async(cx);
        let error_app = cx.to_async();
        let mux = Mux::open(
            &[("speech/follow", json!({}))],
            move |_, value| {
                let _ = item_window.clone().update(|_, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        if let Ok(catalog) = serde_json::from_value::<SpeechCatalog>(value) {
                            this.readiness.accept_catalog(catalog);
                            cx.notify();
                        }
                    });
                });
            },
            move |error| {
                let _ = error_owner.update(&mut error_app.clone(), |this, cx| {
                    this.readiness.carrier_failed(error);
                    cx.notify();
                });
            },
        )
        .ok();
        let selected = stored_microphone();
        let mut card = Self {
            readiness: SpeechReadinessMirror::new(),
            prep: VoicePreparationController::new(),
            choices: vec![MicrophoneChoice {
                id: selected.id.clone(),
                label: selected.label.clone(),
                unavailable: false,
            }],
            selected,
            preview: None,
            preview_error: None,
            level: Rc::default(),
            last_paint: 0.0,
            ticking: false,
            saving: false,
            _mux: mux,
        };
        card.refresh_devices(window, cx);
        card
    }

    fn refresh_devices(&mut self, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let inputs = enumerate_inputs().await;
            let _ = this.update(cx, |this, cx| {
                let previous = this.choices.clone();
                let result = reconcile_microphones(&inputs, &this.selected, None, &previous);
                this.choices = result.choices;
                cx.notify();
            });
        })
        .detach();
    }

    fn start_preview(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.stop_preview();
        let (device, shared) = BrowserMic::new(&self.selected.id);
        drop(device);
        self.preview = Some(shared.clone());
        let id = self.selected.id.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = shared.start(&id, Rc::new(|| {})).await;
            let _ = this.update(cx, |this, cx| {
                this.preview_error = result.err().map(|error| format!("{:?}", error.kind));
                cx.notify();
            });
        })
        .detach();
    }

    fn stop_preview(&mut self) {
        if let Some(shared) = self.preview.take() {
            shared.release_preview();
        }
        *self.level.borrow_mut() = 0.0;
    }

    fn select(&mut self, id: String, label: String, window: &Window, cx: &mut Context<Self>) {
        self.selected = MicrophoneDevice { id, label };
        store_microphone(&self.selected);
        self.start_preview(window, cx);
        self.refresh_devices(window, cx);
        cx.notify();
    }

    fn command(&mut self, command: PreparationCommand, provider: String, window: &Window, cx: &mut Context<Self>) {
        let (method, args) = match command {
            PreparationCommand::Prepare { download_source } => (
                "speech/prepare",
                json!({"providerId": provider, "options": {"downloadSource": download_source}}),
            ),
            PreparationCommand::Cancel => (
                "speech/cancelPreparation",
                json!({"providerId": provider}),
            ),
        };
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::call(method, args).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => this.prep.command_succeeded(&provider),
                    Err(error) => this.prep.command_failed(&provider, error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn configure(&mut self, patch: serde_json::Value, window: &Window, cx: &mut Context<Self>) {
        self.saving = true;
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::call("speech/configure", json!({"patch": patch})).await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                if let Err(error) = result {
                    log::warn!("speech/configure failed: {error}");
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_ticker(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let keep = this
                    .update(cx, |this, cx| {
                        // No paint within the last half second means the card is hidden.
                        if js_sys::Date::now() - this.last_paint > 500.0 {
                            this.ticking = false;
                            this.stop_preview();
                            return false;
                        }
                        if let Some(shared) = &this.preview {
                            *this.level.borrow_mut() = shared.level();
                        }
                        cx.notify();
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
}

impl Drop for VoiceSettingsCard {
    fn drop(&mut self) {
        self.stop_preview();
    }
}

async fn enumerate_inputs() -> Vec<EnumeratedMicrophone> {
    let Some(devices) = web_sys::window().and_then(|window| window.navigator().media_devices().ok())
    else {
        return Vec::new();
    };
    let Ok(promise) = devices.enumerate_devices() else {
        return Vec::new();
    };
    let Ok(list) = JsFuture::from(promise).await else {
        return Vec::new();
    };
    Array::from(&list)
        .iter()
        .filter_map(|item| item.dyn_into::<web_sys::MediaDeviceInfo>().ok())
        .filter(|info| info.kind() == web_sys::MediaDeviceKind::Audioinput)
        .map(|info| EnumeratedMicrophone {
            device_id: info.device_id(),
            group_id: info.group_id(),
            label: info.label(),
        })
        .collect()
}

impl Render for VoiceSettingsCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        self.last_paint = js_sys::Date::now();
        if self.preview.is_none() {
            self.start_preview(window, cx);
        }
        self.start_ticker(window, cx);
        let button = |id: SharedString, label: String, disabled: bool| {
            let base = div()
                .id(id)
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(6.0))
                .text_size(px(13.0))
                .text_color(palette.alias_label_primary)
                .child(label);
            if disabled {
                base.opacity(0.4)
            } else {
                base.cursor_pointer()
                    .hover(move |style| style.bg(palette.alias_interactive_bg_hover))
            }
        };
        let label_style = |text: String| {
            div()
                .text_size(px(12.0))
                .text_color(palette.alias_label_secondary)
                .child(text)
        };
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .py(px(12.0))
            .text_color(palette.alias_label_primary);

        let state = self.readiness.state().clone();
        if let Some(catalog) = &state.catalog {
            if let Some(provider) = catalog.selected_provider() {
                let interaction = self.prep.interaction(provider.id.0.as_str());
                let view = preparation_card_presentation(
                    provider,
                    state.connected,
                    interaction.expanded,
                    &interaction.chosen_source,
                    interaction.submitting,
                    interaction.error.as_deref(),
                    js_sys::Date::now() as u64,
                    LOCALE,
                );
                let provider_id = provider.id.to_string();
                let mut prep = div().flex().flex_col().gap(px(8.0));
                let toggle_id = provider_id.clone();
                let mut summary = div()
                    .id("voice-prep-summary")
                    .flex()
                    .justify_between()
                    .child(div().child(view.disclosure.title.clone()))
                    .child(label_style(view.disclosure.collapsed_metric.clone()));
                if view.disclosure.expandable {
                    summary = summary.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                        this.prep.toggle_expanded(&toggle_id);
                        cx.notify();
                    }));
                }
                prep = prep.child(summary);
                if let Some(progress) = &view.collapsed_progress {
                    let fraction = (progress.value as f32 / progress.max.max(1) as f32).clamp(0.0, 1.0);
                    prep = prep.child(
                        div().h(px(progress.height_px)).w_full().rounded(px(3.0)).bg(palette.alias_interactive_bg_hover).child(
                            div().h_full().w(gpui::relative(fraction)).rounded(px(3.0)).bg(palette.alias_label_primary),
                        ),
                    );
                }
                if view.disclosure.open {
                    for step in &view.disclosure.steps {
                        let mut row = div().flex().flex_col().child(div().child(step.label.clone()));
                        if let Some(detail) = &step.active_detail {
                            row = row.child(label_style(detail.metric.clone()));
                        }
                        prep = prep.child(row);
                    }
                }
                for line in &view.failure_lines {
                    prep = prep.child(label_style(line.clone()));
                }
                if let Some(estimate) = &view.setup_estimate {
                    prep = prep.child(label_style(estimate.intro.clone()));
                    for (name, value) in &estimate.rows {
                        prep = prep.child(label_style(format!("{name}: {value}")));
                    }
                    prep = prep.child(label_style(estimate.note.clone()));
                }
                if let Some(source) = &view.source_choice {
                    let mut options = div().flex().gap(px(6.0)).flex_wrap();
                    for (value, text) in &source.options {
                        let chosen = *value == source.selected;
                        let (provider_id, value) = (provider_id.clone(), value.clone());
                        let mut option = button(
                            format!("voice-source-{value}").into(),
                            text.clone(),
                            source.disabled,
                        );
                        if chosen {
                            option = option.bg(palette.alias_interactive_bg_hover);
                        }
                        if !source.disabled {
                            option = option.on_click(cx.listener(move |this, _, _, cx| {
                                this.prep.choose_source(&provider_id, value.clone());
                                cx.notify();
                            }));
                        }
                        options = options.child(option);
                    }
                    prep = prep
                        .child(label_style(source.label.clone()))
                        .child(options)
                        .child(label_style(source.help.clone()));
                }
                let mut actions = div().flex().gap(px(8.0));
                if let Some(prepare) = &view.prepare {
                    let sources = provider.download_sources.clone().unwrap_or_default();
                    let id = provider_id.clone();
                    let mut action = button("voice-prepare".into(), prepare.label.clone(), prepare.disabled);
                    if !prepare.disabled {
                        action = action.on_click(cx.listener(move |this, _, window, cx| {
                            let command = this.prep.begin_prepare(&id, &sources);
                            this.command(command, id.clone(), window, cx);
                            cx.notify();
                        }));
                    }
                    actions = actions.child(action);
                }
                if let Some(cancel) = &view.cancel {
                    let id = provider_id.clone();
                    let allowed = can_cancel_preparation(&provider.preparation);
                    let mut action = button("voice-cancel".into(), cancel.label.clone(), cancel.disabled || !allowed);
                    if !cancel.disabled && allowed {
                        action = action.on_click(cx.listener(move |this, _, window, cx| {
                            let command = this.prep.begin_cancel(&id);
                            this.command(command, id.clone(), window, cx);
                            cx.notify();
                        }));
                    }
                    actions = actions.child(action);
                }
                prep = prep.child(actions);
                if let Some(error) = &view.command_error {
                    prep = prep.child(label_style(error.clone()));
                }
                card = card.child(prep);
            }
            if let Some(preferences) = voice_preferences_presentation(&state, self.saving, LOCALE) {
                let mut languages = div().flex().gap(px(6.0)).flex_wrap();
                for (value, text) in &preferences.language_options {
                    let mut option = button(
                        format!("voice-lang-{value}").into(),
                        text.clone(),
                        preferences.disabled,
                    );
                    if *value == preferences.selected_language {
                        option = option.bg(palette.alias_interactive_bg_hover);
                    }
                    if !preferences.disabled {
                        let value = value.clone();
                        option = option.on_click(cx.listener(move |this, _, window, cx| {
                            this.configure(json!({"language": value}), window, cx);
                        }));
                    }
                    languages = languages.child(option);
                }
                card = card
                    .child(label_style(preferences.language_label.clone()))
                    .child(languages)
                    .child(label_style(preferences.location_copy.clone()));
            }
        }

        let mut devices = div().flex().gap(px(6.0)).flex_wrap();
        let visible = visible_microphone_choices(&self.choices, &self.selected.id);
        for (index, choice) in visible.iter().enumerate() {
            let name = microphone_display_name(choice, index, &self.selected, LOCALE);
            let (id, label) = (choice.id.clone(), choice.label.clone());
            let mut option = button(format!("voice-mic-{index}").into(), name, false);
            if choice.id == self.selected.id {
                option = option.bg(palette.alias_interactive_bg_hover);
            }
            devices = devices.child(option.on_click(cx.listener(move |this, _, window, cx| {
                this.select(id.clone(), label.clone(), window, cx);
            })));
        }
        let active = input_level_active_bars(*self.level.borrow(), METER_BARS);
        let mut meter = div().flex().items_end().gap(px(2.0)).h(px(16.0));
        for bar in 0..METER_BARS {
            meter = meter.child(
                div()
                    .w(px(4.0))
                    .h(px(4.0 + bar as f32))
                    .rounded(px(1.0))
                    .bg(palette.alias_label_primary)
                    .opacity(if bar < active { 1.0 } else { 0.2 }),
            );
        }
        card = card
            .child(label_style(translate(LOCALE, "inputDevice", &[])))
            .child(devices)
            .child(meter);
        if let Some(error) = &self.preview_error {
            card = card.child(label_style(error.clone()));
        }
        card.into_any_element()
    }
}

