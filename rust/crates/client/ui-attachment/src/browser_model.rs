//! Browser-boundary attachment projections.
//!
//! These types carry already-localized copy and already-authorized image URLs.
//! The wasm renderer consumes them without knowing about sessions, uploads, or
//! Gateway transport; native tests exercise the same projection rules.

/// Browser transfer marker shared with `dsh-util-file-drag`.
pub const FILE_DRAG_TOKEN_TYPE: &str = "application/x-dsh-file";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserAttachmentKind {
    File,
    Image,
}

/// Upload state projected by the conversation owner.
#[derive(Clone, Debug, PartialEq)]
pub enum BrowserUpload {
    Uploading {
        loaded: f64,
        total: Option<f64>,
    },
    Ready,
    /// `refusal` is the already-localized Host refusal. Its presence makes the
    /// failure explanatory rather than retryable.
    Error {
        refusal: Option<String>,
    },
}

impl Default for BrowserUpload {
    fn default() -> Self {
        Self::Uploading {
            loaded: 0.,
            total: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrowserComposerAttachment {
    pub id: String,
    pub kind: BrowserAttachmentKind,
    /// Browser file name. Empty names receive the localized fallback here,
    /// exactly as the React composer does.
    pub name: String,
    pub bytes: f64,
    pub preview_url: Option<String>,
    /// `None` means the upload service has not published a row yet; the oracle
    /// treats that draft as uploading.
    pub upload: Option<BrowserUpload>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserCardState {
    Uploading,
    Ready,
    Error,
}

/// Fully-resolved copy used by the browser attachment surface. Template fields
/// use the oracle `{name}`, `{count}`, `{size}`, and `{label}` substitutions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserAttachmentCopy {
    pub attachment_pending: String,
    pub attachment_scroll_left: String,
    pub attachment_scroll_right: String,
    pub attachment_drop_title: String,
    pub attachment_drop_desc: String,
    pub attachment_drop_blocked: String,
    pub file_label: String,
    pub file_pending: String,
    pub file_remove: String,
    pub file_uploading: String,
    pub file_upload_failed: String,
    pub file_retry: String,
    pub image_label: String,
    pub image_pending: String,
    pub image_original: String,
    pub image_preview: String,
    pub image_close_preview: String,
    pub image_open_original: String,
    pub image_open_original_label: String,
    pub image_loading: String,
    pub image_load_failed: String,
    pub image_remove: String,
}

pub fn interpolate(template: &str, name: &str, value: &str) -> String {
    template.replace(&format!("{{{name}}}"), value)
}

impl BrowserAttachmentCopy {
    pub fn file_remove(&self, name: &str) -> String {
        interpolate(&self.file_remove, "name", name)
    }

    pub fn file_retry(&self, name: &str) -> String {
        interpolate(&self.file_retry, "name", name)
    }

    pub fn image_remove(&self, name: &str) -> String {
        interpolate(&self.image_remove, "name", name)
    }

    pub fn image_open_named(&self, label: &str) -> String {
        interpolate(&self.image_open_original_label, "label", label)
    }

    pub fn drop_description(&self, count: usize, size: &str) -> String {
        interpolate(
            &interpolate(&self.attachment_drop_desc, "count", &count.to_string()),
            "size",
            size,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComposerAttachmentProjection {
    pub id: String,
    pub kind: BrowserAttachmentKind,
    pub name: String,
    pub bytes: f64,
    pub preview_url: Option<String>,
    pub state: BrowserCardState,
    /// `Some` is a determinate fraction before clamping; `None` is the oracle's
    /// animated indeterminate bar.
    pub progress: Option<f64>,
    pub meta: String,
    pub retryable: bool,
    pub refusal: Option<String>,
    pub remove_label: String,
    pub retry_label: String,
    pub open_label: String,
    pub busy: bool,
}

pub fn determinate_progress(loaded: f64, total: Option<f64>) -> Option<f64> {
    match total {
        Some(total) if total > 0. => Some(loaded / total),
        _ => None,
    }
}

/// The width value written by the oracle. File cards clamp both ends; image
/// upload counters cannot become negative in practice, and clamping here keeps
/// the boundary total ordering explicit.
pub fn progress_width_percent(progress: f64) -> f64 {
    progress.clamp(0., 1.) * 100.
}

fn compact_unit(value: f64) -> String {
    if value < 10. {
        let rounded = ((value + f64::EPSILON) * 10.).round() / 10.;
        format!("{rounded:.1}")
    } else {
        value.round().to_string()
    }
}

fn trim_number(value: f64) -> String {
    if value.fract() == 0. {
        format!("{}", value as i64)
    } else {
        format!("{value:.1}")
    }
}

/// Compact byte text matching `fileSizeText` (`312B`, `4.2KB`, `1.5MB`, `2.4GB`).
pub fn file_size_text(bytes: f64) -> String {
    if bytes < 1024. {
        return format!("{}B", trim_number(bytes));
    }
    let kb = bytes / 1024.;
    if kb < 1024. {
        return format!("{}KB", compact_unit(kb));
    }
    let mb = kb / 1024.;
    if mb < 1024. {
        return format!("{}MB", compact_unit(mb));
    }
    format!("{}GB", compact_unit(mb / 1024.))
}

/// Extract the final suffix without changing case, using either path separator.
pub fn file_extension(path: &str) -> &str {
    let start = path.rfind(['/', '\\']).map_or(0, |separator| separator + 1);
    let name = &path[start..];
    name.rfind('.').map_or("", |dot| &name[dot + 1..])
}

/// Ready-file metadata: uppercase suffix capped at eight characters, then size.
pub fn ready_file_meta(name: &str, bytes: f64) -> String {
    let extension = file_extension(name).to_uppercase();
    let extension = extension.chars().take(8).collect::<String>();
    let size = file_size_text(bytes);
    match (extension.is_empty(), size.is_empty()) {
        (false, false) => format!("{extension} {size}"),
        (false, true) => extension,
        (true, false) => size,
        (true, true) => String::new(),
    }
}

pub fn project_composer_attachment(
    attachment: &BrowserComposerAttachment,
    copy: &BrowserAttachmentCopy,
) -> ComposerAttachmentProjection {
    let upload = attachment.upload.clone().unwrap_or_default();
    let (state, progress, refusal) = match upload {
        BrowserUpload::Uploading { loaded, total } => (
            BrowserCardState::Uploading,
            determinate_progress(loaded, total),
            None,
        ),
        BrowserUpload::Ready => (BrowserCardState::Ready, None, None),
        BrowserUpload::Error { refusal } => (BrowserCardState::Error, None, refusal),
    };
    let fallback = match attachment.kind {
        BrowserAttachmentKind::File => &copy.file_label,
        BrowserAttachmentKind::Image => &copy.image_pending,
    };
    let name = if attachment.name.is_empty() {
        fallback.clone()
    } else {
        attachment.name.clone()
    };
    let meta = match state {
        BrowserCardState::Uploading => copy.file_uploading.clone(),
        BrowserCardState::Ready => ready_file_meta(&name, attachment.bytes),
        BrowserCardState::Error => copy.file_upload_failed.clone(),
    };
    let retryable = state == BrowserCardState::Error && refusal.is_none();
    ComposerAttachmentProjection {
        id: attachment.id.clone(),
        kind: attachment.kind,
        remove_label: match attachment.kind {
            BrowserAttachmentKind::File => copy.file_remove(&name),
            BrowserAttachmentKind::Image => copy.image_remove(&name),
        },
        retry_label: copy.file_retry(&name),
        open_label: copy.image_open_original.clone(),
        busy: state == BrowserCardState::Uploading,
        name,
        bytes: attachment.bytes,
        preview_url: attachment.preview_url.clone(),
        state,
        progress,
        meta,
        retryable,
        refusal,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserImageVariant {
    Single,
    Tile,
    Thumbnail,
}

pub fn browser_image_variant(
    count: usize,
    compact: bool,
    thumbnail: bool,
) -> Option<BrowserImageVariant> {
    if count == 0 {
        None
    } else if thumbnail {
        Some(BrowserImageVariant::Thumbnail)
    } else if compact || count > 1 {
        Some(BrowserImageVariant::Tile)
    } else {
        Some(BrowserImageVariant::Single)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserObjectPosition {
    CenterTop,
    LeftCenter,
    Center,
}

impl BrowserObjectPosition {
    pub fn css(self) -> &'static str {
        match self {
            Self::CenterTop => "center top",
            Self::LeftCenter => "left center",
            Self::Center => "center",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrowserSingleFit {
    pub width: u32,
    pub height: u32,
    pub object_position: BrowserObjectPosition,
}

/// Anchor geometry supplied to [`place_browser_tooltip`], in viewport pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrowserAnchorRect {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

/// Tooltip side selected by viewport fitting (`tooltip-placement.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserTooltipSide {
    Right,
    Left,
    Bottom,
    Top,
}

/// Border-box placement before the CSS transform anchoring used by the oracle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrowserTooltipPlacement {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub side: BrowserTooltipSide,
    pub overflow: bool,
}

/// Deterministic tooltip placement transcribed from
/// `ui-primitives/src/tooltip-placement.ts`; attachment refusals request a
/// bottom placement with a twelve-pixel gap.
pub fn place_browser_tooltip(
    anchor: BrowserAnchorRect,
    width: f64,
    height: f64,
    viewport_width: f64,
    viewport_height: f64,
    gap: f64,
    preferred: BrowserTooltipSide,
) -> BrowserTooltipPlacement {
    let margin = 12.;
    let width = width.min((viewport_width - margin * 2.).max(0.));
    let height = height.min((viewport_height - margin * 2.).max(0.));
    let clamp_x = |x: f64| x.max(margin).min(viewport_width - margin - width);
    let clamp_y = |y: f64| y.max(margin).min(viewport_height - margin - height);
    let center_y = clamp_y((anchor.top + anchor.bottom - height) / 2.);
    let center_x = clamp_x((anchor.left + anchor.right - width) / 2.);
    let position = |side| match side {
        BrowserTooltipSide::Right => (anchor.right + 10., center_y),
        BrowserTooltipSide::Left => (anchor.left - 10. - width, center_y),
        BrowserTooltipSide::Bottom => (center_x, anchor.bottom + gap),
        BrowserTooltipSide::Top => (center_x, anchor.top - gap - height),
    };
    let opposite = match preferred {
        BrowserTooltipSide::Right => BrowserTooltipSide::Left,
        BrowserTooltipSide::Left => BrowserTooltipSide::Right,
        BrowserTooltipSide::Bottom => BrowserTooltipSide::Top,
        BrowserTooltipSide::Top => BrowserTooltipSide::Bottom,
    };
    let (first_perpendicular, second_perpendicular) = if matches!(
        preferred,
        BrowserTooltipSide::Right | BrowserTooltipSide::Left
    ) {
        (BrowserTooltipSide::Bottom, BrowserTooltipSide::Top)
    } else {
        (BrowserTooltipSide::Right, BrowserTooltipSide::Left)
    };
    for side in [
        preferred,
        opposite,
        first_perpendicular,
        second_perpendicular,
    ] {
        let (left, top) = position(side);
        if left >= margin
            && top >= margin
            && left + width <= viewport_width - margin
            && top + height <= viewport_height - margin
        {
            return BrowserTooltipPlacement {
                left,
                top,
                width,
                height,
                side,
                overflow: false,
            };
        }
    }
    let (left, top) = position(preferred);
    BrowserTooltipPlacement {
        left: clamp_x(left),
        top: clamp_y(top),
        width,
        height,
        side: preferred,
        overflow: true,
    }
}

/// DeepSeek Chat's lone-image rule: long edge 240px, aspect ratio clamped to
/// `[0.25, 4]`, and never upscaled past the natural dimensions.
pub fn browser_single_fit(width: u32, height: u32) -> BrowserSingleFit {
    let width = width.max(1) as f32;
    let height = height.max(1) as f32;
    let natural = width / height;
    let ratio = natural.clamp(0.25, 4.);
    let (box_width, box_height) = if ratio >= 1. {
        (240., 240. / ratio)
    } else {
        (240. * ratio, 240.)
    };
    let scale = (width / box_width).min(height / box_height).min(1.);
    BrowserSingleFit {
        width: ((box_width * scale).round() as u32).max(1),
        height: ((box_height * scale).round() as u32).max(1),
        object_position: if natural < 0.25 {
            BrowserObjectPosition::CenterTop
        } else if natural > 4. {
            BrowserObjectPosition::LeftCenter
        } else {
            BrowserObjectPosition::Center
        },
    }
}

/// One already-resolved history image consumed by the wasm gallery.
#[derive(Clone, Debug, PartialEq)]
pub struct BrowserMessageImage {
    pub key: String,
    pub label: String,
    pub file_name: String,
    pub source: Option<String>,
    pub error: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub media_type: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrowserMessageImageProjection {
    pub key: String,
    pub label: String,
    pub file_name: String,
    pub source: Option<String>,
    pub error: bool,
    pub variant: BrowserImageVariant,
    pub fit: Option<BrowserSingleFit>,
    pub open_label: String,
    pub loading: bool,
    pub media_type: Option<String>,
}

pub fn project_message_image(
    image: &BrowserMessageImage,
    variant: BrowserImageVariant,
    copy: &BrowserAttachmentCopy,
) -> BrowserMessageImageProjection {
    let dimensions = match (image.width, image.height) {
        (Some(width), Some(height)) => Some((width, height)),
        _ => None,
    };
    let fit = (variant == BrowserImageVariant::Single).then(|| match dimensions {
        Some((width, height)) => browser_single_fit(width, height),
        None => browser_single_fit(240, 240),
    });
    BrowserMessageImageProjection {
        key: image.key.clone(),
        label: image.label.clone(),
        file_name: image.file_name.clone(),
        source: image.source.clone(),
        error: image.error,
        variant,
        fit,
        open_label: copy.image_open_named(&image.label),
        loading: image.source.is_none() && !image.error,
        media_type: image.media_type.clone(),
    }
}

/// Indices into the ordered file list whose entries are directories.
pub fn dropped_directory_indices(
    file_kind_items: &[Option<bool>],
    file_count: usize,
) -> std::collections::BTreeSet<usize> {
    let mut directories = std::collections::BTreeSet::new();
    for (index, directory) in file_kind_items.iter().take(file_count).enumerate() {
        if *directory == Some(true) {
            directories.insert(index);
        }
    }
    directories
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy() -> BrowserAttachmentCopy {
        BrowserAttachmentCopy {
            attachment_pending: "Pending attachments".into(),
            attachment_scroll_left: "Scroll attachments left".into(),
            attachment_scroll_right: "Scroll attachments right".into(),
            attachment_drop_title: "Drag files or images here to add them".into(),
            attachment_drop_desc: "Image limit: up to {count} images, {size} each".into(),
            attachment_drop_blocked: "Files and images cannot be added right now".into(),
            file_label: "File".into(),
            file_pending: "Pending file".into(),
            file_remove: "Remove file {name}".into(),
            file_uploading: "Uploading…".into(),
            file_upload_failed: "Upload failed, click to retry".into(),
            file_retry: "Retry upload {name}".into(),
            image_label: "Image".into(),
            image_pending: "Pending image".into(),
            image_original: "Original image".into(),
            image_preview: "Original image preview".into(),
            image_close_preview: "Close original image preview".into(),
            image_open_original: "View original".into(),
            image_open_original_label: "{label}, view original".into(),
            image_loading: "Loading image…".into(),
            image_load_failed: "Image failed to load; click to retry".into(),
            image_remove: "Remove image {name}".into(),
        }
    }

    #[test]
    fn composer_projection_matches_upload_states_and_fallbacks() {
        let file = BrowserComposerAttachment {
            id: "f".into(),
            kind: BrowserAttachmentKind::File,
            name: ".env".into(),
            bytes: 3.,
            preview_url: None,
            upload: Some(BrowserUpload::Ready),
        };
        let ready = project_composer_attachment(&file, &copy());
        assert_eq!(ready.meta, "ENV 3B");
        assert_eq!(ready.state, BrowserCardState::Ready);

        let uploading = BrowserComposerAttachment {
            upload: Some(BrowserUpload::Uploading {
                loaded: 1.,
                total: Some(4.),
            }),
            ..file.clone()
        };
        let row = project_composer_attachment(&uploading, &copy());
        assert_eq!(row.progress, Some(0.25));
        assert_eq!(progress_width_percent(row.progress.unwrap()), 25.);
        assert_eq!(row.meta, "Uploading…");
        assert!(row.busy);

        let image = BrowserComposerAttachment {
            id: "i".into(),
            kind: BrowserAttachmentKind::Image,
            name: String::new(),
            bytes: 0.,
            preview_url: Some("blob:i".into()),
            upload: Some(BrowserUpload::Error { refusal: None }),
        };
        let row = project_composer_attachment(&image, &copy());
        assert_eq!(row.name, "Pending image");
        assert_eq!(row.retry_label, "Retry upload Pending image");
        assert_eq!(row.remove_label, "Remove image Pending image");
        assert!(row.retryable);

        let refused = BrowserComposerAttachment {
            upload: Some(BrowserUpload::Error {
                refusal: Some("too large".into()),
            }),
            ..image
        };
        let row = project_composer_attachment(&refused, &copy());
        assert!(!row.retryable);
        assert_eq!(row.refusal.as_deref(), Some("too large"));
    }

    #[test]
    fn image_fit_variant_and_directory_projection_match_the_oracle() {
        assert_eq!(
            browser_image_variant(1, false, false),
            Some(BrowserImageVariant::Single)
        );
        assert_eq!(
            browser_image_variant(1, true, false),
            Some(BrowserImageVariant::Tile)
        );
        assert_eq!(
            browser_image_variant(4, false, true),
            Some(BrowserImageVariant::Thumbnail)
        );
        let tall = browser_single_fit(100, 2000);
        assert_eq!((tall.width, tall.height), (60, 240));
        assert_eq!(tall.object_position.css(), "center top");
        let wide = browser_single_fit(4000, 100);
        assert_eq!((wide.width, wide.height), (240, 60));
        assert_eq!(wide.object_position.css(), "left center");
        let small = browser_single_fit(100, 100);
        assert_eq!((small.width, small.height), (100, 100));

        let dirs = dropped_directory_indices(&[Some(true), None, Some(false)], 2);
        assert!(dirs.contains(&0));
        assert_eq!(dirs.len(), 1);
    }

    #[test]
    fn tooltip_placement_matches_bottom_opposite_then_perpendicular_fitting() {
        let placement = place_browser_tooltip(
            BrowserAnchorRect {
                left: 100.,
                right: 164.,
                top: 100.,
                bottom: 164.,
            },
            120.,
            28.,
            800.,
            600.,
            8.,
            BrowserTooltipSide::Top,
        );
        assert_eq!(placement.side, BrowserTooltipSide::Top);
        assert_eq!(placement.left, 72.);
        assert_eq!(placement.top, 64.);
        assert!(!placement.overflow);

        let flipped = place_browser_tooltip(
            BrowserAnchorRect {
                left: 100.,
                right: 164.,
                top: 8.,
                bottom: 72.,
            },
            120.,
            28.,
            800.,
            640.,
            8.,
            BrowserTooltipSide::Top,
        );
        assert_eq!(flipped.side, BrowserTooltipSide::Bottom);
        assert_eq!(flipped.top, 80.);
    }
}
