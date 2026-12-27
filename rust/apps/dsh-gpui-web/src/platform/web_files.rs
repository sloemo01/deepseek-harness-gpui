//! Browser files and images: `File`/`Blob` handles, decoding through an
//! `<img>`, downloads through an anchor and uploads through XHR.

use std::cell::RefCell;
use std::sync::Arc;

use futures::channel::oneshot;
use gpui::RenderImage;
use wasm_bindgen::{JsCast, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    HtmlImageElement, HtmlInputElement, OffscreenCanvas, OffscreenCanvasRenderingContext2d,
    ProgressEvent, Url, XmlHttpRequest,
};

use super::Crop;

pub(crate) type File = web_sys::File;
pub(crate) type Blob = web_sys::Blob;

/// `bytes` as a blob of `media_type`.
pub(crate) fn blob_from_bytes(bytes: &[u8], media_type: &str) -> Option<Blob> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(media_type);
    Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()
}

/// `file` with the media type of its contents. Browsers name a type after the
/// file's ending, and none at all for many pictures.
pub(crate) async fn identified(file: File) -> File {
    let head = match file.slice_with_i32_and_i32(0, crate::app::PICTURE_HEAD as i32) {
        Ok(start) => JsFuture::from(start.array_buffer()).await.ok(),
        Err(_) => None,
    };
    let head = head.map(|head| js_sys::Uint8Array::new(&head).to_vec()).unwrap_or_default();
    let Some(media_type) = crate::app::picture_type(&file.name(), &head) else {
        return file;
    };
    if file.type_() == media_type {
        return file;
    }
    let options = web_sys::FilePropertyBag::new();
    options.set_type(media_type);
    let parts = js_sys::Array::of1(&file);
    File::new_with_blob_sequence_and_options(&parts, &file.name(), &options).unwrap_or(file)
}

/// The whole contents of `file`.
pub(crate) async fn file_bytes(file: &File) -> Option<Vec<u8>> {
    let buffer = JsFuture::from(file.array_buffer()).await.ok()?;
    Some(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// The contents of `file` in base64.
pub(crate) async fn file_base64(file: &File) -> Option<std::rc::Rc<str>> {
    let bytes = file_bytes(file).await?;
    let text: String = bytes.into_iter().map(char::from).collect();
    Some(web_sys::window()?.btoa(&text).ok()?.into())
}

/// Decode an image through the browser, with its natural size. `crops` maps
/// that size to the parts to draw.
pub(crate) async fn decode_image(
    blob: &Blob,
    crops: impl FnOnce(f64, f64) -> Vec<Crop>,
) -> Option<(Vec<Arc<RenderImage>>, (f32, f32))> {
    let source = Url::create_object_url_with_blob(blob).ok()?;
    let result = async {
        let image = HtmlImageElement::new().ok()?;
        image.set_src(&source);
        if JsFuture::from(image.decode()).await.is_err() {
            // Kinds no browser shows, such as TIFF.
            let buffer = JsFuture::from(blob.array_buffer()).await.ok()?;
            let picture = crate::app::upright(&js_sys::Uint8Array::new(&buffer).to_vec())?;
            return super::cropped(&picture, crops);
        }
        let natural = (image.natural_width(), image.natural_height());
        if natural.0 == 0 || natural.1 == 0 {
            return None;
        }
        let drawn = crops(natural.0.into(), natural.1.into())
            .into_iter()
            .map(|crop| draw(&image, crop))
            .collect::<Option<Vec<_>>>()?;
        Some((drawn, (natural.0 as f32, natural.1 as f32)))
    }
    .await;
    let _ = Url::revoke_object_url(&source);
    result
}

fn draw(
    image: &HtmlImageElement,
    ((x, y, w, h), (width, height)): Crop,
) -> Option<Arc<RenderImage>> {
    let canvas = OffscreenCanvas::new(width as u32, height as u32).ok()?;
    let ctx = canvas
        .get_context("2d")
        .ok()??
        .dyn_into::<OffscreenCanvasRenderingContext2d>()
        .ok()?;
    ctx.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
        image, x, y, w, h, 0.0, 0.0, width, height,
    )
    .ok()?;
    let mut bytes = ctx.get_image_data(0.0, 0.0, width, height).ok()?.data().0;
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let rgba = image::RgbaImage::from_raw(width as u32, height as u32, bytes)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(rgba)])))
}

