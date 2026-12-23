//! Native GPUI presentation adapters for the connector-account slot entries.

use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_primitives::units::u131b;
use dsh_ui_prelude::gpui::{
    Animation, AnimationExt, App, Div, ElementId, FontWeight, MouseButton, SharedString, Stateful,
    Window, prelude::*,
};
use dsh_ui_prelude::{
    ActiveTheme, FocusRing, Locale, div, icon, metrics::motion, metrics::radius, px,
};

use super::locales;
use super::presentation::{
    BadgeTone, StateDotState, badge_tone, failure_alert_text, state_dot_state,
};
use super::state::ConnectorAccountNotice;
use super::types::{
    ConnectorAccountButton, ConnectorAccountButtonVariant, ConnectorAccountCommand,
    ConnectorAccountEntry,
};

pub const TOAST_HOLD_MS: u64 = 3_000;
pub const TOAST_FADE_MS: u64 = 1_000;
pub const TOAST_DONE_AFTER_MS: u64 = TOAST_HOLD_MS + TOAST_FADE_MS;

/// Gestures produced by the native surfaces. The integration layer owns asynchronous Remote calls,
/// confirmation state, activation dismissal, and the OS authorization opener.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectorGesture {
    ShowConfirmation {
        account: String,
        button: ConnectorAccountButton,
    },
    RunCommand {
        account: String,
        command: ConnectorAccountCommand,
    },
    CloseConfirmation,
    DismissActivation,
    ConnectActivation {
        account: String,
        command: Option<ConnectorAccountCommand>,
    },
    DismissNotice,
}

pub type Dispatch = Rc<dyn Fn(ConnectorGesture, &mut Window, &mut App)>;

/// Open an authorization page in the native OS browser when it is HTTPS, or HTTP on a loopback
/// address. Returns false without invoking the OS opener for invalid or disallowed URLs.
pub fn open_authorization_page(url: Option<&str>, cx: &mut App) -> bool {
    let Some(url) = url else { return false };
    if !super::state::authorization_page_allowed(url) {
        return false;
    }
    cx.open_url(url);
    true
}

fn resolve(text: &super::types::LocalizedText, locale: Locale) -> String {
    text.resolve(locale).to_owned()
}

fn gesture(
    dispatch: &Dispatch,
    value: ConnectorGesture,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let dispatch = Rc::clone(dispatch);
    move |window, cx| dispatch(value.clone(), window, cx)
}

fn small_button(
    id: impl Into<ElementId>,
    label: String,
    variant: Option<ConnectorAccountButtonVariant>,
    disabled: bool,
    action: ConnectorGesture,
    dispatch: &Dispatch,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let variant = variant.unwrap_or(ConnectorAccountButtonVariant::Ghost);
    let mut control = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(radius::SM))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .child(SharedString::from(label));
    let hover = p.alias_interactive_bg_hover;
    match variant {
        ConnectorAccountButtonVariant::Primary => {
            control = control
                .bg(p.alias_button_primary_fill)
                .text_color(p.alias_label_primary_foreground);
            if !disabled {
                control = control.hover(move |style| style.bg(p.alias_button_primary_hover));
            }
        }
        ConnectorAccountButtonVariant::Ghost => {
            control = control.text_color(p.alias_label_primary);
            if !disabled {
                control = control.hover(move |style| style.bg(hover));
            }
        }
    }
    if variant == ConnectorAccountButtonVariant::Ghost {
        // The source button default is outline even though its explicit variants are only
        // primary/ghost. `render_section_button` passes the effective variant; this branch is
        // kept for direct uses of this helper that mean the primitive ghost treatment.
    }
    if disabled {
        return control.opacity(0.4);
    }
    let click = gesture(dispatch, action.clone());
    let key = gesture(dispatch, action);
    control
        .tab_index(0)
        .cursor_pointer()
        .focus_ring(cx)
        .on_click(move |_, window, cx| click(window, cx))
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                key(window, cx);
            }
        })
}

