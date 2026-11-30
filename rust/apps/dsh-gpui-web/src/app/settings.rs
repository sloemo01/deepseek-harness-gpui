//! Profile-backed appearance settings in the browser shell.

use dsh_ui_prelude::{ActiveTheme, Localize, Theme, ThemePreference, components::icon_button};
use gpui::{
    Context, FocusHandle, IntoElement, MouseButton, ParentElement, Styled, Window, div, prelude::*,
    px, rgba,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

const THEME_NAMESPACE: &str = "ui-theme";

#[derive(Deserialize)]
struct SettingsSnapshot {
    writable: bool,
    namespaces: Vec<Namespace>,
}

#[derive(Deserialize)]
struct Namespace {
    revision: u64,
    value: ThemeValues,
}

#[derive(Deserialize, Default)]
struct ThemeValues {
    preference: Option<String>,
}

pub(super) struct Settings {
    pub(super) open: bool,
    focus: FocusHandle,
    opener: FocusHandle,
    pending: bool,
    writable: bool,
    revision: Option<u64>,
    failed: bool,
}

impl Settings {
    pub(super) fn new(cx: &mut Context<Hero>) -> Self {
        Self {
            open: false,
            focus: cx.focus_handle(),
            opener: cx.focus_handle(),
            pending: false,
            writable: false,
            revision: None,
            failed: false,
        }
    }
}

impl Hero {
    fn apply_theme(&mut self, namespace: Namespace, cx: &mut Context<Self>) {
        let preference = namespace
            .value
            .preference
            .as_deref()
            .and_then(ThemePreference::parse)
            .unwrap_or_default();
        self.settings.revision = Some(namespace.revision);
        crate::diagnostics::set_settings_editable(self.settings.writable);
        cx.update_global::<Theme, _>(|theme, _| theme.set_preference(preference));
        crate::diagnostics::set_theme_preference(preference);
    }

    pub(super) fn load_settings(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.settings.pending {
            return;
        }
        self.settings.pending = true;
        crate::diagnostics::set_settings_editable(false);
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>("settings/describe", json!({})).await;
            let _ = owner.update_in(cx, |hero, _, cx| {
                hero.settings.pending = false;
                match result.and_then(|value| {
                    // Unrelated namespace values have arbitrary JSON shapes.
                    // Decode only the namespace rendered by this modal.
                    let mut value = value;
                    if let Some(namespaces) =
                        value.get_mut("namespaces").and_then(Value::as_array_mut)
                    {
                        namespaces.retain(|ns| {
                            ns.get("ns").and_then(Value::as_str) == Some(THEME_NAMESPACE)
                        });
                    }
                    serde_json::from_value::<SettingsSnapshot>(value)
                        .map_err(|error| error.to_string())
                }) {
                    Ok(snapshot) => {
                        hero.settings.failed = snapshot.namespaces.is_empty();
                        hero.settings.writable = snapshot.writable;
                        hero.settings.revision = None;
                        if let Some(namespace) = snapshot.namespaces.into_iter().next() {
                            hero.apply_theme(namespace, cx);
                        }
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        hero.settings.failed = true;
                        hero.settings.writable = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn write_theme(
        &mut self,
        preference: ThemePreference,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(revision) = self.settings.revision else {
            return;
        };
        if self.settings.pending || !self.settings.writable || cx.theme().preference == preference {
            return;
        }
        self.settings.pending = true;
        crate::diagnostics::set_settings_editable(false);
        self.settings.failed = false;
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Namespace>(
                "settings/mutate",
                json!({
                    "ns": THEME_NAMESPACE,
                    "ops": [{"op": "set", "path": ["preference"], "value": preference.as_str()}],
                    "expectedRevision": revision,
                }),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.settings.pending = false;
                match result {
                    Ok(namespace) => hero.apply_theme(namespace, cx),
                    Err(error) => {
                        log::warn!("{error}");
                        hero.settings.failed = true;
                        hero.load_settings(window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.open = false;
        crate::diagnostics::set_settings_open(false);
        self.settings.opener.focus(window);
        cx.notify();
    }

    pub(super) fn settings_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .id("open-settings")
            .track_focus(&self.settings.opener)
            .absolute()
            .top(px(12.))
            .right(px(12.))
            .px(px(8.))
            .h(px(28.))
            .flex()
            .items_center()
            .rounded(px(14.))
            .text_size(px(14.))
            .text_color(p.alias_label_primary)
            .bg(p.alias_bg_layer_1)
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(|hero, _, window, cx| {
                hero.sessions.open = false;
                hero.workspace_open = false;
                hero.settings.open = true;
                crate::diagnostics::set_settings_open(true);
                hero.settings.focus.focus(window);
                hero.load_settings(window, cx);
                cx.notify();
            }))
            .child(cx.t("settings", "title"))
    }

    pub(super) fn settings_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let selected = cx.theme().preference;
        let enabled =
            self.settings.writable && self.settings.revision.is_some() && !self.settings.pending;
        div()
            .id("settings-backdrop")
            .absolute()
            .inset_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000059))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|hero, _, window, cx| {
                    hero.close_settings(window, cx);
                }),
            )
            .child(
                div()
                    .id("settings-dialog")
                    .track_focus(&self.settings.focus)
                    .tab_group()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_key_down(cx.listener(|hero, event: &gpui::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            hero.close_settings(window, cx);
                        }
                    }))
                    .w(px(360.))
                    .max_w_full()
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.alias_border_l2)
                    .bg(p.alias_bg_layer_2)
                    .text_color(p.alias_label_primary)
                    .shadow_lg()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(cx.t("settings", "title"))
                            .child(
                                icon_button("close-settings", "close-outline", 16., cx).on_click(
                                    cx.listener(|hero, _, window, cx| {
                                        hero.close_settings(window, cx)
                                    }),
                                ),
                            ),
                    )
                    .child(cx.t("settings.theme", "appearance.title"))
                    .child(
                        div().flex().gap(px(8.)).children(
                            [
                                (ThemePreference::Light, "appearance.light"),
                                (ThemePreference::Dark, "appearance.dark"),
                                (ThemePreference::System, "appearance.system"),
                            ]
                            .map(|(preference, key)| {
                                div()
                                    .id(key)
                                    .focusable()
                                    .px(px(12.))
                                    .py(px(6.))
                                    .rounded(px(8.))
                                    .bg(p.alias_bg_layer_1)
                                    .when(preference == selected, |button| {
                                        button.bg(p.alias_interactive_bg_hover)
                                    })
                                    .when(enabled, |button| {
                                        button.cursor_pointer().on_click(cx.listener(
                                            move |hero, _, window, cx| {
                                                hero.write_theme(preference, window, cx)
                                            },
                                        ))
                                    })
                                    .child(cx.t("settings.theme", key))
                            }),
                        ),
                    )
                    .when(self.settings.failed, |dialog| {
                        dialog.child(
                            div()
                                .text_color(p.alias_state_error_primary)
                                .child(cx.t("common", "load.failed")),
                        )
                    }),
            )
    }
}