/// Hands `blob` to the browser as a file download named `name`.
pub(crate) fn save_blob(name: &str, blob: &Blob) -> Result<(), String> {
    let js_error = |error: wasm_bindgen::JsValue| format!("{error:?}");
    let url = Url::create_object_url_with_blob(blob).map_err(js_error)?;
    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("browser document is unavailable")?;
    let anchor = document
        .create_element("a")
        .map_err(js_error)?
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|_| "anchor element is unavailable".to_owned())?;
    anchor.set_href(&url);
    anchor.set_download(name);
    anchor.click();
    Url::revoke_object_url(&url).map_err(js_error)
}

/// Ask the user for files to attach. `_cx` matches the native signature.
pub(crate) fn pick_files(
    _cx: &mut gpui::App,
) -> Result<impl Future<Output = Vec<File>> + use<>, String> {
    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("browser document is unavailable")?;
    let input = document
        .create_element("input")
        .map_err(|error| format!("{error:?}"))?
        .dyn_into::<HtmlInputElement>()
        .map_err(|_| "browser input could not be created")?;
    input.set_type("file");
    input.set_multiple(true);
    input.set_hidden(true);
    let (send, receive) = oneshot::channel();
    let change = Closure::once(move |_: web_sys::Event| {
        let _ = send.send(());
    });
    input.set_onchange(Some(change.as_ref().unchecked_ref()));
    input
        .add_event_listener_with_callback("cancel", change.as_ref().unchecked_ref())
        .map_err(|error| format!("{error:?}"))?;
    document
        .body()
        .ok_or("browser body is unavailable")?
        .append_child(&input)
        .map_err(|error| format!("{error:?}"))?;
    input.click();
    Ok(async move {
        let _ = receive.await;
        input.remove();
        drop(change);
        input.files().map_or_else(Vec::new, |files| {
            (0..files.length())
                .filter_map(|index| files.get(index))
                .collect()
        })
    })
}

/// The browser's file dialog. A new input each time means that choosing the
/// same file twice tells about it twice.
struct Picker {
    input: HtmlInputElement,
    listener: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for Picker {
    fn drop(&mut self) {
        self.input.set_onchange(None);
        let _ = self
            .input
            .remove_event_listener_with_callback("cancel", self.listener.as_ref().unchecked_ref());
        self.input.remove();
    }
}

/// Ask the user for one file of the kinds in `accept`, `None` when they cancel.
/// The dialog opens before this returns, as the browser asks for; without a
/// dialog there is no future. Dropping the future takes the dialog's input away.
pub(crate) fn pick_file(accept: &str) -> Option<impl Future<Output = Option<File>> + use<>> {
    let document = web_sys::window()?.document()?;
    let input = document.create_element("input").ok()?.dyn_into::<HtmlInputElement>().ok()?;
    input.set_type("file");
    input.set_accept(accept);
    input.set_multiple(false);
    input.set_hidden(true);
    let (send, receive) = oneshot::channel();
    let mut send = Some(send);
    let listener = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        if let Some(send) = send.take() {
            let _ = send.send(event.type_() == "change");
        }
    });
    let picker = Picker { input, listener };
    let callback = picker.listener.as_ref().unchecked_ref();
    picker.input.set_onchange(Some(callback));
    picker.input.add_event_listener_with_callback("cancel", callback).ok()?;
    document.body()?.append_child(&picker.input).ok()?;
    picker.input.click();
    Some(async move {
        let chosen = receive.await.unwrap_or(false);
        chosen.then(|| picker.input.files()?.get(0)).flatten()
    })
}

/// What [`post`] sends.
pub(crate) enum PostBody {
    File(File),
    Json(String),
}

