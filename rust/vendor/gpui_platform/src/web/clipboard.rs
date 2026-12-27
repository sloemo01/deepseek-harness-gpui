//! Copying to the system clipboard, and pasting from it.

use futures::channel::oneshot;
use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;

/// Copy `text`, and tell whether the browser did. Call it while an event of
/// the person is handled; browsers refuse to copy otherwise.
///
/// A page that is not encrypted has no clipboard API. There the text is copied
/// from a field, which takes the focus for a moment, and the window hears of
/// that. So the work starts when the event has been handled.
pub fn copy_text(text: &str) -> oneshot::Receiver<bool> {
    let (sender, receiver) = oneshot::channel();
    let text = text.to_owned();
    wasm_bindgen_futures::spawn_local(async move {
        let copied = write(&text).await || copy_from_field(&text).unwrap_or(false);
        sender.send(copied).ok();
    });
    receiver
}

async fn write(text: &str) -> bool {
    let clipboard = web_sys::window()
        .and_then(|window| {
            js_sys::Reflect::get(window.navigator().as_ref(), &"clipboard".into()).ok()
        })
        .and_then(|clipboard| clipboard.dyn_into::<web_sys::Clipboard>().ok());
    match clipboard {
        Some(clipboard) => JsFuture::from(clipboard.write_text(text)).await.is_ok(),
        None => false,
    }
}

fn copy_from_field(text: &str) -> Result<bool, JsValue> {
    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or(JsValue::UNDEFINED)?;
    let body = document.body().ok_or(JsValue::UNDEFINED)?;
    let field: web_sys::HtmlTextAreaElement = document.create_element("textarea")?.unchecked_into();
    field.set_value(text);
    field.set_read_only(true);
    let style = field.style();
    // iOS zooms in on a field with smaller text.
    for (name, value) in [
        ("position", "fixed"),
        ("top", "0"),
        ("left", "-9999px"),
        ("font-size", "16px"),
    ] {
        style.set_property(name, value)?;
    }
    let focused = document
        .active_element()
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    body.append_child(&field)?;
    field.select();
    let copied = command(&document, "copy");
    field.remove();
    if let Some(focused) = focused {
        focused.focus()?;
    }
    copied
}

/// Offer to paste into the focused field. WebKit shows a Paste button of its
/// own at the finger, also on pages without encryption, and the field hears a
/// `paste` event once the person takes it. Other browsers do nothing. WebKit
/// refuses after a long press, so call it while a short tap is handled.
///
/// The page stands still until the person has answered. The offer waits until
/// the page has drawn what the tap changed; WebKit still counts it as part of
/// the tap.
pub(crate) fn offer_paste() {
    let offer = Closure::once_into_js(|| {
        if let Some(document) = web_sys::window().and_then(|window| window.document()) {
            command(&document, "paste").ok();
        }
    });
    if let Some(window) = web_sys::window() {
        window
            .set_timeout_with_callback_and_timeout_and_arguments_0(offer.unchecked_ref(), PASTE_WAIT_MS)
            .ok();
    }
}

/// Two frames where the page draws 30 a second.
const PASTE_WAIT_MS: i32 = 70;

fn command(document: &web_sys::Document, name: &str) -> Result<bool, JsValue> {
    js_sys::Reflect::get(document.as_ref(), &"execCommand".into())
        .and_then(|command| command.dyn_into::<js_sys::Function>())
        .and_then(|command| command.call1(document.as_ref(), &name.into()))
        .map(|done| done.is_truthy())
}
