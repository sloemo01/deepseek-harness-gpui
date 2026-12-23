//! An account's section, status, badge and dialogs. Handlers retain a button's
//! position, never an operation or an authorization URL.
use std::rc::Rc;

use dsh_client_ui_primitives::units::{
    u131a::render::{ModalProps, modal},
    u131b::{StateDotAppearance, StateDotState, state_dot},
    u146c::{ButtonSize, ButtonVariant, TagTone, button, tag},
};
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale};
use gpui::{AnyElement, App, Div, ElementId, FontWeight, Stateful, Window, div, prelude::*, px};

use super::{Button, Confirmation, Entry, Phase, Variant, t};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ButtonId {
    Main(usize),
    Note(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Click(ButtonId),
    Confirm,
    Dismiss,
    Connect,
}

pub(super) type Dispatch = Rc<dyn Fn(Action, &mut Window, &mut App)>;

fn colors(phase: &Phase) -> (StateDotState, TagTone) {
    match phase {
        Phase::Checking => (StateDotState::Ongoing, TagTone::Outline),
        Phase::Connecting => (StateDotState::Ongoing, TagTone::Info),
        Phase::Connected => (StateDotState::Done, TagTone::Success),
        Phase::Disconnected => (StateDotState::Idle, TagTone::Outline),
        Phase::Unavailable => (StateDotState::Warning, TagTone::Warning),
    }
}

fn label(text: &str) -> Div {
    div()
        .min_w_0()
        .text_size(px(13.))
        .line_height(px(20.))
        .child(text.to_owned())
}

fn status_row(entry: &Entry, locale: Locale, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .min_w_0()
        .gap(px(8.))
        .child(state_dot(
            colors(&entry.display.phase).0,
            None,
            StateDotAppearance::Dot,
            crate::platform::reduced_motion(),
            "account-state",
            cx,
        ))
        .child(
            label(entry.display.status.resolve(locale))
                .flex_1()
                .text_color(cx.theme().palette.alias_label_primary),
        )
}

pub(super) fn status(entry: &Entry, locale: Locale, cx: &App) -> AnyElement {
    status_row(entry, locale, cx).into_any_element()
}

pub(super) fn badge(entry: &Entry, locale: Locale, cx: &App) -> Option<AnyElement> {
    let text = entry.display.badge.as_ref()?.resolve(locale);
    (!text.trim().is_empty())
        .then(|| tag(colors(&entry.display.phase).1, text.to_owned(), cx).into_any_element())
}

#[allow(clippy::too_many_arguments)]
fn control(
    id: impl Into<ElementId>,
    text: &str,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    dispatch: &Dispatch,
    action: Action,
    cx: &App,
) -> Stateful<Div> {
    let click = dispatch.clone();
    let disabled = disabled || text.trim().is_empty();
    let element = button(
        id,
        text.to_owned(),
        variant,
        size,
        None,
        disabled,
        Some(Rc::new(move |window, cx| click(action, window, cx))),
        cx,
    )
    .debug_selector(move || match action {
        Action::Click(ButtonId::Main(i)) => format!("account-main-{i}"),
        Action::Click(ButtonId::Note(i)) => format!("account-note-{i}"),
        Action::Confirm => "account-accept".into(),
        Action::Dismiss => "account-dismiss".into(),
        Action::Connect => "account-connect".into(),
    });
    if disabled {
        return element;
    }
    let dispatch = dispatch.clone();
    element
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                dispatch(action, window, cx);
            }
        })
}

fn account_button(
    item: &Button,
    id: ButtonId,
    disabled: bool,
    dispatch: &Dispatch,
    locale: Locale,
    cx: &App,
) -> Option<AnyElement> {
    let text = item.label.resolve(locale);
    if text.trim().is_empty() {
        return None;
    }
    let variant = match &item.variant {
        Some(Variant::Primary) => ButtonVariant::Primary,
        Some(Variant::Ghost) => ButtonVariant::Ghost,
        None => ButtonVariant::Outline,
    };
    let element_id = match id {
        ButtonId::Main(index) => ("account-main", index),
        ButtonId::Note(index) => ("account-note", index),
    };
    let invalid = item.confirm.as_ref().is_some_and(|q| {
        [
            q.title.resolve(locale),
            q.body.resolve(locale),
            q.label.resolve(locale),
        ]
        .iter()
        .any(|s| s.trim().is_empty())
    });
    Some(
        control(
            element_id,
            text,
            variant,
            ButtonSize::Sm,
            disabled || invalid,
            dispatch,
            Action::Click(id),
            cx,
        )
        .into_any_element(),
    )
}