/// POST `body` to the same-origin `path` with `query`. `sent` gets the part of a
/// file that is on its way, from 0 to 1, and `read` the whole text of the answer
/// as far as it is here. Ends early when `stop` does. Answers the HTTP status, 0
/// without a connection, and `None` when the browser refuses the request.
pub(crate) async fn post(
    path: &str,
    query: &[(&str, &str)],
    body: PostBody,
    mut sent: impl FnMut(f64) + 'static,
    read: impl FnMut(&str) + 'static,
    stop: impl Future<Output = ()>,
) -> Option<u16> {
    let xhr = XmlHttpRequest::new().ok()?;
    let upload = xhr.upload().ok()?;
    let mut address = path.to_owned();
    if !query.is_empty() {
        let params = web_sys::UrlSearchParams::new().ok()?;
        query.iter().for_each(|(key, value)| params.append(key, value));
        address = format!("{path}?{}", params.to_string());
    }
    xhr.open_with_async("POST", &address, true).ok()?;
    let kind = if matches!(body, PostBody::File(_)) { "application/octet-stream" } else { "application/json" };
    xhr.set_request_header("content-type", kind).ok()?;

    let read = std::rc::Rc::new(RefCell::new(read));
    let take_text = {
        let xhr = xhr.clone();
        move || {
            if let Ok(Some(text)) = xhr.response_text() {
                (read.borrow_mut())(&text);
            }
        }
    };
    let on_text = {
        let take_text = take_text.clone();
        Closure::<dyn FnMut(ProgressEvent)>::new(move |_| take_text())
    };
    let on_sent = Closure::<dyn FnMut(ProgressEvent)>::new(move |event: ProgressEvent| {
        if event.length_computable() && event.total() > 0.0 {
            sent(event.loaded() / event.total());
        }
    });
    let (settle, settled) = oneshot::channel();
    let mut settle = Some(settle);
    let on_end = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
        if let Some(settle) = settle.take() {
            let _ = settle.send(());
        }
    });
    xhr.set_onprogress(Some(on_text.as_ref().unchecked_ref()));
    xhr.set_onloadend(Some(on_end.as_ref().unchecked_ref()));
    let started = match &body {
        PostBody::File(file) => {
            upload.set_onprogress(Some(on_sent.as_ref().unchecked_ref()));
            xhr.send_with_opt_blob(Some(file))
        }
        PostBody::Json(text) => xhr.send_with_opt_str(Some(text)),
    };
    if started.is_ok() {
        let stop = std::pin::pin!(stop);
        if let futures::future::Either::Right(_) = futures::future::select(settled, stop).await {
            let _ = xhr.abort();
        }
    }
    xhr.set_onprogress(None);
    xhr.set_onloadend(None);
    upload.set_onprogress(None);
    started.ok()?;
    take_text();
    xhr.status().ok()
}

/// POST `file` to the same-origin `path` with `query` and report progress;
/// answers the response text.
pub(crate) async fn upload_file(
    path: &str,
    query: &[(&str, String)],
    file: &File,
    mut on_progress: impl FnMut(f32) + 'static,
) -> Result<String, String> {
    async {
        let params = web_sys::UrlSearchParams::new()?;
        for (key, value) in query {
            params.append(key, value);
        }
        let xhr = XmlHttpRequest::new()?;
        xhr.open_with_async("POST", &format!("{path}?{}", params.to_string()), true)?;
        xhr.set_request_header("content-type", "application/octet-stream")?;
        let upload = xhr.upload()?;
        let progress = Closure::<dyn FnMut(ProgressEvent)>::new(move |event: ProgressEvent| {
            if event.length_computable() && event.total() > 0.0 {
                on_progress((event.loaded() / event.total()).clamp(0.0, 1.0) as f32);
            }
        });
        let (sender, receiver) = oneshot::channel();
        let sender = RefCell::new(Some(sender));
        let settled = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
            if let Some(sender) = sender.borrow_mut().take() {
                let _ = sender.send(());
            }
        });
        upload.set_onprogress(Some(progress.as_ref().unchecked_ref()));
        xhr.set_onloadend(Some(settled.as_ref().unchecked_ref()));
        let result = match xhr.send_with_opt_blob(Some(file)) {
            Ok(()) => receiver.await.map_err(|_| "upload observer dropped".into()),
            Err(error) => Err(error),
        };
        upload.set_onprogress(None);
        xhr.set_onloadend(None);
        result?;
        let status = xhr.status()?;
        if !(200..300).contains(&status) {
            return Err(format!("HTTP {status}").into());
        }
        xhr.response_text()?
            .ok_or_else(|| "upload response is not text".into())
    }
    .await
    .map_err(|error: wasm_bindgen::JsValue| {
        error.as_string().unwrap_or_else(|| format!("{error:?}"))
    })
}

