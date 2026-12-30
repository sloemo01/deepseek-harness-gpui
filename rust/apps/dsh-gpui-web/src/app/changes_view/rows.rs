//! The files region: cards with a header and the lines of a file.

use std::rc::Rc;

use dsh_client_ui_primitives::units::u129a::FileTypeIcon;
use dsh_client_ui_primitives::units::u146c::atoms::{
    ButtonSize, ButtonVariant, TagTone, button, tag,
};
use dsh_experimental_client_ui_forge::units::u044::types::{
    DiffSide, ForgeDiffFile, ForgeDiffStatus,
};
use dsh_experimental_client_ui_forge::units::u048a::diff_rows::{GapEdge, GapExpansion};
use dsh_experimental_client_ui_forge::units::u048b::card::grouped;
use dsh_experimental_client_ui_forge::units::u048c::diff_file::{
    GapRowKind, gap_row_kind, whole_gap_expansion,
};
use dsh_experimental_client_ui_forge::units::u054c::model::{ViewedState, renamed_from};
use dsh_experimental_client_ui_forge::units::u067b::file_label::path_parts_of;
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Elevation, icon};
use gpui::{
    AnyElement, App, Context, FontWeight, HighlightStyle, MouseButton, Rgba, ScrollWheelEvent,
    SharedString, StyledText, Window, div, font, list, prelude::*, px, relative,
};

use super::model::{At, Between, Body, Cell, Drawn, Item, Kind};
use super::toolbar::Open;
use super::{ChangesView, Track};
use crate::app::forge_panel::{ForgeCopy, Scope};
use crate::app::motion;

/// Height of a file's header.
pub(super) const HEAD: f32 = 36.0;
/// Space between two files.
pub(super) const GAP: f32 = 12.0;
/// Height of one line.
pub(super) const LINE: f32 = 22.0;
/// Width from which the header has room for words beside its marks.
const ROOMY: f32 = 520.0;

/// Widths the rows of one file share.
#[derive(Clone, Copy)]
pub(super) struct Columns {
    pub(super) number: f32,
    pub(super) sign: f32,
    size: f32,
    character: f32,
}

/// Colors of a line.
pub(super) struct Tint {
    pub(super) line: Rgba,
    pub(super) gutter: Rgba,
    pub(super) marker: Rgba,
}

pub(super) fn tint(kind: Kind, cx: &App) -> Option<Tint> {
    let p = cx.theme().palette;
    match kind {
        Kind::Add => Some(Tint {
            line: p.alias_file_diff_added_bg,
            gutter: p.alias_file_diff_added_gutter,
            marker: p.alias_file_diff_added_marker,
        }),
        Kind::Del => Some(Tint {
            line: p.alias_file_diff_deleted_bg,
            gutter: p.alias_file_diff_deleted_gutter,
            marker: p.alias_file_diff_deleted_marker,
        }),
        Kind::Context => None,
    }
}

/// The added and deleted lines of a file or of several.
pub(super) fn counts(additions: u64, deletions: u64, deleted: f32, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .gap(px(6.0))
        .font_family(cx.theme().typography.code_family.clone())
        .child(
            div()
                .text_color(p.alias_state_success_primary)
                .child(format!("+{}", grouped(additions))),
        )
        .child(
            div()
                .min_w(px(deleted))
                .text_right()
                .text_color(p.alias_state_error_primary)
                .child(format!("−{}", grouped(deletions))),
        )
}

/// What a file's badge says, and the letter that stands for it in a narrow
/// view.
fn badge(
    file: &ForgeDiffFile,
    uncommitted: bool,
    copy: ForgeCopy,
) -> Option<(SharedString, &'static str)> {
    let changed = change_badge(file, copy);
    if !uncommitted {
        return changed;
    }
    let label = copy.t("diff.badgeUncommitted");
    let text = match changed {
        Some((text, _)) => format!("{text} · {label}").into(),
        None => label,
    };
    Some((text, "U"))
}

fn change_badge(file: &ForgeDiffFile, copy: ForgeCopy) -> Option<(SharedString, &'static str)> {
    match file.status {
        ForgeDiffStatus::Added => Some((copy.t("diff.newFile"), "A")),
        ForgeDiffStatus::Deleted => Some((copy.t("diff.deletedFile"), "D")),
        ForgeDiffStatus::Renamed => {
            let from = renamed_from(file.previous_path.as_deref()?, &file.path);
            Some((copy.t_with("diff.renamed", &[("from", &from)]), "R"))
        }
        ForgeDiffStatus::Modified => None,
    }
}

/// Both paths of a renamed file, else its path.
pub(super) fn full_path(file: &ForgeDiffFile, copy: ForgeCopy) -> SharedString {
    match &file.previous_path {
        Some(from) => copy.t_with("diff.renamedPath", &[("from", from), ("path", &file.path)]),
        None => file.path.clone().into(),
    }
}

