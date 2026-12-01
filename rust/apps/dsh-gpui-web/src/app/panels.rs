//! Docked right sidebar from the oracle `SidebarRight` tab host: the Start
//! launcher, the session-scoped Workspace files tree, and one tab per opened
//! text file.

use dsh_client_ui_core::interaction::markdown_plain_text;
use dsh_client_ui_core::layout::shell::{RIGHTBAR_DEFAULT_RATIO, compute_columns};
use dsh_client_ui_primitives::units::u129a::{FileTypeIcon, FileTypeKind};
use dsh_ui_prelude::{
    ActiveTheme, Localize, components::truncated, icon, metrics::radius, panel::PanelState,
};
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window,
    div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::json;

use super::Hero;
use crate::transport;

const MAX_ENTRIES: usize = 128;
const MAX_PREVIEW_BYTES: usize = 16 * 1024;
const PREVIEW_LINES: usize = 120;
/// Oracle tab host and tool header rows.
const HEADER_ROW: f32 = 38.0;
/// Oracle file tree indentation per depth.
const TREE_INDENT: f32 = 16.0;

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum EntryKind {
    File,
    Directory,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Entry {
    name: SharedString,
    #[serde(rename = "type")]
    kind: EntryKind,
}

#[derive(Deserialize)]
struct Directory {
    entries: Vec<Entry>,
    truncated: bool,
}

#[derive(Deserialize)]
struct FilePage {
    text: String,
    eof: bool,
}

struct TreeRow {
    path: String,
    name: SharedString,
    kind: EntryKind,
    depth: usize,
    expanded: bool,
}

struct Preview {
    path: String,
    text: SharedString,
    truncated: bool,
}

#[derive(Clone, PartialEq)]
enum Tab {
    Start,
    Files,
    File {
        path: String,
        name: SharedString,
    },
    /// A plan under review, shown in full.
    Plan {
        text: SharedString,
        title: SharedString,
    },
    /// One changed file's turn diff, from `workspaceChanges/diff`.
    Diff {
        seq: i64,
        index: usize,
        name: SharedString,
    },
}

#[derive(Deserialize)]
struct DiffHunk {
    lines: Vec<String>,
}

#[derive(Deserialize)]
struct DiffReply {
    kind: String,
    #[serde(default)]
    hunks: Vec<DiffHunk>,
}

struct DiffView {
    seq: i64,
    index: usize,
    /// Diff lines with their leading `+`, `-` or space marker, hunks separated by an empty line.
    lines: Vec<SharedString>,
    note: Option<&'static str>,
}

#[derive(Default)]
pub(super) struct Panels {
    open: bool,
    fullscreen: bool,
    tabs: Vec<Tab>,
    active: usize,
    tree: Vec<TreeRow>,
    tree_loaded: bool,
    listing_truncated: bool,
    preview: Option<Preview>,
    /// File shown in the floating panel (`Open in floating panel`).
    float: Option<String>,
    /// Top-left of the floating panel; `None` uses the default seat.
    float_pos: Option<gpui::Point<gpui::Pixels>>,
    /// Pointer offset inside the panel while its title bar is dragged.
    float_drag: Option<gpui::Point<gpui::Pixels>>,
    diff: Option<DiffView>,
    wrap: bool,
    pending: bool,
    failed: bool,
    generation: u64,
}

impl Panels {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn reset(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            pending: self.pending,
            ..Self::default()
        };
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    fn publish(&self) {
        crate::diagnostics::set_panel_data(
            self.tree.len(),
            self.preview
                .as_ref()
                .map_or(0, |preview| preview.text.len()),
        );
    }
}

/// Oracle three-column solve: the right bar takes 45% of the viewport while
/// the center keeps its minimum.
pub(super) fn right_width(viewport: f32, sidebar: f32) -> f32 {
    compute_columns(
        viewport,
        sidebar,
        viewport * RIGHTBAR_DEFAULT_RATIO,
        sidebar,
        false,
    )
    .rightbar
}

impl Hero {
    pub(super) fn right_panel_shortcut(
        &mut self,
        command: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(path) = self.panels.float.clone()
            && self.floating_focus.contains_focused(window, cx)
        {
            return match command {
                "page.close" => {
                    self.close_floating_panel(window, cx);
                    true
                }
                "page.refresh" => {
                    self.preview_file(path, window, cx);
                    true
                }
                _ => false,
            };
        }
        if !self.panels.open
            || self.pages.active.is_some()
            || !self.panel_focus.contains_focused(window, cx)
        {
            return false;
        }
        match (command, self.panels.active_tab()) {
            ("pane.fullscreen.toggle", _) => self.toggle_right_fullscreen(window, cx),
            ("page.close", Some(tab)) if *tab != Tab::Start || self.panels.tabs.len() > 1 => {
                self.close_tab(self.panels.active, cx);
            }
            ("page.refresh", Some(Tab::Files)) => self.list_files(String::new(), window, cx),
            ("page.refresh", Some(Tab::File { path, .. })) => {
                self.preview_file(path.clone(), window, cx);
            }
            _ => return false,
        }
        true
    }

    fn toggle_right_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panels.fullscreen = !self.panels.fullscreen;
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_right(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panels.open {
            self.panels.reset();
        } else {
            self.panels.open = true;
            self.panels.tabs = vec![Tab::Start];
            self.panels.active = 0;
        }
        self.panels.publish();
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Publish the docked column width before the composer measures its row.
    pub(super) fn sync_right_width(&self, window: &Window) {
        let viewport = f32::from(window.viewport_size().width);
        super::set_right_width(if self.panels.open {
            if self.panels.fullscreen {
                viewport - self.sidebar_width()
            } else {
                right_width(viewport, self.sidebar_width())
            }
        } else {
            0.0
        });
    }

    fn open_files_tab(&mut self, window: &Window, cx: &mut Context<Self>) {
        let existing = self.panels.tabs.iter().position(|tab| *tab == Tab::Files);
        match (existing, self.panels.active_tab()) {
            (Some(ix), _) => self.panels.active = ix,
            (None, Some(Tab::Start)) => self.panels.tabs[self.panels.active] = Tab::Files,
            (None, _) => {
                self.panels.tabs.push(Tab::Files);
                self.panels.active = self.panels.tabs.len() - 1;
            }
        }
        if !self.panels.tree_loaded {
            self.list_files(String::new(), window, cx);
        }
        cx.notify();
    }

    /// Open the right sidebar on a diff tab for one file of a turn's changes.
    pub(super) fn open_changes_diff(
        &mut self,
        seq: i64,
        index: usize,
        name: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        if !self.panels.open {
            self.panels.open = true;
            self.panels.tabs = vec![Tab::Start];
            self.panels.active = 0;
        }
        let tab = Tab::Diff { seq, index, name };
        if let Some(ix) = self
            .panels
            .tabs
            .iter()
            .position(|existing| *existing == tab)
        {
            self.panels.active = ix;
        } else if let Some(Tab::Start) = self.panels.active_tab() {
            self.panels.tabs[self.panels.active] = tab;
        } else {
            self.panels.tabs.push(tab);
            self.panels.active = self.panels.tabs.len() - 1;
        }
        self.panels.diff = None;
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        let generation = self.panels.generation;
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<DiffReply>(
                "workspaceChanges/diff",
                json!({"sessionId": session_id, "seq": seq, "index": index}),
            )
            .await;
            let _ = owner.update(cx, |hero, cx| {
                if hero.panels.generation != generation {
                    return;
                }
                match result {
                    Ok(reply) => {
                        let note = match reply.kind.as_str() {
                            "binary" => Some("changes.binary"),
                            "oversized" => Some("changes.oversized"),
                            _ => None,
                        };
                        let mut lines = Vec::new();
                        for (ix, hunk) in reply.hunks.into_iter().enumerate() {
                            if ix > 0 {
                                lines.push(SharedString::default());
                            }
                            lines.extend(hunk.lines.into_iter().take(2000).map(SharedString::from));
                        }
                        hero.panels.diff = Some(DiffView {
                            seq,
                            index,
                            lines,
                            note,
                        });
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        hero.panels.failed = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Open the right sidebar on the full text of a plan under review.
    pub(super) fn open_plan_tab(
        &mut self,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.panels.open {
            self.panels.open = true;
            self.panels.tabs = vec![Tab::Start];
            self.panels.active = 0;
        }
        let title = markdown_plain_text(&text, "first-line");
        let title = if title.is_empty() {
            cx.t("plan", "preview.title")
        } else {
            title.into()
        };
        let tab = Tab::Plan { text, title };
        if let Some(ix) = self
            .panels
            .tabs
            .iter()
            .position(|existing| *existing == tab)
        {
            self.panels.active = ix;
        } else if let Some(Tab::Start) = self.panels.active_tab() {
            self.panels.tabs[self.panels.active] = tab;
        } else {
            self.panels.tabs.push(tab);
            self.panels.active = self.panels.tabs.len() - 1;
        }
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        cx.notify();
    }

    fn close_tab(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.panels.tabs.len() {
            return;
        }
        if let Tab::File { path, .. } = &self.panels.tabs[ix]
            && self
                .panels
                .preview
                .as_ref()
                .is_some_and(|preview| &preview.path == path)
        {
            self.panels.preview = None;
        }
        self.panels.tabs.remove(ix);
        if self.panels.tabs.is_empty() {
            self.panels.tabs.push(Tab::Start);
        }
        self.panels.active = self.panels.active.min(self.panels.tabs.len() - 1);
        self.panels.publish();
        cx.notify();
    }

    fn activate_tab(&mut self, ix: usize, window: &Window, cx: &mut Context<Self>) {
        self.panels.active = ix;
        if let Some(Tab::File { path, .. }) = self.panels.tabs.get(ix).cloned()
            && self
                .panels
                .preview
                .as_ref()
                .is_none_or(|preview| preview.path != path)
        {
            self.preview_file(path, window, cx);
        }
        cx.notify();
    }

    fn finish_file_request(
        &mut self,
        generation: u64,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.panels.pending = false;
        if self.panels.generation == generation {
            return true;
        }
        if self.panels.open && self.panels.tabs.contains(&Tab::Files) {
            self.list_files(String::new(), window, cx);
        }
        false
    }

    /// List one directory. The root replaces the tree; a folder inserts its
    /// children below its row, within the retained-entry cap.
    fn list_files(&mut self, path: String, window: &Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        if self.panels.pending {
            return;
        }
        self.panels.pending = true;
        self.panels.failed = false;
        let generation = self.panels.generation;
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Directory>(
                "workspaceFiles/list",
                json!({"workspaceFileScopeId": session_id, "path": path}),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if !hero.finish_file_request(generation, window, cx) {
                    return;
                }
                match result {
                    Ok(page) => hero.insert_listing(&path, page),
                    Err(error) => {
                        log::warn!("{error}");
                        hero.panels.failed = true;
                    }
                }
                hero.panels.publish();
                cx.notify();
            });
        })
        .detach();
    }

    fn insert_listing(&mut self, path: &str, page: Directory) {
        let panels = &mut self.panels;
        let (at, depth) = if path.is_empty() {
            panels.tree.clear();
            panels.tree_loaded = true;
            (0, 0)
        } else {
            let Some(ix) = panels.tree.iter().position(|row| row.path == path) else {
                return;
            };
            panels.tree[ix].expanded = true;
            (ix + 1, panels.tree[ix].depth + 1)
        };
        let room = MAX_ENTRIES.saturating_sub(panels.tree.len());
        panels.listing_truncated |= page.truncated || page.entries.len() > room;
        let rows: Vec<_> = page
            .entries
            .into_iter()
            .take(room)
            .map(|entry| TreeRow {
                path: if path.is_empty() {
                    entry.name.to_string()
                } else {
                    format!("{path}/{}", entry.name)
                },
                name: entry.name,
                kind: entry.kind,
                depth,
                expanded: false,
            })
            .collect();
        panels.tree.splice(at..at, rows);
    }

    fn collapse_folder(&mut self, ix: usize, cx: &mut Context<Self>) {
        let depth = self.panels.tree[ix].depth;
        self.panels.tree[ix].expanded = false;
        let end = self.panels.tree[ix + 1..]
            .iter()
            .position(|row| row.depth <= depth)
            .map_or(self.panels.tree.len(), |offset| ix + 1 + offset);
        self.panels.tree.drain(ix + 1..end);
        self.panels.listing_truncated = false;
        self.panels.publish();
        cx.notify();
    }

    /// Open `path` in the docked column's file tab, opening the column first.
    pub(super) fn open_workspace_path(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = self.workspace_relative(path);
        if !self.panels.open {
            self.toggle_right(window, cx);
        }
        let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned();
        self.open_file_tab(path, name.into(), window, cx);
    }

    fn open_file_tab(
        &mut self,
        path: String,
        name: SharedString,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let tab = Tab::File {
            path: path.clone(),
            name,
        };
        if let Some(ix) = self
            .panels
            .tabs
            .iter()
            .position(|existing| *existing == tab)
        {
            self.panels.active = ix;
        } else {
            self.panels.tabs.push(tab);
            self.panels.active = self.panels.tabs.len() - 1;
        }
        self.preview_file(path, window, cx);
    }

    /// The file menu's "Open in floating panel": previews `path` in a window
    /// over the chat instead of a sidebar tab.
    pub(super) fn open_floating_panel(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = self.workspace_relative(path);
        self.panels.float = Some(path.clone());
        self.floating_focus.focus(window);
        self.preview_file(path, window, cx);
        cx.notify();
    }

    fn close_floating_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.panels.float.take() else {
            return;
        };
        self.panels.float_drag = None;
        if self.panels.preview.as_ref().is_some_and(|preview| preview.path == path)
            && !self.panels.tabs.iter().any(|tab| matches!(tab, Tab::File { path: open, .. } if open == &path))
        {
            self.panels.preview = None;
        }
        self.panels.publish();
        if self.panels.open {
            self.panel_focus.focus(window);
        }
        cx.notify();
    }

    /// The floating preview window, when one is open.
    pub(super) fn floating_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let path = self.panels.float.clone()?;
        let p = cx.theme().palette;
        let name: SharedString = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned().into();
        let dock_path = path.clone();
        let origin = self
            .panels
            .float_pos
            .unwrap_or_else(|| gpui::point(px(160.0), px(120.0)));
        let dragging = self.panels.float_drag.is_some();
        let hero = cx.weak_entity();
        let down_hero = hero.clone();
        let move_hero = hero.clone();
        let up_hero = hero.clone();
        let dock_hero = hero.clone();
        let floating_focus = self.floating_focus.clone();
        let panel = div()
                .id("floating-panel")
                .track_focus(&self.floating_focus)
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, _| floating_focus.focus(window))
                .absolute()
                .left(origin.x)
                .top(origin.y)
                .w(px(380.0))
                .h(px(300.0))
                .flex()
                .flex_col()
                .rounded(px(24.0))
                .bg(p.alias_bg_layer_2)
                .border_1()
                .border_color(p.alias_border_l2)
                .shadow_lg()
                .occlude()
                .overflow_hidden()
                .text_color(p.alias_label_primary)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .h(px(40.0))
                        .px(px(20.0))
                        .text_size(px(13.0))
                        .cursor_grab()
                        .on_mouse_down(gpui::MouseButton::Left, move |event, _, cx| {
                            let position = event.position;
                            let _ = down_hero.update(cx, |hero, _| {
                                let at = hero
                                    .panels
                                    .float_pos
                                    .unwrap_or_else(|| gpui::point(px(160.0), px(120.0)));
                                hero.panels.float_drag = Some(position - at);
                            });
                        })
                        .child(
                            dsh_client_ui_primitives::units::u129a::FileTypeIcon::path(path.clone())
                                .size(16.0)
                                .render(cx),
                        )
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .child(
                            div()
                                .id("float-dock")
                                .cursor_pointer()
                                .on_click(move |_, window, cx| {
                                    let path = dock_path.clone();
                                    let _ = dock_hero.update(cx, |hero, cx| {
                                        hero.panels.float = None;
                                        hero.open_workspace_path(path, window, cx);
                                    });
                                })
                                .child(icon("panel-left-outline").size(16.0).color(p.alias_label_secondary)),
                        )
                        .child(
                            div()
                                .id("float-close")
                                .cursor_pointer()
                                .on_click(move |_, window, cx| {
                                    let _ = hero.update(cx, |hero, cx| {
                                        hero.close_floating_panel(window, cx);
                                    });
                                })
                                .child(icon("close-outline").size(16.0).color(p.alias_label_secondary)),
                        ),
                )
                .child(self.file_body(&path, cx));
        if !dragging {
            return Some(panel.into_any_element());
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .on_mouse_move(move |event, _, cx| {
                    let position = event.position;
                    let _ = move_hero.update(cx, |hero, cx| {
                        if let Some(grab) = hero.panels.float_drag {
                            hero.panels.float_pos = Some(position - grab);
                            cx.notify();
                        }
                    });
                })
                .on_mouse_up(gpui::MouseButton::Left, move |_, _, cx| {
                    let _ = up_hero.update(cx, |hero, _| hero.panels.float_drag = None);
                })
                .child(panel)
                .into_any_element(),
        )
    }

    fn preview_file(&mut self, path: String, window: &Window, cx: &mut Context<Self>) {
        let Some(session_id) = self.turn.session.clone() else {
            return;
        };
        if self.panels.pending {
            return;
        }
        self.panels.pending = true;
        self.panels.failed = false;
        let generation = self.panels.generation;
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<FilePage>(
                "workspaceFiles/read",
                json!({
                    "workspaceFileScopeId": session_id,
                    "path": path,
                    "range": {"offset": 1, "limit": PREVIEW_LINES},
                }),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if !hero.finish_file_request(generation, window, cx) {
                    return;
                }
                if hero.panels.float.as_ref() != Some(&path)
                    && !hero.panels.tabs.iter().any(|tab| matches!(tab, Tab::File { path: open, .. } if open == &path))
                {
                    return;
                }
                match result {
                    Ok(mut page) => {
                        let truncated = !page.eof || page.text.len() > MAX_PREVIEW_BYTES;
                        page.text
                            .truncate(page.text.floor_char_boundary(MAX_PREVIEW_BYTES));
                        hero.panels.preview = Some(Preview {
                            path,
                            text: page.text.into(),
                            truncated,
                        });
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        hero.panels.failed = true;
                    }
                }
                hero.panels.publish();
                cx.notify();
            });
        })
        .detach();
    }

    /// `path` relative to the workspace root when it lies under it.
    fn workspace_relative(&self, path: String) -> String {
        self.workspace_root()
            .and_then(|root| {
                path.strip_prefix(&format!("{}/", root.trim_end_matches('/')))
                    .map(str::to_owned)
            })
            .unwrap_or(path)
    }

    fn workspace_root(&self) -> Option<String> {
        let session = self.turn.session.as_deref()?;
        self.sessions.cwd_of(session)
    }

    /// The docked column; `None` while closed or without a session.
    pub(super) fn right_sidebar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        crate::diagnostics::set_card_count(
            "planPreview",
            usize::from(
                self.panels.open && matches!(self.panels.active_tab(), Some(Tab::Plan { .. })),
            ),
        );
        if !self.panels.open {
            return None;
        }
        let viewport = f32::from(window.viewport_size().width);
        let width = if self.panels.fullscreen {
            viewport - self.sidebar_width()
        } else {
            right_width(viewport, self.sidebar_width())
        };
        if width <= 0.0 {
            return None;
        }
        let p = cx.theme().palette;
        let body = match self.panels.active_tab().cloned() {
            Some(Tab::Files) => self.files_body(cx).into_any_element(),
            Some(Tab::File { path, .. }) => self.file_body(&path, cx).into_any_element(),
            Some(Tab::Plan { text, .. }) => div()
                .id("plan-full")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pt(px(20.0))
                .pb(px(40.0))
                .px(px(24.0))
                .text_size(px(14.0))
                .line_height(px(24.0))
                .child(super::md::render(
                    &text,
                    "plan-tab",
                    &Default::default(),
                    cx,
                ))
                .into_any_element(),
            Some(Tab::Diff { seq, index, name }) => {
                self.diff_body(seq, index, &name, cx).into_any_element()
            }
            _ => self.start_body(cx).into_any_element(),
        };
        Some(
            div()
                .id("right-sidebar")
                .track_focus(&self.panel_focus)
                .flex()
                .flex_col()
                .flex_none()
                .h_full()
                .w(px(width))
                .bg(p.alias_bg_base)
                .border_l_1()
                .border_color(p.alias_border_l3)
                .text_color(p.alias_label_primary)
                .font_family(cx.theme().typography.text_family.clone())
                .child(self.tab_strip(cx))
                .child(body)
                .into_any_element(),
        )
    }

    fn tab_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let secondary = p.alias_label_secondary;
        let hover = p.alias_interactive_bg_hover;
        let tool = |id: &'static str, glyph: &'static str| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .child(icon(glyph).size(15.0).color(secondary))
        };
        let mut strip = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(HEADER_ROW))
            .pt(px(10.0))
            .pl(px(10.0))
            .pr(px(6.0));
        for (ix, tab) in self.panels.tabs.iter().enumerate() {
            let active = ix == self.panels.active;
            let (glyph, label): (AnyElement, SharedString) = match tab {
                Tab::Start => (
                    icon("compass-outline")
                        .size(16.0)
                        .color(p.alias_label_tertiary)
                        .into_any_element(),
                    cx.t("sidebarRight", "tab.guide.title"),
                ),
                Tab::Files => (
                    guide_artwork("guide-files", 16.0).into_any_element(),
                    cx.t("sidebarFiles", "type.label"),
                ),
                Tab::Plan { title, .. } => (
                    FileTypeIcon::kind(FileTypeKind::Other)
                        .size(16.0)
                        .render(cx)
                        .into_any_element(),
                    title.clone(),
                ),
                Tab::Diff { name, .. } => (
                    FileTypeIcon::path(name.to_string())
                        .size(16.0)
                        .render(cx)
                        .into_any_element(),
                    name.clone(),
                ),
                Tab::File { name, .. } => (
                    FileTypeIcon::path(name.to_string())
                        .size(16.0)
                        .render(cx)
                        .into_any_element(),
                    name.clone(),
                ),
            };
            let closeable = *tab != Tab::Start || self.panels.tabs.len() > 1;
            // The oracle shows a lone Start tab as a plain label with no chip.
            let lone_start = self.panels.tabs.len() == 1 && *tab == Tab::Start;
            strip = strip.child(
                div()
                    .id(SharedString::from(format!("right-tab-{ix}")))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .w(px(100.0))
                    .h(px(28.0))
                    .pl(px(10.0))
                    .pr(px(4.0))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .line_height(px(13.0))
                    .when(active && !lone_start, |tab| tab.bg(p.alias_interactive_bg_hover_solid))
                    .hover(move |style| style.bg(hover))
                    .on_click(cx.listener(move |hero, _, window, cx| {
                        hero.activate_tab(ix, window, cx);
                    }))
                    .child(glyph)
                    .child(div().flex_1().min_w_0().child(truncated(label)))
                    .when(closeable, |tab| {
                        tab.child(
                            div()
                                .id(SharedString::from(format!("right-tab-close-{ix}")))
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(20.0))
                                .rounded(px(radius::SM))
                                .hover(move |style| style.bg(hover))
                                .on_click(cx.listener(move |hero, _, _, cx| {
                                    cx.stop_propagation();
                                    hero.close_tab(ix, cx);
                                }))
                                .child(
                                    icon("close-outline")
                                        .size(14.0)
                                        .color(p.alias_label_tertiary),
                                ),
                        )
                    }),
            );
        }
        let lone_start = self.panels.tabs == [Tab::Start];
        strip
            .when(!lone_start, |strip| {
                strip.child(tool("right-new-tab", "plus-outline").on_click(cx.listener(
                    |hero, _, _, cx| {
                        hero.panels.tabs.push(Tab::Start);
                        hero.panels.active = hero.panels.tabs.len() - 1;
                        cx.notify();
                    },
                )))
            })
            .child(div().flex_1())
            .child(tool("right-split", "compare-split-outline").opacity(0.4))
            .child(
                tool(
                    "right-fullscreen",
                    if self.panels.fullscreen {
                        "sidebar-right-exit-fullscreen"
                    } else {
                        "sidebar-right-fullscreen"
                    },
                )
                .on_click(cx.listener(|hero, _, window, cx| {
                    hero.toggle_right_fullscreen(window, cx);
                })),
            )
            .child(
                tool("right-collapse", "panel-left-outline")
                    .bg(hover)
                    .on_click(cx.listener(|hero, _, window, cx| hero.toggle_right(window, cx))),
            )
    }

    fn start_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let card = |id: &'static str| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(14.0))
                .w(px(380.0))
                .max_w_full()
                .min_h(px(56.0))
                .px(px(20.0))
                .py(px(14.0))
                .rounded(px(radius::XL))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l3)
                .bg(p.alias_bg_layer_1)
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        };
        let text = |title: SharedString, description: Option<SharedString>, chevron: bool| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(3.0))
                .child(
                    // The oracle puts the chevron inline after the title.
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .min_w_0()
                        .text_size(px(14.0))
                        .line_height(px(19.6))
                        .text_color(p.alias_label_primary)
                        .child(truncated(title))
                        .when(chevron, |row| {
                            row.child(
                                icon("chevron-down-outline")
                                    .size(14.0)
                                    .color(p.alias_label_tertiary),
                            )
                        }),
                )
                .when_some(description, |column, description| {
                    column.child(
                        truncated(description)
                            .text_size(px(11.0))
                            .line_height(px(15.4))
                            .text_color(p.alias_label_tertiary),
                    )
                })
        };
        let seat = |art: AnyElement| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(26.0))
                .child(art)
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap(px(14.0))
            .px(px(24.0))
            .py(px(14.0))
            .child(
                div().mb(px(16.0)).child(
                    icon("compass-outline")
                        .size(56.0)
                        .color(p.specific_guide_hero),
                ),
            )
            .child(
                card("guide-files")
                    .on_click(cx.listener(|hero, _, window, cx| hero.open_files_tab(window, cx)))
                    .child(seat(guide_artwork("guide-files", 26.0).into_any_element()))
                    .child(text(
                        cx.t("sidebarFiles", "guide.title"),
                        Some(cx.t("sidebarFiles", "guide.description")),
                        false,
                    )),
            )
            .child(
                card("guide-terminal")
                    .child(seat(
                        guide_artwork("guide-terminal", 26.0).into_any_element(),
                    ))
                    .child(text(
                        cx.t("sidebarTerminal", "new"),
                        Some(cx.t("sidebarTerminal", "description")),
                        true,
                    )),
            )
            .child(
                card("guide-more")
                    .child(seat(guide_artwork("guide-more", 22.0).into_any_element()))
                    .child(text(cx.t("sidebarRight", "tab.guide.more"), None, false)),
            )
            // The oracle column rises 5% of the pane above the middle.
            .child(div().h(px(75.0)))
    }

    fn crumb(&self, path: &str, cx: &App) -> impl IntoElement {
        let p = cx.theme().palette;
        let root = self.workspace_root().unwrap_or_default();
        let full = if path.is_empty() {
            root
        } else {
            format!("{}/{path}", root.trim_end_matches('/'))
        };
        let (directory, name) = match full.rfind('/') {
            Some(ix) => (full[..=ix].to_owned(), full[ix + 1..].to_owned()),
            None => (String::new(), full),
        };
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .text_size(px(12.0))
            .line_height(px(18.0))
            .child(div().text_color(p.alias_label_tertiary).child(directory))
            .child(div().text_color(p.alias_label_primary).child(name))
    }

    fn tool_header(
        &self,
        path: &str,
        tools: Vec<(&'static str, &'static str)>,
        cx: &App,
    ) -> impl IntoElement {
        let p = cx.theme().palette;
        let hover = p.alias_interactive_bg_hover;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(HEADER_ROW))
            .pl(px(16.0))
            .pr(px(6.0))
            .border_b_1()
            .border_color(p.alias_border_l3)
            .child(self.crumb(path, cx))
            .children(tools.into_iter().map(move |(id, glyph)| {
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .child(icon(glyph).size(15.0).color(p.alias_label_secondary))
            }))
    }

    fn files_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let hover = p.alias_interactive_bg_hover;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.tool_header(
                "",
                vec![
                    ("files-reload", "refresh-outline"),
                    ("files-search", "search-outline"),
                ],
                cx,
            ))
            .child(
                div()
                    .id("files-tree")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pt(px(8.0))
                    .px(px(8.0))
                    .text_size(px(13.0))
                    .line_height(px(19.5))
                    .when(self.panels.pending && self.panels.tree.is_empty(), |tree| {
                        tree.child(
                            PanelState::Loading {
                                message: Some(cx.t("sidebarFiles", "loading")),
                                rows: 1,
                            }
                            .render(None, cx),
                        )
                    })
                    .when(self.panels.failed, |tree| {
                        tree.child(cx.t("common", "load.failed"))
                    })
                    .when(
                        self.panels.tree.is_empty()
                            && self.panels.tree_loaded
                            && !self.panels.pending,
                        |tree| {
                            tree.child(
                                PanelState::Empty {
                                    glyph: "folder-close",
                                    message: cx.t("sidebarFiles", "empty"),
                                }
                                .render(None, cx),
                            )
                        },
                    )
                    .children(self.panels.tree.iter().enumerate().map(|(ix, row)| {
                        let path = row.path.clone();
                        let name = row.name.clone();
                        let kind = row.kind;
                        let expanded = row.expanded;
                        let glyph: AnyElement = match kind {
                            EntryKind::Directory => icon(if expanded {
                                "folder-open"
                            } else {
                                "folder-close"
                            })
                            .size(16.0)
                            .color(p.alias_label_tertiary)
                            .into_any_element(),
                            _ => FileTypeIcon::path(name.to_string())
                                .size(16.0)
                                .render(cx)
                                .into_any_element(),
                        };
                        div()
                            .id(SharedString::from(format!("file-row-{}", row.path)))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_h(px(29.5))
                            .py(px(5.0))
                            .pl(px(10.0 + TREE_INDENT * row.depth as f32))
                            .pr(px(10.0))
                            .rounded(px(radius::SM))
                            .cursor_pointer()
                            .hover(move |style| style.bg(hover))
                            .on_click(cx.listener(move |hero, _, window, cx| match kind {
                                EntryKind::Directory if expanded => hero.collapse_folder(ix, cx),
                                EntryKind::Directory => hero.list_files(path.clone(), window, cx),
                                EntryKind::File => {
                                    hero.open_file_tab(path.clone(), name.clone(), window, cx)
                                }
                                EntryKind::Other => {}
                            }))
                            .child(glyph)
                            .child(truncated(row.name.clone()))
                    }))
                    .when(self.panels.listing_truncated, |tree| {
                        tree.child(
                            div()
                                .px(px(10.0))
                                .text_color(p.alias_label_tertiary)
                                .child(cx.t("sidebarFiles", "truncated")),
                        )
                    }),
            )
    }

    fn diff_body(
        &self,
        seq: i64,
        index: usize,
        name: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = cx.theme().palette;
        let code = cx.theme().typography.code_family.clone();
        let diff = self
            .panels
            .diff
            .as_ref()
            .filter(|diff| diff.seq == seq && diff.index == index);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.tool_header(name, Vec::new(), cx))
            .child(
                div()
                    .id("diff-preview")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pt(px(8.0))
                    .font_family(code)
                    .text_size(px(11.0))
                    .line_height(px(19.0))
                    .text_color(p.alias_label_primary)
                    .when_some(diff, |body, diff| {
                        body.children(diff.note.map(|key| {
                            div()
                                .px(px(16.0))
                                .text_color(p.alias_label_tertiary)
                                .child(cx.t("deliverables", key))
                        }))
                        .children(diff.lines.iter().map(|line| {
                            let (bg, color) = match line.chars().next() {
                                Some('+') => (
                                    Some(p.alias_file_diff_added_bg),
                                    p.alias_file_diff_added_marker,
                                ),
                                Some('-') => (
                                    Some(p.alias_file_diff_deleted_bg),
                                    p.alias_file_diff_deleted_marker,
                                ),
                                _ => (None, p.alias_label_primary),
                            };
                            div()
                                .px(px(16.0))
                                .min_h(px(19.0))
                                .text_color(color)
                                .when_some(bg, |row, bg| row.bg(bg))
                                .child(line.clone())
                        }))
                    })
                    .when(diff.is_none(), |body| {
                        body.child(
                            PanelState::Loading {
                                message: Some(cx.t("sidebarFiles", "loading")),
                                rows: 1,
                            }
                            .render(None, cx),
                        )
                    }),
            )
    }

    fn file_body(&self, path: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let code = cx.theme().typography.code_family.clone();
        let office = matches!(
            path.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).as_deref(),
            Some("docx" | "xlsx" | "pptx" | "doc" | "xls" | "ppt")
        );
        let preview = self
            .panels
            .preview
            .as_ref()
            .filter(|preview| preview.path == path && !office);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.tool_header(
                path,
                vec![
                    (
                        "file-wrap",
                        if self.panels.wrap {
                            "wrap-fill"
                        } else {
                            "nowrap-fill"
                        },
                    ),
                    ("file-reload", "refresh-outline"),
                    ("file-tree", "workspace-tree-outline"),
                ],
                cx,
            ))
            .child(
                div()
                    .id("file-preview")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(8.0))
                    .pt(px(8.0))
                    .font_family(code)
                    .text_size(px(11.0))
                    .line_height(px(19.0))
                    .text_color(p.alias_label_primary)
                    .when_some(preview, |body, preview| {
                        body.child(preview.text.clone())
                            .when(preview.truncated, |body| {
                                body.child(
                                    div()
                                        .pt(px(8.0))
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(p.alias_label_tertiary)
                                        .child(cx.t("sidebarFiles", "truncated")),
                                )
                            })
                    })
                    .when(office, |body| {
                        body.flex()
                            .flex_col()
                            .items_center()
                            .gap(px(12.0))
                            .pt(px(20.0))
                            .px(px(16.0))
                            .font_family(cx.theme().typography.text_family.clone())
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_secondary)
                            .child(
                                dsh_client_ui_primitives::units::u129a::FileTypeIcon::path(
                                    path.to_owned(),
                                )
                                .size(36.0)
                                .render(cx),
                            )
                            .child(
                                div()
                                    .text_center()
                                    .child(cx.t("sidebarOffice", "invalid")),
                            )
                    })
                    .when(preview.is_none() && !office && self.panels.pending, |body| {
                        body.child(
                            PanelState::Loading {
                                message: Some(cx.t("sidebarFiles", "loading")),
                                rows: 1,
                            }
                            .render(None, cx),
                        )
                    }),
            )
    }
}

fn guide_artwork(glyph: &'static str, size: f32) -> gpui::Img {
    gpui::img(dsh_ui_prelude::icons::icon_asset_path(
        glyph,
        Default::default(),
    ))
    .size(px(size))
    .flex_none()
}
