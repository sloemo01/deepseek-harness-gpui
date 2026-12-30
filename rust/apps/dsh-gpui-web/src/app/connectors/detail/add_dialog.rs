//! "Add server" as a dialog over "My plugins": the form of a server's page,
//! with its buttons kept in view below the fields.

use dsh_client_ui_primitives::units::{
    u131a::render::{ModalProps, modal},
    u146c::{ButtonSize, ButtonVariant, button},
};
use gpui::{AnyElement, Window, div, prelude::*, px};

use super::{Controller, Cx, Detail, Status, action, t};

impl Controller {
    /// The dialog, or the question about a local command that stands in its place.
    pub(in crate::app::connectors) fn add_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Option<AnyElement> {
        if self.detail.as_ref().is_none_or(|d| d.id.is_some()) {
            self.detail = Some(Detail::new(None, &self.language, window, cx));
        }
        if let Some(question) = self.detail_modal(window, cx) {
            return Some(question);
        }
        let notices =
            (self.status == Status::Error || self.failure.is_some()).then(|| self.notices(cx));
        let d = self.detail.as_ref()?;
        let page = d.page();
        let lang = &self.language;
        let check = d.draft(false, cx);
        let fields = self.checked_fields(d, &check, window, cx);
        let close = action(cx, page, |this, _, cx| {
            // A save that is under way opens the new page when it ends.
            if !this.saving {
                this.navigate(None, cx);
            }
        });
        let footer = div()
            .flex()
            .gap(px(8.))
            .child(button(
                "server-add-cancel",
                t(lang, "form.cancel"),
                ButtonVariant::Ghost,
                ButtonSize::Md,
                None,
                self.saving,
                Some(close.clone()),
                cx,
            ))
            .child(button(
                "server-add-save",
                t(lang, "form.save"),
                ButtonVariant::Primary,
                ButtonSize::Md,
                None,
                self.saving,
                Some(action(cx, page, |this, _, cx| {
                    this.detail_submit(false, cx)
                })),
                cx,
            ));
        let height = f32::from(window.viewport_size().height);
        let body = div()
            .id("server-add-content")
            .debug_selector(|| "server-add-content".into())
            .flex()
            .flex_col()
            .gap(px(12.))
            .min_h_0()
            // The padding, which the margin takes back, is the room of a focus ring.
            .m(px(-4.))
            .p(px(4.))
            .overflow_y_scroll()
            .children(notices)
            .child(fields);
        let panel = modal(
            &ModalProps {
                title: t(lang, "form.addTitle"),
                width: Some(560.),
                max_height: Some((height - 48.).min(800.)),
                close_label: Some(t(lang, "close")),
                ..Default::default()
            },
            Some(body.into_any_element()),
            Some(footer.into_any_element()),
            close.clone(),
            cx,
        );
        let focus = window.use_keyed_state("server-add-dialog", cx, |window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window);
            focus
        });
        Some(
            panel
                .track_focus(focus.read(cx))
                .capture_key_down(move |event, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        close(window, cx);
                    }
                })
                .into_any_element(),
        )
    }
}