/// Put an image on the clipboard as PNG, the one format browsers accept. Safari
/// allows it only while a click is handled, so the writing starts with the call
/// and the picture follows.
pub(crate) fn copy_image(blob: Blob) -> impl Future<Output = Result<(), String>> + use<> {
    let written = write_image(blob);
    async move {
        let done = match written {
            Ok(written) => JsFuture::from(written).await.map(drop),
            Err(error) => Err(error),
        };
        done.map_err(|error| format!("{error:?}"))
    }
}

async fn as_png(blob: Blob) -> Result<Blob, wasm_bindgen::JsValue> {
    if blob.type_() == "image/png" {
        return Ok(blob);
    }
    let window = web_sys::window().ok_or("no window")?;
    let bitmap: web_sys::ImageBitmap =
        JsFuture::from(window.create_image_bitmap_with_blob(&blob)?)
            .await?
            .dyn_into()?;
    let canvas = web_sys::OffscreenCanvas::new(bitmap.width(), bitmap.height())?;
    let context: web_sys::OffscreenCanvasRenderingContext2d =
        canvas.get_context("2d")?.ok_or("no canvas")?.dyn_into()?;
    context.draw_image_with_image_bitmap(&bitmap, 0.0, 0.0)?;
    JsFuture::from(canvas.convert_to_blob()?).await?.dyn_into()
}

fn write_image(blob: Blob) -> Result<js_sys::Promise, wasm_bindgen::JsValue> {
    let png = wasm_bindgen_futures::future_to_promise(async move { as_png(blob).await.map(Into::into) });
    let global = js_sys::global();
    let constructor: js_sys::Function =
        js_sys::Reflect::get(&global, &"ClipboardItem".into())?.dyn_into()?;
    let formats = js_sys::Object::new();
    js_sys::Reflect::set(&formats, &"image/png".into(), &png)?;
    let item = js_sys::Reflect::construct(&constructor, &js_sys::Array::of1(&formats))?;
    let navigator = js_sys::Reflect::get(&global, &"navigator".into())?;
    let clipboard = js_sys::Reflect::get(&navigator, &"clipboard".into())?;
    let write: js_sys::Function = js_sys::Reflect::get(&clipboard, &"write".into())?.dyn_into()?;
    write.call1(&clipboard, &js_sys::Array::of1(&item))?.dyn_into()
}

/// Bytes of standard base64 `text`.
pub(crate) fn base64_decode(text: &str) -> Option<Vec<u8>> {
    // `atob` returns one character per byte.
    let binary = web_sys::window()?.atob(text).ok()?;
    Some(binary.chars().map(|byte| byte as u8).collect())
}

/// The page's `paste` listener takes clipboard files on the web.
pub(crate) fn clipboard_files(_cx: &gpui::App) -> Vec<File> {
    Vec::new()
}

/// Asked only after a paste that brought files, which the web takes elsewhere.
pub(crate) fn clipboard_has_text(_cx: &gpui::App) -> bool {
    false
}

/// A file named `name` holding `bytes` of `media_type`.
pub(crate) fn file_from_bytes(name: &str, media_type: &str, bytes: Vec<u8>) -> Option<File> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes.as_slice()));
    let options = web_sys::FilePropertyBag::new();
    options.set_type(media_type);
    File::new_with_u8_array_sequence_and_options(&parts, name, &options).ok()
}

/// The contents of `blob` as a file named `name`.
pub(crate) fn blob_file(blob: &Blob, name: &str) -> Option<File> {
    let options = web_sys::FilePropertyBag::new();
    options.set_type(&blob.type_());
    File::new_with_blob_sequence_and_options(&js_sys::Array::of1(blob), name, &options).ok()
}