impl ChangesView {
    /// Distance of the cards from the edges of the region.
    fn inset(&self) -> f32 {
        if self.width.get() <= 380.0 { 6.0 } else { 10.0 }
    }

    /// The region that shows the files, or why there are none.
    pub(super) fn files(&mut self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let region = div().flex_1().min_w_0().h_full().min_h_0();
        let key = self.data_key();
        let Some(data) = self.current() else {
            return match self.failure.as_ref().filter(|(of, _)| *of == key) {
                Some((_, failure)) => region
                    .child(self.failed(*failure, copy, cx))
                    .into_any_element(),
                None if self.cut_off(cx) => region
                    .child(self.stopped("stream.failed", copy, cx))
                    .into_any_element(),
                None => region.child(self.loading(copy, cx)).into_any_element(),
            };
        };
        let empty = if data.files.is_empty() {
            Some("diff.empty")
        } else {
            self.shown.is_empty().then_some("lens.empty")
        };
        if let Some(key) = empty {
            let empty = centered(cx).child(copy.t(key));
            if self.orphans.is_empty() {
                return region.child(empty).into_any_element();
            }
            let orphans = (0..self.orphans.len()).map(|at| self.orphan(at, copy, cx));
            let orphans: Vec<_> = orphans.collect();
            return region
                .child(
                    div()
                        .id("changes-orphans")
                        .size_full()
                        .overflow_y_scroll()
                        .children(orphans)
                        .child(empty.h(px(160.0))),
                )
                .into_any_element();
        }
        let theme = cx.theme();
        self.region = f32::from(self.list.viewport_bounds().size.width);
        let track = Track {
            list: self.list.clone(),
            tops: self.tops.clone(),
        };
        let scrollbar = self
            .bar
            .always(
                &track,
                theme.scrollbar_thumb(Elevation::L1, false),
                theme.scrollbar_thumb(Elevation::L1, true),
            )
            .right(px(2.0));
        let view = cx.weak_entity();
        let scrolled = self.list.clone();
        let selection = crate::app::selection::layer(
            self.selection.clone(),
            self.selection_bounds.clone(),
            move |step, window, _| {
                scrolled.scroll_by(step);
                window.refresh();
            },
            {
                let view = view.clone();
                move |_, cx| {
                    let _ = view.update(cx, |view, cx| view.choose_selected_text(cx));
                }
            },
            cx,
        );
        let rows = list(self.list.clone(), move |ix, _, cx| {
            let row = view
                .update(cx, |view, cx| view.item(ix, cx))
                .unwrap_or_else(|_| div().into_any_element());
            #[cfg(test)]
            let row = super::heavy::row_probe(ix, row);
            row
        })
        .size_full()
        .pb(px(self.inset()));
        region
            .id("changes-files")
            .relative()
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                if view.threads.writes.typing(window, cx) {
                    return;
                }
                let pressed = event.keystroke.modifiers;
                let key = event.keystroke.key.as_str();
                if pressed.modified() && !(key == "v" && pressed == gpui::Modifiers::shift()) {
                    return;
                }
                match key {
                    "v" => view.toggle_viewed(cx),
                    "left" => view.step(false, cx),
                    "right" => view.step(true, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, window, _| {
                    if view.open.is_none() {
                        window.focus(&view.focus);
                    }
                }),
            )
            .child(selection)
            .child(rows)
            .children(self.stuck_header(copy, cx))
            .child(scrollbar)
            .children(crate::app::selection::knobs(&self.selection, cx))
            .children(crate::app::selection::copy_action(&self.selection, *self.selection_bounds.borrow(), cx))
            .into_any_element()
    }

