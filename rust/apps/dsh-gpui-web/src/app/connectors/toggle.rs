//! The plugins area's buttons as the connectors and servers use them.

use std::rc::Rc;

use dsh_client_ui_plugin_manager::units::u151a::enable_toggle_button;
use dsh_ui_prelude::{Catalog, Locale};
use gpui::{AnyElement, App, SharedString, Window};

/// "Enable" or "Disable"; a press asks for the other state.
pub(super) fn enable_button(
    id: impl Into<SharedString>,
    on: bool,
    busy: bool,
    blocked: bool,
    press: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let id = id.into();
    let locale = cx
        .try_global::<Catalog>()
        .map_or(Locale::En, |catalog| catalog.locale());
    enable_toggle_button(
        id.clone(),
        SharedString::from(format!("{id}-progress")),
        on,
        !on,
        busy,
        blocked,
        locale,
        Rc::new(move |window, cx| press(!on, window, cx)),
        cx,
    )
}