fn modal_ghost_button(
    id: impl Into<ElementId>,
    label: String,
    action: ConnectorGesture,
    dispatch: &Dispatch,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let click = gesture(dispatch, action.clone());
    let key = gesture(dispatch, action);
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .px(px(14.0))
        .rounded(px(radius::MD))
        .text_size(px(14.0))
        .line_height(px(22.0))
        .text_color(p.alias_label_primary)
        .tab_index(0)
        .cursor_pointer()
        .focus_ring(cx)
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .on_click(move |_, window, cx| click(window, cx))
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                key(window, cx);
            }
        })
        .child(SharedString::from(label))
}

fn section_button(
    account: &str,
    item: &ConnectorAccountButton,
    ordinal: usize,
    disabled: bool,
    dispatch: &Dispatch,
    cx: &App,
    locale: Locale,
) -> Stateful<Div> {
    let label = resolve(&item.label, locale);
    let action = if item.confirm.is_some() {
        ConnectorGesture::ShowConfirmation {
            account: account.to_owned(),
            button: item.clone(),
        }
    } else {
        ConnectorGesture::RunCommand {
            account: account.to_owned(),
            command: item.command.clone(),
        }
    };
    let effective = match item.variant {
        Some(ConnectorAccountButtonVariant::Primary) => {
            Some(ConnectorAccountButtonVariant::Primary)
        }
        Some(ConnectorAccountButtonVariant::Ghost) => Some(ConnectorAccountButtonVariant::Ghost),
        None => None,
    };
    let mut button = small_button(
        ElementId::Name(SharedString::from(format!(
            "connector-account-button-{account}-{ordinal}-{label}"
        ))),
        label,
        effective,
        disabled,
        action,
        dispatch,
        cx,
    );
    if item.variant.is_none() {
        // Re-style the default as the source's outline button. The helper builds ghost chrome for
        // explicit ghost buttons, so apply the hairline here rather than conflating the two.
        button = button
            .border(px(0.5))
            .border_color(cx.theme().palette.alias_border_l3);
    }
    button
}

fn primitive_dot_state(state: StateDotState) -> u131b::StateDotState {
    match state {
        StateDotState::Ongoing => u131b::StateDotState::Ongoing,
        StateDotState::Done => u131b::StateDotState::Done,
        StateDotState::Idle => u131b::StateDotState::Idle,
        StateDotState::Warning => u131b::StateDotState::Warning,
    }
}

fn primitive_tag_tone(tone: BadgeTone) -> u131b::TagTone {
    match tone {
        BadgeTone::Outline => u131b::TagTone::Outline,
        BadgeTone::Info => u131b::TagTone::Info,
        BadgeTone::Success => u131b::TagTone::Success,
        BadgeTone::Warning => u131b::TagTone::Warning,
    }
}

/// The oracle modalEnter keyframes: one 200ms ease-in-out opacity ramp on the
/// masked overlay, dropped entirely under reduced motion.
fn entrance(
    element: Stateful<Div>,
    id: &'static str,
    reduced_motion: bool,
) -> dsh_ui_prelude::gpui::AnyElement {
    if reduced_motion {
        return element.into_any_element();
    }
    element
        .with_animation(
            id,
            Animation::new(Duration::from_millis(200)),
            |element, progress| {
                element.opacity(motion::cubic_bezier((0.42, 0.0, 0.58, 1.0), progress))
            },
        )
        .into_any_element()
}

/// The section plus its confirmation overlay. The overlay is separate because the source Modal is
/// body-portaled rather than layout-nested in the section.
pub struct ConnectorAccountSectionElements {
    pub section: Div,
    pub confirmation: Option<dsh_ui_prelude::gpui::AnyElement>,
}