pub(super) fn section(
    entry: &Entry,
    disabled: bool,
    dispatch: Dispatch,
    locale: Locale,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let display = &entry.display;
    let actions = display
        .buttons
        .iter()
        .enumerate()
        .filter_map(|(i, b)| account_button(b, ButtonId::Main(i), disabled, &dispatch, locale, cx))
        .collect::<Vec<_>>();
    let status = status_row(entry, locale, cx)
        .flex_wrap()
        .min_h(px(28.))
        .when(!actions.is_empty(), |row| {
            row.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .ml_auto()
                    .children(actions),
            )
        });
    let mut root = div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(8.))
        .text_color(p.alias_label_primary)
        .child(
            div()
                .mb(px(4.))
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .child(entry.copy.title.resolve(locale).to_owned()),
        )
        .child(status);
    if let Some(detail) = &display.detail {
        root = root.child(label(detail.resolve(locale)).text_color(p.alias_label_secondary));
    }
    for (index, note) in display.notes.iter().enumerate() {
        let action = note.button.as_ref().and_then(|b| {
            account_button(b, ButtonId::Note(index), disabled, &dispatch, locale, cx)
        });
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .min_h(px(28.))
                .gap(px(8.))
                .child(
                    label(note.text.resolve(locale))
                        .text_color(p.alias_label_secondary)
                        .flex_1(),
                )
                .children(action),
        );
    }
    if let Some(failure) = &display.failure {
        let failed = |text: &str| label(text).text_color(p.alias_state_error_primary);
        root = root.child(failed(failure.text.resolve(locale)));
        if !failure.details.is_empty() {
            let details = failure.details.join(" · ");
            let text = t(locale, "failure.details").replace("{details}", &details);
            root = root.child(failed(&text));
        }
    }
    root.child(label(entry.copy.hint.resolve(locale)).text_color(p.alias_label_tertiary))
        .into_any_element()
}

struct Question<'a> {
    title: &'a str,
    body: &'a str,
    accept: &'a str,
    dismiss: &'static str,
    action: Action,
}

fn dialog(
    question: Question<'_>,
    disabled: bool,
    dispatch: Dispatch,
    locale: Locale,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if [question.title, question.body, question.accept]
        .iter()
        .any(|s| s.trim().is_empty())
    {
        return None;
    }
    // Focus the dialog on mount, not a destructive action. The shared modal
    // handles Escape, scrim clicks and the close button through the same callback.
    let focus = window.use_keyed_state("connector-account-dialog", cx, |window, cx| {
        let handle = cx.focus_handle();
        handle.focus(window);
        handle
    });
    let footer = div()
        .flex()
        .gap(px(8.))
        .child(control(
            "account-dismiss",
            t(locale, question.dismiss),
            ButtonVariant::Ghost,
            ButtonSize::Md,
            false,
            &dispatch,
            Action::Dismiss,
            cx,
        ))
        .child(control(
            "account-confirm",
            question.accept,
            ButtonVariant::Primary,
            ButtonSize::Md,
            disabled,
            &dispatch,
            question.action,
            cx,
        ));
    let props = ModalProps {
        title: question.title.to_owned(),
        description: Some(question.body.to_owned()),
        close_label: Some(t(locale, "close").to_owned()),
        ..Default::default()
    };
    Some(
        modal(
            &props,
            None,
            Some(footer.into_any_element()),
            Rc::new(move |window, cx| dispatch(Action::Dismiss, window, cx)),
            cx,
        )
        .track_focus(focus.read(cx))
        .tab_group()
        .into_any_element(),
    )
}

pub(super) fn confirm(
    question: &Confirmation,
    disabled: bool,
    dispatch: Dispatch,
    locale: Locale,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    dialog(
        Question {
            title: question.title.resolve(locale),
            body: question.body.resolve(locale),
            accept: question.label.resolve(locale),
            dismiss: "action.cancel",
            action: Action::Confirm,
        },
        disabled,
        dispatch,
        locale,
        window,
        cx,
    )
}

