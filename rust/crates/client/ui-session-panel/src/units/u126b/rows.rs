//! Environment project row, shared panel row geometry, and `PanelFold`.

use std::rc::Rc;

use dsh_prelude::serde_json::{Value, json};
use dsh_ui_prelude::gpui::{AnyElement, App, MouseButton, Window, div, prelude::*, px};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, FocusRing, icon};

use super::geometry::row as row_metrics;

/// Abbreviate a POSIX home directory for display. Windows-style paths and homes
/// are never abbreviated, matching `abbreviateHomePath` exactly.
pub fn abbreviate_home_path(path: &str, home: Option<&str>) -> String {
    let windows_style = |value: &str| {
        value.len() >= 3
            && value.as_bytes()[0].is_ascii_alphabetic()
            && value.as_bytes()[1] == b':'
            && matches!(value.as_bytes()[2], b'/' | b'\\')
            || value.starts_with("\\\\")
    };
    let Some(home) = home.filter(|home| !home.is_empty()) else {
        return path.to_owned();
    };
    if windows_style(path) || windows_style(home) {
        return path.to_owned();
    }
    let root = home.trim_end_matches('/');
    if root.is_empty() || root == "/" {
        return path.to_owned();
    }
    if path.trim_end_matches('/') == root {
        return "~".to_owned();
    }
    if let Some(rest) = path.strip_prefix(&format!("{root}/")) {
        return format!("~/{rest}");
    }
    path.to_owned()
}

/// Split a path for display: directories through their last separator and the
/// final segment. Trailing separators are dropped first; separator-only paths are all name.
pub fn path_parts_of(path: &str) -> (String, String) {
    let trimmed = path.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return (String::new(), path.to_owned());
    }
    let cut = trimmed.rfind(['/', '\\']).map_or(0, |index| index + 1);
    (trimmed[..cut].to_owned(), trimmed[cut..].to_owned())
}

fn is_root_directory(directory: &str) -> bool {
    directory == "/"
        || directory == "\\"
        || (directory.len() == 3
            && directory.as_bytes()[0].is_ascii_alphabetic()
            && directory.as_bytes()[1] == b':'
            && matches!(directory.as_bytes()[2], b'/' | b'\\'))
}

/// Parent text exactly as `ProjectRow` derives it.
pub fn project_parent(directory: &str) -> String {
    if is_root_directory(directory) {
        directory.to_owned()
    } else {
        directory.trim_end_matches(['/', '\\']).to_owned()
    }
}

/// The working-directory projection: `Unknown` before it arrives, `Known(None)`
/// when it records none, and `Known(Some(path))` for the current directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkingDirectoryProjection<'a> {
    Unknown,
    Known(Option<&'a str>),
}

/// Resolve current working directory → creation cwd → listing Workspace.
pub fn resolve_project_path<'a>(
    current: WorkingDirectoryProjection<'a>,
    created_in: Option<&'a str>,
    workspace_path: Option<&'a str>,
) -> Option<&'a str> {
    match current {
        WorkingDirectoryProjection::Known(Some(path)) => Some(path),
        WorkingDirectoryProjection::Known(None) | WorkingDirectoryProjection::Unknown => {
            created_in.or(workspace_path)
        }
    }
}

