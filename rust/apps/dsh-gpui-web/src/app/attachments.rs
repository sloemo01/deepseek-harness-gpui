use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use futures::channel::oneshot;
use gpui::{
    Animation, AnimationExt, AnyElement, Hsla, IntoElement, PathBuilder, RenderImage, canvas, div,
    point, prelude::*, px,
};
use serde::Deserialize;
use wasm_bindgen::{JsCast, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    File, HtmlImageElement, HtmlInputElement, OffscreenCanvas, OffscreenCanvasRenderingContext2d,
    ProgressEvent, Url, XmlHttpRequest,
};

use super::image_limits::refusal_reason;

const UPLOAD_PATH: &str = "/api/session/uploadFileBinary";

#[derive(Clone)]
pub(super) struct Attachment {
    pub(super) id: uuid::Uuid,
    pub(super) file: File,
    pub(super) state: Upload,
}

#[derive(Clone)]
pub(super) enum Upload {
    Queued,
    Uploading(Option<f32>),
    Ready(String),
    /// The contents in base64, which a message to a subagent carries itself.
    Inline(std::rc::Rc<str>),
    /// With the reason when the Host refused the file, which a retry can't change.
    Failed(Option<String>),
}

/// The contents of `file` in base64.
pub(super) async fn inline(file: &web_sys::File) -> Option<std::rc::Rc<str>> {
    let buffer = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
        .await
        .ok()?;
    let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
    let text: String = bytes.into_iter().map(char::from).collect();
    Some(web_sys::window()?.btoa(&text).ok()?.into())
}

pub(super) fn is_image(media_type: &str) -> bool {
    matches!(
        media_type,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    )
}

/// A part of an image, `(x, y, width, height)`, and the pixels to draw it at.
pub(super) type Crop = ((f64, f64, f64, f64), (f64, f64));

/// Decode an image through the browser, with its natural size. `crops` maps
/// that size to the parts to draw.
pub(super) async fn decode(
    blob: &web_sys::Blob,
    crops: impl FnOnce(f64, f64) -> Vec<Crop>,
) -> Option<(Vec<Arc<RenderImage>>, (f32, f32))> {
    let source = Url::create_object_url_with_blob(blob).ok()?;
    let result = async {
        let image = HtmlImageElement::new().ok()?;
        image.set_src(&source);
        JsFuture::from(image.decode()).await.ok()?;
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

pub(super) fn pick_files() -> Result<impl Future<Output = Vec<File>>, String> {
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Receipt {
    receipt_id: String,
}

pub(super) struct UploadError {
    pub(super) message: String,
    /// Why the Host refused the file.
    pub(super) refusal: Option<String>,
}

impl From<String> for UploadError {
    fn from(message: String) -> Self {
        Self {
            message,
            refusal: None,
        }
    }
}

pub(super) async fn upload(
    session: &str,
    file: &File,
    mut on_progress: impl FnMut(f32) + 'static,
) -> Result<String, UploadError> {
    let body = async {
        let query = web_sys::UrlSearchParams::new()?;
        query.append("sessionId", session);
        let name = file.name();
        if !name.is_empty() {
            query.append("name", &name);
        }
        let media_type = file.type_();
        if is_image(&media_type) {
            query.append("mediaType", &media_type);
        }
        let xhr = XmlHttpRequest::new()?;
        xhr.open_with_async(
            "POST",
            &format!("{UPLOAD_PATH}?{}", query.to_string()),
            true,
        )?;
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
    })?;
    let envelope: serde_json::Value =
        serde_json::from_str(&body).map_err(|error| error.to_string())?;
    if envelope["ok"].as_bool() != Some(true) {
        let error = &envelope["error"];
        return Err(UploadError {
            message: error["message"]
                .as_str()
                .unwrap_or("File upload failed")
                .to_owned(),
            refusal: refusal_reason(error).map(str::to_owned),
        });
    }
    serde_json::from_value::<Receipt>(envelope["value"].clone())
        .map(|receipt| receipt.receipt_id)
        .map_err(|error| error.to_string().into())
}

pub(super) fn upload_spinner(id: uuid::Uuid, color: Hsla) -> AnyElement {
    let turns = Rc::new(Cell::new(0.0_f32));
    let paint_turns = turns.clone();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let center = bounds.center();
            let angle = (paint_turns.get() - 0.125) * std::f32::consts::TAU;
            let point_at =
                |angle: f32| center + point(px(9.0 * angle.cos()), px(9.0 * angle.sin()));
            let mut arc = PathBuilder::stroke(px(2.0));
            arc.move_to(point_at(angle));
            arc.arc_to(
                point(px(9.0), px(9.0)),
                px(0.0),
                true,
                true,
                point_at(angle + 1.5 * std::f32::consts::PI),
            );
            if let Ok(path) = arc.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(20.0))
    .with_animation(
        gpui::SharedString::from(format!("file-card-spin-{id}")),
        Animation::new(Duration::from_millis(800)).repeat(),
        move |element, delta| {
            turns.set(delta);
            element
        },
    )
    .into_any_element()
}

pub(super) fn upload_progress(
    id: uuid::Uuid,
    progress: Option<f32>,
    image: bool,
    fill: Hsla,
    track: Hsla,
) -> impl IntoElement {
    let inset = if image { 8.0 } else { 12.0 };
    let card_width = if image { 64.0 } else { 240.0 };
    let width = (card_width - 2.0 * inset) * 0.35;
    let bar = div().relative().h_full().rounded(px(1.0)).bg(fill);
    let bar = if let Some(progress) = progress {
        bar.w(gpui::relative(progress)).into_any_element()
    } else if image && super::motion::reduced() {
        bar.w(px(width)).into_any_element()
    } else {
        bar.w(px(width))
            .with_animation(
                gpui::SharedString::from(format!("upload-progress-{id}")),
                Animation::new(Duration::from_millis(2400)).repeat(),
                move |bar, t| bar.left(px(width * progress_offset(t))),
            )
            .into_any_element()
    };
    div()
        .absolute()
        .left(px(inset))
        .right(px(inset))
        .bottom(px(if image { 6.0 } else { 5.0 }))
        .h(px(2.0))
        .rounded(px(1.0))
        .bg(track)
        .overflow_hidden()
        .child(bar)
}

fn progress_offset(t: f32) -> f32 {
    let direction = 1.0 - (2.0 * t - 1.0).abs();
    let eased = dsh_client_ui_core::layout::metrics::motion::cubic_bezier(
        (0.42, 0.0, 0.58, 1.0),
        direction,
    );
    -0.7 + 2.9 * eased
}
