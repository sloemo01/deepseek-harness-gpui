//! The Host's image limits and the messages for refused attachments.

use dsh_ui_prelude::Localize;
use gpui::{App, SharedString};
use serde::Deserialize;
use serde_json::Value;

const NS: &str = "conversation";

/// The `imageLimits` projection.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ImageLimits {
    max_image_bytes: u64,
    max_images_per_message: usize,
    max_message_image_bytes: u64,
    max_image_dimension: u32,
    media_types: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum Excess {
    Count,
    Image,
    Total,
}

impl ImageLimits {
    /// The first limit that adding `added` files to a draft that already holds
    /// images of the sizes `held` would break. Only images are limited.
    fn excess<'a>(
        &self,
        held: impl Iterator<Item = u64>,
        added: impl Iterator<Item = (&'a str, u64)>,
    ) -> Option<Excess> {
        let added: Vec<u64> = added
            .filter(|(media_type, _)| self.media_types.iter().any(|known| known == media_type))
            .map(|(_, bytes)| bytes)
            .collect();
        let (held, held_bytes) = held.fold((0, 0), |(count, sum), bytes| (count + 1, sum + bytes));
        if held + added.len() > self.max_images_per_message {
            Some(Excess::Count)
        } else if added.iter().any(|bytes| *bytes > self.max_image_bytes) {
            Some(Excess::Image)
        } else if held_bytes + added.iter().sum::<u64>() > self.max_message_image_bytes {
            Some(Excess::Total)
        } else {
            None
        }
    }

    /// Why the files can't be added, or `None` when they can.
    pub(super) fn refusal<'a>(
        &self,
        held: impl Iterator<Item = u64>,
        added: impl Iterator<Item = (&'a str, u64)>,
        cx: &App,
    ) -> Option<SharedString> {
        self.excess(held, added)
            .map(|excess| self.excess_text(&excess, cx))
    }

    fn excess_text(&self, excess: &Excess, cx: &App) -> SharedString {
        let (key, name, value) = match excess {
            Excess::Count => (
                "image.tooMany",
                "count",
                self.max_images_per_message.to_string(),
            ),
            Excess::Image => (
                "image.fileTooLarge",
                "size",
                size_text(self.max_image_bytes),
            ),
            Excess::Total => (
                "image.totalTooLarge",
                "size",
                size_text(self.max_message_image_bytes),
            ),
        };
        cx.t_with(NS, key, &[(name, &value)]).into()
    }

    /// The limits as the second line of the drop invitation.
    pub(super) fn invitation(&self, cx: &App) -> SharedString {
        cx.t_with(
            NS,
            "attachment.dropDesc",
            &[
                ("count", &self.max_images_per_message.to_string()),
                ("size", &size_text(self.max_image_bytes)),
            ],
        )
        .into()
    }
}

fn size_text(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if bytes.is_multiple_of(MB) {
        format!("{}MB", bytes / MB)
    } else {
        format!("{:.1}MB", bytes as f64 / MB as f64)
    }
}

/// The message for an attachment the Host refused with `reason`.
pub(super) fn attachment_error_text(
    reason: &str,
    limits: Option<&ImageLimits>,
    cx: &App,
) -> SharedString {
    let key = match reason {
        "MODEL_DOES_NOT_SUPPORT_IMAGES" => Some("image.modelUnsupported"),
        "FILE_NOT_STAGED" => Some("file.notStaged"),
        "IMAGE_TOO_MANY_PIXELS" => Some("image.tooManyPixels"),
        "INVALID_IMAGE" | "IMAGE_TYPE_MISMATCH" => Some("image.unsupportedType"),
        _ => None,
    };
    if let Some(key) = key {
        return cx.t(NS, key).into();
    }
    if let Some(limits) = limits {
        match reason {
            "IMAGE_DIMENSION_TOO_LARGE" => {
                let size = limits.max_image_dimension.to_string();
                return cx
                    .t_with(NS, "image.dimensionTooLarge", &[("size", &size)])
                    .into();
            }
            "TOO_MANY_IMAGES" => return limits.excess_text(&Excess::Count, cx),
            "IMAGE_TOO_LARGE" => return limits.excess_text(&Excess::Image, cx),
            "IMAGES_TOO_LARGE" => return limits.excess_text(&Excess::Total, cx),
            _ => {}
        }
    }
    cx.t_with(NS, "image.sendFailed", &[("reason", reason)])
        .into()
}

/// The refusal reason of an attachment error answered by the Host.
pub(super) fn refusal_reason(error: &Value) -> Option<&str> {
    matches!(
        error["code"].as_str(),
        Some("session/attachment-invalid" | "subagent/attachment-invalid")
    )
    .then(|| error["details"]["reason"].as_str())
    .flatten()
}

/// The message for a prompt the Host refused with `error`.
pub(super) fn prompt_error_text(
    error: &Value,
    limits: Option<&ImageLimits>,
    cx: &App,
) -> SharedString {
    if let Some(reason) = refusal_reason(error) {
        return attachment_error_text(reason, limits, cx);
    }
    let code = error["code"].as_str().unwrap_or_default();
    if code == "session/writer-held" {
        return cx.t(NS, "error.sessionInUse").into();
    }
    let message = error["message"].as_str().unwrap_or("request failed");
    format!("{message} ({code})").into()
}
