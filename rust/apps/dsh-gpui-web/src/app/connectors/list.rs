//! Switching a custom MCP server. A local launch is never an immediate switch action.
use std::rc::Rc;

use dsh_client_ui_primitives::units::{
    u131a::render::{RiskConfirmationProps, risk_confirmation},
    u146c::atoms::{ButtonSize, ButtonVariant, button},
};
use dsh_ui_prelude::ActiveTheme;
use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use serde_json::Value;

use super::controller::{Controller, Failure, Server, Status};
use super::{fmt, t};

fn local(raw: &Value) -> bool {
    raw.get("transport").and_then(Value::as_str) == Some("stdio")
}

fn summary(server: &Server, language: &str) -> String {
    let Some(raw) = &server.raw else {
        return t(language, "custom.unreadable");
    };
    raw.get(if local(raw) { "command" } else { "url" })
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

#[derive(Debug, PartialEq, Eq)]
enum Toggle {
    Disabled,
    Confirm,
    Set(bool),
}

// Failed rows remain switched on; inherited rows can be switched but not removed.
fn toggle(server: &Server) -> Toggle {
    let Some(raw) = &server.raw else {
        return Toggle::Disabled;
    };
    let next = server.state == "off";
    if next && local(raw) {
        Toggle::Confirm
    } else {
        Toggle::Set(next)
    }
}

impl Controller {
    fn current_attempt(&self, attempt: u64) -> bool {
        self.attempt == attempt
    }

    fn confirmed(&self, attempt: u64) -> Option<String> {
        if !self.current_attempt(attempt) {
            return None;
        }
        let (id, true) = self.enabling.as_ref()? else {
            return None;
        };
        self.servers
            .iter()
            .find(|row| row.id == *id && toggle(row) == Toggle::Confirm)
            .map(|row| row.id.clone())
    }

    pub(super) fn notices(&self, cx: &mut Context<Self>) -> AnyElement {
        if matches!(self.status, Status::Unavailable)
            || (!matches!(self.status, Status::Error) && self.failure.is_none())
        {
            return gpui::Empty.into_any_element();
        }
        let language = &self.language;
        let notice = |text: String, retry: bool| {
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(cx.theme().palette.alias_label_secondary)
                .child(div().flex_1().min_w_0().child(text))
                .child(
                    button(
                        if retry {
                            "servers-retry"
                        } else {
                            "servers-dismiss"
                        },
                        t(language, if retry { "retry" } else { "close" }),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        None,
                        false,
                        None,
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if retry {
                            this.retry(cx);
                        } else {
                            this.failure = None;
                            cx.notify();
                        }
                    })),
                )
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .when(matches!(self.status, Status::Error), |root| {
                root.child(notice(t(language, "custom.loadFailed"), true))
            })
            .children(self.failure.as_ref().map(|failure| {
                notice(
                    match failure {
                        Failure::Conflict => t(language, "custom.conflict"),
                        Failure::Refused(message) => {
                            fmt(language, "custom.refused", &[("message", message)])
                        }
                    },
                    false,
                )
            }))
            .into_any_element()
    }

    /// A server's switch. A command asks first.
    pub(super) fn switch_server(&mut self, id: &str, next: bool, cx: &mut Context<Self>) {
        let Some(row) = self.servers.iter().find(|s| s.id == id) else {
            return;
        };
        if self.enabling.is_some() {
            return;
        }
        match toggle(row) {
            Toggle::Confirm if next => {
                self.invalidate_launch();
                self.enabling = Some((id.to_owned(), false));
                cx.notify();
            }
            Toggle::Set(enabled) if enabled == next => self.set_enabled(id.to_owned(), enabled, cx),
            _ => {}
        }
    }

    pub(super) fn enable_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let attempt = self.attempt;
        let (id, checked) = self.enabling.as_ref()?;
        let server = self
            .servers
            .iter()
            .find(|s| s.id == *id && toggle(s) == Toggle::Confirm)?;
        let language = &self.language;
        let props = RiskConfirmationProps {
            title: t(language, "stdio.title"),
            description: fmt(
                language,
                "stdio.enableBody",
                &[("command", &summary(server, language))],
            ),
            acknowledge_label: t(language, "stdio.acknowledge"),
            cancel_label: t(language, "form.cancel"),
            close_label: t(language, "close"),
            confirm_label: t(language, "stdio.enableConfirm"),
            acknowledged: *checked,
            disabled: false,
        };
        let ack = cx.weak_entity();
        let cancel = ack.clone();
        let confirm = ack.clone();
        let close: dsh_client_ui_primitives::units::u131a::render::UiAction =
            Rc::new(move |_, cx| {
                let _ = cancel.update(cx, |this, cx| {
                    if this.attempt == attempt {
                        this.invalidate_launch();
                        cx.notify();
                    }
                });
            });
        let escape = close.clone();
        let focus = window.use_keyed_state("enable-server-confirmation", cx, |window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window);
            focus
        });
        Some(
            risk_confirmation(
                &props,
                Rc::new(move |checked, _, cx| {
                    let _ = ack.update(cx, |this, cx| {
                        if this.current_attempt(attempt)
                            && let Some((_, value)) = this.enabling.as_mut()
                        {
                            *value = checked;
                            cx.notify();
                        }
                    });
                }),
                close,
                Rc::new(move |_, cx| {
                    let _ = confirm.update(cx, |this, cx| {
                        if let Some(id) = this.confirmed(attempt) {
                            this.invalidate_launch();
                            this.set_enabled(id, true, cx);
                            cx.notify();
                        }
                    });
                }),
                cx,
            )
            .track_focus(focus.read(cx))
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    escape(window, cx);
                }
            })
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn server() -> Server {
        Server {
            id: "fixture".into(),
            error: String::new(),
            name: "Example".into(),
            state: "off".into(),
            raw: Some(json!({"transport":"stdio","command":"fixture-only","args":["a"]})),
            inherited: false,
        }
    }

    #[test]
    fn unreadable_rows_are_locked_but_inherited_and_failed_rows_can_switch() {
        let mut row = server();
        row.raw = None;
        assert_eq!(toggle(&row), Toggle::Disabled);
        assert_eq!(summary(&row, "en"), t("en", "custom.unreadable"));
        row.inherited = true;
        row.raw = Some(json!({"transport":"streamable-http", "url":"https://example.invalid/mcp"}));
        assert_eq!(toggle(&row), Toggle::Set(true));
        assert_eq!(summary(&row, "en"), "https://example.invalid/mcp");
        row.state = "failed".into();
        assert_eq!(toggle(&row), Toggle::Set(false));
    }

    #[test]
    fn local_enable_requires_a_fresh_acknowledgement_for_the_exact_command() {
        let row = server();
        assert_eq!(summary(&row, "en"), "fixture-only");
        assert_eq!(toggle(&row), Toggle::Confirm);
        let mut c = Controller::empty("en");
        c.status = Status::Ready;
        c.servers.push(row.clone());
        c.enabling = Some((row.id.clone(), false));
        let attempt = c.attempt;
        assert!(c.confirmed(attempt).is_none());
        c.enabling.as_mut().unwrap().1 = true;
        assert_eq!(c.confirmed(attempt).as_deref(), Some("fixture"));
        c.invalidate_launch();
        c.enabling = Some((row.id, true));
        assert!(c.confirmed(attempt).is_none());
        assert!(c.confirmed(c.attempt).is_some());
        c.servers[0].state = "on".into();
        assert!(c.confirmed(c.attempt).is_none());
    }
}