/// Exact directory context-menu target protocol surface.
pub fn directory_target(session_id: &str, path: &str) -> Value {
    json!({
        "kind": "directory",
        "value": {
            "sessionId": session_id,
            "path": path,
        }
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectContextMenuActivation {
    pub target: Value,
    pub client_x: f64,
    pub client_y: f64,
}

pub type ProjectContextMenuOpen = Rc<dyn Fn(ProjectContextMenuActivation, &mut Window, &mut App)>;

struct RowTooltip(String);
impl Render for RowTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .max_w(px(360.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(radius::SM))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .whitespace_normal()
            .child(self.0.clone())
    }
}

/// Environment row naming the Session's working folder. The menu button is the
/// host's `contextMenu.button` factory product; the full unabbreviated path is
/// always the context-menu target while the display abbreviates only a POSIX home.
#[allow(clippy::too_many_arguments)]
pub fn project_row(
    session_id: &str,
    path: &str,
    home: Option<&str>,
    project_label: &str,
    menu_button: Option<AnyElement>,
    open_menu: ProjectContextMenuOpen,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let shown = abbreviate_home_path(path, home);
    let (directory, name) = path_parts_of(&shown);
    let parent = project_parent(&directory);
    let tooltip = format!("{project_label}\n{shown}");
    let target = directory_target(session_id, path);
    let group = "session-panel-project-row";
    let has_menu = menu_button.is_some();

    let mut folder = div()
        .id("session-panel-project-folder")
        .flex()
        .items_baseline()
        .min_w_0()
        .h(px(20.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .tooltip(move |_, cx| cx.new(|_| RowTooltip(tooltip.clone())).into())
        .child(
            div()
                .flex_none()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(name),
        );
    if !parent.is_empty() {
        folder = folder
            .child(
                div()
                    .flex_none()
                    .px(px(4.0))
                    .text_color(p.alias_label_tertiary)
                    .child("·"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(p.alias_label_tertiary)
                    .child(parent),
            );
    }

    let body = div()
        .flex()
        .flex_1()
        .items_center()
        .gap(px(row_metrics::GAP))
        .min_w_0()
        .h(px(row_metrics::MIN_HEIGHT))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(row_metrics::ICON_BOX))
                .child(icon("folder-close").size(16.0)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(folder),
        );

    let mut row = div()
        .id("session-panel-project-row")
        .group(group)
        .relative()
        .flex()
        .items_center()
        .gap(px(row_metrics::GAP))
        .min_w_0()
        .min_h(px(row_metrics::MIN_HEIGHT))
        .px(px(row_metrics::INLINE_PADDING))
        .rounded(px(radius::SM))
        .text_color(p.alias_label_primary)
        .text_size(px(13.0))
        .line_height(px(20.0))
        .child(body)
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            cx.stop_propagation();
            open_menu(
                ProjectContextMenuActivation {
                    target: target.clone(),
                    client_x: f32::from(event.position.x) as f64,
                    client_y: f32::from(event.position.y) as f64,
                },
                window,
                cx,
            );
        });
    if has_menu {
        row = row.hover(move |style| style.bg(p.alias_interactive_bg_hover));
    }
    if let Some(menu_button) = menu_button {
        row = row.child(
            div()
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(row_metrics::MENU_WIDTH))
                .opacity(0.0)
                .group_hover(group, |style| style.opacity(1.0))
                .child(menu_button),
        );
    }
    row.into_any_element()
}

/// The fold control of a Session panel list. Its body is the button: a 14px
/// chevron in the 16px icon column and the quiet 12/18 label where row names start.
pub fn panel_fold(
    expanded: bool,
    label: String,
    _accessible_name: String,
    on_toggle: Rc<dyn Fn(&mut Window, &mut App)>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .relative()
        .flex()
        .items_center()
        .gap(px(row_metrics::GAP))
        .min_w_0()
        .min_h(px(row_metrics::MIN_HEIGHT))
        .px(px(row_metrics::INLINE_PADDING))
        .rounded(px(radius::SM))
        .text_color(p.alias_label_tertiary)
        .text_size(px(12.0))
        .line_height(px(18.0))
        .hover(move |style| {
            style
                .bg(p.alias_interactive_bg_hover)
                .text_color(p.alias_label_secondary)
        })
        .child(
            div()
                .id("session-panel-fold-button")
                .flex()
                .flex_1()
                .items_center()
                .gap(px(row_metrics::GAP))
                .min_w_0()
                .h(px(row_metrics::MIN_HEIGHT))
                .cursor_pointer()
                .focusable()
                .tab_index(0)
                .focus_ring_inset(cx)
                .on_click(move |_, window, cx| on_toggle(window, cx))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(row_metrics::ICON_BOX))
                        .child(
                            icon(if expanded {
                                "chevron-up-outline"
                            } else {
                                "chevron-down-outline"
                            })
                            .size(14.0)
                            .color(p.alias_label_tertiary),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(label),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abbreviates_only_posix_homes() {
        assert_eq!(
            abbreviate_home_path("/Users/me/a", Some("/Users/me")),
            "~/a"
        );
        assert_eq!(abbreviate_home_path("/Users/me", Some("/Users/me/")), "~");
        assert_eq!(
            abbreviate_home_path("C:\\Users\\me\\a", Some("C:\\Users\\me")),
            "C:\\Users\\me\\a"
        );
        assert_eq!(abbreviate_home_path("/a", Some("/")), "/a");
    }

    #[test]
    fn path_parts_match_workspace_path_oracle() {
        assert_eq!(
            path_parts_of("/work/project/notes.md"),
            ("/work/project/".into(), "notes.md".into())
        );
        assert_eq!(
            path_parts_of("C:\\work\\project\\notes.md"),
            ("C:\\work\\project\\".into(), "notes.md".into())
        );
        assert_eq!(
            path_parts_of("/work/project/"),
            ("/work/".into(), "project".into())
        );
        assert_eq!(
            path_parts_of("notes.md"),
            (String::new(), "notes.md".into())
        );
        assert_eq!(path_parts_of("/"), (String::new(), "/".into()));
    }

    #[test]
    fn project_parent_preserves_only_root_separator() {
        assert_eq!(project_parent("/"), "/");
        assert_eq!(project_parent("/srv/"), "/srv");
        assert_eq!(project_parent("~/projects/"), "~/projects");
    }

    #[test]
    fn resolution_and_target_protocol_are_exact() {
        assert_eq!(
            resolve_project_path(
                WorkingDirectoryProjection::Known(Some("/current")),
                Some("/created"),
                Some("/workspace")
            ),
            Some("/current")
        );
        assert_eq!(
            resolve_project_path(
                WorkingDirectoryProjection::Known(None),
                Some("/created"),
                Some("/workspace")
            ),
            Some("/created")
        );
        assert_eq!(
            resolve_project_path(
                WorkingDirectoryProjection::Unknown,
                None,
                Some("/workspace")
            ),
            Some("/workspace")
        );
        assert_eq!(
            directory_target("s", "/p"),
            json!({"kind":"directory","value":{"sessionId":"s","path":"/p"}})
        );
    }
}
