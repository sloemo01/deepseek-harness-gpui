//! GPUI file navigator body and search input chrome.

use dsh_client_ui_primitives::units::u129a::FileTypeIcon;
use dsh_ui_prelude::gpui::{
    Context, FocusHandle, KeyDownEvent, MouseButton, Render, SharedString, Window, div, prelude::*,
    px,
};
use dsh_ui_prelude::locale::Catalog;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Locale, icon};

use super::controller::FilesController;
use super::locales;
use super::model::{EntryKind, match_ranges};

fn locale(cx: &dsh_ui_prelude::gpui::App) -> Locale {
    cx.try_global::<Catalog>()
        .map_or(Locale::En, |catalog| catalog.locale())
}

pub fn files_copy(
    cx: &dsh_ui_prelude::gpui::App,
    key: &str,
    args: &[(&str, &str)],
) -> SharedString {
    locales::copy(locale(cx), key, args).into()
}

/// Native file navigator. The controller supplies host-normalized rows; this
/// view owns click selection, disclosure expansion, search editing, keyboard
/// behavior, hover and exact theme layering.
pub struct FilesNavigatorView {
    pub controller: FilesController,
    focus: FocusHandle,
    editing_search: bool,
    fill_width: bool,
}

impl FilesNavigatorView {
    pub fn new(controller: FilesController, cx: &mut Context<Self>) -> Self {
        Self {
            controller,
            focus: cx.focus_handle(),
            editing_search: false,
            fill_width: false,
        }
    }

    pub fn set_fill_width(&mut self, fill_width: bool) {
        self.fill_width = fill_width;
    }

    pub fn toggle_search(&mut self) {
        let next = !self.controller.state().search_visible;
        self.controller.set_search_visible(next);
    }

    fn search_row(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let query = self.controller.state().query.clone();
        let show_hidden = self.controller.state().show_hidden;
        let settings_button = div()
            .id("files-search-settings-toggle")
            .flex_none()
            .size(px(24.0))
            .p(px(4.0))
            .items_center()
            .justify_center()
            .rounded(px(radius::SM))
            .cursor_pointer()
            .text_color(p.alias_label_secondary)
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .child(icon("search-outline").size(14.0));
        let hidden_button = div()
            .id("files-show-hidden")
            .flex_none()
            .size(px(24.0))
            .p(px(4.0))
            .items_center()
            .justify_center()
            .rounded(px(radius::SM))
            .cursor_pointer()
            .text_color(p.alias_label_secondary)
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.controller.toggle_show_hidden();
                cx.notify();
            }))
            .child(
                icon(if show_hidden {
                    "eye-outline"
                } else {
                    "eye-off-outline"
                })
                .size(14.0),
            );
        let input = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h_full()
            .px(px(4.0))
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _cx| {
                    this.editing_search = true;
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                match key {
                    "escape" => {
                        if this.controller.state().query.is_empty() {
                            this.editing_search = false;
                        } else {
                            this.controller.set_query("");
                        }
                    }
                    "backspace" => {
                        let mut value = this.controller.state().query.clone();
                        value.pop();
                        this.controller.set_query(&value);
                    }
                    _ if event.keystroke.modifiers.control
                        || event.keystroke.modifiers.platform =>
                    {
                        if key.eq_ignore_ascii_case("v") {
                            if let Some(item) =
                                cx.read_from_clipboard().and_then(|item| item.text())
                            {
                                let mut value = this.controller.state().query.clone();
                                value.push_str(&item);
                                this.controller.set_query(&value);
                            }
                        }
                    }
                    _ if key.len() == 1 && !key.chars().next().is_some_and(|c| c.is_control()) => {
                        let mut value = this.controller.state().query.clone();
                        value.push_str(key);
                        this.controller.set_query(&value);
                    }
                    _ => {}
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .text_color(if query.is_empty() {
                p.alias_label_dimmed
            } else {
                p.alias_label_primary
            })
            .overflow_hidden()
            .whitespace_nowrap()
            .child(if query.is_empty() {
                SharedString::from(files_copy(cx, "search.placeholder", &[]))
            } else {
                SharedString::from(query.clone())
            });
        let mut field = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .h_full()
            .px(px(2.0))
            .rounded(px(radius::MD))
            .bg(p.alias_bg_layer_1)
            .border(px(0.5))
            .border_color(p.alias_border_l4)
            .child(settings_button)
            .child(input)
            .child(hidden_button);
        if !query.is_empty() {
            field = field.child(
                div()
                    .id("files-search-clear")
                    .flex_none()
                    .size(px(24.0))
                    .p(px(4.0))
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .text_color(p.alias_label_secondary)
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.controller.set_query("");
                        cx.notify();
                    }))
                    .child(icon("close-outline").size(14.0)),
            );
        }
        div()
            .flex_none()
            .h(px(42.0))
            .px(px(8.0))
            .pt(px(8.0))
            .pb(px(4.0))
            .child(field)
    }
}