/// Render the `plugins.bundle.config` entry: title, status line, buttons, detail, notes,
/// failure alert, hint, and the confirmation requested by one button.
pub fn render_connector_account_section(
    entry: &ConnectorAccountEntry,
    confirming: Option<&ConnectorAccountButton>,
    busy: bool,
    linked: bool,
    locale: Locale,
    reduced_motion: bool,
    dispatch: &Dispatch,
    cx: &App,
) -> ConnectorAccountSectionElements {
    let p = cx.theme().palette;
    let disabled = busy || !linked;
    let display = &entry.display;

    let mut status = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .min_h(px(28.0))
        .child(u131b::state_dot(
            primitive_dot_state(state_dot_state(display.phase)),
            None,
            u131b::StateDotAppearance::Dot,
            reduced_motion,
            ElementId::Name(SharedString::from(format!(
                "connector-account-state-{}",
                entry.key
            ))),
            cx,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_primary)
                .child(SharedString::from(resolve(&display.status, locale))),
        );

    let mut actions = div().flex().flex_wrap().gap(px(8.0)).ml_auto();
    for (ordinal, item) in display.buttons.iter().enumerate() {
        actions = actions.child(section_button(
            &entry.key, item, ordinal, disabled, dispatch, cx, locale,
        ));
    }
    status = status.child(actions);

    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .mb(px(4.0))
                .text_size(px(14.0))
                .line_height(px(20.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(SharedString::from(resolve(&entry.copy.title, locale))),
        )
        .child(status);

    if let Some(detail) = &display.detail {
        section = section.child(copy_paragraph(
            resolve(detail, locale),
            p.alias_label_secondary,
        ));
    }

    for (ordinal, note) in display.notes.iter().enumerate() {
        let text = resolve(&note.text, locale);
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .min_h(px(28.0))
            .child(
                div()
                    .min_w_0()
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(p.alias_label_secondary)
                    .child(SharedString::from(text)),
            );
        if let Some(button) = &note.button {
            row = row.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .ml_auto()
                    .child(section_button(
                        &entry.key,
                        button,
                        display.buttons.len() + ordinal,
                        disabled,
                        dispatch,
                        cx,
                        locale,
                    )),
            );
        }
        section = section.child(row);
    }

    if let Some(failure) = &display.failure {
        let text = failure_alert_text(failure, locale, |text| resolve(text, locale));
        section = section.child(copy_paragraph(text, p.alias_state_error_primary));
    }

    section = section.child(copy_paragraph(
        resolve(&entry.copy.hint, locale),
        p.alias_label_tertiary,
    ));

    let confirmation = confirming.and_then(|button| {
        button.confirm.as_ref().map(|confirmation| {
            render_confirm_dialog(
                resolve(&confirmation.title, locale),
                resolve(&confirmation.body, locale),
                resolve(&confirmation.label, locale),
                disabled,
                ConnectorGesture::RunCommand {
                    account: entry.key.clone(),
                    command: button.command.clone(),
                },
                locale,
                reduced_motion,
                dispatch,
                cx,
            )
        })
    });

    ConnectorAccountSectionElements {
        section,
        confirmation,
    }
}

fn copy_paragraph(text: String, color: dsh_ui_prelude::gpui::Rgba) -> Div {
    div()
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(color)
        .child(SharedString::from(text))
}

