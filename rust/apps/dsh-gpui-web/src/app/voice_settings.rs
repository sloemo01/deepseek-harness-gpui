//! Voice-input configuration card shown in the voice bundle's details on the
//! Plugins page: speech setup (download source, prepare, cancel, progress),
//! recognition language, and the input device with a live level meter.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use dsh_client_ui_primitives::units::u133a::menu::MenuItem;
use dsh_experimental_client_ui_voice_input::units::u077a::preparation::VoicePreparationController;
use dsh_experimental_client_ui_voice_input::units::u077a::{
    EnumeratedMicrophone, MICROPHONE_PREFERENCE_KEY, MicrophoneChoice, MicrophoneDevice,
    PreparationCommand, SpeechCatalog, SpeechReadinessMirror, can_cancel_preparation,
    input_level_active_bars, microphone_display_name, preparation_card_presentation,
    reconcile_microphones, translate, visible_microphone_choices, voice_preferences_presentation,
};
use dsh_ui_prelude::{
    ActiveTheme, Elevation,
    menu_style::{self, MenuStyle},
    morph::morph,
    scrollbar::Scrollbar,
};
use gpui::{
    AnyElement, Bounds, Context, Corner, InteractiveElement, IntoElement, ParentElement, Pixels,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, anchored,
    deferred, div, point, px,
};
use serde_json::json;

use super::mic::{BrowserMic, MicShared};
use super::voice::voice_locale;
use crate::transport::{self, Mux};

pub(super) const BUNDLE: &str = "@deepseek-ai/dsh-experimental-voice-input-bundle";
const METER_BARS: usize = 8;
const TICK: Duration = Duration::from_millis(80);

/// A menu is never taller than this; more rows scroll.
const MENU_HEIGHT: f32 = 320.0;
/// Space a menu keeps to the window's edge.
const MENU_MARGIN: f32 = 12.0;
/// Letters typed within this time belong to one word.
const TYPING_MS: f64 = 1000.0;

/// The menu that is open under one of the fields.
struct OpenMenu {
    id: SharedString,
    /// The row that the arrow keys or typed letters stand on.
    value: String,
    above: bool,
    height: f32,
    scroll: ScrollHandle,
    bar: Scrollbar,
    typed: String,
    typed_at: f64,
}

/// Side and height of a menu of `rows` rows at a field that spans `top` to
/// `bottom` in a window of `window` height: below it, unless fewer than six
/// rows fit there and more above.
fn menu_place(rows: usize, top: f32, bottom: f32, window: f32) -> (bool, f32) {
    let wanted = menu_style::height(rows).min(MENU_HEIGHT);
    let edge = menu_style::ANCHOR + MENU_MARGIN;
    let (over, under) = (top - edge, window - bottom - edge);
    let above = under < wanted.min(menu_style::height(6)) && over > under;
    (above, wanted.min(if above { over } else { under }).max(menu_style::height(1)))
}

