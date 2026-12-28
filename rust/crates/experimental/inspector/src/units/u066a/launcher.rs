//! Window-local capture metadata only. The source adapter answers `List`,
//! forwards subscription snapshots and persists `Viewed` outside the view.
use super::{InspectorLocale, launcher_locales::text};
use dsh_ui_prelude::{
    ActiveTheme,
    gpui::{
        Context, EventEmitter, FocusHandle, FontWeight, KeyDownEvent, SharedString, Window, div,
        prelude::*, px,
    },
    hint::{Side, hint},
    icon,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, rc::Rc};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StallProfileSummary {
    pub id: String,
    pub captured_at: u64,
    pub duration_ms: f64,
}
impl StallProfileSummary {
    fn identity(&self) -> String {
        format!("{}:{}", self.id, self.captured_at)
    }
}

/// The adapter supplies local wall-clock parts, not a browser-locale string.
#[derive(Clone, Copy)]
pub struct CaptureTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub today: bool,
}
impl CaptureTime {
    pub fn label(self, locale: InspectorLocale) -> String {
        let time = text(locale, "time")
            .replace("{hour}", &format!("{:02}", self.hour))
            .replace("{minute}", &format!("{:02}", self.minute))
            .replace("{second}", &format!("{:02}", self.second));
        if self.today {
            return time;
        }
        let date = text(locale, "date")
            .replace("{year}", &self.year.to_string())
            .replace("{month}", &format!("{:02}", self.month))
            .replace("{day}", &format!("{:02}", self.day));
        text(locale, "capturedAt")
            .replace("{date}", &date)
            .replace("{time}", &time)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum LauncherEvent {
    List(u64),
    Viewed(String),
    OpenPanel(Option<StallProfileSummary>),
}
#[derive(Default)]
enum Menu {
    #[default]
    Closed,
    Loading,
    Failed,
    Ready(Vec<StallProfileSummary>),
}
#[derive(Default)]
struct Captures {
    generation: u64,
    menu: Menu,
    latest: Vec<StallProfileSummary>,
    viewed: BTreeSet<String>,
    received: bool,
}
impl Captures {
    fn restore(raw: &str) -> Self {
        Self {
            viewed: serde_json::from_str(raw).unwrap_or_default(),
            ..Self::default()
        }
    }
    fn unread(&self) -> usize {
        self.latest
            .iter()
            .filter(|p| !self.viewed.contains(&p.identity()))
            .count()
    }
    fn retain(&mut self) -> String {
        self.viewed
            .retain(|v| self.latest.iter().any(|p| p.identity() == *v));
        serde_json::to_string(&self.viewed).expect("string set")
    }
    fn snapshot(&mut self, profiles: Vec<StallProfileSummary>) -> Option<String> {
        self.latest = profiles;
        self.received |= !self.latest.is_empty();
        self.received.then(|| self.retain())
    }
    fn request(&mut self) -> u64 {
        self.generation += 1;
        self.menu = Menu::Loading;
        self.generation
    }
    fn settle(
        &mut self,
        generation: u64,
        answer: Result<Vec<StallProfileSummary>, ()>,
    ) -> Option<String> {
        if self.generation != generation || !matches!(self.menu, Menu::Loading) {
            return None;
        }
        let Ok(mut profiles) = answer else {
            self.menu = Menu::Failed;
            return None;
        };
        self.viewed
            .extend(profiles.iter().map(StallProfileSummary::identity));
        profiles.reverse();
        self.menu = Menu::Ready(profiles);
        Some(self.retain())
    }
}
/// Mount only when a connected Inspector source can handle the events.
pub struct InspectorLauncher {
    pub locale: InspectorLocale,
    captures: Captures,
    focus: FocusHandle,
    calendar: Rc<dyn Fn(u64) -> CaptureTime>,
}
impl EventEmitter<LauncherEvent> for InspectorLauncher {}
impl InspectorLauncher {
    pub fn new(
        locale: InspectorLocale,
        viewed: &str,
        calendar: Rc<dyn Fn(u64) -> CaptureTime>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            locale,
            captures: Captures::restore(viewed),
            focus: cx.focus_handle(),
            calendar,
        }
    }
    pub fn snapshot(&mut self, profiles: Vec<StallProfileSummary>, cx: &mut Context<Self>) {
        if let Some(data) = self.captures.snapshot(profiles) {
            cx.emit(LauncherEvent::Viewed(data));
        }
        cx.notify();
    }
    pub fn settle(
        &mut self,
        generation: u64,
        result: Result<Vec<StallProfileSummary>, ()>,
        cx: &mut Context<Self>,
    ) {
        if let Some(data) = self.captures.settle(generation, result) {
            cx.emit(LauncherEvent::Viewed(data));
        }
        cx.notify();
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        cx.emit(LauncherEvent::List(self.captures.request()));
        cx.notify();
    }
    fn open(
        &mut self,
        p: Option<StallProfileSummary>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.captures.menu = Menu::Closed;
        window.focus(&self.focus);
        cx.emit(LauncherEvent::OpenPanel(p));
        cx.notify();
    }
}
impl Render for InspectorLauncher {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let locale = self.locale;
        let t = |id: &str| text(locale, id);
        let count = self.captures.unread();
        let title = if count > 0 {
            t("launcherUnread").replace("{count}", &count.to_string())
        } else {
            t("launcher").into()
        };
        let trigger = div()
            .id("inspector-launcher")
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .size(px(34.))
            .rounded(px(100.))
            .bg(p.alias_button_floating_fill)
            .shadow(cx.theme().elevation_panel(p.alias_border_l3))
            .cursor_pointer()
            .hover(move |s| s.bg(p.alias_button_floating_hover))
            .child(icon("gauge-outline").size(16.).color(p.alias_label_primary))
            .child(hint("inspector-launcher-label", title, Side::Top))
            .when(count > 0, |el| {
                el.child(
                    div()
                        .absolute()
                        .right(px(-4.))
                        .top(px(-4.))
                        .flex()
                        .justify_center()
                        .items_center()
                        .min_w(px(18.))
                        .h(px(18.))
                        .px(px(4.))
                        .rounded(px(99.))
                        .bg(p.alias_state_error_primary)
                        .text_color(p.alias_label_primary_foreground)
                        .text_size(px(11.))
                        .line_height(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(if count > 99 {
                            "99+".to_owned()
                        } else {
                            count.to_string()
                        }),
                )
            })
            .on_click(cx.listener(|this, _, window, cx| {
                window.focus(&this.focus);
                if matches!(this.captures.menu, Menu::Closed) {
                    this.refresh(cx);
                } else {
                    this.captures.menu = Menu::Closed;
                    cx.notify();
                }
            }));
        let root = div()
            .id("inspector-launcher-root")
            .absolute()
            .bottom(px(16.))
            .right(px(16.))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(8.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && !matches!(this.captures.menu, Menu::Closed) {
                    this.captures.menu = Menu::Closed;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if !matches!(this.captures.menu, Menu::Closed) {
                    this.captures.menu = Menu::Closed;
                    cx.notify();
                }
            }));
        if matches!(self.captures.menu, Menu::Closed) {
            return root.child(trigger);
        }
        let mut menu = div()
            .flex()
            .flex_col()
            .min_w(px(260.))
            .p(px(6.))
            .rounded(px(10.))
            .bg(p.alias_bg_layer_1)
            .shadow(cx.theme().elevation_panel(p.alias_border_l3))
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .p(px(6.))
                    .text_color(p.alias_label_tertiary)
                    .child(t("heading")),
            );
        let item = |id: SharedString| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        };
        let mut list = div()
            .id("inspector-captures")
            .flex()
            .flex_col()
            .max_h(px(280.))
            .overflow_y_scroll();
        match &self.captures.menu {
            Menu::Ready(profiles) if !profiles.is_empty() => {
                for profile in profiles {
                    let capture = profile.clone();
                    list = list.child(
                        item(profile.identity().into())
                            .justify_between()
                            .flex_none()
                            .child((self.calendar)(profile.captured_at).label(locale))
                            .child(div().text_color(p.alias_label_tertiary).child(format!(
                                "{:.0} {}",
                                profile.duration_ms.round(),
                                t("milliseconds")
                            )))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open(Some(capture.clone()), window, cx)
                            })),
                    );
                }
            }
            phase => {
                list = list.child(div().p(px(6.)).text_color(p.alias_label_tertiary).child(t(
                    match phase {
                        Menu::Loading => "loading",
                        Menu::Failed => "failed",
                        _ => "empty",
                    },
                )))
            }
        }
        menu = menu
            .child(list)
            .child(
                item("refresh-captures".into())
                    .child(icon("refresh-outline").size(14.))
                    .child(t("refresh"))
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
            .child(
                item("open-inspector".into())
                    .child(icon("inspect-outline").size(14.))
                    .child(t("openPanel"))
                    .on_click(cx.listener(|this, _, window, cx| this.open(None, window, cx))),
            );
        root.child(menu).child(trigger)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn capture(at: u64) -> StallProfileSummary {
        StallProfileSummary {
            id: "1".into(),
            captured_at: at,
            duration_ms: 120.5,
        }
    }
    #[test]
    fn viewed_identity_survives_initial_empty_but_not_eviction_or_id_reuse() {
        let mut state = Captures::restore(r#"["1:10"]"#);
        assert!(state.snapshot(vec![]).is_none());
        state.snapshot(vec![capture(10)]);
        assert_eq!(state.unread(), 0);
        state.snapshot(vec![capture(11)]);
        assert_eq!(state.unread(), 1);
        let id = state.request();
        assert_eq!(
            state.settle(id, Ok(vec![capture(11)])).unwrap(),
            r#"["1:11"]"#
        );
        assert_eq!(state.unread(), 0);
        assert_eq!(state.snapshot(vec![]).unwrap(), "[]");
    }
    #[test]
    fn late_reads_dont_mark_new_items_viewed_or_reopen_the_menu() {
        let mut state = Captures::restore("invalid");
        state.snapshot(vec![capture(1), capture(2), capture(3)]);
        let a = state.request();
        let b = state.request();
        assert!(state.settle(a, Ok(vec![capture(3)])).is_none());
        state.settle(b, Err(()));
        assert!(matches!(state.menu, Menu::Failed));
        assert_eq!(state.unread(), 3);
        let c = state.request();
        state.settle(c, Ok(vec![capture(1), capture(2)]));
        assert_eq!(state.unread(), 1);
        assert!(matches!(&state.menu,Menu::Ready(p) if p[0].captured_at==2));
        let d = state.request();
        state.menu = Menu::Closed;
        assert!(state.settle(d, Ok(vec![capture(3)])).is_none());
        assert_eq!(state.unread(), 1);
    }
    #[test]
    fn date_order_uses_application_locale() {
        let at = CaptureTime {
            year: 2026,
            month: 3,
            day: 5,
            hour: 9,
            minute: 7,
            second: 8,
            today: false,
        };
        assert_eq!(at.label(InspectorLocale::En), "2026-03-05 09:07:08");
        assert_eq!(at.label(InspectorLocale::De), "05.03.2026 09:07:08");
        assert_eq!(
            CaptureTime { today: true, ..at }.label(InspectorLocale::Zh),
            "09:07:08"
        );
    }
}