impl Render for FilesNavigatorView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let state_open = self.controller.state().open;
        let width = self.controller.state().width;
        let mut root = div()
            .h_full()
            .when(self.fill_width, |this| this.w_full())
            .when(!self.fill_width, |this| {
                this.w(px(if state_open { width } else { 0.0 }))
            })
            .when(!state_open, |this| this.overflow_hidden())
            .flex()
            .flex_col()
            .bg(p.alias_bg_base)
            .when(!self.fill_width, |this| {
                this.border_l(px(0.5)).border_color(p.alias_border_l3)
            })
            .text_color(p.alias_label_primary)
            .text_size(px(13.0));
        if !state_open {
            return root;
        }
        let searching = !self.controller.state().query.is_empty();
        if self.controller.state().search_visible || searching {
            root = root.child(self.search_row(cx));
        }
        let rows = self.controller.rows();
        if searching {
            let count = rows
                .iter()
                .filter(|row| row.kind == EntryKind::File)
                .count()
                .to_string();
            root = root.child(
                div()
                    .flex_none()
                    .min_h(px(18.0))
                    .px(px(18.0))
                    .pt(px(2.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .child(files_copy(cx, "search.results", &[("count", &count)])),
            );
        }
        let mut list = div()
            .id("files-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(8.0))
            .pb(px(8.0))
            .pl(px(8.0))
            .pr(px(2.0));
        if self.controller.state().root_loading {
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(3.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .child(files_copy(cx, "loading", &[])),
            );
        } else if rows.is_empty() {
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(3.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .child(files_copy(
                        cx,
                        if self.controller.state().query.is_empty() {
                            "empty"
                        } else {
                            "search.empty"
                        },
                        &[],
                    )),
            );
        } else {
            let row_count = rows.len();
            for row in rows {
                let path = row.path.clone();
                let selected = row.selected;
                let mut item = div()
                    .id(SharedString::from(format!("file-row-{path}")))
                    .flex()
                    .items_center()
                    .py(px(5.0))
                    .pr(px(10.0))
                    .gap(px(6.0))
                    .pl(px(10.0 + row.depth as f32 * 22.0))
                    .cursor_pointer()
                    .rounded(px(radius::MD))
                    .text_color(p.alias_label_primary)
                    .bg(if selected {
                        p.alias_interactive_bg_active
                    } else {
                        p.alias_bg_base
                    })
                    .hover(move |style| {
                        if selected {
                            style.bg(p.alias_interactive_bg_active)
                        } else {
                            style.bg(p.alias_interactive_bg_hover)
                        }
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            match row.kind {
                                EntryKind::Directory => this.controller.toggle(&path),
                                EntryKind::File => this.controller.select(&path),
                            }
                            cx.notify();
                        }),
                    );
                item = match row.kind {
                    EntryKind::Directory => item.child(
                        icon(if row.expanded {
                            "folder-open"
                        } else {
                            "folder-close"
                        })
                        .size(16.0)
                        .color(p.alias_label_tertiary),
                    ),
                    EntryKind::File => {
                        item.child(FileTypeIcon::path(row.name.clone()).size(16.0).render(cx))
                    }
                };
                let query = self.controller.state().query.clone();
                let ranges = if searching {
                    match_ranges(&row.name, &query)
                } else {
                    Vec::new()
                };
                let mut name = div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap();
                if ranges.is_empty() {
                    name = name.child(row.name.clone());
                } else {
                    let mut at = 0usize;
                    for range in ranges {
                        if range.start > at {
                            name = name.child(row.name[at..range.start].to_string());
                        }
                        let end = range.start + range.length;
                        name = name.child(
                            div()
                                .text_color(p.alias_state_business_primary)
                                .child(row.name[range.start..end].to_string()),
                        );
                        at = end;
                    }
                    if at < row.name.len() {
                        name = name.child(row.name[at..].to_string());
                    }
                }
                list = list.child(item.child(name));
            }
            if self.controller.state().truncated {
                let count = row_count.to_string();
                list = list.child(
                    div()
                        .px(px(10.0))
                        .py(px(3.0))
                        .text_size(px(12.0))
                        .text_color(p.alias_label_tertiary)
                        .child(if searching {
                            files_copy(cx, "search.truncated", &[("count", &count)])
                        } else {
                            files_copy(cx, "truncated", &[])
                        }),
                );
            }
        }
        root.child(list)
    }
}

/// Search-file occurrence rows preserve ordering and expose range metadata for
/// renderers; highlighting itself happens at paint time to avoid rebuilding paths.
pub fn occurrence_label(path: &str, name: &str) -> String {
    if path.ends_with(name) {
        path.into()
    } else {
        format!("{path}/{name}")
    }
}
