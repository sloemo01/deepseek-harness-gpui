//! rc.4 `FirstUseNotice`: a one-option question, not an approval. Only the
//! Host decides whether it has already been seen and when to ask for access.
use super::*;
use crate::app::{
    cua_authorize::{
        self,
        locales::{self, keys::*},
    },
    pages::Panel,
};
use dsh_ui_prelude::{Catalog, FocusRing, Locale};
use serde_json::json;
use std::sync::{Arc, OnceLock};

const ID: &str = "cua-first-use";
const ACK: &str = "Got it";
const TITLE: &str = "New feature: computer use";
const LEAD: &str = "DeepSeek Harness can now operate desktop apps for you.";
const MAC: &str = "Computer use needs the Accessibility and Screen Recording permissions. Open Plugin settings and grant them before you start.";
const REST: &str = "You will be asked to approve any app before the agent accesses it, actions run in the background whenever possible without taking over your mouse or keyboard unless you allow it, and pressing Stop in the conversation stops all operations. In Plugins → Computer use, you can turn this feature on or off and configure app permissions and preferences.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Notice {
    Standard,
    Mac,
}

/// Inspect the wire request before the more permissive question parser can
/// discard a malformed extra option, intent or call-bound wait identity.
pub(super) fn select(request: &Value) -> Option<Notice> {
    if request.get("callId").is_some() || request.pointer("/wait/callId").is_some() {
        return None;
    }
    let [item] = request.get("questions")?.as_array()?.as_slice() else {
        return None;
    };
    if item.get("id")?.as_str()? != ID
        || item.get("question")?.as_str()? != TITLE
        || item.get("intent").is_some()
        || !matches!(item.get("multiSelect"), None | Some(Value::Bool(false)))
    {
        return None;
    }
    let [option] = item.get("options")?.as_array()?.as_slice() else {
        return None;
    };
    if option.get("label")?.as_str()? != ACK {
        return None;
    }
    match item
        .get("detail")?
        .as_str()?
        .strip_prefix(LEAD)?
        .strip_prefix(' ')?
    {
        REST => Some(Notice::Standard),
        text if text.strip_prefix(MAC)?.strip_prefix(' ')? == REST => Some(Notice::Mac),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Settings,
    Acknowledge,
}

impl Notice {
    // The trailing action is emphasized. A macOS host needs system permissions
    // before use, so point to settings without requesting them here.
    fn actions(self) -> [Action; 2] {
        match self {
            Self::Standard => [Action::Settings, Action::Acknowledge],
            Self::Mac => [Action::Acknowledge, Action::Settings],
        }
    }
}

impl Action {
    fn answer(self) -> Option<Value> {
        match self {
            Self::Settings => None,
            Self::Acknowledge => Some(json!({"answers":[{"id":ID,"selected":[ACK]}]})),
        }
    }
}

fn shortcut(event: &KeyDownEvent, focused_button: Option<Action>) -> Option<Action> {
    let m = event.keystroke.modifiers;
    if event.is_held || m.control || m.alt || m.platform || m.shift {
        return None;
    }
    match event.keystroke.key.as_str() {
        "enter" => Some(focused_button.unwrap_or(Action::Acknowledge)),
        "space" => focused_button,
        _ => None,
    }
}

fn acknowledgement(locale: Locale, seconds: Option<u64>) -> SharedString {
    match seconds {
        Some(seconds) => locales::get_with(
            locale,
            FIRST_USE_ACKNOWLEDGE_COUNTDOWN,
            &[("seconds", &seconds.to_string())],
        )
        .into(),
        None => locales::get(locale, FIRST_USE_ACKNOWLEDGE).into(),
    }
}

impl Hero {
    fn first_use_action(
        &mut self,
        row_id: &str,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .current_question(row_id)
            .and_then(|row| row.first_use)
            .is_none()
        {
            return;
        }
        if let Some(answer) = action.answer() {
            if self.approvals_client_id().is_none() {
                return;
            }
            self.settle_question(row_id.to_owned(), Ok(answer), cx);
        } else {
            // The settings action leaves the question pending, including for a side chat.
            self.hold_question(row_id, cx);
            if !self.in_host(window, cx, Self::first_use_settings) {
                self.first_use_settings(window, cx);
            }
        }
    }

    fn first_use_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_panel(Panel::Plugins, window, cx);
        if let Some(page) = self.pages.plugins() {
            page.update(cx, |page, cx| page.show_computer_use(cx));
        }
    }

    pub(super) fn first_use_card(
        &self,
        row: &PendingQuestion,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let locale = cx.global::<Catalog>().locale();
        let t = |name| locales::get(locale, name);
        let p = cx.theme().palette;
        let busy = row.busy.is_some();

        let height = self
            .composer_restyle
            .as_ref()
            .and_then(|style| style.text_max_height(window.viewport_size().height.into()))
            .unwrap_or(336.);
        let column = self.column_width(window);
        let width = self
            .content_width(window)
            .min(column - 2. * super::super::composer::text_side())
            .max(0.);
        let pad = px(16.);
        let control = |action: Action, variant: ButtonVariant, cx: &mut Context<Self>| {
            let (id, label) = match action {
                Action::Settings => ("first-use-settings", t(FIRST_USE_OPEN_SETTINGS).into()),
                Action::Acknowledge => (
                    "first-use-acknowledge",
                    acknowledgement(locale, row.timeout.as_ref().and_then(Observation::seconds)),
                ),
            };
            let click = row.row_id.clone();
            let keyboard = click.clone();
            button(id, label, variant, busy, cx).when(!busy, |button| {
                button
                    .tab_index(0)
                    .focus_ring(cx)
                    .on_click(cx.listener(move |hero, _, window, cx| {
                        cx.stop_propagation();
                        hero.first_use_action(&click, action, window, cx);
                    }))
                    .on_key_down(cx.listener(move |hero, event: &KeyDownEvent, window, cx| {
                        if let Some(command) = shortcut(event, Some(action)) {
                            cx.stop_propagation();
                            hero.stop_press = None;
                            hero.first_use_action(&keyboard, command, window, cx);
                        }
                    }))
            })
        };
        static ICON: OnceLock<Arc<gpui::Image>> = OnceLock::new();
        let image = ICON.get_or_init(|| {
            Arc::new(gpui::Image::from_bytes(
                gpui::ImageFormat::Svg,
                cua_authorize::ICON_SVG.as_bytes().to_vec(),
            ))
        });
        let points = [
            (FIRST_USE_APPROVAL_LABEL, FIRST_USE_APPROVAL_BODY),
            (FIRST_USE_BACKGROUND_LABEL, FIRST_USE_BACKGROUND_BODY),
            (FIRST_USE_STOP_LABEL, FIRST_USE_STOP_BODY),
        ];
        let body = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(10.))
            .pt(px(10.))
            .px(pad)
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(p.alias_label_secondary)
            .child(t(FIRST_USE_LEAD))
            .when(row.first_use == Some(Notice::Mac), |body| {
                body.child(t(FIRST_USE_MACOS_PERMISSIONS))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(points.into_iter().map(|(label, body)| {
                        div()
                            .flex()
                            .items_start()
                            .gap(px(10.))
                            .child(
                                div()
                                    .mt(px(8.))
                                    .size(px(5.))
                                    .flex_none()
                                    .rounded_full()
                                    .bg(p.alias_label_tertiary),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.alias_label_primary)
                                            .child(t(label)),
                                    )
                                    .child(t(body)),
                            )
                    })),
            )
            .child(
                div()
                    .text_color(p.alias_label_secondary)
                    .child(t(FIRST_USE_SETTINGS_HINT)),
            );
        let feedback = row.feedback.clone().map(|f| match f {
            Feedback::Key(k) => cx.t(NS, k),
            Feedback::Text(text) => text,
        });
        let focus = row.options.clone();
        let keyboard = row.row_id.clone();
        let scroll = row.body.handle.clone();
        let [secondary, primary] = row.first_use.expect("selected notice").actions();
        let secondary = control(secondary, ButtonVariant::Outline, cx);
        let primary = control(primary, ButtonVariant::Primary, cx);
        div()
            .id("first-use-notice")
            .flex()
            .flex_col()
            .w(px(width))
            .min_h_0()
            .tab_group()
            .bg(p.specific_input_major)
            .rounded(px(radius::XL))
            .overflow_hidden()
            .shadow(cx.theme().elevation_panel(p.alias_border_l2_darkmode_thin))
            .when(!busy, |card| {
                card.on_key_down(cx.listener(move |hero, event: &KeyDownEvent, window, cx| {
                    if focus.is_focused(window)
                        && let Some(command) = shortcut(event, None)
                    {
                        cx.stop_propagation();
                        hero.stop_press = None;
                        hero.first_use_action(&keyboard, command, window, cx);
                    }
                }))
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .px(pad)
                    .pt(px(14.))
                    .gap(px(8.))
                    .child(gpui::img(image.clone()).flex_none().size(px(28.)))
                    .child(
                        div()
                            .min_w_0()
                            .text_color(p.alias_label_primary)
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(15.))
                            .line_height(px(22.))
                            .child(t(FIRST_USE_TITLE)),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_auto()
                    .min_h_0()
                    .max_h(px(height))
                    .child(
                        div()
                            .id("first-use-body")
                            .track_focus(&row.options)
                            .tab_index(0)
                            .focus_ring(cx)
                            .overflow_hidden()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .flex_auto()
                            .track_scroll(&row.body.handle)
                            .on_scroll_wheel(move |e, window, cx| {
                                wheel::scroll("first-use-body", &scroll, e, window, cx)
                            })
                            .child(body),
                    )
                    .child(
                        row.body
                            .bar
                            .always(
                                &row.body.handle,
                                cx.theme().scrollbar_thumb(Elevation::L2, false),
                                cx.theme().scrollbar_thumb(Elevation::L2, true),
                            )
                            .right_0(),
                    ),
            )
            .when_some(feedback, |card, text| {
                card.child(
                    div()
                        .px(pad)
                        .pb(px(8.))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(p.alias_state_error_primary)
                        .child(text),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap(px(8.))
                    .px(pad)
                    .py(px(14.))
                    .child(secondary)
                    .child(primary),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host_request(detail: String) -> Value {
        json!({"questions":[{"id":"cua-first-use","question":"New feature: computer use",
            "detail": detail, "options":[{"label":"Got it"}]}]})
    }

    #[test]
    fn first_use_requires_the_host_shape_before_question_normalization() {
        let request = host_request(format!("{LEAD} {REST}"));
        assert_eq!(select(&request), Some(Notice::Standard));
        let mut mac = host_request(format!("{LEAD} {MAC} {REST}"));
        mac["timeout"] = json!({"id":"mock"});
        mac["questions"][0]["multiSelect"] = json!(false);
        assert_eq!(select(&mac), Some(Notice::Mac));
        for (field, value) in [
            ("id", json!("cua-app-access")),
            ("question", json!("New feature: computer use!")),
            ("detail", json!(format!("{LEAD} {REST} "))),
            ("detail", Value::Null),
            ("multiSelect", json!(true)),
            ("intent", json!({"kind":"approval"})),
            ("intent", Value::Null),
            ("options", json!([{"label":"Allow"}])),
            ("options", json!([{"label":"Got it"},{}])),
            ("options", json!([])),
        ] {
            let mut invalid = request.clone();
            invalid["questions"][0][field] = value;
            assert_eq!(select(&invalid), None, "{field}");
        }
        let mut multiple = request.clone();
        multiple["questions"]
            .as_array_mut()
            .unwrap()
            .push(request["questions"][0].clone());
        assert_eq!(select(&multiple), None);
        let mut bound = request.clone();
        bound["wait"] = json!({"callId":"mock"});
        assert_eq!(select(&bound), None);
        let mut bound = request;
        bound["callId"] = json!("mock");
        assert_eq!(select(&bound), None);
    }

    #[test]
    fn settings_never_answers_and_the_fixed_ack_grants_nothing() {
        assert_eq!(
            Notice::Mac.actions(),
            [Action::Acknowledge, Action::Settings]
        );
        assert_eq!(
            Notice::Standard.actions(),
            [Action::Settings, Action::Acknowledge]
        );
        assert_eq!(Action::Settings.answer(), None);
        assert_eq!(
            Action::Acknowledge.answer(),
            Some(json!({"answers":[{"id":"cua-first-use","selected":["Got it"]}]}))
        );
        let mut press = KeyDownEvent {
            keystroke: gpui::Keystroke {
                key: "enter".into(),
                ..Default::default()
            },
            is_held: false,
        };
        assert_eq!(shortcut(&press, None), Some(Action::Acknowledge));
        assert_eq!(
            shortcut(&press, Some(Action::Settings)).and_then(Action::answer),
            None
        );
        press.is_held = true;
        assert_eq!(shortcut(&press, None), None);
        press.is_held = false;
        press.keystroke.modifiers.shift = true;
        assert_eq!(shortcut(&press, None), None);
        press.keystroke.modifiers.shift = false;
        press.keystroke.key = "escape".into();
        assert_eq!(shortcut(&press, None), None);
    }

    #[test]
    fn countdown_displays_zero_without_changing_the_answer() {
        for language in Locale::ALL {
            let shown = acknowledgement(language, Some(0));
            assert!(shown.contains('0'));
            assert!(!shown.contains("{seconds}"));
            assert_eq!(
                acknowledgement(language, None).as_ref(),
                locales::get(language, FIRST_USE_ACKNOWLEDGE)
            );
        }
        assert_eq!(acknowledgement(Locale::En, Some(0)).as_ref(), "Got it (0s)");
        assert_ne!(acknowledgement(Locale::Zh, None).as_ref(), ACK);
    }
}
