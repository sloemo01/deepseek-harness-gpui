//! The head of a saved server's page: picture, name, what it connects to, and its switch.

use dsh_client_ui_primitives::units::{
    u129a::switch,
    u131b::artwork::{PluginArtworkKind, plugin_artwork_image},
};
use dsh_ui_prelude::{ActiveTheme, components::hairline, metrics::radius};
use gpui::{AnyElement, App, FontWeight, SharedString, Window, div, prelude::*, px};

use super::{Controller, Cx, Server};

impl Controller {
    pub(super) fn server_head(&self, server: &Server, cx: &mut Cx) -> AnyElement {
        let p = cx.theme().palette;
        let raw = server.raw.as_ref();
        let summary = raw
            .and_then(|raw| raw.get("command").or_else(|| raw.get("url")))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let owner = cx.weak_entity();
        let id = server.id.clone();
        let control = switch(
            SharedString::from(format!("server-head-enable-{}", server.id)),
            server.state != "off",
            raw.is_some()
                .then_some(move |next: bool, _: &mut Window, cx: &mut App| {
                    let _ = owner.update(cx, |this, cx| this.switch_server(&id, next, cx));
                }),
            cx,
        );
        div()
            .flex()
            .items_center()
            .gap(px(14.))
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(48.))
                    .border(hairline())
                    .border_color(p.alias_border_l3)
                    .rounded(px(radius::LG))
                    .child(
                        plugin_artwork_image(PluginArtworkKind::Default, Some(36.)).size(px(36.)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(22.))
                            .line_height(px(30.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(server.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .text_color(p.alias_label_tertiary)
                            .child(summary),
                    ),
            )
            .child(div().flex_none().child(control))
            .into_any_element()
    }
}
