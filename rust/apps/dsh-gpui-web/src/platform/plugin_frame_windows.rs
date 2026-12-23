//! Plugin views cannot be mounted until the WebView2 carrier is available.

pub(super) use dsh_client_ui_sidebar_browser::units::u169b::holes::holes;
use gpui::{Bounds, Pixels, Window};

pub(super) enum Event {}

pub(super) enum PageView {}

impl PageView {
    pub(super) fn evaluate(&self, _: &str, _: u64) {
        match *self {}
    }

    pub(super) fn on_screen(&self) -> bool {
        match *self {}
    }

    pub(super) fn focus(&self) {
        match *self {}
    }

    pub(super) fn leave_keyboard(&self) {
        match *self {}
    }

    pub(super) fn hide(&mut self) {
        match *self {}
    }

    pub(super) fn present(&mut self, _: Bounds<Pixels>, _: &Window) {
        match *self {}
    }

    pub(super) fn cut_out(&mut self, _: Bounds<Pixels>, _: &[(Bounds<Pixels>, f32)]) {
        match *self {}
    }

    pub(super) fn accept_input(&self) {
        match *self {}
    }

    pub(super) fn restrict_input(&self, _: f64, _: &[(f64, f64, f64, f64)]) {
        match *self {}
    }

    pub(super) fn pass_wheel(
        &self,
        _: f64,
        _: &[(f64, f64, f64, f64)],
        _: &[((f64, f64, f64, f64), bool, bool)],
    ) {
        match *self {}
    }
}
