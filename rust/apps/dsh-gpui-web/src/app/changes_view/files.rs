//! The changed files as a tree: beside the diffs of a wide view, and in the
//! menu of the toolbar.

use std::collections::HashSet;

use dsh_client_ui_primitives::units::u129a::FileTypeIcon;
use dsh_client_ui_primitives::units::u146c::atoms::input;
use dsh_experimental_client_ui_forge::units::u048a::file_tree::{
    ChangedFileNode, changed_file_tree, filter_file_tree, viewed_nodes,
};
use dsh_experimental_client_ui_forge::units::u054c::model::ViewedState;
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{
    AnyElement, Context, MouseButton, MouseMoveEvent, MouseUpEvent, SharedString, Window, div,
    prelude::*, px,
};

use super::{ChangesView, Tree, rows};
use crate::app::forge_panel::ForgeCopy;
use crate::app::motion;

const LEAST: f32 = 200.0;
const MOST: f32 = 600.0;
/// Width the diffs keep beside the tree.
const DIFFS: f32 = 320.0;
const ROW: f32 = 30.0;

/// One row of the open tree.
struct Row {
    node: ChangedFileNode,
    depth: usize,
    open: bool,
    /// Every file in it is viewed.
    viewed: bool,
}

fn open_rows(
    nodes: &[ChangedFileNode],
    depth: usize,
    closed: &HashSet<String>,
    viewed: &HashSet<String>,
    out: &mut Vec<Row>,
) {
    for node in nodes {
        let folder = matches!(node, ChangedFileNode::Directory { .. });
        let open = folder && !closed.contains(node.path());
        out.push(Row {
            node: node.clone(),
            depth,
            open,
            viewed: viewed.contains(node.path()),
        });
        if open {
            open_rows(node.children(), depth + 1, closed, viewed, out);
        }
    }
}

impl ChangesView {
    fn tree_rows(&self, cx: &gpui::App) -> Vec<Row> {
        let files: Vec<_> = self.shown.iter().map(|file| (**file).clone()).collect();
        let query = self.search.read(cx).value().trim().to_owned();
        let nodes = filter_file_tree(&changed_file_tree(&files), &query);
        let mut rows = Vec::new();
        // A search opens every folder that holds a match.
        let none = HashSet::new();
        let closed = if query.is_empty() {
            &self.closed_folders
        } else {
            &none
        };
        let viewed = self
            .shown
            .iter()
            .filter(|file| self.state_of(file) == ViewedState::Viewed)
            .map(|file| file.path.clone())
            .collect();
        open_rows(&nodes, 0, closed, &viewed_nodes(&nodes, &viewed), &mut rows);
        rows
    }

    /// Height the tree needs to show every file at once.
    pub(super) fn tree_height(&self) -> f32 {
        let folders: HashSet<&str> = self
            .shown
            .iter()
            .filter_map(|file| Some(file.path.rsplit_once('/')?.0))
            .collect();
        (self.shown.len() + folders.len()) as f32 * ROW + 60.0
    }

