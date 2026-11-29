//! Link and permission glyph classification plus native inline-vector artwork.

use dsh_ui_prelude::{
    div,
    gpui::{IntoElement, SharedString, prelude::*},
    icon,
    icons::IconWeight,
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

/// Classifies file-system-ish paths and URLs exactly by basename/extension;
/// unknown or extensionless values use the oracle's folder fallback.
pub fn classify_link_path(path: &str) -> LinkIconKind {
    let lower = path.trim_end_matches('/').to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(lower.as_str());
    let Some((_, ext)) = name.rsplit_once('.') else {
        return LinkIconKind::Folder;
    };
    match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp" | "ico" => {
            LinkIconKind::Image
        }
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "rs" | "py" | "go" | "java" | "c" | "cc"
        | "cpp" | "h" | "hpp" | "cs" | "rb" | "php" | "swift" | "kt" | "kts" | "scala" | "sh"
        | "bash" | "zsh" | "fish" | "css" | "scss" | "less" | "html" | "vue" | "svelte" => {
            LinkIconKind::Code
        }
        "md" | "markdown" | "txt" | "pdf" | "doc" | "docx" | "rtf" | "odt" | "csv" | "tsv"
        | "xls" | "xlsx" | "ppt" | "pptx" | "json" | "yaml" | "yml" | "toml" | "xml" => {
            LinkIconKind::Document
        }
        _ => LinkIconKind::Other,
    }
}

pub fn link_icon_glyph(kind: LinkIconKind) -> &'static str {
    match kind {
        LinkIconKind::Url => "globe-outline",
        LinkIconKind::Folder => "folder-outline",
        LinkIconKind::Code => "code-outline",
        LinkIconKind::Image => "link-image",
        LinkIconKind::Document => "link-document",
        LinkIconKind::Other => "link-other",
    }
}

fn weight(medium: bool) -> IconWeight {
    if medium {
        IconWeight::Medium
    } else {
        IconWeight::Regular
    }
}

pub fn link_icon(kind: LinkIconKind, size: f32, medium: bool) -> impl IntoElement {
    div().flex_none().child(
        icon(link_icon_glyph(kind))
            .size(size)
            .weight(weight(medium)),
    )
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

pub fn permission_icon_glyph(kind: PermissionIconKind) -> &'static str {
    match kind {
        PermissionIconKind::ReadOnly => "permission-read-only",
        PermissionIconKind::WorkspaceWrite => "permission-workspace-write",
        PermissionIconKind::FullAccess => "permission-full-access",
        PermissionIconKind::AutoReview => "permission-auto-review",
    }
}

pub fn permission_icon(kind: PermissionIconKind, size: f32, medium: bool) -> impl IntoElement {
    div().flex_none().child(
        icon(permission_icon_glyph(kind))
            .size(size)
            .weight(weight(medium)),
    )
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
        assert_eq!(classify_link_path("README.md"), LinkIconKind::Document);
        assert_eq!(classify_link_path("photo.JPEG"), LinkIconKind::Image);
        assert_eq!(classify_link_path("directory"), LinkIconKind::Folder);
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
        .map(link_icon_glyph)
        .collect::<std::collections::HashSet<_>>();
        assert_eq!(paths.len(), 6);
    }
}
