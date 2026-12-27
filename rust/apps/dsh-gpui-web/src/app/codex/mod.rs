//! GPUI subscription surfaces. Reuse the native dictionary without pulling the
//! host's HTTP and credential dependencies into the WASM client.
#[path = "../../../../../crates/experimental/codex-subscription/src/locale.rs"]
mod locale;
mod controls;
mod diagnostics;
pub(crate) mod figures;
mod forecast;
mod page;
pub(crate) mod predictions;
mod subtasks;
mod usage_card;
pub(crate) mod voice;
mod web;
pub(crate) mod image_row;
pub(crate) mod original;
pub(crate) mod settings;
pub(crate) mod sketch;
pub(crate) mod quota;
mod remote;
pub(crate) mod picker;
pub(crate) use controls::{frame, plain_button};
use dsh_ui_prelude::Catalog;
use gpui::App;

/// The subscription's provider id.
pub(crate) const PROVIDER: &str = "openai-codex";
pub(crate) fn t(cx: &App, key: &'static str) -> &'static str {
    locale::text(language(cx), key)
}
/// The code of the interface language.
pub(crate) fn language(cx: &App) -> &'static str {
    cx.global::<Catalog>().locale().code()
}
