use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use dsh_ui_prelude::{ActiveTheme, Localize, icons::icon, locale::ns};
use futures::channel::oneshot;
use gpui::{
    Animation, AnimationExt, AnyElement, App, Hsla, IntoElement, ParentElement, PathBuilder,
    RenderImage, Styled, WeakEntity, canvas, div, img, point, prelude::*, px,
};
use serde::Deserialize;
use wasm_bindgen::{JsCast, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    File, HtmlImageElement, HtmlInputElement, OffscreenCanvas, OffscreenCanvasRenderingContext2d,
    ProgressEvent, Url, XmlHttpRequest,
};

use super::Hero;

const UPLOAD_PATH: &str = "/api/session/uploadFileBinary";
pub(super) const MAX_FILES: usize = 12;

#[derive(Clone)]
pub(super) struct Attachment {
    pub(super) id: uuid::Uuid,
    pub(super) file: File,
    pub(super) state: Upload,
    pub(super) thumbnail: Option<Arc<RenderImage>>,
}

#[derive(Clone)]
pub(super) enum Upload {
    Queued,
    Uploading(Option<f32>),
    Ready(String),
    Failed,
}

pub(super) fn is_image(media_type: &str) -> bool {
    matches!(
        media_type,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    )
}

pub(super) async fn thumbnail(file: &File) -> Option<Arc<RenderImage>> {
    const EDGE: u32 = 128;
    let source = Url::create_object_url_with_blob(file).ok()?;
    let result = async {
        let image = HtmlImageElement::new().ok()?;
        image.set_src(&source);
        JsFuture::from(image.decode()).await.ok()?;
        let width = f64::from(image.natural_width());
        let height = f64::from(image.natural_height());
        let side = width.min(height);
        if side == 0.0 {
            return None;
        }
        let canvas = OffscreenCanvas::new(EDGE, EDGE).ok()?;
        let ctx = canvas
            .get_context("2d")
            .ok()??
            .dyn_into::<OffscreenCanvasRenderingContext2d>()
            .ok()?;
        let edge = f64::from(EDGE);
        ctx.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
            &image,
            (width - side) / 2.0,
            (height - side) / 2.0,
            side,
            side,
            0.0,
            0.0,
            edge,
            edge,
        )
        .ok()?;
        let mut bytes = ctx.get_image_data(0.0, 0.0, edge, edge).ok()?.data().0;
        for pixel in bytes.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let rgba = image::RgbaImage::from_raw(EDGE, EDGE, bytes)?;
        Some(Arc::new(RenderImage::new([image::Frame::new(rgba)])))
    }
    .await;
    let _ = Url::revoke_object_url(&source);
    result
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
            (0..files.length().min(MAX_FILES as u32))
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

pub(super) async fn upload(
    session: &str,
    file: &File,
    mut on_progress: impl FnMut(f32) + 'static,
) -> Result<String, String> {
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
        return Err(envelope["error"]["message"]
            .as_str()
            .unwrap_or("File upload failed")
            .to_owned());
    }
    serde_json::from_value::<Receipt>(envelope["value"].clone())
        .map(|receipt| receipt.receipt_id)
        .map_err(|error| error.to_string())
}

fn upload_spinner(id: uuid::Uuid, color: Hsla) -> AnyElement {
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

fn upload_progress(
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

pub(super) fn render(
    rows: &[Attachment],
    locked: bool,
    owner: WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    if rows.is_empty() {
        return None;
    }
    let p = cx.theme().palette;
    Some(
        div()
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .children(rows.iter().map(|row| {
                let id = row.id;
                let button = |name: &'static str, glyph, retry| {
                    let owner = owner.clone();
                    div()
                        .id(gpui::SharedString::from(format!("{name}-{id}")))
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(!locked, |button| {
                            button.cursor_pointer().on_click(move |_, window, cx| {
                                let _ = owner.update(cx, |hero, cx| {
                                    hero.change_attachment(id, retry, window, cx)
                                });
                            })
                        })
                        .child(icon(glyph).size(14.0))
                };
                if let Upload::Queued | Upload::Uploading(_) = row.state {
                    let progress = match row.state {
                        Upload::Uploading(progress) => progress,
                        _ => None,
                    };
                    if is_image(&row.file.type_()) {
                        let group = gpui::SharedString::from(format!("pending-image-{id}"));
                        return div()
                            .id(group.clone())
                            .group(group.clone())
                            .relative()
                            .flex_none()
                            .size(px(64.0))
                            .child(
                                div()
                                    .size_full()
                                    .rounded(px(16.0))
                                    .overflow_hidden()
                                    .border(px(0.5))
                                    .border_color(p.alias_border_l2_darkmode_thin)
                                    .bg(p.alias_interactive_bg_hover)
                                    .children(
                                        row.thumbnail
                                            .clone()
                                            .map(|image| img(image).size_full().rounded(px(16.0))),
                                    ),
                            )
                            .when(matches!(row.state, Upload::Uploading(_)), |tile| {
                                tile.child(upload_progress(
                                    id,
                                    progress,
                                    true,
                                    p.alias_brand_primary.into(),
                                    p.specific_file_upload_track.into(),
                                ))
                            })
                            .child(
                                button("remove-image", "close-fill", false)
                                    .absolute()
                                    .top(px(4.0))
                                    .right(px(4.0))
                                    .size(px(18.0))
                                    .rounded_full()
                                    .bg(p.alias_button_contrast_fill)
                                    .text_color(p.alias_label_primary_inverted)
                                    .opacity(0.0)
                                    .group_hover(group, |button| button.opacity(1.0)),
                            );
                    }
                    return div()
                        .id(gpui::SharedString::from(format!("pending-file-{id}")))
                        .relative()
                        .flex()
                        .items_center()
                        .flex_none()
                        .w(px(240.0))
                        .h(px(64.0))
                        .gap(px(10.0))
                        .rounded(px(16.0))
                        .border(px(0.5))
                        .border_color(p.alias_border_l2)
                        .bg(p.specific_input_major)
                        .px(px(12.0))
                        .child(
                            div()
                                .size(px(28.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(upload_spinner(id, p.alias_label_primary.into())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    dsh_ui_prelude::components::truncated(row.file.name())
                                        .text_size(px(14.0))
                                        .line_height(px(22.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(p.alias_label_primary),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .line_height(px(15.0))
                                        .text_color(p.alias_label_tertiary)
                                        .child(cx.t(ns::CONVERSATION, "file.uploading")),
                                ),
                        )
                        .child(
                            button("remove-file", "close-outline", false)
                                .absolute()
                                .right(px(6.0))
                                .top(px(6.0)),
                        )
                        .child(upload_progress(
                            id,
                            progress,
                            false,
                            p.alias_brand_primary.into(),
                            p.specific_file_upload_track.into(),
                        ));
                }
                div()
                    .id(gpui::SharedString::from(format!("file-{id}")))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .max_w(px(220.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(p.alias_border_l2)
                    .px(px(8.0))
                    .py(px(3.0))
                    .text_size(px(12.0))
                    .child(icon("paperclip-outline").size(14.0))
                    .child(dsh_ui_prelude::components::truncated(row.file.name()))
                    .when(matches!(row.state, Upload::Failed), |row| {
                        row.text_color(p.alias_state_error_primary).child(button(
                            "retry-file",
                            "refresh-outline",
                            true,
                        ))
                    })
                    .child(button("remove-file", "close-outline", false))
            }))
            .into_any_element(),
    )
}
