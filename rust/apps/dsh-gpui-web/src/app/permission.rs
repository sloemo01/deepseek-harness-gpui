use std::{cell::Cell, rc::Rc};

use dsh_client_ui_primitives::units::u131a::render::{RiskConfirmationProps, risk_confirmation};
use dsh_ui_prelude::{ActiveTheme, Localize, icon};
use gpui::{
    AnyElement, App, Bounds, Context, IntoElement, Pixels, SharedString, WeakEntity, Window, div,
    prelude::*, px,
};
use dsh_client_ui_settings_general::units::u158b::general_controls::GeneralControlIntent;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Hero, transport};

const NS: &str = "permission.access";
const FULL: &str = "danger-full-access";
const AUTO: &str = "auto";

#[derive(Deserialize)]
struct Catalog {
    options: Vec<Preset>,
}

#[derive(Deserialize)]
struct Preset {
    value: String,
    name: String,
}

#[derive(Clone, Default)]
pub(super) struct Picker {
    options: Option<Rc<Vec<Preset>>>,
    loading: bool,
    pub(super) open: bool,
    confirmation: Option<String>,
    acknowledged: bool,
    pending: Option<String>,
    pub(super) saving: Option<String>,
    pub(super) anchor: Rc<Cell<Bounds<Pixels>>>,
}

impl Picker {
    pub(super) fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn is_open(&self) -> bool {
        self.open || self.confirmation.is_some()
    }

    pub(super) fn dismiss(&mut self) {
        self.open = false;
        self.confirmation = None;
        self.acknowledged = false;
        self.pending = None;
    }

    pub(super) fn reset(&mut self) {
        self.dismiss();
        self.saving = None;
    }
}

pub(super) fn presentation(value: &str) -> (Option<&'static str>, Option<&'static str>) {
    match value {
        "read-only" => (Some("permission-read-only"), Some("preset.readOnly")),
        "workspace-write" => (
            Some("permission-workspace-write"),
            Some("preset.workspaceWrite"),
        ),
        FULL => (Some("permission-full-access"), Some("preset.fullAccess")),
        AUTO => (Some("permission-auto-review"), Some("auto.label")),
        _ => (None, None),
    }
}

pub(super) fn label(picker: &Picker, value: &str, cx: &App) -> SharedString {
    match presentation(value).1 {
        Some(key) => cx.t(NS, key),
        None => {
            let name = picker
                .options
                .as_deref()
                .and_then(|options| options.iter().find(|row| row.value == value))
                .map_or(value, |row| row.name.as_str());
            title_case(name).into()
        }
    }
}

/// A preset key such as `my-preset` as a title; other names stay as they are.
fn title_case(name: &str) -> String {
    let key = !name.is_empty()
        && name.split('-').all(|word| {
            !word.is_empty() && word.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9'))
        });
    if !key {
        return name.to_owned();
    }
    let words = name
        .split('-')
        .map(|word| word[..1].to_uppercase() + &word[1..]);
    words.collect::<Vec<_>>().join(" ")
}

pub(super) fn menu(
    picker: &Picker,
    current: &str,
    owner: WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let options = picker.options.as_deref().filter(|_| picker.open)?;
    let p = cx.theme().palette;
    let outside = owner.clone();
    let anchor = picker.anchor.clone();
    let body = div()
        .id("permission-menu")
        .occlude()
        .min_w(px(144.0))
        .max_w(px(360.0))
        .max_h(px(360.0))
        .overflow_y_scroll()
        .p(px(4.0))
        .rounded(px(16.0))
        .backdrop_filter(px(40.0), 1.5)
        .bg(p.menu_surface_fill)
        .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
        .on_mouse_down_out(move |event, window, cx| {
            if !anchor.get().contains(&event.position) {
                let _ = outside.update(cx, |hero, cx| hero.dismiss_permission(window, cx));
            }
        })
        .children(options.iter().map(|option| {
            let value = option.value.clone();
            let selected = value == current;
            let owner = owner.clone();
            div()
                .id(SharedString::from(format!("permission-{value}")))
                .flex()
                .items_center()
                .gap(px(6.0))
                .min_h(px(34.0))
                .px(px(8.0))
                .rounded(px(8.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_primary)
                .cursor_pointer()
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                .when_some(presentation(&value).0, |row, glyph| {
                    row.child(icon(glyph).size(14.0).color(p.alias_menu_icon))
                })
                .child(div().flex_1().child(label(picker, &value, cx)))
                .when(value == AUTO, |row| {
                    row.child(div().text_size(px(8.0)).child(cx.t(NS, "auto.badge")))
                })
                .when(selected, |row| row.child(icon("check-outline").size(14.0)))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    let _ = owner.update(cx, |hero, cx| {
                        hero.dismiss_permission(window, cx);
                        if !selected {
                            if [FULL, AUTO].contains(&value.as_str()) {
                                hero.permission.confirmation = Some(value.clone());
                                cx.notify();
                            } else {
                                hero.queue_permission(value.clone(), window, cx);
                            }
                        }
                    });
                })
        }));
    Some(
        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .child(
                gpui::deferred(
                    gpui::anchored()
                        .anchor(gpui::Corner::BottomLeft)
                        .snap_to_window_with_margin(px(12.0))
                        .child(div().mb(px(4.0)).child(super::motion::menu_enter(
                            "permission-motion",
                            div().child(body),
                        ))),
                )
                .with_priority(2),
            )
            .into_any_element(),
    )
}

