//! Voice-input configuration card shown in the voice bundle's details on the
//! Plugins page: speech setup (download source, prepare, cancel, progress),
//! recognition language, and the input device with a live level meter.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use dsh_client_ui_primitives::units::u133a::menu::{Menu, MenuEntry, MenuItem};
use dsh_experimental_client_ui_voice_input::units::u077a::preparation::VoicePreparationController;
use dsh_experimental_client_ui_voice_input::units::u077a::{
    EnumeratedMicrophone, MICROPHONE_PREFERENCE_KEY, MicrophoneChoice, MicrophoneDevice,
    PreparationCommand, SpeechCatalog, SpeechReadinessMirror, can_cancel_preparation,
    input_level_active_bars, microphone_display_name, preparation_card_presentation,
    reconcile_microphones, translate, visible_microphone_choices, voice_preferences_presentation,
};
use dsh_ui_prelude::ActiveTheme;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use serde_json::json;

use super::mic::{BrowserMic, MicShared};
use super::voice::voice_locale;
use crate::transport::{self, Mux};

pub(super) const BUNDLE: &str = "@deepseek-ai/dsh-experimental-voice-input-bundle";
const METER_BARS: usize = 8;
const TICK: Duration = Duration::from_millis(80);

type SelectVoiceOption =
    Rc<dyn Fn(&mut VoiceSettingsCard, &str, &Window, &mut Context<VoiceSettingsCard>)>;

