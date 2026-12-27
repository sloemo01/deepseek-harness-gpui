//! Voice calls on a system whose window has no web view to run them in.
use futures::channel::mpsc;
use gpui::{App, IntoElement, div};

#[derive(Clone)]
pub(crate) enum VoicePage {}

impl VoicePage {
    /// A window of the app needs no tap for the microphone or for sound.
    pub(crate) fn preload() {}
    pub(crate) fn prime(_: bool) {}
    pub(crate) fn unlock() {}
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