/// The first choice whose name starts with the typed letters.
fn typed_choice<'a>(choices: &'a [(String, String)], typed: &str) -> Option<&'a str> {
    let typed = typed.to_lowercase();
    choices
        .iter()
        .find(|(_, label)| label.to_lowercase().starts_with(&typed))
        .map(|(id, _)| id.as_str())
}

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
    dropdown: Option<OpenMenu>,
    /// Where each field was drawn last, for the side its menu opens to.
    fields: Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>,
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
            fields: Rc::default(),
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
    fn open_menu(&mut self, id: &SharedString, selected: &str, choices: &[(String, String)], window: &Window) {
        let place = self.fields.borrow().get(id).copied().unwrap_or_default();
        let (above, height) = menu_place(
            choices.len(),
            f32::from(place.top()),
            f32::from(place.bottom()),
            f32::from(window.viewport_size().height),
        );
        let scroll = ScrollHandle::new();
        if let Some(index) = choices.iter().position(|(choice, _)| choice == selected) {
            scroll.scroll_to_item(index);
        }
        self.dropdown = Some(OpenMenu {
            id: id.clone(),
            value: selected.to_owned(),
            above,
            height,
            scroll,
            bar: Scrollbar::default(),
            typed: String::new(),
            typed_at: 0.0,
        });
    }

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
        let narrow = window.viewport_size().width <= px(480.0);
        let open = self.dropdown.as_ref().filter(|open| open.id == id && !disabled);
        let value = options
            .iter()
            .find(|option| option.id == selected)
            .map(|option| option.label.clone())
            .unwrap_or_default();
        // Oracle native `<select>` stays enabled with only unavailable options;
        // it just has nothing to pick.
        let inert = options.iter().all(|option| option.disabled);
        // Every row, so that an index is also the row's place in the list.
        let rows = options
            .iter()
            .map(|option| (option.id.clone(), option.label.clone()))
            .collect::<Vec<_>>();
        let diagnostic = match id.as_ref() {
            "voice-mic" => Some(0),
            "voice-provider" => Some(1),
            "voice-language" => Some(2),
            _ => None,
        };
        let diagnostic_value = value.clone();
        let fields = self.fields.clone();
        let measured = id.clone();
        let trigger = div()
            .id(id.clone())
            .relative()
            .flex()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .min_w_0()
            .h(px(menu_style::row(menu_style::ROW)))
            .px(px(12.0))
            .rounded(px(10.0))
            .bg(palette.alias_bg_module_platform)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(morph(format!("{id}-value"), value)),
            )
            .children(meter)
            .child(super::motion::turning_chevron(
                &id,
                open.is_some(),
                180,
                14.0,
                palette.alias_label_tertiary,
            ))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), _, _| {
                        fields.borrow_mut().insert(measured.clone(), bounds);
                        if let Some(index) = diagnostic {
                            crate::diagnostics::voice_settings_bounds(index, bounds, &diagnostic_value);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
        let trigger = if disabled {
            trigger.opacity(0.4)
        } else if inert {
            trigger
        } else {
            let (click_id, click_selected, click_rows) = (id.clone(), selected.to_owned(), rows.clone());
            let (key_id, key_selected, key_select) = (id.clone(), selected.to_owned(), select.clone());
            let choices = options
                .iter()
                .filter(|option| !option.disabled)
                .map(|option| (option.id.clone(), option.label.clone()))
                .collect::<Vec<_>>();
            trigger
                .focusable()
                .tab_index(0)
                .cursor_pointer()
                .hover(move |style| style.bg(palette.alias_interactive_bg_hover))
                .on_click(cx.listener(move |this, event, window, cx| {
                    if super::press::closed_by(&click_id, event) {
                        return;
                    }
                    if this.dropdown.as_ref().is_some_and(|open| open.id == click_id) {
                        this.dropdown = None;
                    } else {
                        this.open_menu(&click_id, &click_selected, &click_rows, window);
                    }
                    cx.notify();
                }))
                .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                    let is_open = this.dropdown.as_ref().is_some_and(|open| open.id == key_id);
                    let key = event.keystroke.key.as_str();
                    let held = event.keystroke.modifiers;
                    let letter = event
                        .keystroke
                        .key_char
                        .as_deref()
                        .filter(|text| !held.platform && !held.control && !text.trim().is_empty());
                    match key {
                        "up" | "down" | "home" | "end" => {
                            if !is_open {
                                this.open_menu(&key_id, &key_selected, &rows, window);
                            }
                            let Some(open) = &mut this.dropdown else { return };
                            let at = choices.iter().position(|(id, _)| *id == open.value);
                            let last = choices.len() - 1;
                            let next = match (key, at) {
                                ("home", _) | ("down", None) => 0,
                                ("end", _) | ("up", None | Some(0)) => last,
                                ("up", Some(at)) => at - 1,
                                (_, Some(at)) => (at + 1) % choices.len(),
                                _ => 0,
                            };
                            open.stand_on(&choices[next].0, &rows);
                        }
                        "enter" | "space" if !event.is_held => {
                            if is_open {
                                let value = this.dropdown.take().map(|open| open.value).unwrap_or_default();
                                if choices.iter().any(|(id, _)| *id == value) {
                                    key_select(this, &value, window, cx);
                                }
                            } else {
                                this.open_menu(&key_id, &key_selected, &rows, window);
                            }
                        }
                        "escape" if is_open => this.dropdown = None,
                        "tab" if is_open => {
                            this.dropdown = None;
                            cx.notify();
                            return;
                        }
                        _ => {
                            let (Some(letter), Some(open)) =
                                (letter, this.dropdown.as_mut().filter(|open| open.id == key_id))
                            else {
                                return;
                            };
                            let now = crate::platform::date_now();
                            if now - open.typed_at > TYPING_MS {
                                open.typed.clear();
                            }
                            open.typed_at = now;
                            open.typed.push_str(letter);
                            if let Some(found) = typed_choice(&choices, &open.typed).map(str::to_owned) {
                                open.stand_on(&found, &rows);
                            }
                        }
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }))
        };
        let menu = open.map(|open| self.menu(open, selected, options, select, cx));
        let field = div()
            .relative()
            .w_full()
            .max_w(px(320.0))
            .min_w_0()
            .child(trigger)
            .children(menu);
        let label = div().w(px(150.0)).flex_none().child(label);
        let row = div()
            .flex()
            .text_size(px(13.0))
            .line_height(px(18.0))
            .gap(px(12.0))
            .child(label)
            .child(field);
        if narrow {
            row.flex_col().gap(px(6.0)).into_any_element()
        } else {
            row.items_center().into_any_element()
        }
    }

    /// The open menu: as wide as its field, and inside the window.
    fn menu(
        &self,
        open: &OpenMenu,
        selected: &str,
        options: Vec<MenuItem>,
        select: SelectVoiceOption,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let palette = theme.palette;
        let field = self.fields.borrow().get(&open.id).copied().unwrap_or_default();
        let (corner, offset) = if open.above {
            (Corner::BottomLeft, -menu_style::ANCHOR)
        } else {
            (Corner::TopLeft, f32::from(field.size.height) + menu_style::ANCHOR)
        };
        let rows = options.into_iter().enumerate().map(|(index, option)| {
            let select = select.clone();
            let value = option.id.clone();
            div()
                .id(("voice-option", index))
                .menu_row()
                .child(div().flex_1().min_w_0().truncate().child(option.label))
                .when(option.id == selected, |row| {
                    row.child(
                        dsh_ui_prelude::icons::icon("check-outline")
                            .size(14.0)
                            .color(palette.alias_label_primary),
                    )
                })
                .when(option.id == open.value, |row| row.bg(palette.alias_interactive_bg_hover))
                // The pointer moves the same mark as the arrow keys.
                .when(!option.disabled, |row| {
                    let value = option.id.clone();
                    row.on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if let Some(open) = this.dropdown.as_mut().filter(|open| open.value != value) {
                            open.value.clone_from(&value);
                            cx.notify();
                        }
                    }))
                })
                .when(option.disabled, |row| row.opacity(0.4))
                .when(!option.disabled, |row| {
                    row.cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.dropdown = None;
                            select(this, &value, window, cx);
                            cx.notify();
                        }))
                })
        });
        let closing = open.id.clone();
        let card = super::menu::card(cx)
            .id(SharedString::from(format!("{}-menu", open.id)))
            .relative()
            .w(field.size.width)
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                if this.dropdown.as_ref().is_some_and(|open| open.id == closing) {
                    super::press::dismissed(closing.clone(), event.position);
                    this.dropdown = None;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .id("voice-options")
                    .flex()
                    .flex_col()
                    .gap(px(menu_style::GAP))
                    .max_h(px(open.height - 2.0 * menu_style::PAD))
                    .overflow_y_scroll()
                    .track_scroll(&open.scroll)
                    .children(rows),
            )
            .child(
                open.bar
                    .always(
                        &open.scroll,
                        theme.scrollbar_thumb(Elevation::L2, false),
                        theme.scrollbar_thumb(Elevation::L2, true),
                    )
                    .absolute()
                    .top(px(menu_style::PAD))
                    .bottom(px(menu_style::PAD))
                    .right(px(1.0))
                    .w(px(4.0)),
            );
        div()
            .absolute()
            .top_0()
            .left_0()
            .child(
                deferred(
                    anchored()
                        .anchor(corner)
                        .offset(point(px(0.0), px(offset)))
                        .snap_to_window_with_margin(px(MENU_MARGIN))
                        .child(super::motion::menu(format!("{}-menu", open.id), card)),
                )
                .with_priority(3),
            )
            .into_any_element()
    }
}

