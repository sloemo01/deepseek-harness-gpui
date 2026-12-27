//! Live View opens the Computer Use plugin item, not a system permission prompt.
use super::{PluginManagerSurface, View};
use gpui::Context;

impl PluginManagerSurface {
    pub(in crate::app) fn show_cua_bundle(&mut self, cx: &mut Context<Self>) {
        self.activated = None;
        self.cua_setup = None;
        self.navigation.set_view(View::Item {
            id: crate::app::cua_authorize::ITEM.into(),
        });
        self.ensure_inputs(cx);
        cx.notify();
    }
}
