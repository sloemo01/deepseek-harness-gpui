//! Native plugin-surface state. The WKWebView implementation lands with the
//! plugin-document host; until then the shared shell keeps the same API and
//! simply has no third-party surfaces.

use std::cell::RefCell;

use gpui::{IntoElement, Styled, div};

use crate::app::plugin_bridge::{PluginSection, SlotEntry};

pub(crate) fn set_modal(_modal: bool) {}
pub(crate) fn ensure_mounted() {}
pub(crate) fn sections() -> Vec<PluginSection> { Vec::new() }
pub(crate) fn booting() -> bool { false }
pub(crate) fn viewport(_id: String) -> impl IntoElement { div().size_full() }
pub(crate) fn sweep() -> impl IntoElement { div().absolute().size_0() }
pub(crate) fn pending(_id: Option<&str>) -> bool { false }
pub(crate) fn catalog() -> Vec<SlotEntry> { Vec::new() }
pub(crate) fn has_slot(_slot: &str) -> bool { false }
pub(crate) fn measure(_id: &str) -> Option<(f32, f32)> { None }
pub(crate) fn set_session(_session: Option<&str>) {}
pub(crate) fn surface(_id: String, _content: String) -> impl IntoElement { div().size_full() }
pub(crate) fn overlay(_id: &'static str, _slot: &'static str) -> impl IntoElement {
    div().absolute().inset_0()
}

/// A `'static` copy of `id`, leaked once per distinct value.
pub(crate) fn intern(id: &str) -> &'static str {
    thread_local! {
        static INTERNED: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }
    INTERNED.with_borrow_mut(|interned| {
        interned.iter().copied().find(|known| *known == id).unwrap_or_else(|| {
            let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
            interned.push(leaked);
            leaked
        })
    })
}
