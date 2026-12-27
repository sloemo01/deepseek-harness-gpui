use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, Hsla, IntoElement, PathBuilder, canvas, div, point,
    prelude::*, px,
};
use serde::Deserialize;

use crate::platform::File;
pub(super) use crate::platform::{decode_image as decode, pick_files};

use super::image_limits::refusal_reason;

const UPLOAD_PATH: &str = "/api/session/uploadFileBinary";

#[derive(Clone)]
pub(super) struct Attachment {
    pub(super) id: uuid::Uuid,
    pub(super) file: File,
    pub(super) state: Upload,
    /// What was drawn on the picture, to go on with.
    pub(super) edited: Option<std::rc::Rc<Edited>>,
}

impl Attachment {
    /// A file that still has to be sent to the Host.
    pub(super) fn queued(file: File) -> Self {
        Self { id: uuid::Uuid::new_v4(), file, state: Upload::Queued, edited: None }
    }
}

/// What was done to a picture before it was added to the draft.
#[derive(Clone)]
pub(super) struct Edited {
    /// The picture as it was before.
    pub(super) original: std::rc::Rc<super::message_images::Loaded>,
    pub(super) edits: super::image_edits::Edits,
    /// The attachment that marks the area to remove.
    pub(super) mask: Option<uuid::Uuid>,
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
pub(super) async fn inline(file: &File) -> Option<std::rc::Rc<str>> {
    crate::platform::file_base64(file).await
}

pub(super) fn is_image(media_type: &str) -> bool {
    matches!(
        media_type,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    )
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
    let mut query = vec![("sessionId", session.to_owned())];
    let name = file.name();
    if !name.is_empty() {
        query.push(("name", name));
    }
    let media_type = file.type_();
    if is_image(&media_type) {
        query.push(("mediaType", media_type));
    }
    let body = crate::platform::upload_file(UPLOAD_PATH, &query, file, move |progress| {
        on_progress(progress)
    })
    .await?;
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
    let id = gpui::SharedString::from(format!("file-card-spin-{id}"));
    gpui::live(id, Duration::from_millis(800), move |turn| {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let center = bounds.center();
                let angle = (turn - 0.125) * std::f32::consts::TAU;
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
    })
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