impl Hero {
    pub(super) fn toggle_permission(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.permission.open {
            return self.dismiss_permission(window, cx);
        }
        self.permission.open = true;
        if !self.permission.loading {
            self.permission.loading = true;
            cx.spawn_in(window, async move |owner, cx| {
                let result =
                    transport::unary::<Catalog>("permissionPresets/catalog", json!({})).await;
                let _ = owner.update_in(cx, |hero, window, cx| {
                    hero.permission.loading = false;
                    match result {
                        Ok(catalog) => hero.permission.options = Some(Rc::new(catalog.options)),
                        Err(error) => {
                            log::warn!("{error}");
                            hero.permission.open = false;
                        }
                    }
                    hero.sync_composer(window, cx);
                    cx.notify();
                });
            })
            .detach();
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn dismiss_permission(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.permission.dismiss();
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Queue the default permission for the session about to open, unless a
    /// preset was already picked for it.
    pub(super) fn pin_default_permission(&mut self) {
        if self.permission.pending.is_none() {
            self.permission.pending = self.settings.general.permission.clone();
        }
    }

    pub(super) fn queue_permission(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>) {
        self.permission.pending = Some(value);
        self.ensure_composer_session(window, cx);
        self.dispatch_permission(window, cx);
    }

    pub(super) fn dispatch_permission(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.turn.snapshot_ready {
            return;
        }
        let (Some(session), Some(value)) =
            (self.turn.session.clone(), self.permission.pending.take())
        else {
            return;
        };
        self.permission.saving = Some(value.clone());
        self.sync_composer(window, cx);
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>(
                "commands/execute",
                json!({ "agentId": session, "line": format!("/permission {value}"), "submittedAttachments": [] }),
            ).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.turn.session.as_ref() != Some(&session) || hero.permission.saving.as_ref() != Some(&value) {
                    return;
                }
                hero.permission.saving = None;
                if let Err(error) = result.and_then(|value| {
                    if value.get("matched").and_then(Value::as_bool) == Some(false)
                        || value.pointer("/result/kind").and_then(Value::as_str) == Some("error")
                    {
                        Err(value.pointer("/result/text").and_then(Value::as_str).unwrap_or("Permission command did not succeed").to_owned())
                    } else {
                        Ok(())
                    }
                }) {
                    log::warn!("{error}");
                }
                hero.refresh_projections(window, cx);
                hero.send_queued_prompt(window, cx);
                hero.sync_composer(window, cx);
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn permission_confirmation(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let value = self.permission.confirmation.clone()?;
        let key = |regular, auto| {
            cx.t(NS, if value == AUTO { auto } else { regular })
                .to_string()
        };
        let props = RiskConfirmationProps {
            title: key("confirm.title", "auto.confirm.title"),
            description: key("confirm.description", "auto.confirm.description"),
            acknowledge_label: key("confirm.acknowledge", "auto.confirm.acknowledge"),
            confirm_label: key("confirm.enable", "auto.confirm.enable"),
            cancel_label: cx.t(NS, "confirm.cancel").to_string(),
            close_label: cx.t(NS, "close").to_string(),
            acknowledged: self.permission.acknowledged,
            disabled: false,
        };
        let acknowledge = cx.weak_entity();
        let cancel = acknowledge.clone();
        let confirm = acknowledge.clone();
        Some(
            risk_confirmation(
                &props,
                Rc::new(move |checked, _, cx| {
                    let _ = acknowledge.update(cx, |hero, cx| {
                        hero.permission.acknowledged = checked;
                        cx.notify();
                    });
                }),
                Rc::new(move |window, cx| {
                    let _ = cancel.update(cx, |hero, cx| hero.dismiss_permission(window, cx));
                }),
                Rc::new(move |window, cx| {
                    let _ = confirm.update(cx, |hero, cx| {
                        if hero.permission.acknowledged {
                            hero.dismiss_permission(window, cx);
                            hero.queue_permission(value.clone(), window, cx);
                        }
                    });
                }),
                cx,
            )
            .into_any_element(),
        )
    }

    /// The Settings default-permission choice asks the same risk question
    /// before it writes Full access; the reducer holds the pending answer.
    pub(super) fn settings_full_access_confirmation(
        &self,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let confirmation = self.settings.general.permission_confirmation?;
        let props = RiskConfirmationProps {
            title: cx.t(NS, "confirm.title").to_string(),
            description: cx.t(NS, "confirm.description").to_string(),
            acknowledge_label: cx.t(NS, "confirm.acknowledge").to_string(),
            confirm_label: cx.t(NS, "confirm.enable").to_string(),
            cancel_label: cx.t(NS, "confirm.cancel").to_string(),
            close_label: cx.t(NS, "close").to_string(),
            acknowledged: confirmation.acknowledged,
            disabled: false,
        };
        let acknowledge = cx.weak_entity();
        let cancel = acknowledge.clone();
        let confirm = acknowledge.clone();
        Some(
            risk_confirmation(
                &props,
                Rc::new(move |checked, window, cx| {
                    let _ = acknowledge.update(cx, |hero, cx| {
                        hero.general_intent(
                            GeneralControlIntent::SetFullAccessAcknowledged(checked),
                            window,
                            cx,
                        );
                    });
                }),
                Rc::new(move |window, cx| {
                    let _ = cancel.update(cx, |hero, cx| {
                        hero.general_intent(
                            GeneralControlIntent::CancelFullAccessPermission,
                            window,
                            cx,
                        );
                    });
                }),
                Rc::new(move |window, cx| {
                    let _ = confirm.update(cx, |hero, cx| {
                        hero.general_intent(
                            GeneralControlIntent::ConfirmFullAccessPermission,
                            window,
                            cx,
                        );
                    });
                }),
                cx,
            )
            .into_any_element(),
        )
    }
}