/// The stored microphone preference, or the system input.
pub(super) fn stored_microphone() -> MicrophoneDevice {
    let value = crate::platform::local_storage()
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
    if let Some(storage) = crate::platform::local_storage() {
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
    preview_error: Option<&'static str>,
    configure_error: Option<String>,
    level: Rc<RefCell<f32>>,
    last_paint: f64,
    ticking: bool,
    saving: bool,
    dropdown: Option<(SharedString, String)>,
    _mux: Option<Mux>,
}

impl VoiceSettingsCard {
    fn follow(window: &mut Window, cx: &mut Context<Self>) -> Option<Mux> {
        let owner = cx.weak_entity();
        let error_owner = owner.clone();
        let item_window = window.to_async(cx);
        let error_window = item_window.clone();
        Mux::open(
            &[("speech/follow", json!({}))],
            move |_, value| {
                let _ = item_window.clone().update(|_, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        match serde_json::from_value::<SpeechCatalog>(value) {
                            Ok(catalog) => {
                                this.readiness.accept_catalog(catalog);
                                cx.notify();
                            }
                            Err(error) => log::warn!(
                                "speech/follow sent a catalog this client cannot read: {error}"
                            ),
                        }
                    });
                });
            },
            move |error| {
                log::warn!("speech/follow failed: {error}");
                let _ = error_window.clone().update(|window, cx| {
                    let _ = error_owner.update(cx, |this, cx| {
                        if !super::auto_resume::unavailable(&error) {
                            this.follow_later(window, cx);
                        }
                        this.readiness.carrier_failed(error);
                        cx.notify();
                    });
                });
            },
        )
        .inspect_err(|error| log::warn!("speech/follow could not open: {error}"))
        .ok()
    }

    /// Open `speech/follow` again after its connection was lost.
    fn follow_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |card, cx| {
            cx.background_executor().timer(super::voice::FOLLOW_RETRY).await;
            let _ = card.update_in(cx, |card, window, cx| card._mux = Self::follow(window, cx));
        })
        .detach();
    }

    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mux = Self::follow(window, cx);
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
            configure_error: None,
            level: Rc::default(),
            last_paint: 0.0,
            ticking: false,
            saving: false,
            dropdown: None,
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
        let started = shared.start(&self.selected.id, Rc::new(|| {}));
        cx.spawn_in(window, async move |this, cx| {
            let result = started.await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .preview
                    .as_ref()
                    .is_some_and(|active| Rc::ptr_eq(active, &shared))
                {
                    this.preview_error = result
                        .err()
                        .map(|error| error.kind.key());
                }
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
        self.preview_error = None;
    }

    fn select(&mut self, id: String, label: String, window: &Window, cx: &mut Context<Self>) {
        self.selected = MicrophoneDevice { id, label };
        store_microphone(&self.selected);
        self.start_preview(window, cx);
        self.refresh_devices(window, cx);
        cx.notify();
    }

    fn command(
        &mut self,
        command: PreparationCommand,
        provider: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let (method, args) = match command {
            PreparationCommand::Prepare { download_source } => (
                "speech/prepare",
                json!({"providerId": provider, "options": {"downloadSource": download_source}}),
            ),
            PreparationCommand::Cancel => {
                ("speech/cancelPreparation", json!({"providerId": provider}))
            }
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
        if self.saving || !self.readiness.state().connected {
            return;
        }
        self.configure_error = None;
        self.saving = true;
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::call("speech/configure", json!({"patch": patch})).await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                this.configure_error = result.err();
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
                        if crate::platform::date_now() - this.last_paint > 500.0 {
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

#[cfg(target_arch = "wasm32")]
async fn enumerate_inputs() -> Vec<EnumeratedMicrophone> {
    crate::platform::enumerate_microphones().await
}

#[cfg(not(target_arch = "wasm32"))]
async fn enumerate_inputs() -> Vec<EnumeratedMicrophone> {
    use cpal::traits::{DeviceTrait, HostTrait};

    cpal::default_host()
        .input_devices()
        .map(|devices| {
            devices
                .filter_map(|device| device.name().ok())
                .map(|name| EnumeratedMicrophone {
                    device_id: name.clone(),
                    group_id: String::new(),
                    label: name,
                })
                .collect()
        })
        .unwrap_or_default()
}

impl VoiceSettingsCard {
    fn dropdown(
        &self,
        id: SharedString,
        label: String,
        selected: &str,
        options: Vec<MenuItem>,
        disabled: bool,
        meter: Option<AnyElement>,
        select: SelectVoiceOption,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let palette = cx.theme().palette;
        let highlight = self
            .dropdown
            .as_ref()
            .filter(|(open, _)| *open == id)
            .map(|(_, value)| value.as_str());
        let value = options
            .iter()
            .find(|option| option.id == selected)
            .map(|option| option.label.clone())
            .unwrap_or_default();
        let choices = options
            .iter()
            .filter(|option| !option.disabled)
            .map(|option| option.id.clone())
            .collect::<Vec<_>>();
        let selected = selected.to_owned();
        // Oracle native `<select>` stays enabled with only unavailable options;
        // it just has nothing to pick.
        let inert = choices.is_empty();
        let diagnostic = match id.as_ref() {
            "voice-mic" => Some(0),
            "voice-provider" => Some(1),
            "voice-language" => Some(2),
            _ => None,
        };
        let diagnostic_value = value.clone();
        let anchor = div()
            .id(id.clone())
            .relative()
            .flex()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .min_w_0()
            .h(px(30.0))
            .px(px(10.0))
            .rounded(px(6.0))
            .border(px(0.5))
            .border_color(palette.alias_border_l1)
            .child(div().flex_1().min_w_0().truncate().child(value))
            .children(meter)
            .child(dsh_ui_prelude::icons::icon("chevron-down-outline").size(12.0));
        let anchor = if let Some(index) = diagnostic {
            anchor.child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), _, _| {
                        crate::diagnostics::voice_settings_bounds(index, bounds, &diagnostic_value);
                    },
                )
                .absolute()
                .inset_0(),
            )
        } else {
            anchor
        };
        let anchor = if disabled {
            anchor.opacity(0.4)
        } else if inert {
            anchor
        } else {
            let click_id = id.clone();
            let click_selected = selected.clone();
            let key_id = id.clone();
            let key_select = select.clone();
            anchor
                .focusable()
                .tab_index(0)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.dropdown = if this
                        .dropdown
                        .as_ref()
                        .is_some_and(|(open, _)| *open == click_id)
                    {
                        None
                    } else {
                        Some((click_id.clone(), click_selected.clone()))
                    };
                    cx.notify();
                }))
                .on_key_down(
                    cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                        let open = this.dropdown.as_ref().filter(|(open, _)| *open == key_id);
                        let value = open.map_or(selected.as_str(), |(_, value)| value.as_str());
                        match event.keystroke.key.as_str() {
                            "up" | "down" => {
                                let index = choices.iter().position(|choice| choice == value);
                                let next = match (index, event.keystroke.key.as_str()) {
                                    (Some(index), "up") => {
                                        (index + choices.len() - 1) % choices.len()
                                    }
                                    (Some(index), _) => (index + 1) % choices.len(),
                                    (None, "up") => choices.len() - 1,
                                    (None, _) => 0,
                                };
                                this.dropdown = Some((key_id.clone(), choices[next].clone()));
                            }
                            "enter" | "space" if !event.is_held => {
                                if open.is_some() {
                                    let (_, value) = this.dropdown.take().unwrap();
                                    if choices.contains(&value) {
                                        key_select(this, &value, window, cx);
                                    }
                                } else {
                                    this.dropdown = Some((key_id.clone(), selected.clone()));
                                }
                            }
                            "escape" if open.is_some() => this.dropdown = None,
                            "tab" if open.is_some() => {
                                this.dropdown = None;
                                cx.notify();
                                return;
                            }
                            _ => return,
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
        let owner = cx.entity();
        let close_owner = owner.clone();
        let menu = Menu::new(
            highlight.is_some() && !disabled && !inert,
            anchor.into_any_element(),
            move |_, cx| {
                close_owner.update(cx, |this, cx| {
                    this.dropdown = None;
                    cx.notify();
                });
            },
        )
        .compact(true)
        .portal(true)
        .items(options.into_iter().map(MenuEntry::from).collect::<Vec<_>>())
        .selected_id(highlight)
        .on_select(move |value, window, cx| {
            owner.update(cx, |this, cx| {
                this.dropdown = None;
                select(this, value, window, cx);
                cx.notify();
            });
        });
        let field = div()
            .w_full()
            .max_w(px(280.0))
            .min_w_0()
            .id(SharedString::from(format!("{id}-field")))
            .child(menu);
        let label = div().w(px(100.0)).flex_none().child(label);
        let row = div()
            .flex()
            .text_size(px(13.0))
            .line_height(px(15.0))
            .gap(px(12.0))
            .child(label)
            .child(field);
        if window.viewport_size().width <= px(480.0) {
            row.flex_col().gap(px(6.0)).into_any_element()
        } else {
            row.items_center().into_any_element()
        }
    }
}

impl Render for VoiceSettingsCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        let locale = voice_locale(cx);
        self.last_paint = crate::platform::date_now();
        if self.preview.is_none() {
            self.start_preview(window, cx);
        }
        self.start_ticker(window, cx);
        // Oracle `Button` size sm (28px, 8px corners, 12px/18px text); outline adds a hairline.
        let button = |id: SharedString, label: String, disabled: bool, outline: bool| {
            let base = div()
                .id(id)
                .flex()
                .items_center()
                .h(px(28.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(palette.alias_label_primary)
                .child(label);
            let base = if outline {
                base.border(px(0.5)).border_color(palette.alias_border_l3)
            } else {
                base
            };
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
                .line_height(px(15.0))
                .text_color(palette.alias_label_secondary)
                .child(text)
        };
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            // Oracle `.preferences` margin: 18px, after the details divider.
            .pt(px(20.0))
            .pb(px(12.0))
            .text_color(palette.alias_label_primary);

        let state = self.readiness.state().clone();
        if let Some(catalog) = &state.catalog {
            let visible = visible_microphone_choices(&self.choices, &self.selected.id);
            let missing = visible
                .iter()
                .any(|choice| choice.id == self.selected.id && choice.unavailable);
            let options = visible
                .iter()
                .enumerate()
                .map(|(index, choice)| {
                    let mut item = MenuItem::new(
                        choice.id.clone(),
                        microphone_display_name(choice, index, &self.selected, locale),
                    );
                    item.disabled = choice.unavailable;
                    item
                })
                .collect();
            let active = input_level_active_bars(*self.level.borrow(), METER_BARS);
            let meter = (!missing && self.preview_error.is_none()).then(|| {
                div()
                    .flex()
                    .flex_none()
                    .gap(px(3.0))
                    .children((0..METER_BARS).map(|bar| {
                        div()
                            .w(px(3.0))
                            .h(px(12.0))
                            .rounded(px(1.0))
                            .bg(if bar < active {
                                palette.alias_state_success_primary
                            } else {
                                palette.alias_border_l1
                            })
                    }))
                    .into_any_element()
            });
            card = card.child(self.dropdown(
                "voice-mic".into(),
                translate(locale, "inputDevice", &[]),
                &self.selected.id,
                options,
                false,
                meter,
                Rc::new(|this, id, window, cx| {
                    if let Some(choice) = this.choices.iter().find(|choice| choice.id == id) {
                        this.select(id.to_owned(), choice.label.clone(), window, cx);
                    }
                }),
                window,
                cx,
            ));
            if missing {
                card = card.child(label_style(translate(locale, "deviceMissing", &[])));
            } else if let Some(error) = self.preview_error {
                card = card.child(label_style(if crate::platform::secure_page() {
                    translate(locale, error, &[])
                } else {
                    super::session_menu::local_copy(super::microphone_notice::NEEDS, cx).to_string()
                }));
            }
            if let Some(preferences) = voice_preferences_presentation(&state, self.saving, locale) {
                card = card
                    .child(
                        self.dropdown(
                            "voice-provider".into(),
                            preferences.provider_label,
                            &preferences.selected_provider,
                            preferences
                                .provider_options
                                .into_iter()
                                .map(|(id, text)| MenuItem::new(id, text))
                                .collect(),
                            preferences.disabled,
                            None,
                            Rc::new(|this, value, window, cx| {
                                this.configure(json!({"providerId": value}), window, cx);
                            }),
                            window,
                            cx,
                        ),
                    );
                if let Some(current) = preferences.current_provider {
                    card = card.child(label_style(current));
                }
                if let Some(text) = preferences.cloud_billing {
                    let mut billing = div()
                        .flex().flex_col().items_start().gap(px(4.0))
                        .text_size(px(12.0))
                        .text_color(palette.alias_label_tertiary)
                        .child(text);
                    if let (Some(label), Some(url)) =
                        (preferences.cloud_guide, preferences.cloud_guide_url)
                    {
                        billing = billing.child(
                            div().id("voice-cloud-guide")
                                .text_color(palette.alias_link)
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .child(label)
                                .on_click(move |_, _, _| crate::platform::open_url(&url)),
                        );
                    }
                    card = card.child(billing);
                }
                card = card.child(self.dropdown(
                    "voice-language".into(),
                    preferences.language_label,
                    &preferences.selected_language,
                    preferences
                        .language_options
                        .into_iter()
                        .map(|(id, text)| MenuItem::new(id, text))
                        .collect(),
                    preferences.disabled,
                    None,
                    Rc::new(|this, value, window, cx| {
                        this.configure(json!({"language": value}), window, cx);
                    }),
                    window,
                    cx,
                ));
                if let Some(fallback) = preferences.language_fallback {
                    card = card.child(label_style(fallback).text_color(palette.alias_label_tertiary));
                }
                card = card.child(div().text_size(px(13.0)).line_height(px(16.0)).child(preferences.location_copy));
                if let Some(help) = preferences.auto_help {
                    card = card.child(label_style(help).text_color(palette.alias_label_tertiary));
                }
                if let Some(error) = &self.configure_error {
                    card = card.child(label_style(translate(locale, "failed", &[("message", error)])));
                }
            }
            for (place, provider) in catalog.preparation_providers().into_iter().enumerate() {
                let interaction = self.prep.interaction(provider.id.0.as_str());
                let view = preparation_card_presentation(
                    provider,
                    state.connected,
                    interaction.expanded,
                    &interaction.chosen_source,
                    interaction.submitting,
                    interaction.error.as_deref(),
                    crate::platform::date_now() as u64,
                    locale,
                );
                let provider_id = provider.id.to_string();
                let mut prep = div()
                    .id(SharedString::from(format!("voice-prep-{provider_id}")))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    // 18px from the settings above to the first card.
                    .when(place == 0, |card| card.mt(px(6.0)))
                    .p(px(14.0))
                    .rounded(px(10.0))
                    .border(px(0.5))
                    .border_color(palette.alias_border_l1)
                    .text_size(px(13.0))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(view.provider_name.clone()),
                    );
                // Oracle `.setupEstimate`: tinted box with a 72px term column.
                if let Some(estimate) = &view.setup_estimate {
                    let mut terms = div().flex().flex_col().gap(px(6.0));
                    for (name, value) in &estimate.rows {
                        terms = terms.child(
                            div()
                                .flex()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(72.0))
                                        .flex_none()
                                        .text_color(palette.alias_label_tertiary)
                                        .child(name.clone()),
                                )
                                .child(div().flex_1().min_w_0().child(value.clone())),
                        );
                    }
                    prep = prep.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .p(px(12.0))
                            .rounded(px(8.0))
                            .bg(palette.alias_interactive_bg_hover)
                            .text_color(palette.alias_label_secondary)
                            .line_height(px(21.0))
                            .child(estimate.intro.clone())
                            .child(terms)
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(palette.alias_label_tertiary)
                                    .child(estimate.note.clone()),
                            ),
                    );
                }
                let toggle_id = provider_id.clone();
                let mut summary = div()
                    .id(SharedString::from(format!(
                        "voice-prep-summary-{provider_id}"
                    )))
                    .flex()
                    .items_center()
                    .min_h(px(28.0))
                    .gap(px(8.0))
                    .text_color(palette.alias_label_secondary)
                    // Oracle `DisclosureRow` with an idle step `StateDot`.
                    .child({
                        use dsh_experimental_client_ui_voice_input::units::u077a::types::SpeechPreparationPhase;
                        use dsh_client_ui_primitives::units::u131b::{
                            StateDotAppearance, StateDotState, state_dot,
                        };
                        // Oracle `preparationTone`.
                        let tone = match provider.preparation.phase {
                            SpeechPreparationPhase::Ready | SpeechPreparationPhase::Standby => {
                                StateDotState::Done
                            }
                            SpeechPreparationPhase::Failed => StateDotState::Error,
                            SpeechPreparationPhase::Unprepared
                            | SpeechPreparationPhase::Unavailable
                            | SpeechPreparationPhase::Cancelled => StateDotState::Idle,
                            _ => StateDotState::Ongoing,
                        };
                        state_dot(
                            tone,
                            Some(16.0),
                            StateDotAppearance::Step,
                            false,
                            SharedString::from(format!("voice-prep-dot-{provider_id}")),
                            cx,
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .flex_1()
                            .min_w_0()
                            .child(view.disclosure.title.clone())
                            .when(view.disclosure.expandable && !view.disclosure.open, |row| {
                                row.child(
                                    dsh_ui_prelude::icons::icon("chevron-down-outline").size(12.0),
                                )
                            }),
                    )
                    .child(label_style(view.disclosure.collapsed_metric.clone()));
                if view.disclosure.expandable {
                    summary =
                        summary
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.prep.toggle_expanded(&toggle_id);
                                cx.notify();
                            }));
                }
                prep = prep.child(summary);
                if let Some(progress) = &view.collapsed_progress {
                    let fraction =
                        (progress.value as f32 / progress.max.max(1) as f32).clamp(0.0, 1.0);
                    prep = prep.child(
                        div()
                            .h(px(progress.height_px))
                            .w_full()
                            .rounded(px(3.0))
                            .bg(palette.alias_interactive_bg_hover)
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(fraction))
                                    .rounded(px(3.0))
                                    .bg(palette.alias_label_primary),
                            ),
                    );
                }
                if view.disclosure.open {
                    for step in &view.disclosure.steps {
                        let mut row = div()
                            .flex()
                            .flex_col()
                            .child(div().child(step.label.clone()));
                        if let Some(detail) = &step.active_detail {
                            row = row.child(label_style(detail.metric.clone()));
                        }
                        prep = prep.child(row);
                    }
                }
                for line in &view.failure_lines {
                    prep = prep.child(label_style(line.clone()));
                }
                if let Some(source) = &view.source_choice {
                    let id = provider_id.clone();
                    prep = prep
                        .child(
                            self.dropdown(
                                format!("voice-source-{provider_id}").into(),
                                source.label.clone(),
                                &source.selected,
                                source
                                    .options
                                    .iter()
                                    .cloned()
                                    .map(|(id, text)| MenuItem::new(id, text))
                                    .collect(),
                                source.disabled,
                                None,
                                Rc::new(move |this, value, _, _| {
                                    this.prep.choose_source(&id, value.to_owned());
                                }),
                                window,
                                cx,
                            ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(palette.alias_label_tertiary)
                                .child(source.help.clone()),
                        );
                }
                let mut actions = div().flex().gap(px(8.0));
                if let Some(prepare) = &view.prepare {
                    let sources = provider.download_sources.clone().unwrap_or_default();
                    let id = provider_id.clone();
                    let mut action = button(
                        "voice-prepare".into(),
                        prepare.label.clone(),
                        prepare.disabled,
                        true,
                    );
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
                    let mut action = button(
                        "voice-cancel".into(),
                        cancel.label.clone(),
                        cancel.disabled || !allowed,
                        false,
                    );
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
        } else {
            card = card.child(label_style(translate(locale, "loading", &[])));
        }
        if let Some(error) = &state.error {
            card = card.child(label_style(translate(locale, "failed", &[("message", error)])));
        }
        card.into_any_element()
    }
}
