//! Link and permission glyph classification plus native inline-vector artwork.

use dsh_ui_prelude::{
    div,
    gpui::{Image, ImageFormat, Img, IntoElement, SharedString, img, prelude::*},
    px,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkIconKind {
    Url,
    Folder,
    Code,
    Image,
    Document,
    Other,
}

/// Derives a file path's link-icon category from its extension, like the
/// oracle's `classifyLinkPath`: unknown and missing extensions use the plain
/// paper glyph; the result is never `Url` or `Folder`.
pub fn classify_link_path(path: &str) -> LinkIconKind {
    use crate::units::u129a::{FileType, classify_file_type, file_extension};
    use crate::units::u129b::{is_code_file_type, is_link_code_extension};
    let file_type = classify_file_type(path, None);
    let extension = file_extension(path);
    if is_code_file_type(file_type.as_str()) {
        return if is_link_code_extension(extension) {
            LinkIconKind::Code
        } else {
            LinkIconKind::Other
        };
    }
    if extension.is_empty() {
        return LinkIconKind::Other;
    }
    match file_type {
        FileType::Code | FileType::Html => LinkIconKind::Code,
        FileType::Image => LinkIconKind::Image,
        FileType::Excel | FileType::Pdf | FileType::Ppt | FileType::Word => LinkIconKind::Document,
        FileType::Markdown
        | FileType::Other
        | FileType::Video
        | FileType::Folder
        | FileType::Detailed(_) => LinkIconKind::Other,
    }
}

fn svg_img(path_data: &str, size: f32, stroke_width: f32) -> Img {
    let source = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="{stroke_width}" stroke-linecap="round" stroke-linejoin="round">{path_data}</svg>"#
    );
    img(std::sync::Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        source.into_bytes(),
    )))
    .w(px(size))
    .h(px(size))
}

const GLOBE: &str = r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3c2.2 2.4 3.4 5.4 3.4 9s-1.2 6.6-3.4 9c-2.2-2.4-3.4-5.4-3.4-9S9.8 5.4 12 3z"/>"#;
const FOLDER: &str =
    r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#;
const CODE: &str = r#"<path d="m8 7-5 5 5 5"/><path d="m16 7 5 5-5 5"/><path d="m13.5 4-3 16"/>"#;
const IMAGE: &str = r#"<rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="8.5" cy="10" r="1.5"/><path d="m5 18 5-5 3 3 3.5-3.5L21 17"/>"#;
const DOCUMENT: &str =
    r#"<path d="M6 2h8l5 5v15H6z"/><path d="M14 2v5h5"/><path d="M9 12h7M9 16h7"/>"#;
const OTHER: &str = r#"<path d="M6 2h8l5 5v15H6z"/><path d="M14 2v5h5"/>"#;

pub fn link_icon_path(kind: LinkIconKind) -> &'static str {
    match kind {
        LinkIconKind::Url => GLOBE,
        LinkIconKind::Folder => FOLDER,
        LinkIconKind::Code => CODE,
        LinkIconKind::Image => IMAGE,
        LinkIconKind::Document => DOCUMENT,
        LinkIconKind::Other => OTHER,
    }
}

pub fn link_icon(kind: LinkIconKind, size: f32, medium: bool) -> impl IntoElement {
    let stroke = if medium { 1.3 } else { 1.0 };
    div()
        .flex_none()
        .child(svg_img(link_icon_path(kind), size, stroke))
}