    pub(super) fn file_tree(
        &self,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let rows = self.tree_rows(cx);
        let menu = self.open == Some(super::Open::Files);
        let place = if menu { "menu" } else { "tree" };
        let empty = rows.is_empty();
        let drawn = rows
            .into_iter()
            .map(|row| self.tree_row(row, place, copy, cx))
            .collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .text_size(px(12.0))
            .child(
                div()
                    .flex_none()
                    .p(px(8.0))
                    .child(input(self.search.clone(), None, window, cx).w_full()),
            )
            .child(
                div()
                    .id(SharedString::from(format!("changes-{place}-rows")))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(4.0))
                    .pb(px(6.0))
                    .when(empty, |list| {
                        list.child(
                            div()
                                .px(px(8.0))
                                .py(px(12.0))
                                .text_color(p.alias_label_secondary)
                                .child(copy.t("diff.noMatchingFiles")),
                        )
                    })
                    .children(drawn),
            )
            .into_any_element()
    }

    fn tree_row(
        &self,
        row: Row,
        place: &str,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let path = row.node.path().to_owned();
        let name = row.node.name().to_owned();
        let id = format!("changes-{place}-{path}");
        let file = match &row.node {
            ChangedFileNode::File { file, .. } => Some(file),
            ChangedFileNode::Directory { .. } => None,
        };
        let picked = file.is_some() && self.picked.as_ref() == Some(&path);
        let renamed = file
            .filter(|file| file.previous_path.is_some())
            .map(|file| rows::full_path(file, copy));
        let chevron = div().flex_none().w(px(12.0)).when(file.is_none(), |seat| {
            seat.child(motion::folding_chevron(
                &format!("{id}-chevron"),
                row.open,
                120,
                12.0,
                p.alias_label_secondary,
            ))
        });
        let mark = match file {
            Some(_) => FileTypeIcon::path(path.clone())
                .size(14.0)
                .render(cx)
                .into_any_element(),
            None => icon("folder-close")
                .size(14.0)
                .color(p.alias_label_secondary)
                .into_any_element(),
        };
        let counts = file.map(|file| {
            if file.binary {
                div()
                    .flex_none()
                    .text_color(p.alias_label_secondary)
                    .child(copy.t("diff.binaryLabel"))
            } else {
                rows::counts(file.additions, file.deletions, self.deleted_width(cx), cx)
            }
        });
        let is_file = file.is_some();
        let threads = if is_file {
            self.threads.unresolved(&path)
        } else {
            0
        };
        let viewed = row.viewed;
        div()
            .id(SharedString::from(id.clone()))
            .relative()
            .flex()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .min_h(px(ROW))
            .py(px(4.0))
            .pr(px(6.0))
            .pl(px(8.0 + row.depth as f32 * 14.0))
            .rounded(px(radius::SM))
            .cursor_pointer()
            .when(picked, |row| row.bg(p.alias_interactive_bg_hover))
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .child(chevron)
            .child(
                div()
                    .flex_none()
                    .when(viewed, |mark| mark.opacity(0.5))
                    .child(mark),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(viewed, |name| name.text_color(p.alias_label_tertiary))
                    .child(truncated(name)),
            )
            .children((threads > 0).then(|| {
                div()
                    .id(SharedString::from(format!("{id}-threads")))
                    .relative()
                    .flex_none()
                    .min_w(px(16.0))
                    .px(px(5.0))
                    .rounded(px(radius::XS))
                    .bg(gpui::Hsla::from(p.alias_state_business_primary).opacity(0.12))
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_center()
                    .text_color(p.alias_state_business_primary)
                    .child(threads.to_string())
                    .child(
                        hint(
                            format!("{id}-threads-tip"),
                            copy.t_with("thread.treeCount", &[("count", &threads.to_string())]),
                            Side::Bottom,
                        )
                        .delay(500),
                    )
            }))
            .children(counts.map(|counts| counts.when(viewed, |counts| counts.opacity(0.5))))
            .children(renamed.map(|text| hint(format!("{id}-tip"), text, Side::Left).delay(500)))
            .on_click(cx.listener(move |view, _, _, cx| {
                if is_file {
                    view.open = None;
                    view.jump(&path, cx);
                    return;
                }
                if !view.closed_folders.remove(&path) {
                    view.closed_folders.insert(path.clone());
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// The tree beside the files, with the edge that resizes it.
    pub(super) fn tree_pane(
        &mut self,
        width: f32,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let least = self.lens_width(copy, window, cx).max(LEAST);
        let most = (width - DIFFS).clamp(least, MOST.max(least));
        self.tree_width = self.tree_width.clamp(least, most);
        let left = self.tree == Tree::Left;
        let view = cx.weak_entity();
        let dragging = self.tree_drag.is_some();
        let edge = div()
            .id("changes-tree-edge")
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(8.0))
            .map(|edge| {
                if left {
                    edge.right(px(-4.0))
                } else {
                    edge.left(px(-4.0))
                }
            })
            .occlude()
            .cursor_col_resize()
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(2.0))
                    .h_full()
                    .when(dragging, |line| line.bg(p.alias_state_business_primary)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &gpui::MouseDownEvent, _, cx| {
                    view.tree_drag = Some((f32::from(event.position.x), view.tree_width));
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        // The drag follows the pointer wherever it goes in the window.
        let follow = gpui::canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                if !dragging {
                    return;
                }
                let moved = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != gpui::DispatchPhase::Capture {
                        return;
                    }
                    let _ = moved.update(cx, |view, cx| {
                        let Some((from, width)) = view.tree_drag else {
                            return;
                        };
                        let by = f32::from(event.position.x) - from;
                        let by = if view.tree == Tree::Left { by } else { -by };
                        view.tree_width = (width + by).round().clamp(least, most);
                        cx.notify();
                    });
                });
                let view = view.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        let _ = view.update(cx, |view, cx| {
                            view.tree_drag = None;
                            cx.notify();
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0();
        let pane = div()
            .relative()
            .flex_none()
            .h_full()
            .min_h_0()
            .w(px(self.tree_width))
            .border_color(p.alias_border_l3);
        let pane = if left {
            pane.border_r(hairline())
        } else {
            pane.border_l(hairline())
        };
        pane.child(self.file_tree(copy, window, cx))
            .child(edge)
            .child(follow)
            .into_any_element()
    }
}