/// Render a native equivalent of the primitive Modal's centered overlay. Escape, the mask, and
/// the close button all issue the same close gesture; activation/confirmation copy comes from callers.
pub fn render_confirm_dialog(
    title: String,
    body: String,
    label: String,
    disabled: bool,
    confirm_action: ConnectorGesture,
    locale: Locale,
    reduced_motion: bool,
    dispatch: &Dispatch,
    cx: &App,
) -> dsh_ui_prelude::gpui::AnyElement {
    let p = cx.theme().palette;
    let close_for_mask = Rc::clone(dispatch);
    let close_for_escape = Rc::clone(dispatch);
    let close_for_button = Rc::clone(dispatch);
    let close_for_button_key = Rc::clone(dispatch);
    let confirm_dispatch_click = Rc::clone(dispatch);
    let confirm_dispatch_key = Rc::clone(dispatch);
    let confirm_for_click = confirm_action.clone();
    let confirm_for_key = confirm_action;

    let close_button = div()
        .id("connector-account-confirm-close")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(radius::SM))
        .text_color(p.alias_label_secondary)
        .tab_index(0)
        .cursor_pointer()
        .focus_ring(cx)
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .on_click(move |_, window, cx| {
            close_for_button(ConnectorGesture::CloseConfirmation, window, cx)
        })
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                close_for_button_key(ConnectorGesture::CloseConfirmation, window, cx);
            }
        })
        .child(icon("close-outline").size(14.0));

    let cancel = modal_ghost_button(
        "connector-account-confirm-cancel",
        locales::translate(locale, "action.cancel").to_owned(),
        ConnectorGesture::CloseConfirmation,
        dispatch,
        cx,
    );

    let mut confirm = div()
        .id("connector-account-confirm-primary")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .px(px(14.0))
        .rounded(px(radius::MD))
        .text_size(px(14.0))
        .line_height(px(22.0))
        .bg(p.alias_button_primary_fill)
        .text_color(p.alias_label_primary_foreground)
        .child(SharedString::from(label));
    if disabled {
        confirm = confirm.opacity(0.4);
    } else {
        confirm = confirm
            .tab_index(0)
            .cursor_pointer()
            .focus_ring(cx)
            .hover(move |style| style.bg(p.alias_button_primary_hover))
            .on_click(move |_, window, cx| {
                confirm_dispatch_click(ConnectorGesture::CloseConfirmation, window, cx);
                confirm_dispatch_click(confirm_for_click.clone(), window, cx);
            })
            .on_key_down(move |event, window, cx| {
                if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    confirm_dispatch_key(ConnectorGesture::CloseConfirmation, window, cx);
                    confirm_dispatch_key(confirm_for_key.clone(), window, cx);
                }
            });
    }

    let panel = div()
        .id("connector-account-confirm-panel")
        .flex()
        .flex_col()
        .gap(px(20.0))
        .w(px(380.0))
        .max_w_full()
        .pb(px(24.0))
        .overflow_hidden()
        .rounded(px(radius::PANEL))
        .bg(p.alias_bg_layer_2)
        .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_key_down(move |event, window, cx| {
            if !event.is_held && event.keystroke.key == "escape" {
                cx.stop_propagation();
                close_for_escape(ConnectorGesture::CloseConfirmation, window, cx);
            }
        })
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .pt(px(22.0))
                        .px(px(24.0))
                        .pb(px(12.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .line_height(px(24.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.alias_label_primary)
                                .child(SharedString::from(title)),
                        )
                        .child(close_button),
                )
                .child(
                    div().mt(px(8.0)).px(px(24.0)).child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(p.alias_label_primary)
                            .child(SharedString::from(body)),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .px(px(24.0))
                .child(cancel)
                .child(confirm),
        );

    entrance(
        div()
            .id("connector-account-confirm-overlay")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .bg(p.alias_bg_mask_1)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                close_for_mask(ConnectorGesture::CloseConfirmation, window, cx);
            })
            .child(panel),
        "connector-account-confirm-enter",
        reduced_motion,
    )
}

/// Render the shared detail badge, or nothing while no badge is published.
pub fn render_connector_account_badge(
    entry: Option<&ConnectorAccountEntry>,
    locale: Locale,
    cx: &App,
) -> Option<Div> {
    let entry = entry?;
    let badge = entry.display.badge.as_ref()?;
    Some(u131b::tag(
        primitive_tag_tone(badge_tone(entry.display.phase)),
        SharedString::from(resolve(badge, locale)),
        cx,
    ))
}

/// Render the activation prompt. `None` means the phase is not disconnected, exactly like the
/// source Modal's `open={phase === 'disconnected'}` returning no dialog tree.
pub fn render_connector_account_activation(
    entry: &ConnectorAccountEntry,
    linked: bool,
    locale: Locale,
    reduced_motion: bool,
    dispatch: &Dispatch,
    cx: &App,
) -> Option<dsh_ui_prelude::gpui::AnyElement> {
    if !super::presentation::activation_visible(entry.display.phase) {
        return None;
    }
    let activation = &entry.copy.activation;
    let connect_label = resolve(&activation.connect, locale);
    let action = ConnectorGesture::ConnectActivation {
        account: entry.key.clone(),
        command: entry.display.connect.clone(),
    };
    Some(render_activation_dialog(
        resolve(&activation.title, locale),
        resolve(&activation.body, locale),
        connect_label,
        !linked,
        action,
        locale,
        reduced_motion,
        dispatch,
        cx,
    ))
}

