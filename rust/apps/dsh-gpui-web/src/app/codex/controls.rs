//! Cards, rows and controls of the subscription pages. Sizes follow the final
//! `.codexFlat` rules of client-styles.js: 1px frame with 12px corners, 52px
//! rows, 32px controls with 10px corners, and a hairline under every row but
//! the last.
use dsh_ui_prelude::morph::morph;
use dsh_ui_prelude::menu_style::MenuStyle;
use super::{
    super::{Hero, menu},
    settings::{FIELDS, State},
    t,
};
use dsh_client_ui_primitives::units::u129a::{ButtonKind, ButtonSize, button, switch};
use dsh_ui_prelude::{
    ActiveTheme,
    hint::{Side, hint},
    icons::icon,
};
use gpui::{
    AnyElement, App, Context, Corner, Div, FontWeight, SharedString, Stateful, WeakEntity, Window,
    anchored, deferred, div, point, prelude::*, px,
};
use serde_json::{Value, json};

/// One dropdown choice: its text, whether it is the saved one, and the request
/// it sends.
#[derive(Default)]
pub(super) struct Choice {
    pub label: String,
    /// Shown but not offered.
    pub disabled: bool,
    /// Whether a line sets this choice apart from the next.
    pub divided: bool,
    /// A second line under the label; empty for none.
    pub detail: String,
    pub selected: bool,
    pub method: &'static str,
    pub payload: Value,
}

/// Borrowed view of the settings state the pages draw from.
pub(super) struct Ui<'a> {
    pub s: &'a State,
    pub owner: WeakEntity<Hero>,
    pub cx: &'a App,
}

/// The card of the pages for Codex and Claude Code.
pub(crate) fn frame(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .mb(px(8.))
        .px(px(16.))
        .py(px(2.))
        .border_1()
        .border_color(cx.theme().palette.alias_border_l2)
        .rounded(px(12.))
}

/// The button on those cards; without an action it is disabled.
pub(crate) fn plain_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    action: Option<impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static>,
    cx: &App,
) -> Stateful<Div> {
    button(id.into(), ButtonKind::Outline, ButtonSize::Small, label.into(), action, cx)
        .h(px(32.))
        .px(px(12.))
        .rounded(px(10.))
        .text_size(px(13.))
}

