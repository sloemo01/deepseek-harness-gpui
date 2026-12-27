//! The list of every review thread, beside the files or over them.
//!
//! Port of ThreadList.tsx.

use dsh_client_ui_primitives::units::u146c::atoms::{TagTone, tag};
use dsh_experimental_client_ui_forge::units::u050b::threads::{
    ThreadListLayout, plain_excerpt, thread_filter_counts, thread_groups, thread_list_layout,
    thread_meta,
};
use dsh_experimental_client_ui_forge::units::u050c::review_threads::{ThreadFilter, ThreadPlace};
use dsh_experimental_client_ui_forge::units::u050c::thread_state::PlacedThread;
use dsh_experimental_client_ui_forge::units::u067b::file_label::path_parts_of;
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};

use super::ChangesView;
use super::threads::{author_of, outdated_tag};
use crate::app::forge_panel::ForgeCopy;
use crate::app::review_page::avatar;

fn filter_key(filter: ThreadFilter) -> &'static str {
    match filter {
        ThreadFilter::Unresolved => "thread.filter.unresolved",
        ThreadFilter::Resolved => "thread.filter.resolved",
        ThreadFilter::All => "thread.filter.all",
    }
}

impl ChangesView {
    /// The button that shows the list, while there are threads.
    pub(super) fn threads_toggle(
        &self,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let count = self.threads.count()?;
        let p = cx.theme().palette;
        let open = self.threads.list_open;
        Some(
            div()
                .id("changes-threads")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .h(px(28.0))
                .px(px(8.0))
                .rounded(px(radius::SM))
                .whitespace_nowrap()
                .cursor_pointer()
                .text_color(p.alias_label_primary)
                .when(open, |button| button.bg(p.alias_interactive_bg_hover))
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .child(copy.t("thread.list"))
                .child(
                    div()
                        .px(px(5.0))
                        .rounded(px(radius::XS))
                        .bg(p.alias_card_fill)
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .text_color(p.alias_label_secondary)
                        .child(count.to_string()),
                )
                .on_click(cx.listener(|view, _, window, cx| {
                    view.threads.list_open = !view.threads.list_open;
                    if view.threads.list_open && view.list_layout().covers_files() {
                        window.focus(&view.threads.list_focus);
                    }
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    fn list_layout(&self) -> ThreadListLayout {
        thread_list_layout(self.width.get())
    }

    fn close_list(&mut self, cx: &mut Context<Self>) {
        self.threads.list_open = false;
        cx.notify();
    }

    /// Close the list where it stands over the files. Returns whether it did.
    pub(super) fn close_covering_list(&mut self, cx: &mut Context<Self>) -> bool {
        let closes = self.threads.list_open
            && self.threads.count().is_some()
            && self.list_layout().covers_files();
        if closes {
            self.close_list(cx);
        }
        closes
    }

    pub(super) fn thread_list(
        &self,
        width: f32,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let total = self
            .threads
            .count()
            .filter(|_| self.threads.list_open)?
            .to_string();
        let theme = cx.theme();
        let p = theme.palette;
        let layout = thread_list_layout(width);
        let shadow = theme.elevation_panel(p.alias_border_l1);
        let full = layout == ThreadListLayout::FullWidth;
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .min_h(px(40.0))
            .pl(px(if full { 6.0 } else { 12.0 }))
            .pr(px(6.0));
        let head = if full {
            head.child(
                div()
                    .id("changes-threads-back")
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .h(px(28.0))
                    .pl(px(4.0))
                    .pr(px(8.0))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .child(
                        icon("chevron-left-outline")
                            .size(14.0)
                            .color(p.alias_label_primary),
                    )
                    .child(copy.t("thread.back"))
                    .on_click(cx.listener(|view, _, _, cx| view.close_list(cx))),
            )
        } else {
            head.child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(copy.t("thread.list")),
            )
            .child(
                div()
                    .px(px(6.0))
                    .rounded(px(radius::XS))
                    .bg(p.alias_card_fill)
                    .text_size(px(11.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_secondary)
                    .child(total.clone()),
            )
            .child(div().flex_1())
            .child(
                super::toolbar::glyph_button(
                    "changes-threads-close".into(),
                    "close-outline",
                    false,
                    cx,
                )
                .child(
                    hint(
                        "changes-threads-close-tip",
                        copy.t("thread.close"),
                        Side::Bottom,
                    )
                    .delay(500)
                    .align_end(),
                )
                .on_click(cx.listener(|view, _, _, cx| view.close_list(cx))),
            )
        };
        let counts = thread_filter_counts(&self.threads.placed.entries);
        let segments = counts.into_iter().enumerate().map(|(ix, (filter, count))| {
            super::toolbar::segment(
                ("changes-thread-filter", ix).into(),
                copy.t(filter_key(filter)),
                Some(count),
                true,
                self.threads.filter == filter,
                cx,
            )
            .on_click(cx.listener(move |view, _, _, cx| {
                view.threads.filter = filter;
                cx.notify();
            }))
        });
        let filters = div()
            .flex_none()
            .w_full()
            .px(px(12.0))
            .pb(px(10.0))
            .border_b(hairline())
            .border_color(p.alias_border_l3)
            .child(super::toolbar::segments(cx).children(segments));
        let foot = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .w_full()
            .px(px(12.0))
            .py(px(10.0))
            .border_t(hairline())
            .border_color(p.alias_border_l3)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_secondary)
            .when(self.threads.truncated(), |foot| {
                let more = copy.t_with("thread.truncated", &[("count", &total)]);
                foot.child(format!("{more} · "))
            })
            .children(self.page().map(|page| {
                let label = copy.t_with("thread.openAll", &[("forge", &self.forge(copy))]);
                div()
                    .id("changes-threads-page")
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .text_color(p.alias_state_business_primary)
                    .cursor_pointer()
                    .hover(|style| style.underline())
                    .child(
                        icon(self.forge_glyph())
                            .size(14.0)
                            .color(p.alias_state_business_primary),
                    )
                    .child(label)
                    .on_click(move |_, _, _| crate::platform::open_url(&page))
            }));
        let pane = div()
            .id("changes-thread-list")
            .track_focus(&self.threads.list_focus)
            .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    view.close_list(cx);
                    cx.stop_propagation();
                }
            }))
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .bg(p.alias_bg_base)
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            // Full width follows the edges, not the width of the last frame.
            .when(!full, |pane| {
                pane.w(px(layout.width(width)))
                    .border_l(hairline())
                    .border_color(p.alias_border_l3)
            })
            .child(head)
            .child(filters)
            .child(self.thread_rows(copy, cx))
            .child(foot);
        Some(match layout {
            ThreadListLayout::Docked => pane.flex_none().into_any_element(),
            ThreadListLayout::Covering => div()
                .id("changes-threads-scrim")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .justify_end()
                .bg(p.alias_bg_mask_1)
                .on_click(cx.listener(|view, _, _, cx| view.close_list(cx)))
                .child(
                    pane.shadow(shadow)
                        .occlude()
                        .on_click(|_, _, cx| cx.stop_propagation()),
                )
                .into_any_element(),
            ThreadListLayout::FullWidth => pane.absolute().inset_0().occlude().into_any_element(),
        })
    }