fn render_activation_dialog(
    title: String,
    body: String,
    connect_label: String,
    disabled: bool,
    connect: ConnectorGesture,
    locale: Locale,
    reduced_motion: bool,
    dispatch: &Dispatch,
    cx: &App,
) -> dsh_ui_prelude::gpui::AnyElement {
    // Geometry is identical to confirmation; only footer gestures/copy differ.
    let p = cx.theme().palette;
    let close_mask = Rc::clone(dispatch);
    let close_escape = Rc::clone(dispatch);
    let close_button_dispatch = Rc::clone(dispatch);
    let close_button_key = Rc::clone(dispatch);
    let connect_dispatch_click = Rc::clone(dispatch);
    let connect_dispatch_key = Rc::clone(dispatch);
    let connect_click = connect.clone();
    let connect_key = connect;

    let close_button = div()
        .id("connector-account-activation-close")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(radius::SM))
        .text_color(p.alias_label_secondary)
        .tab_index(0)
        .cursor_pointer()
        .focus_ring(cx)
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .on_click(move |_, window, cx| {
            close_button_dispatch(ConnectorGesture::DismissActivation, window, cx)
        })
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                close_button_key(ConnectorGesture::DismissActivation, window, cx);
            }
        })
        .child(icon("close-outline").size(14.0));

    let later = modal_ghost_button(
        "connector-account-activation-later",
        locales::translate(locale, "activation.later").to_owned(),
        ConnectorGesture::DismissActivation,
        dispatch,
        cx,
    );

    let mut connect_button = div()
        .id("connector-account-activation-connect")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .px(px(14.0))
        .rounded(px(radius::MD))
        .text_size(px(14.0))
        .line_height(px(22.0))
        .bg(p.alias_button_primary_fill)
        .text_color(p.alias_label_primary_foreground)
        .child(SharedString::from(connect_label));
    if disabled {
        connect_button = connect_button.opacity(0.4);
    } else {
        connect_button = connect_button
            .tab_index(0)
            .cursor_pointer()
            .focus_ring(cx)
            .hover(move |style| style.bg(p.alias_button_primary_hover))
            .on_click(move |_, window, cx| {
                connect_dispatch_click(connect_click.clone(), window, cx)
            })
            .on_key_down(move |event, window, cx| {
                if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    connect_dispatch_key(connect_key.clone(), window, cx);
                }
            });
    }

    let panel = div()
        .id("connector-account-activation-panel")
        .flex()
        .flex_col()
        .gap(px(20.0))
        .w(px(380.0))
        .max_w_full()
        .pb(px(24.0))
        .overflow_hidden()
        .rounded(px(radius::PANEL))
        .bg(p.alias_bg_layer_2)
        .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_key_down(move |event, window, cx| {
            if !event.is_held && event.keystroke.key == "escape" {
                cx.stop_propagation();
                close_escape(ConnectorGesture::DismissActivation, window, cx);
            }
        })
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .pt(px(22.0))
                        .px(px(24.0))
                        .pb(px(12.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .line_height(px(24.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.alias_label_primary)
                                .child(SharedString::from(title)),
                        )
                        .child(close_button),
                )
                .child(
                    div().mt(px(8.0)).px(px(24.0)).child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(p.alias_label_primary)
                            .child(SharedString::from(body)),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .px(px(24.0))
                .child(later)
                .child(connect_button),
        );

    entrance(
        div()
            .id("connector-account-activation-overlay")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .bg(p.alias_bg_mask_1)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                close_mask(ConnectorGesture::DismissActivation, window, cx);
            })
            .child(panel),
        "connector-account-activation-enter",
        reduced_motion,
    )
}

/// Render the shell-overlay outcome toast. The owner keys the mounted element by `seq` and starts
/// the [`TOAST_DONE_AFTER_MS`] dismissal timer; press input remains absent, matching the source.
pub fn render_connector_account_toast(
    notice: Option<&ConnectorAccountNotice>,
    locale: Locale,
    opacity: f32,
    cx: &App,
) -> Option<Div> {
    let notice = notice?;
    let (text, success) = match notice {
        ConnectorAccountNotice::Succeeded { text, .. } => (resolve(text, locale), true),
        ConnectorAccountNotice::ActionFailed { .. } => (
            locales::translate(locale, "notice.action-failed").to_owned(),
            false,
        ),
    };
    let leading = (!success).then(|| icon("warning-outline").size(16.0).into_any_element());
    Some(u131b::toast_body(
        text,
        success,
        leading,
        Vec::new(),
        opacity,
        cx,
    ))
}