pub(super) fn heading(label: &str) -> Div {
    div()
        .mt(px(10.))
        .mb(px(2.))
        .text_size(px(14.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .child(label.to_owned())
}

impl Ui<'_> {
    pub fn t(&self, key: &'static str) -> &'static str {
        t(self.cx, key)
    }

    /// Whether the host reports this preference, and so implements it.
    pub fn has(&self, field: &str) -> bool {
        self.s.prefs.get(field).is_some()
    }

    pub fn on(&self, field: &str) -> bool {
        match &self.s.prefs[field] {
            Value::Bool(on) => *on,
            Value::String(value) => !matches!(value.as_str(), "off" | ""),
            _ => false,
        }
    }

    pub fn frame(&self) -> Div {
        frame(self.cx)
    }

    pub fn card(&self, title: Option<&str>, rows: Vec<Div>) -> AnyElement {
        if rows.is_empty() {
            return div().into_any_element();
        }
        let line = self.cx.theme().palette.alias_border_l2;
        let last = rows.len() - 1;
        self.frame()
            .children(title.map(heading))
            .children(rows.into_iter().enumerate().map(|(index, row)| {
                row.when(index != last, |row| row.border_b_1().border_color(line))
            }))
            .into_any_element()
    }

    /// Label column. `help` opens as a tooltip on the label; `note` stays visible.
    pub fn copy(
        &self,
        id: &str,
        label: &str,
        beta: bool,
        help: Option<&str>,
        note: Option<String>,
    ) -> Div {
        let p = self.cx.theme().palette;
        let mut text = div()
            .relative()
            .flex()
            .max_w_full()
            .items_center()
            .gap(px(6.))
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(p.alias_label_primary)
            .child(div().min_w_0().child(label.to_owned()))
            .when(beta, |row| row.child(self.beta()));
        if let Some(help) = help {
            text = text.child(
                hint(format!("codex-help-{id}"), help.to_owned(), Side::Bottom)
                    .delay(300)
                    .max_width(360.)
                    .live(),
            );
        }
        div()
            .flex()
            .flex_col()
            .items_start()
            .flex_grow()
            .flex_shrink()
            .flex_basis(px(240.))
            .min_w_0()
            .child(text)
            .children(note.map(|note| self.note(note)))
    }

    pub fn note(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(self.cx.theme().palette.alias_label_tertiary)
            .child(text.into())
    }

    fn beta(&self) -> Div {
        let p = self.cx.theme().palette;
        div()
            .flex()
            .items_center()
            .h(px(16.))
            .px(px(6.))
            .rounded_full()
            .bg(p.alias_bg_module_platform)
            .text_color(p.alias_label_tertiary)
            .text_size(px(10.))
            .font_weight(FontWeight::MEDIUM)
            .child(self.t("quickQuotaBeta"))
    }

    pub fn row(&self, copy: Div, control: impl IntoElement) -> Div {
        div()
            .flex()
            .flex_wrap()
            .flex_none()
            .items_center()
            .justify_between()
            .gap_x(px(16.))
            .gap_y(px(6.))
            .min_h(px(52.))
            .py(px(8.))
            .child(copy)
            .child(control)
    }

    /// The segmented choice row of one preference.
    pub fn choice_row(
        &self,
        field: &'static str,
        title: &'static str,
        help: Option<&'static str>,
        note: Option<String>,
        beta: bool,
        enabled: bool,
    ) -> Div {
        self.row(
            self.copy(field, self.t(title), beta, help.map(|key| self.t(key)), note),
            self.segments(field, enabled),
        )
    }

    pub fn segments(&self, field: &'static str, enabled: bool) -> Div {
        self.segments_where(field, |_| enabled)
    }

    /// Segments of which only some can be chosen.
    pub fn segments_where(&self, field: &'static str, offered: impl Fn(&str) -> bool) -> Div {
        let p = self.cx.theme().palette;
        let saved = &self.s.prefs[field];
        let options = FIELDS
            .iter()
            .find(|(name, ..)| *name == field)
            .map_or(&[][..], |(.., options)| *options);
        let mut group = div()
            .flex()
            .flex_wrap()
            .flex_none()
            .max_w_full()
            .items_center()
            .gap(px(2.))
            .p(px(2.))
            .min_h(px(32.))
            .rounded(px(10.))
            .bg(p.alias_bg_module_platform);
        for &(value, key) in options {
            if value == "ultrafast"
                && saved != value
                && self.s.catalog["ultrafastModels"]
                    .as_array()
                    .is_none_or(Vec::is_empty)
            {
                continue;
            }
            let enabled = offered(value) && !self.s.prefs.is_null();
            let selected =
                saved == value || saved.as_u64().is_some_and(|n| n.to_string() == value);
            let payload = if field == "streamIdleTimeoutMinutes" {
                json!(value.parse::<u64>().ok())
            } else {
                json!(value)
            };
            let owner = self.owner.clone();
            group = group.child(
                div()
                    .id(SharedString::from(format!("codex-{field}-{value}")))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(3.))
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .text_size(px(13.))
                    .whitespace_nowrap()
                    .text_color(p.alias_label_tertiary)
                    .when(selected, |item| {
                        item.bg(p.alias_bg_layer_2)
                            .text_color(p.alias_label_primary)
                            .border_1()
                            .border_color(p.alias_border_l3)
                    })
                    .child(self.t(key))
                    .when(field == "quickQuotaMode" && value == "forecast", |item| {
                        item.child(
                            div()
                                .text_size(px(9.))
                                .text_color(p.alias_label_tertiary)
                                .child(self.t("quickQuotaBeta")),
                        )
                    })
                    .when(!enabled, |item| item.opacity(0.5))
                    .when(enabled && !selected, |item| {
                        item.cursor_pointer().on_click(move |_, window, cx| {
                            let patch = json!({"patch":{(field):payload}});
                            let _ = owner.update(cx, |hero, cx| {
                                hero.save_subscription(patch, window, cx);
                            });
                        })
                    }),
            );
        }
        group
    }

    /// A switch that saves `patch(next)`.
    pub fn toggle(
        &self,
        id: impl std::fmt::Display,
        checked: bool,
        enabled: bool,
        patch: impl Fn(bool) -> Value + 'static,
    ) -> Stateful<Div> {
        let owner = self.owner.clone();
        let live = enabled && !self.s.prefs.is_null();
        switch(
            SharedString::from(format!("codex-switch-{id}")),
            checked,
            live.then_some(move |next: bool, window: &mut Window, cx: &mut App| {
                let patch = json!({"patch":patch(next)});
                let _ = owner.update(cx, |hero, cx| hero.save_subscription(patch, window, cx));
            }),
            self.cx,
        )
    }

    /// Title, live state sentence and switch of one boolean preference.
    pub fn switch_row(
        &self,
        field: &'static str,
        title: &'static str,
        help: &'static str,
        note: &'static str,
    ) -> Div {
        self.row(
            self.copy(
                field,
                self.t(title),
                false,
                Some(self.t(help)),
                Some(self.t(note).into()),
            ),
            self.toggle(field, self.on(field), true, move |next| json!({(field):next})),
        )
    }

    pub fn dropdown(
        &self,
        id: impl Into<SharedString>,
        value: &str,
        choices: Vec<Choice>,
    ) -> Div {
        let id: SharedString = id.into();
        let target = id.clone();
        let p = self.cx.theme().palette;
        let open = self.s.expanded == id.as_ref();
        let enabled = !choices.is_empty();
        let owner = self.owner.clone();
        let trigger = div()
            .id(id.clone())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .h(px(32.))
            .min_w(px(108.))
            .max_w(px(300.))
            .px(px(12.))
            .rounded(px(10.))
            .bg(p.alias_bg_module_platform)
            .text_size(px(13.))
            .child(div().min_w_0().truncate().child(morph(format!("{id}-value"), value.to_owned())))
            .child(
                crate::app::motion::turning_chevron(&id, open, 180, 14., p.alias_label_tertiary),
            )
            .when(!enabled, |row| row.opacity(0.5))
            .when(enabled, |row| {
                row.cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |event, _, cx| {
                        if crate::app::press::closed_by(&target, event) {
                            return;
                        }
                        let _ = owner.update(cx, |hero, cx| {
                            hero.subscription.expanded =
                                if open { String::new() } else { target.to_string() };
                            cx.notify();
                        });
                    })
            });
        let mut field = div().relative().flex_none().child(trigger);
        if open {
            field = field.child(
                div().absolute().top_0().right_0().child(
                    deferred(
                        anchored()
                            .anchor(Corner::TopRight)
                            .offset(point(px(0.), px(36.)))
                            .snap_to_window_with_margin(px(12.))
                            .child(crate::app::motion::menu(format!("{id}-menu"), self.options(id, choices))),
                    )
                    .with_priority(2),
                ),
            );
        }
        field
    }

    fn options(&self, id: SharedString, choices: Vec<Choice>) -> AnyElement {
        let p = self.cx.theme().palette;
        let closing = self.owner.clone();
        menu::card(self.cx)
            .id(SharedString::from(format!("{id}-menu")))
            .min_w(px(180.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(move |event, _, cx| {
                let _ = closing.update(cx, |hero, cx| {
                    if hero.subscription.expanded == id.as_ref() {
                        crate::app::press::dismissed(id.clone(), event.position);
                        hero.subscription.expanded.clear();
                        cx.notify();
                    }
                });
            })
            .children(choices.into_iter().enumerate().map(|(index, choice)| {
                let owner = self.owner.clone();
                let Choice {
                    label,
                    disabled,
                    divided,
                    detail,
                    selected,
                    method,
                    payload,
                } = choice;
                let row = div()
                    .id(("codex-option", index))
                    .menu_row()
                    .justify_between()
                    .py(px(if detail.is_empty() { 0. } else { 6. }))
                    .map(|row| {
                        if detail.is_empty() {
                            row.whitespace_nowrap().child(label)
                        } else {
                            row.child(div().w(px(240.)).child(label).child(self.note(detail)))
                        }
                    })
                    .when(selected, |row| {
                        row.child(icon("check-outline").size(14.).color(p.alias_label_primary))
                    })
                    .when(disabled, |row| row.opacity(0.5))
                    .when(!disabled, |row| {
                        row.cursor_pointer()
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .on_click(move |_, window, cx| {
                                let _ = owner.update(cx, |hero, cx| {
                                    hero.subscription.expanded.clear();
                                    cx.notify();
                                    if !method.is_empty() {
                                        let payload = payload.clone();
                                        hero.subscription_request(method, payload, window, cx);
                                    }
                                });
                            })
                    });
                div().flex().flex_col().flex_none().child(row).when(divided, |item| {
                    let line = div().h(px(1.)).mx(px(8.)).my(px(4.)).bg(p.alias_border_l2);
                    item.child(line)
                })
            }))
            .into_any_element()
    }

    /// An outlined 32px button that sends one request.
    pub fn button(
        &self,
        id: impl Into<SharedString>,
        label: &str,
        enabled: bool,
        method: &'static str,
        payload: Value,
    ) -> Stateful<Div> {
        let owner = self.owner.clone();
        self.plain(id, label, enabled, move |hero, window, cx| {
            hero.subscription_request(method, payload.clone(), window, cx);
        }, owner)
    }

    pub fn plain(
        &self,
        id: impl Into<SharedString>,
        label: &str,
        enabled: bool,
        action: impl Fn(&mut Hero, &mut Window, &mut Context<Hero>) + 'static,
        owner: WeakEntity<Hero>,
    ) -> Stateful<Div> {
        plain_button(
            id,
            label.to_owned(),
            enabled.then_some(
                move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    let _ = owner.update(cx, |hero, cx| action(hero, window, cx));
                },
            ),
            self.cx,
        )
    }

    /// A collapsible header: title, summary on the right and a chevron.
    pub fn fold(&self, id: &'static str, title: &str, summary: String, medium: bool) -> Stateful<Div> {
        let p = self.cx.theme().palette;
        let owner = self.owner.clone();
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .min_h(px(if medium { 48. } else { 44. }))
            .text_size(px(13.))
            .line_height(px(20.))
            .when(medium, |row| row.font_weight(FontWeight::MEDIUM))
            .cursor_pointer()
            .child(
                // Without room beside the title the summary goes below it.
                div()
                    .flex()
                    .flex_wrap()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .justify_between()
                    .gap_x(px(12.))
                    .child(div().max_w_full().child(title.to_owned()))
                    .child(
                        div()
                            .max_w_full()
                            .text_size(px(12.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.alias_label_tertiary)
                            .child(summary),
                    ),
            )
            .child(
                crate::app::motion::turning_chevron(id, self.s.open.contains(id), 180, 14., p.alias_label_tertiary),
            )
            .on_click(move |_, _, cx| {
                let _ = owner.update(cx, |hero, cx| {
                    let open = &mut hero.subscription.open;
                    if !open.remove(id) {
                        open.insert(id);
                    }
                    cx.notify();
                });
            })
    }

    /// A bordered field that saves by itself on Enter or when left.
    pub fn saving_field(&self, key: &str) -> Div {
        let field = self.s.fields.get(key);
        let wrong = field.is_some_and(|field| field.invalid);
        self.field(field.map(|field| field.input.clone())).when(wrong, |item| {
            item.border_color(self.cx.theme().palette.alias_state_error_primary)
        })
    }

    /// A bordered text field.
    pub fn field(&self, input: Option<impl IntoElement>) -> Div {
        let p = self.cx.theme().palette;
        div()
            .w_full()
            .px(px(8.))
            .py(px(6.))
            .border_1()
            .border_color(p.alias_border_l3)
            .rounded(px(8.))
            .children(input)
    }
}