    fn thread_rows(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let files: Vec<_> = self
            .data
            .iter()
            .flat_map(|data| &data.files)
            .map(|file| &**file)
            .collect();
        let entries = &self.threads.placed.entries;
        let groups = thread_groups(entries, &files, self.threads.filter);
        let rows = div()
            .id("changes-thread-rows")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .px(px(6.0))
            .py(px(4.0));
        if groups.is_empty() {
            let key = if entries.is_empty() {
                "thread.empty"
            } else {
                "thread.none"
            };
            return rows
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(24.0))
                        .text_center()
                        .text_color(p.alias_label_secondary)
                        .child(copy.t(key)),
                )
                .into_any_element();
        }
        rows.children(groups.into_iter().enumerate().map(|(ix, group)| {
            let (folder, name) = path_parts_of(&group.path);
            let folder = folder.trim_end_matches(['/', '\\']).to_owned();
            let items: Vec<_> = group
                .entries
                .into_iter()
                .map(|entry| self.thread_row(entry, copy, cx))
                .collect();
            div()
                .w_full()
                .when(ix > 0, |group| group.mt(px(6.0)))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(6.0))
                        .w_full()
                        .pt(px(8.0))
                        .px(px(6.0))
                        .pb(px(4.0))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .child(div().min_w_0().child(truncated(name)))
                        .when(!folder.is_empty(), |label| {
                            label.child(
                                div()
                                    .min_w_0()
                                    .map(|mut folder| {
                                        // The name gives up room last.
                                        folder.style().flex_shrink = Some(1000.0);
                                        folder
                                    })
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(p.alias_label_tertiary)
                                    .child(truncated(folder)),
                            )
                        }),
                )
                .children(items)
        }))
        .into_any_element()
    }

    fn thread_row(
        &self,
        entry: PlacedThread,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let PlacedThread { thread, place } = &entry;
        let first = thread.comments.first();
        let author = first.and_then(|comment| comment.author.as_ref());
        let meta = thread_meta(thread, place, |key, values| {
            let values: Vec<_> = values
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect();
            copy.t_with(key, &values).to_string()
        });
        let text = plain_excerpt(first.map_or("", |comment| &comment.body));
        let tags: Vec<_> = outdated_tag(place, copy, cx)
            .into_iter()
            .chain(
                (*place == ThreadPlace::Elsewhere)
                    .then(|| tag(TagTone::Neutral, copy.t("thread.elsewhereTag"), cx)),
            )
            .chain(
                thread
                    .resolved
                    .then(|| tag(TagTone::Success, copy.t("thread.filter.resolved"), cx)),
            )
            .chain(
                author
                    .is_some_and(|author| author.bot)
                    .then(|| tag(TagTone::Outline, copy.t("thread.bot"), cx)),
            )
            .collect();
        let face = avatar(
            author.and_then(|author| author.avatar_url.as_deref()),
            &author_of(first, copy),
            22.0,
            cx,
        );
        div()
            .id(SharedString::from(format!("changes-thread-{}", thread.id)))
            .flex()
            .gap(px(8.0))
            .w_full()
            .px(px(6.0))
            .py(px(8.0))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .child(face)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(2.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.alias_label_tertiary)
                            .child(meta),
                    )
                    .when(!text.is_empty(), |row| {
                        row.child(div().w_full().line_clamp(2).text_ellipsis().child(text))
                    })
                    .when(!tags.is_empty(), |row| {
                        row.child(div().flex().flex_wrap().gap(px(4.0)).children(tags))
                    }),
            )
            .on_click(cx.listener(move |view, _, _, cx| {
                // A list over the files would cover the thread it opens.
                if view.list_layout().covers_files() {
                    view.threads.list_open = false;
                }
                view.open_thread(&entry, true, cx);
                cx.notify();
            }))
            .into_any_element()
    }
}