pub(super) fn activation(
    entry: &Entry,
    disabled: bool,
    dispatch: Dispatch,
    locale: Locale,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if !matches!(entry.display.phase, Phase::Disconnected) {
        return None;
    }
    let q = &entry.copy.activation;
    dialog(
        Question {
            title: q.title.resolve(locale),
            body: q.body.resolve(locale),
            accept: q.connect.resolve(locale),
            dismiss: "activation.later",
            action: Action::Connect,
        },
        disabled,
        dispatch,
        locale,
        window,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, Render, TestAppContext};
    use serde_json::json;
    use std::cell::RefCell;

    #[test]
    fn account_colors_distinguish_waiting_connected_and_unavailable() {
        use StateDotState::*;
        assert_eq!(colors(&Phase::Checking), (Ongoing, TagTone::Outline));
        assert_eq!(colors(&Phase::Connecting), (Ongoing, TagTone::Info));
        assert_eq!(colors(&Phase::Connected), (Done, TagTone::Success));
        assert_eq!(colors(&Phase::Disconnected), (Idle, TagTone::Outline));
        assert_eq!(colors(&Phase::Unavailable), (Warning, TagTone::Warning));
    }

    // A fake presentation and an in-memory gesture recorder. No Host or
    // transport is mounted, even when clicking a button labelled Connect.
    fn example() -> Entry {
        serde_json::from_value(json!({
            "key":"sample",
            "copy":{"title":"Sample service","hint":"Shared", "activation":{
                "title":"Welcome", "body":"Connect this service?", "connect":"Connect"}},
            "display":{
                "phase":"disconnected","status":"Offline", "buttons":[
                    {"label":"Retry", "command":{"kind":"start","operation":"retry"}},
                    {"label":"", "command":{"kind":"start","operation":"retry"}}
                ],"notes":[{"text":"First"},{"text":"Second","button":{
                    "label":"Sign out","command":{"kind":"start","operation":"sign-out"},
                    "confirm":{"title":"Sign out?","body":"Remove this connection?","label":"Remove"}
                }}]
            }
        })).unwrap()
    }
    struct Example {
        entry: Entry,
        actions: Rc<RefCell<Vec<Action>>>,
        prompt: Option<Action>,
        disabled: bool,
    }
    impl Render for Example {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let actions = self.actions.clone();
            let dispatch: Dispatch = Rc::new(move |action, _, _| actions.borrow_mut().push(action));
            let mut root = div().size_full().child(section(
                &self.entry,
                self.disabled,
                dispatch.clone(),
                Locale::En,
                cx,
            ));
            let modal = match self.prompt {
                Some(Action::Confirm) => confirm(
                    self.entry.display.notes[1]
                        .button
                        .as_ref()
                        .and_then(|button| button.confirm.as_ref())
                        .unwrap(),
                    self.disabled,
                    dispatch,
                    Locale::En,
                    window,
                    cx,
                ),
                Some(Action::Connect) => {
                    activation(&self.entry, self.disabled, dispatch, Locale::En, window, cx)
                }
                _ => None,
            };
            root = root.children(modal);
            root
        }
    }
    fn init(cx: &mut TestAppContext) {
        cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, Locale::En));
    }
    #[gpui::test]
    fn account_actions_preserve_note_index_and_disable_duplicate_submissions(
        cx: &mut TestAppContext,
    ) {
        init(cx);
        let actions = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, _| Example {
            entry: example(),
            actions: actions.clone(),
            prompt: None,
            disabled: false,
        });
        assert!(cx.debug_bounds("account-main-1").is_none());
        let note = cx.debug_bounds("account-note-1").unwrap();
        cx.simulate_click(note.center(), gpui::Modifiers::default());
        assert!(actions.borrow().as_slice() == [Action::Click(ButtonId::Note(1))]);
        view.update(cx, |view, cx| {
            view.disabled = true;
            cx.notify();
        });
        cx.run_until_parked();
        let retry = cx.debug_bounds("account-main-0").unwrap();
        cx.simulate_click(retry.center(), gpui::Modifiers::default());
        assert_eq!(actions.borrow().len(), 1);
    }
    #[gpui::test]
    fn a_confirmation_escapes_and_a_connected_account_has_no_prompt(cx: &mut TestAppContext) {
        init(cx);
        let actions = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, _| Example {
            entry: example(),
            actions: actions.clone(),
            prompt: Some(Action::Confirm),
            disabled: false,
        });
        cx.simulate_keystrokes("escape");
        assert!(actions.borrow().as_slice() == [Action::Dismiss]);
        view.update(cx, |view, cx| {
            assert!(badge(&view.entry, Locale::En, cx).is_none());
            view.prompt = Some(Action::Connect);
            view.entry.display.phase = Phase::Connected;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("account-connect").is_none());
    }
}