pub fn link_icon_for_path(path: &str, size: f32, medium: bool) -> impl IntoElement {
    link_icon(classify_link_path(path), size, medium)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PermissionIconKind {
    ReadOnly,
    WorkspaceWrite,
    FullAccess,
    AutoReview,
}

const READ_ONLY: &str = r#"<path vector-effect="non-scaling-stroke" d="M5.08545 8.13775L7.18455 10.2368C7.26636 10.3187 7.4003 10.3142 7.47649 10.2271L11.5148 5.61194" stroke="currentColor"/><path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"/>"#;
const WORKSPACE_WRITE: &str = r#"<path vector-effect="non-scaling-stroke" d="M14 6.68994V4L9.40444 2.14859C8.49914 1.80919 7.50155 1.80917 6.59624 2.14853L2 4V7.11961C2 11.6089 5.44423 13.5975 8.00035 14.5779C8.404 14.4231 8.8303 14.2432 9.264 14.035" stroke="currentColor" stroke-linejoin="round"/><path vector-effect="non-scaling-stroke" d="M5.5 6.5H10.5M5.5 10H8.5" stroke="currentColor"/><path vector-effect="non-scaling-stroke" d="M10.37865 13.47795L14.23015 8.23882M12.5 13H15.5" stroke="currentColor"/>"#;
const FULL_ACCESS: &str = r#"<path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"/><path vector-effect="non-scaling-stroke" d="M8 4.5V10" stroke="currentColor"/><path vector-effect="non-scaling-stroke" d="M8 11V12" stroke="currentColor"/>"#;
const AUTO_REVIEW: &str = r#"<path vector-effect="non-scaling-stroke" d="M6.59624 2.14853C7.50155 1.80917 8.49914 1.80919 9.40444 2.14859L14 4V7.11961C14 11.6089 10.5565 13.5975 8.00035 14.5779C5.44423 13.5975 2 11.6089 2 7.11961V4L6.59624 2.14853Z" stroke="currentColor" stroke-linejoin="round"/><path vector-effect="non-scaling-stroke" d="M5.75 10.15L8 4.95L10.25 10.15M6.5 8.5H9.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#;

fn permission_svg_img(path_data: &str, size: f32, stroke_width: f32) -> Img {
    let source = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 16 16" fill="none" aria-hidden="true" stroke-width="{stroke_width}">{path_data}</svg>"#
    );
    img(std::sync::Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        source.into_bytes(),
    )))
    .w(px(size))
    .h(px(size))
}

pub fn permission_icon_path(kind: PermissionIconKind) -> &'static str {
    match kind {
        PermissionIconKind::ReadOnly => READ_ONLY,
        PermissionIconKind::WorkspaceWrite => WORKSPACE_WRITE,
        PermissionIconKind::FullAccess => FULL_ACCESS,
        PermissionIconKind::AutoReview => AUTO_REVIEW,
    }
}

pub fn permission_icon(kind: PermissionIconKind, size: f32, medium: bool) -> impl IntoElement {
    let stroke = if medium { 1.3 } else { 1.0 };
    div()
        .flex_none()
        .child(permission_svg_img(permission_icon_path(kind), size, stroke))
}

pub fn permission_icon_label(kind: PermissionIconKind) -> SharedString {
    match kind {
        PermissionIconKind::ReadOnly => "Read only",
        PermissionIconKind::WorkspaceWrite => "Workspace write",
        PermissionIconKind::FullAccess => "Full access",
        PermissionIconKind::AutoReview => "Auto review",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification_is_extension_and_fallback_exact() {
        assert_eq!(classify_link_path("src/main.rs"), LinkIconKind::Code);
        assert_eq!(classify_link_path("README.md"), LinkIconKind::Other);
        assert_eq!(classify_link_path("report.pdf"), LinkIconKind::Document);
        assert_eq!(classify_link_path("photo.JPEG"), LinkIconKind::Image);
        assert_eq!(classify_link_path("directory"), LinkIconKind::Other);
        assert_eq!(classify_link_path("archive.bin"), LinkIconKind::Other);
    }

    #[test]
    fn all_icon_kinds_have_distinct_artwork() {
        let paths = [
            LinkIconKind::Url,
            LinkIconKind::Folder,
            LinkIconKind::Code,
            LinkIconKind::Image,
            LinkIconKind::Document,
            LinkIconKind::Other,
        ]
        .into_iter()
        .map(link_icon_path)
        .collect::<std::collections::HashSet<_>>();
        assert_eq!(paths.len(), 6);
    }
}