impl OpenMenu {
    /// Stand on the row `value` and bring it into sight.
    fn stand_on(&mut self, value: &str, rows: &[(String, String)]) {
        self.value = value.to_owned();
        if let Some(index) = rows.iter().position(|(id, _)| id == value) {
            self.scroll.scroll_to_item(index);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_opens_where_more_of_it_fits() {
        assert_eq!(menu_place(3, 400.0, 432.0, 1000.0), (false, menu_style::height(3)));
        assert_eq!(menu_place(79, 400.0, 432.0, 1000.0), (false, MENU_HEIGHT), "more rows scroll");
        assert_eq!(menu_place(79, 700.0, 732.0, 800.0), (true, MENU_HEIGHT), "no room below");
        assert_eq!(menu_place(3, 700.0, 732.0, 800.0), (true, menu_style::height(3)));
        let (above, height) = menu_place(79, 700.0, 732.0, 1000.0);
        assert!(!above && height == 1000.0 - 732.0 - menu_style::ANCHOR - MENU_MARGIN, "six rows are enough");
    }

    #[test]
    fn typed_letters_find_a_language() {
        let choices = [("auto", "Detect automatically"), ("de", "German"), ("ka", "Georgian"), ("es", "Español")]
            .map(|(id, label)| (id.to_owned(), label.to_owned()));
        assert_eq!(typed_choice(&choices, "g"), Some("de"));
        assert_eq!(typed_choice(&choices, "GEO"), Some("ka"));
        assert_eq!(typed_choice(&choices, "españ"), Some("es"));
        assert_eq!(typed_choice(&choices, "x"), None);
    }
}
