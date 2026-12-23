//! Voice calls on a system whose window has no web view to run them in.
use futures::channel::mpsc;
use gpui::{App, IntoElement, div};

#[derive(Clone)]
pub(crate) enum VoicePage {}

impl VoicePage {
    pub(crate) fn open(_: &mut App) -> Option<(Self, mpsc::UnboundedReceiver<String>)> {
        None
    }
    pub(crate) fn send(&self, _: &str) {}
    pub(crate) fn orb(&self) -> impl IntoElement + use<> {
        div()
    }
    pub(crate) fn keep(&self) -> impl IntoElement + use<> {
        div()
    }
}
