//! Session-scoped workspace files and text preview in the right sidebar.

use dsh_ui_prelude::{ActiveTheme, Localize, icon, panel::PanelState};
use gpui::{
    Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::json;

use super::Hero;
use crate::transport;

const MAX_ENTRIES: usize = 128;
const MAX_PREVIEW_BYTES: usize = 16 * 1024;
const PREVIEW_LINES: usize = 120;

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

struct Preview {
    title: SharedString,
    text: SharedString,
    truncated: bool,
}

#[derive(Default)]
pub(super) struct Panels {
    open: bool,
    directory: String,
    entries: Vec<Entry>,
    listing_truncated: bool,
    preview: Option<Preview>,
    pending: bool,
    failed: bool,
    generation: u64,
}

impl Panels {
    pub(super) fn reset(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            pending: self.pending,
            ..Self::default()
        };
    }
}

impl Hero {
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
        if self.panels.open {
            self.list_files(String::new(), window, cx);
        }
        false
    }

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
                    Ok(page) => {
                        hero.panels.directory = path;
                        hero.panels.listing_truncated =
                            page.truncated || page.entries.len() > MAX_ENTRIES;
                        hero.panels.entries.clear();
                        hero.panels
                            .entries
                            .extend(page.entries.into_iter().take(MAX_ENTRIES));
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        hero.panels.failed = true;
                    }
                }
                crate::diagnostics::set_panel_data(hero.panels.entries.len(), 0);
                cx.notify();
            });
        })
        .detach();
    }

    fn preview_file(
        &mut self,
        name: SharedString,
        path: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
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
                let mut bytes = 0;
                match result {
                    Ok(mut page) => {
                        let truncated = !page.eof || page.text.len() > MAX_PREVIEW_BYTES;
                        page.text
                            .truncate(page.text.floor_char_boundary(MAX_PREVIEW_BYTES));
                        bytes = page.text.len();
                        hero.panels.preview = Some(Preview {
                            title: name,
                            text: page.text.into(),
                            truncated,
                        });
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        hero.panels.failed = true;
                    }
                }
                crate::diagnostics::set_panel_data(hero.panels.entries.len(), bytes);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn right_sidebar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let viewport = window.viewport_size();
        let panel_width = (viewport.width - px(104.)).clamp(px(100.), px(310.));
        let panel_height = (viewport.height - px(60.)).clamp(px(100.), px(540.));
        let p = cx.theme().palette;
        let code = cx.theme().typography.code_family.clone();
        div()
            .absolute()
            .top(px(12.))
            .right(px(92.))
            .text_size(px(14.))
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .id("toggle-files")
                    .h(px(28.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded(px(14.))
                    .bg(p.alias_bg_layer_1)
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|hero, _, window, cx| {
                        if hero.panels.open {
                            hero.panels.reset();
                            crate::diagnostics::set_panel_data(0, 0);
                        } else {
                            hero.panels.open = true;
                            hero.list_files(String::new(), window, cx);
                        }
                        cx.notify();
                    }))
                    .child(cx.t("sidebarFiles", "type.label")),
            )
            .when(self.panels.open, |root| {
                root.child(
                    div()
                        .id("workspace-panels")
                        .absolute()
                        .top(px(36.))
                        .right(px(0.))
                        .w(panel_width)
                        .max_h(panel_height)
                        .occlude()
                        .overflow_y_scroll()
                        .p(px(10.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.alias_border_l2)
                        .bg(p.alias_bg_layer_2)
                        .shadow_lg()
                        .when(self.panels.pending, |panel| {
                            panel.child(
                                PanelState::Loading {
                                    message: Some(cx.t("sidebarFiles", "loading")),
                                    rows: 1,
                                }
                                .render(None, cx),
                            )
                        })
                        .when(self.panels.failed, |panel| {
                            panel.child(
                                PanelState::Error {
                                    message: cx.t("common", "load.failed"),
                                }
                                .render(None, cx),
                            )
                        })
                        .when_some(self.panels.preview.as_ref(), |panel, preview| {
                            panel
                                .child(
                                    div()
                                        .id("close-preview")
                                        .p(px(6.))
                                        .cursor_pointer()
                                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                                        .on_click(cx.listener(|hero, _, _, cx| {
                                            hero.panels.preview = None;
                                            crate::diagnostics::set_panel_data(
                                                hero.panels.entries.len(),
                                                0,
                                            );
                                            cx.notify();
                                        }))
                                        .child(cx.t("sidebarFiles", "type.label")),
                                )
                                .child(div().p(px(6.)).child(preview.title.clone()))
                                .child(
                                    div()
                                        .p(px(6.))
                                        .font_family(code)
                                        .text_size(px(12.))
                                        .child(preview.text.clone()),
                                )
                                .when(preview.truncated, |panel| {
                                    panel.child(cx.t("sidebarFiles", "truncated"))
                                })
                        })
                        .when(self.panels.preview.is_none(), |panel| {
                            panel
                                .when(!self.panels.directory.is_empty(), |panel| {
                                    panel.child(
                                        div()
                                            .id("parent-directory")
                                            .p(px(6.))
                                            .cursor_pointer()
                                            .hover(move |style| {
                                                style.bg(p.alias_interactive_bg_hover)
                                            })
                                            .on_click(cx.listener(|hero, _, window, cx| {
                                                let parent = hero
                                                    .panels
                                                    .directory
                                                    .rsplit_once('/')
                                                    .map_or("", |(path, _)| path);
                                                hero.list_files(parent.to_owned(), window, cx);
                                            }))
                                            .child(".."),
                                    )
                                })
                                .when(
                                    self.panels.entries.is_empty()
                                        && !self.panels.pending
                                        && !self.panels.failed,
                                    |panel| {
                                        panel.child(
                                            PanelState::Empty {
                                                glyph: "folder-close",
                                                message: cx.t("sidebarFiles", "empty"),
                                            }
                                            .render(None, cx),
                                        )
                                    },
                                )
                                .children(self.panels.entries.iter().map(|entry| {
                                    let name = entry.name.clone();
                                    let kind = entry.kind;
                                    div()
                                        .id(name.clone())
                                        .flex()
                                        .gap(px(6.))
                                        .items_center()
                                        .p(px(6.))
                                        .rounded(px(6.))
                                        .when(kind != EntryKind::Other, |row| {
                                            row.cursor_pointer()
                                                .hover(move |style| {
                                                    style.bg(p.alias_interactive_bg_hover)
                                                })
                                                .on_click(cx.listener(
                                                    move |hero, _, window, cx| {
                                                        let path =
                                                            if hero.panels.directory.is_empty() {
                                                                name.to_string()
                                                            } else {
                                                                format!(
                                                                    "{}/{}",
                                                                    hero.panels.directory, name
                                                                )
                                                            };
                                                        match kind {
                                                            EntryKind::Directory => {
                                                                hero.list_files(path, window, cx)
                                                            }
                                                            EntryKind::File => hero.preview_file(
                                                                name.clone(),
                                                                path,
                                                                window,
                                                                cx,
                                                            ),
                                                            EntryKind::Other => {}
                                                        }
                                                    },
                                                ))
                                        })
                                        .child(
                                            icon(if kind == EntryKind::Directory {
                                                "folder-close"
                                            } else {
                                                "link-document"
                                            })
                                            .size(16.)
                                            .color(p.alias_label_secondary),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .text_ellipsis()
                                                .whitespace_nowrap()
                                                .child(entry.name.clone()),
                                        )
                                }))
                                .when(self.panels.listing_truncated, |panel| {
                                    panel.child(cx.t("sidebarFiles", "truncated"))
                                })
                        }),
                )
            })
    }
}