    /// The header of the file whose lines are at the top, over them. The next
    /// file's header pushes it away.
    fn stuck_header(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> Option<AnyElement> {
        let top = self.list.logical_scroll_top();
        let item = *self.items.get(top.item_ix)?;
        let file = item.file()?;
        let above = if file == 0 { self.inset() } else { GAP };
        if matches!(item, Item::Head(_)) && f32::from(top.offset_in_item) <= above {
            return None;
        }
        let open = self
            .expansion
            .is_expanded(self.shown.get(file)?, &self.marks);
        if !open {
            return None;
        }
        let viewport = self.list.viewport_bounds();
        let pushed = self
            .head_of(file + 1)
            .and_then(|next| self.list.bounds_for_item(next))
            .map_or(0.0, |next| {
                let next = f32::from(next.top() - viewport.top()) + GAP;
                (next - HEAD).min(0.0)
            });
        let inset = self.inset();
        Some(
            div()
                .absolute()
                .top(px(pushed))
                .left(px(inset))
                .right(px(inset))
                .occlude()
                .on_mouse_down(MouseButton::Left, self.presses(file, cx))
                .child(self.file_header(file, true, copy, cx))
                .into_any_element(),
        )
    }

    /// Remember the file as the one the reader is on.
    fn presses(
        &self,
        file: usize,
        cx: &mut Context<Self>,
    ) -> Box<dyn Fn(&gpui::MouseDownEvent, &mut Window, &mut App)> {
        let path = self.shown.get(file).map(|file| file.path.clone());
        Box::new(cx.listener(move |view, _, _, _| view.pressed = path.clone()))
    }

    /// One item of the list.
    fn item(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let copy = crate::app::forge_panel::copy(cx);
        let inset = self.inset();
        let Some(item) = self.items.get(ix).copied() else {
            return div().into_any_element();
        };
        match item {
            Item::Orphan(at) => self.orphan(at, copy, cx),
            Item::Head(file) => div()
                .w_full()
                .px(px(inset))
                .pt(px(if file == 0 { inset } else { GAP }))
                .on_mouse_down(MouseButton::Left, self.presses(file, cx))
                .child(self.file_header(file, false, copy, cx))
                .into_any_element(),
            Item::Row(index, row) => {
                let Some(file) = self.shown.get(index).cloned() else {
                    return div().into_any_element();
                };
                let body = self.body(&file);
                self.read_ahead(&file, &body, cx);
                let last = self.ends_card(ix);
                let drawn = self.row(&file, &body, row, last, copy, cx);
                let drawn = gpui::selectable_row(&self.selection, ix, drawn).into_any_element();
                self.framed(index, last, drawn, cx)
            }
            Item::Note(index, note) => {
                let (Some(file), Some(note)) = (
                    self.shown.get(index).cloned(),
                    self.notes.get(note).cloned(),
                ) else {
                    return div().into_any_element();
                };
                let body = self.body(&file);
                let follows = ix.checked_sub(1).is_some_and(|above| {
                    matches!(self.items[above], Item::Note(_, above)
                        if matches!(*self.notes[above], Between::Card(_)))
                });
                let drawn = self.note(&note, &file.path, &body, follows, copy, cx);
                self.framed(index, self.ends_card(ix), drawn, cx)
            }
        }
    }

    /// Whether an item is the last of its file.
    fn ends_card(&self, ix: usize) -> bool {
        matches!(self.items.get(ix + 1), None | Some(Item::Head(_)))
    }

    /// A row between the edges of its file's card.
    fn framed(
        &self,
        index: usize,
        last: bool,
        row: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .w_full()
            .on_mouse_down(MouseButton::Left, self.presses(index, cx))
            .px(px(self.inset()))
            .child(
                div()
                    .w_full()
                    .border_l(hairline())
                    .border_r(hairline())
                    .border_color(cx.theme().palette.alias_border_l4)
                    .when(last, |card| {
                        card.border_b(hairline()).rounded_b(px(radius::LG))
                    })
                    .child(row),
            )
            .into_any_element()
    }

    fn file_header(
        &self,
        index: usize,
        stuck: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let file = self.shown[index].clone();
        let open = self.expansion.is_expanded(&file, &self.marks);
        let roomy = self.width.get() > ROOMY;
        let place = if stuck { "stuck" } else { "file" };
        let id = |part: &str| SharedString::from(format!("changes-{place}-{part}-{}", file.path));
        let (folder, name) = path_parts_of(&file.path);
        let folder = folder.trim_end_matches(['/', '\\']).to_owned();
        let path = file.path.clone();
        let toggle = cx.listener(move |view, _, _, cx| view.toggle_file(&path, cx));
        let card = if stuck { 0.0 } else { radius::LG };
        let deleted = self.deleted_width(cx);
        let group = id("writes");
        let hover = group.clone();
        // Beside the commits of the branch, what no commit has stands out.
        let uncommitted = file.untracked && self.scope() == Some(Scope::Branch);
        div()
            .w_full()
            .id(group.clone())
            // The tools a pointer brings here would come under the finger that
            // taps the row. It has them in the file's menu.
            .when(self.width.get() <= 380.0 && self.scope().is_some() && !dsh_ui_prelude::touch::is(), |header| {
                header.on_hover(cx.listener(move |view, over, _, cx| {
                    let active = &mut view.local_writes.hover;
                    if *over {
                        *active = Some(hover.clone());
                    } else if active.as_ref() == Some(&hover) {
                        *active = None;
                    }
                    cx.notify();
                }))
            })
            .rounded_t(px(card))
            .when(!open, |header| header.rounded_b(px(card)))
            .bg(p.alias_bg_base)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .w_full()
                    .min_h(px(HEAD))
                    .pl(px(8.0))
                    .pr(px(4.0))
                    .rounded_t(px(card))
                    .when(!open, |header| {
                        header.rounded_b(px(card)).border_b(hairline())
                    })
                    .when(!stuck, |header| header.border_t(hairline()))
                    .border_l(hairline())
                    .border_r(hairline())
                    .border_color(p.alias_border_l4)
                    .bg(p.alias_interactive_bg_hover)
                    .child(
                        div()
                            .id(id("toggle"))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .w(px(20.0))
                            .h(px(24.0))
                            .rounded(px(radius::SM))
                            .cursor_pointer()
                            .child(motion::folding_chevron(
                                &format!("changes-{place}-{}", file.path),
                                open,
                                120,
                                14.0,
                                p.alias_label_tertiary,
                            ))
                            .on_click(toggle),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .overflow_hidden()
                            .child(
                                div().flex_none().child(
                                    FileTypeIcon::path(file.path.clone()).size(16.0).render(cx),
                                ),
                            )
                            .child(
                                div()
                                    .id(id("path"))
                                    .relative()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(6.0))
                                    .min_w_0()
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
                                                .text_color(p.alias_label_tertiary)
                                                .child(truncated(folder)),
                                        )
                                    })
                                    .child(
                                        hint(id("path-tip"), full_path(&file, copy), Side::Bottom)
                                            .delay(500)
                                            .max_width(360.0),
                                    ),
                            ),
                    )
                    .children((self.state_of(&file) == ViewedState::Changed).then(|| {
                        div().flex_none().max_w(relative(0.3)).child(tag(
                            TagTone::Warning,
                            copy.t("viewed.changed"),
                            cx,
                        ))
                    }))
                    .children(self.unresolved_pill(&file.path, place, copy, cx))
                    .children(badge(&file, uncommitted, copy).map(|(text, letter)| {
                        div()
                            .flex_none()
                            .max_w(relative(0.5))
                            .px(px(if roomy { 6.0 } else { 5.0 }))
                            .rounded(px(4.0))
                            .bg(p.alias_card_fill)
                            .text_size(px(11.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_label_secondary)
                            .when(!roomy, |badge| {
                                badge.font_family(cx.theme().typography.code_family.clone())
                            })
                            .child(truncated(if roomy { text } else { letter.into() }))
                    }))
                    .child(if file.binary {
                        div()
                            .flex_none()
                            .text_color(p.alias_label_secondary)
                            .child(copy.t("diff.binaryLabel"))
                    } else {
                        counts(file.additions, file.deletions, deleted, cx)
                    })
                    .children(self.write_tools(&file, group, copy, cx))
                    .child(self.viewed_chip(&file, place, roomy, copy, cx))
                    .child(self.file_menu(&file, place, copy, cx)),
            )
            .when(open, |header| {
                header.child(div().w_full().h(hairline()).bg(p.alias_border_l3))
            })
            .into_any_element()
    }

    /// Room the widest count of deleted lines needs, so that the counts of all
    /// files end at one line.
    pub(super) fn deleted_width(&self, cx: &App) -> f32 {
        let widest = self
            .shown
            .iter()
            .filter(|file| !file.binary)
            .map(|file| grouped(file.deletions).len() + 1)
            .max()
            .unwrap_or_default();
        widest as f32 * self.character(12.0, cx)
    }

    /// Width of one character of code.
    pub(super) fn character(&self, size: f32, cx: &App) -> f32 {
        let text = cx.text_system();
        let code = text.resolve_font(&font(cx.theme().typography.code_family.clone()));
        text.ch_width(code, px(size)).map_or(size * 0.6, f32::from)
    }

    fn file_menu(
        &self,
        file: &Rc<ForgeDiffFile>,
        place: &str,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let menu = Open::File(format!("{place}:{}", file.path));
        let (_, name) = path_parts_of(&file.path);
        let path = file.path.clone();
        let url = self
            .current()
            .and_then(|data| data.urls.get(&file.path))
            .filter(|_| file.status != ForgeDiffStatus::Deleted)
            .cloned();
        let whole = self
            .scope()
            .filter(|_| self.head.is_none() && file.status != ForgeDiffStatus::Deleted)
            .and_then(|_| self.checkout(cx))
            .map(|checkout| format!("{}/{}", checkout.root.trim_end_matches('/'), file.path));
        let content = (self.open.as_ref() == Some(&menu)).then(|| {
            crate::app::menu::surface(cx)
                .child(
                    crate::app::menu::row(
                        "changes-copy-path",
                        "",
                        copy.t("diff.copyPath"),
                        Vec::new(),
                        Some(crate::app::menu::Tone::Normal),
                        cx,
                    )
                    .on_click(cx.listener(move |view, _, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(path.clone()));
                        view.close_menu(cx);
                        view.notice("toast.pathCopied", &[], true, cx);
                    })),
                )
                .children(whole.map(|path| {
                    crate::app::menu::row(
                        "changes-show-file",
                        "",
                        copy.t("diff.openFileInSidebar"),
                        Vec::new(),
                        Some(crate::app::menu::Tone::Normal),
                        cx,
                    )
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.close_menu(cx);
                        cx.emit(super::ChangesEvent::OpenFile(path.clone()));
                    }))
                }))
                .children(self.write_rows(file, copy, cx))
                .children(url.map(|url| {
                    crate::app::menu::row(
                        "changes-open-file",
                        "",
                        copy.t_with("diff.openFileInBrowser", &[("forge", &self.forge(copy))]),
                        Vec::new(),
                        Some(crate::app::menu::Tone::Normal),
                        cx,
                    )
                    .on_click(cx.listener(move |view, _, _, cx| {
                        crate::platform::open_url(&url);
                        view.close_menu(cx);
                    }))
                }))
                .into_any_element()
        });
        let label = copy.t_with("diff.moreActions", &[("name", &name)]);
        self.tool("ellipsis-outline", label, menu, content, cx)
    }

    // ---- lines ----

    pub(super) fn columns(&self, body: &Body, cx: &App) -> Columns {
        let size = cx.theme().typography.code_font_size;
        let character = self.character(size, cx);
        Columns {
            number: body.digits as f32 * character + 12.0,
            sign: size * 1.4,
            size,
            character,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &self,
        file: &Rc<ForgeDiffFile>,
        body: &Rc<Body>,
        row: usize,
        last: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(drawn) = body.rows.get(row).copied() else {
            return div().into_any_element();
        };
        let columns = self.columns(body, cx);
        // The card does not clip what it holds, so its last row has its corners.
        let foot = if last { radius::LG } else { 0.0 };
        let family = cx.theme().typography.code_family.clone();
        let code = |element: gpui::Stateful<gpui::Div>| {
            element
                .flex()
                .w_full()
                .min_h(px(LINE))
                .line_height(px(LINE))
                .text_size(px(columns.size))
                .font_family(family.clone())
        };
        match drawn {
            Drawn::Note(note) => self
                .bar_row(("changes-note", row), last, cx)
                .child(copy.t(note.key()))
                .into_any_element(),
            Drawn::Folded(count) => {
                let path = file.path.clone();
                let text = copy.t_with(
                    "filterLens.folded",
                    &[
                        ("count", &count.to_string()),
                        ("lens", self.filters.chosen().unwrap_or_default()),
                    ],
                );
                self.pressable(("changes-filter-unfold", row), last, cx)
                    .child(truncated(text))
                    .child(copy.t("filterLens.unfold"))
                    .on_click(cx.listener(move |view, _, _, cx| view.unfold_filter(&path, cx)))
                    .into_any_element()
            }
            Drawn::Large => {
                let path = file.path.clone();
                let changed = grouped(file.additions + file.deletions);
                self.pressable(("changes-large", row), last, cx)
                    .child(glyph("chevrons-up-down-outline", cx))
                    .child(copy.t_with("diff.largeCollapsed", &[("count", &changed)]))
                    .on_click(cx.listener(move |view, _, _, cx| view.reveal(&path, cx)))
                    .into_any_element()
            }
            Drawn::Gap {
                index, count, edge, ..
            } => self.gap(file, index, count, edge, last, copy, cx),
            Drawn::Line { kind, old, new, at } => {
                let tint = tint(kind, cx);
                let sign = match kind {
                    Kind::Add => "+",
                    Kind::Del => "-",
                    Kind::Context => "",
                };
                let marker = tint.as_ref().map(|tint| tint.marker);
                let numbers: Vec<Option<u32>> = match body.single {
                    Some(DiffSide::L) => vec![old],
                    Some(DiffSide::R) => vec![new],
                    None => vec![old, new],
                };
                let gutter = columns.number * numbers.len() as f32 + columns.sign;
                let sides: &[DiffSide] = match &body.single {
                    Some(side) => std::slice::from_ref(side),
                    None => &[DiffSide::L, DiffSide::R],
                };
                // A line belongs to the new side unless it was deleted.
                let own = if kind == Kind::Del {
                    DiffSide::L
                } else {
                    DiffSide::R
                };
                let path = &file.path;
                let marked = |side, line: Option<u32>| {
                    line.is_some_and(|line| self.lines.marked(path, side, line))
                };
                let marked = marked(DiffSide::L, old) || marked(DiffSide::R, new);
                code(div().id(("changes-line", row)))
                    .relative()
                    .group(Self::hover_group(file, row, own))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, _, _, _| view.press_text()),
                    )
                    .on_mouse_move(self.drags(file, (old, new), cx))
                    .rounded_b(px(foot))
                    .when_some(tint.as_ref(), |line, tint| line.bg(tint.line))
                    .when(marked, |line| line.child(self.line_mark(cx)))
                    .children(
                        numbers
                            .iter()
                            .zip(sides)
                            .enumerate()
                            .map(|(ix, (number, side))| {
                                let foot = if ix == 0 { foot } else { 0.0 };
                                let ahead = columns.number * (numbers.len() - 1 - ix) as f32;
                                let at = (row, *side);
                                let edges = (ahead, foot);
                                let tint = tint.as_ref();
                                self.line_number(
                                    file,
                                    at,
                                    *number,
                                    tint,
                                    columns,
                                    edges,
                                    *side == own,
                                    copy,
                                    cx,
                                )
                            }),
                    )
                    .child(gpui::unselectable(
                        div()
                            .flex_none()
                            .w(px(columns.sign))
                            .text_center()
                            .when_some(marker, |cell, color| cell.text_color(color))
                            .child(sign),
                    ))
                    .child(self.code(file, body, kind, at, 6.0, cx))
                    .when(!self.wrap, |line| {
                        line.on_scroll_wheel(self.slide(file, body, columns, gutter, false, cx))
                    })
                    .into_any_element()
            }
            Drawn::Pair { left, right } => {
                let side = |cell: Option<Cell>, side: DiffSide, cx: &mut Context<Self>| {
                    let feet = match side {
                        DiffSide::L => (foot, 0.0),
                        DiffSide::R => (0.0, foot),
                    };
                    let drawn = self.cell(file, body, cell, (row, side), columns, feet, copy, cx);
                    let pressed = self.selected_side.clone();
                    let other = pressed.get() != side;
                    let drawn = if other {
                        gpui::unselectable(drawn).into_any_element()
                    } else {
                        drawn.into_any_element()
                    };
                    div()
                        .flex_1()
                        .flex_basis(px(0.0))
                        .min_w_0()
                        .flex()
                        .on_mouse_down(MouseButton::Left, move |_, window, _| {
                            if pressed.replace(side) != side {
                                window.refresh();
                            }
                        })
                        .child(drawn)
                };
                let left_number = left.map(|left| left.number);
                let right_number = right.map(|right| right.number);
                let left = side(left, DiffSide::L, cx);
                let right = side(right, DiffSide::R, cx)
                    .border_l(hairline())
                    .border_color(cx.theme().palette.alias_border_l3);
                let numbers = (left_number, right_number);
                code(div().id(("changes-pair", row)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, _, _, _| view.press_text()),
                    )
                    .on_mouse_move(self.drags(file, numbers, cx))
                    .child(left)
                    .child(right)
                    .when(!self.wrap, |line| {
                        line.on_scroll_wheel(self.slide(
                            file,
                            body,
                            columns,
                            columns.number,
                            true,
                            cx,
                        ))
                    })
                    .into_any_element()
            }
        }
    }

    /// Choose more lines as the pointer passes a row with these numbers.
    fn drags(
        &self,
        file: &Rc<ForgeDiffFile>,
        numbers: (Option<u32>, Option<u32>),
        cx: &mut Context<Self>,
    ) -> Box<dyn Fn(&gpui::MouseMoveEvent, &mut Window, &mut App)> {
        let file = file.clone();
        Box::new(cx.listener(move |view, event, _, cx| view.drag_lines(&file, numbers, event, cx)))
    }

    /// Move the lines of a file sideways while they do not wrap.
    fn slide(
        &self,
        file: &Rc<ForgeDiffFile>,
        body: &Body,
        columns: Columns,
        gutter: f32,
        half: bool,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ScrollWheelEvent, &mut Window, &mut App) + 'static {
        let region = self.region - 2.0 * self.inset();
        let room = if half { region / 2.0 } else { region } - gutter - 22.0;
        let most = (body.widest as f32 * columns.character - room).max(0.0);
        let path = file.path.clone();
        cx.listener(move |view, event: &ScrollWheelEvent, _, cx| {
            let delta = event.delta.pixel_delta(px(LINE));
            let shifted = event.modifiers.shift && delta.x == px(0.0);
            let aside = f32::from(if shifted { delta.y } else { delta.x });
            if !shifted && aside.abs() <= f32::from(delta.y).abs() {
                return;
            }
            let now = view.slides.entry(path.clone()).or_default();
            *now = (*now - aside).clamp(0.0, most);
            cx.stop_propagation();
            cx.notify();
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn cell(
        &self,
        file: &Rc<ForgeDiffFile>,
        body: &Rc<Body>,
        cell: Option<Cell>,
        at: (usize, DiffSide),
        columns: Columns,
        (left, right): (f32, f32),
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let side = div()
            .flex()
            .w_full()
            .min_w_0()
            .rounded_bl(px(left))
            .rounded_br(px(right));
        let Some(cell) = cell else {
            let mut fill = cx.theme().palette.alias_interactive_bg_hover;
            fill.a *= 0.5;
            return side.bg(fill);
        };
        let tint = tint(cell.kind, cx);
        let marked = self.lines.marked(&file.path, at.1, cell.number);
        side.when_some(tint.as_ref(), |side, tint| side.bg(tint.line))
            .relative()
            .group(Self::hover_group(file, at.0, at.1))
            .when(marked, |side| side.child(self.line_mark(cx)))
            .child(self.line_number(
                file,
                at,
                Some(cell.number),
                tint.as_ref(),
                columns,
                (0.0, left),
                true,
                copy,
                cx,
            ))
            .child(self.code(file, body, cell.kind, cell.at, columns.sign + 6.0, cx))
    }

    /// The text of one line, in the colors of its language.
    #[allow(clippy::too_many_arguments)]
    fn code(
        &self,
        file: &Rc<ForgeDiffFile>,
        body: &Rc<Body>,
        kind: Kind,
        at: At,
        indent: f32,
        cx: &App,
    ) -> gpui::Div {
        let theme = cx.theme();
        let text = body.text(at).to_owned();
        let tokens = body
            .runs
            .get(at.run)
            .and_then(|run| run.tokens(at.line, body.language.as_deref()));
        let color = if tokens.is_none() && kind == Kind::Context {
            theme.palette.alias_label_secondary
        } else {
            theme.palette.alias_label_primary
        };
        let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = tokens
            .into_iter()
            .flatten()
            .filter_map(|(range, span)| Some((range, span.style(theme.appearance)?)))
            .collect();
        let text = StyledText::new(text).with_highlights(highlights);
        let cell = div()
            .flex_1()
            .min_w_0()
            .pl(px(indent))
            .pr(px(16.0))
            .text_color(color);
        if self.wrap {
            return cell.whitespace_normal().child(text);
        }
        let aside = self.slides.get(&file.path).copied().unwrap_or_default();
        cell.overflow_hidden()
            .whitespace_nowrap()
            .child(div().relative().left(px(-aside)).child(text))
    }

    /// The strip of a gap or a note.
    fn bar_row(
        &self,
        id: impl Into<gpui::ElementId>,
        last: bool,
        cx: &App,
    ) -> gpui::Stateful<gpui::Div> {
        let p = cx.theme().palette;
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .min_h(px(26.0))
            .px(px(12.0))
            .bg(p.alias_card_fill)
            .text_color(p.alias_label_tertiary)
            .when(last, |strip| strip.rounded_b(px(radius::LG)))
    }

    fn pressable(
        &self,
        id: impl Into<gpui::ElementId>,
        last: bool,
        cx: &App,
    ) -> gpui::Stateful<gpui::Div> {
        let p = cx.theme().palette;
        self.bar_row(id, last, cx)
            .cursor_pointer()
            .hover(move |style| {
                style
                    .bg(p.alias_interactive_bg_hover)
                    .text_color(p.alias_label_primary)
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn gap(
        &self,
        file: &Rc<ForgeDiffFile>,
        index: usize,
        count: Option<u32>,
        edge: GapEdge,
        last: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let loading = self
            .contexts
            .get(&file.path)
            .is_some_and(super::model::Context::loading);
        let label = match count {
            Some(count) => copy.t_with("diff.unchanged", &[("count", &grouped(u64::from(count)))]),
            None => copy.t("diff.unchangedRest"),
        };
        let id = SharedString::from(format!("changes-gap-{index}-{}", file.path));
        let GapRowKind::Steps { down, up } = gap_row_kind(count, edge) else {
            let strip = if loading {
                self.bar_row(id, last, cx)
            } else {
                let file = file.clone();
                self.pressable(id, last, cx)
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.expand(&file, index, whole_gap_expansion(count), cx);
                    }))
            };
            return strip
                .child(glyph("chevrons-up-down-outline", cx))
                .child(label)
                .into_any_element();
        };
        let step = |down: bool, cx: &mut Context<Self>| {
            let (glyph_name, key, expansion) = if down {
                (
                    "chevron-down-outline",
                    "diff.expandDown",
                    GapExpansion::Down,
                )
            } else {
                ("chevron-up-outline", "diff.expandUp", GapExpansion::Up)
            };
            let file = file.clone();
            let id = format!("changes-gap-{key}-{index}-{}", file.path);
            div()
                .id(SharedString::from(id.clone()))
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(22.0))
                .h(px(20.0))
                .rounded(px(radius::SM))
                .child(icon(glyph_name).size(12.0).color(p.alias_label_secondary))
                .when(!loading, |step| {
                    step.cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.expand(&file, index, expansion, cx);
                        }))
                })
                .child(hint(
                    format!("{id}-tip"),
                    copy.t_with(key, &[("count", "20")]),
                    Side::Bottom,
                ))
        };
        let steps = [(true, down), (false, up)]
            .into_iter()
            .filter(|(_, shown)| *shown)
            .map(|(down, _)| step(down, cx))
            .collect::<Vec<_>>();
        self.bar_row(id, last, cx)
            .gap(px(2.0))
            .pl(px(7.0))
            .children(steps)
            .child(div().ml(px(4.0)).child(label))
            .into_any_element()
    }

    // ---- in the place of files ----

    fn failed(
        &self,
        failure: super::ChangesFailure,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.weak_entity();
        let url = self.page();
        let action = |id: &'static str, label, run: Rc<dyn Fn(&mut Window, &mut App)>, cx: &App| {
            button(
                id,
                label,
                ButtonVariant::Outline,
                ButtonSize::Sm,
                None,
                false,
                Some(run),
                cx,
            )
        };
        let recur = if self.base_failed() {
            let run_view = view.clone();
            let run: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                let _ = run_view.update(cx, |view, cx| view.use_automatic_base(cx));
            });
            Some(action("changes-use-automatic-base", copy.t("diff.useAutomaticBase"), run, cx))
        } else if self.head_missing() {
            let run_view = view.clone();
            let run: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                let _ = run_view.update(cx, |view, cx| view.back_to_own_head(cx));
            });
            Some(action("changes-head-back", copy.t("diff.head.back"), run, cx))
        } else {
            None
        };
        let shown = view.clone();
        let all = (recur.is_none() && failure.show_all_commits()).then(|| {
            let run: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                let _ = shown.update(cx, |view, cx| view.choose_commits(super::Chosen::All, cx));
            });
            action("changes-all-commits", copy.t("commits.showAll"), run, cx)
        });
        let retry = (recur.is_none() && failure.retry()).then(|| {
            let run: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                let _ = view.update(cx, |view, cx| view.refresh(cx));
            });
            action("changes-retry", copy.t("retry"), run, cx)
        });
        let open = url.map(|url| {
            let label = copy.t_with("diff.viewInBrowser", &[("forge", &self.forge(copy))]);
            let run: Rc<dyn Fn(&mut Window, &mut App)> =
                Rc::new(move |_, _| crate::platform::open_url(&url));
            action("changes-browser", label, run, cx)
        });
        centered(cx)
            .child(self.failure_text(failure, copy))
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .children(recur)
                    .children(all)
                    .children(retry)
                    .children(open),
            )
            .into_any_element()
    }

    /// Why nothing can be read, with a way to try again.
    fn stopped(&self, key: &str, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let retry: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
            let _ = view.update(cx, |view, cx| view.refresh(cx));
        });
        centered(cx)
            .child(copy.t(key))
            .child(button(
                "changes-reconnect",
                copy.t("retry"),
                ButtonVariant::Outline,
                ButtonSize::Sm,
                None,
                false,
                Some(retry),
                cx,
            ))
            .into_any_element()
    }

    /// Grey files in the place of those that are read.
    fn loading(&self, copy: ForgeCopy, cx: &App) -> AnyElement {
        const WIDTHS: [f32; 12] = [
            0.62, 0.48, 0.74, 0.35, 0.81, 0.56, 0.44, 0.69, 0.28, 0.52, 0.77, 0.39,
        ];
        let p = cx.theme().palette;
        let fill = |width: f32, height: f32| {
            div()
                .flex_none()
                .w(px(width))
                .h(px(height))
                .rounded(px(4.0))
                .bg(p.alias_bg_skeleton)
        };
        let column = |lines: usize, offset: usize| {
            div()
                .flex_1()
                .min_w_0()
                .children((0..lines).map(move |line| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .h(px(18.0))
                        .px(px(12.0))
                        .child(fill(20.0, 8.0))
                        .child(div().flex_1().child(
                            fill(0.0, 8.0).w(relative(WIDTHS[(line + offset) % WIDTHS.len()])),
                        ))
                }))
        };
        let files = [
            (0.46, 7, true),
            (0.34, 4, false),
            (0.52, 0, false),
            (0.28, 0, false),
        ];
        div()
            .size_full()
            .overflow_hidden()
            .p(px(self.inset()))
            .child(
                div()
                    .mb(px(10.0))
                    .px(px(4.0))
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(p.alias_label_secondary)
                    .child(copy.t("diff.loading")),
            )
            .children(
                files
                    .into_iter()
                    .enumerate()
                    .map(|(at, (path, lines, split))| {
                        let open = lines > 0;
                        div()
                            .when(at > 0, |file| file.mt(px(GAP)))
                            .rounded(px(radius::LG))
                            .border(hairline())
                            .border_color(p.alias_border_l4)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .h(px(HEAD))
                                    .pl(px(12.0))
                                    .pr(px(10.0))
                                    .rounded_t(px(radius::LG))
                                    .when(!open, |header| header.rounded_b(px(radius::LG)))
                                    .bg(p.alias_interactive_bg_hover)
                                    .child(fill(14.0, 14.0))
                                    .child(div().flex_1().child(fill(0.0, 10.0).w(relative(path))))
                                    .child(fill(52.0, 10.0)),
                            )
                            .when(open, |file| {
                                file.child(
                                    div()
                                        .flex()
                                        .py(px(5.0))
                                        .border_t(hairline())
                                        .border_color(p.alias_border_l3)
                                        .child(column(lines, at * 5))
                                        .when(split && self.split, |lines_| {
                                            lines_.child(
                                                column(lines, at * 5 + 4)
                                                    .border_l(hairline())
                                                    .border_color(p.alias_border_l3),
                                            )
                                        }),
                                )
                            })
                    }),
            )
            .into_any_element()
    }
}

fn glyph(name: &'static str, cx: &App) -> impl IntoElement + use<> {
    icon(name)
        .size(12.0)
        .color(cx.theme().palette.alias_label_tertiary)
}

/// A sentence in the middle of the region.
pub(super) fn centered(cx: &App) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .p(px(24.0))
        .text_size(px(13.0))
        .font_weight(FontWeight::NORMAL)
        .text_center()
        .text_color(cx.theme().palette.alias_label_secondary)
}
