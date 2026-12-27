//! Choosing lines of a file and commenting on them.
//!
//! Port of the selecting parts of DiffFile.tsx and of ReviewComposer.tsx.

use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_experimental_client_ui_forge::units::u044::types::{
    DiffSide, ForgeCommitRange, ForgeDiffFile, ForgeLineComment, ForgeReviewRequest,
    ForgeReviewRequestKind, ForgeReviewWrite, ForgeReviewWriteKind,
};
use dsh_experimental_client_ui_forge::units::u048a::review::{
    ReviewComment, ReviewHead, ReviewSelection, ReviewSource, review_range, select_review_lines,
};
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{
    AnyElement, App, Context, MouseButton, MouseDownEvent, MouseMoveEvent, SharedString, Window,
    div, prelude::*, px,
};

use super::model::{Drawn, Item};
use super::rows::{Columns, Tint};
use super::toolbar::Open;
use super::writes::Slot;
use super::{ChangesEvent, ChangesView, Quote, ShownCommits};
use crate::app::forge_panel::{ForgeCopy, Scope, Source};
use crate::app::menu;

/// Widest a form among the lines gets.
pub(super) const WIDEST: f32 = 680.0;

/// How the pointer is choosing lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag {
    /// From a line number.
    Number,
    /// From the plus beside one, which opens the form on release.
    Plus,
}

/// The lines the reader chose, and the comments being written on lines.
#[derive(Default)]
pub(super) struct Lines {
    chosen: Option<ReviewSelection>,
    /// The chosen lines are those of the selected text, which shows itself.
    as_text: bool,
    /// Where choosing began: a file, a side and a line.
    origin: Option<(String, DiffSide, u32)>,
    drag: Option<Drag>,
    /// The open forms in the order they opened. Each keeps its lines.
    forms: Vec<ReviewSelection>,
}

/// The form of some lines of a file.
fn slot_of(comment: &ReviewComment) -> Slot {
    Slot::Lines(format!("{}:{}", comment.path, review_range(comment)))
}

fn covers(comment: &ReviewComment, path: &str, side: DiffSide, line: u32) -> bool {
    comment.path == path
        && comment.side == side
        && (comment.start_line..=comment.end_line).contains(&line)
}

/// Whether the changes of the file hold `line` of `side`.
fn in_hunks(file: &ForgeDiffFile, side: DiffSide, line: u32) -> bool {
    file.hunks.iter().any(|hunk| {
        let (start, count) = match side {
            DiffSide::L => (hunk.old_start, hunk.old_lines),
            DiffSide::R => (hunk.new_start, hunk.new_lines),
        };
        (start..start + count).contains(&line)
    })
}

impl Lines {
    pub(super) fn form(&self, at: usize) -> Option<&ReviewSelection> {
        self.forms.get(at)
    }

    /// The open forms of a file, each with the line it stands under.
    pub(super) fn forms_of(&self, path: &str) -> Vec<(usize, DiffSide, u32)> {
        let forms = self.forms.iter().map(|form| &form.comment).enumerate();
        forms
            .filter(|(_, comment)| comment.path == path)
            .map(|(at, comment)| (at, comment.side, comment.end_line))
            .collect()
    }

    /// Whether a line is chosen or being commented on.
    pub(super) fn marked(&self, path: &str, side: DiffSide, line: u32) -> bool {
        let chosen = self.chosen.as_ref().filter(|_| !self.as_text);
        let mut ranges = chosen.into_iter().chain(&self.forms);
        ranges.any(|range| covers(&range.comment, path, side, line))
    }

    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The chosen lines end at `line`, where the button that comments on them
    /// stands.
    fn ends_at(&self, path: &str, side: DiffSide, line: u32) -> bool {
        let chosen = self.chosen.as_ref().filter(|_| self.drag.is_none());
        chosen.is_some_and(|chosen| {
            let comment = &chosen.comment;
            comment.path == path && comment.side == side && comment.end_line == line
        })
    }
}

type Press = Rc<dyn Fn(&mut Window, &mut App)>;

impl ChangesView {
    /// What the shown lines are a part of.
    pub(super) fn review_source(&self) -> Option<ReviewSource> {
        let data = self.current()?;
        let commits = self.commits.chosen.range().map(|range| ForgeCommitRange {
            from: range.from.clone(),
            to: range.to.clone(),
        });
        Some(match &self.source {
            Source::Change(url) => ReviewSource::Change {
                url: url.clone(),
                head_sha: data.head_sha.clone()?,
                commits,
            },
            Source::Local(scope) => ReviewSource::Local {
                scope: scope.encode().to_owned(),
                base: data.base.clone().filter(|_| *scope == Scope::Branch),
                base_ref: if *scope == Scope::Branch {
                    self.base_ref().map(str::to_owned)
                } else {
                    None
                },
                commits,
                head: self.head.as_ref().map(|head| ReviewHead {
                    key: head.r#ref.clone(),
                    name: head.name.clone(),
                    root: data.worktree.clone(),
                }),
            },
        })
    }

    /// Choose a line, or with `extend` every line from where choosing began.
    /// Lines that are not of one hunk leave the choice as it was.
    fn choose_lines(
        &mut self,
        file: &ForgeDiffFile,
        side: DiffSide,
        line: u32,
        extend: bool,
    ) -> bool {
        let Some(source) = self.review_source() else {
            return false;
        };
        let began = self.lines.origin.as_ref();
        let began = began.filter(|(path, of, _)| extend && *path == file.path && *of == side);
        let from = began.map(|(_, _, from)| *from);
        let Some(comment) = select_review_lines(file, side, from.unwrap_or(line), line) else {
            return false;
        };
        if from.is_none() {
            self.lines.origin = Some((file.path.clone(), side, line));
        }
        self.lines.chosen = Some(ReviewSelection { source, comment });
        self.lines.as_text = false;
        true
    }

    fn press_line(
        &mut self,
        file: &ForgeDiffFile,
        side: DiffSide,
        line: u32,
        drag: Drag,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        self.pressed = Some(file.path.clone());
        self.selection.clear();
        let chosen = self.choose_lines(file, side, line, event.modifiers.shift);
        // Lines that were not taken leave the earlier choice, which the
        // release must not comment on.
        if chosen || drag == Drag::Number {
            self.lines.drag = Some(drag);
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The pointer moved over a row while it chooses lines.
    pub(super) fn drag_lines(
        &mut self,
        file: &ForgeDiffFile,
        (old, new): (Option<u32>, Option<u32>),
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) {
        if self.lines.drag.is_none() {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.lines.drag = None;
            cx.notify();
            return;
        }
        let Some((path, side, _)) = self.lines.origin.clone() else {
            return;
        };
        let line = if side == DiffSide::L { old } else { new };
        if path != file.path {
            return;
        }
        if let Some(line) = line
            && self.choose_lines(file, side, line, true)
        {
            cx.notify();
        }
    }

    /// The pointer was released, wherever it is.
    pub(super) fn release_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.lines.drag.take() else {
            return;
        };
        if drag == Drag::Plus {
            self.comment_on_lines(window, cx);
        }
        cx.notify();
    }

    /// A press in the text of a line begins to select it.
    pub(super) fn press_text(&mut self) {
        self.lines.chosen = None;
        self.lines.origin = None;
    }

    /// Choose the lines of the text that was selected on one side of a file.
    pub(super) fn choose_selected_text(&mut self, cx: &mut Context<Self>) {
        let found = self.selected_lines();
        if found.is_none() && !self.lines.as_text {
            return;
        }
        self.lines.as_text = found.is_some();
        self.lines.chosen = found;
        cx.notify();
    }

    fn selected_lines(&self) -> Option<ReviewSelection> {
        let ends = self.selection.rows()?;
        let (first, last) = (ends.start.0, ends.end.0);
        let Item::Row(file, _) = *self.items.get(first)? else {
            return None;
        };
        let body = self.bodies.get(&self.shown.get(file)?.path)?;
        let mut shown = Vec::new();
        for item in self.items.get(first..=last)? {
            match item {
                Item::Row(of, row) if *of == file => shown.push(*body.rows.get(*row)?),
                Item::Note(of, _) if *of == file => {}
                _ => return None,
            }
        }
        // A selection up to the start of a line does not take it.
        if ends.end.1 == 0 && shown.len() > 1 {
            shown.pop();
        }
        let file = self.shown.get(file)?;
        let numbers = |row: &Drawn| match row {
            Drawn::Line { old, new, .. } => (*old, *new),
            Drawn::Pair { left, right } => (
                left.map(|left| left.number),
                right.map(|right| right.number),
            ),
            _ => (None, None),
        };
        // An unchanged line above another is of the new side.
        let side = match shown.first()? {
            Drawn::Pair { .. } => self.selected_side.get(),
            row if numbers(row).1.is_some() => DiffSide::R,
            _ => DiffSide::L,
        };
        let mut lines = shown
            .iter()
            .map(numbers)
            .filter_map(|(old, new)| match side {
                DiffSide::L => old,
                DiffSide::R => new,
            });
        let from = lines.next()?;
        let to = lines.next_back().unwrap_or(from);
        let comment = select_review_lines(file, side, from, to)?;
        let source = self.review_source()?;
        Some(ReviewSelection { source, comment })
    }

    /// Open the form of the chosen lines, or go to the one that is open.
    fn comment_on_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chosen) = self.lines.chosen.take() else {
            return;
        };
        self.lines.origin = None;
        self.lines.as_text = false;
        self.selection.clear();
        let slot = slot_of(&chosen.comment);
        if !self.threads.writes.focus(&slot, window, cx) {
            self.lines.forms.push(chosen);
            self.write_text(slot, String::new(), "", window, cx);
            self.arrange();
        }
        cx.notify();
    }

    /// The form of `slot` closed.
    pub(super) fn forget_lines(&mut self, slot: &Slot) {
        let open = self.lines.forms.len();
        self.lines
            .forms
            .retain(|form| slot_of(&form.comment) != *slot);
        if self.lines.forms.len() != open {
            self.selection.clear();
            self.arrange();
        }
    }

    /// The comment of a form with the text written so far.
    fn written_comment(&self, at: usize, cx: &App) -> Option<(Slot, ReviewSelection)> {
        let mut selection = self.lines.form(at)?.clone();
        let slot = slot_of(&selection.comment);
        selection.comment.body = self.threads.writes.text(&slot, cx);
        Some((slot, selection))
    }

    fn quote_lines(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some((slot, selection)) = self.written_comment(at, cx) else {
            return;
        };
        if self.threads.writes.start(&slot) {
            let lines = Box::new(selection);
            cx.emit(ChangesEvent::Quote(Quote::Lines {
                lines,
                record: None,
            }));
            cx.notify();
        }
    }

    /// The chat took the quote of some lines, or could not. Those of a form
    /// become a record.
    pub(in crate::app) fn lines_quoted(
        &mut self,
        lines: &ReviewSelection,
        record: Option<usize>,
        taken: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(record) = record {
            return self.record_quoted(record, taken, cx);
        }
        let failed = crate::app::forge_panel::copy(cx).t(self.quote_copy().failed);
        self.settle_form(&slot_of(&lines.comment), (!taken).then_some(failed), cx);
        if taken {
            self.record_quote(lines.clone(), cx);
            self.records_changed(cx);
        }
    }

    /// Add the comment to the review the user has not submitted, which starts
    /// one, or publish it alone.
    fn send_lines(&mut self, at: usize, joins: bool, cx: &mut Context<Self>) {
        self.close_menu(cx);
        let Some((slot, selection)) = self.written_comment(at, cx) else {
            return;
        };
        let ReviewSource::Change { head_sha, .. } = selection.source.clone() else {
            return;
        };
        if !self.threads.writes.start(&slot) {
            return;
        }
        let written = selection.clone();
        let comment = ForgeLineComment {
            path: selection.comment.path,
            side: selection.comment.side,
            start_line: selection.comment.start_line,
            end_line: selection.comment.end_line,
            body: selection.comment.body,
        };
        if joins {
            let kind = ForgeReviewWriteKind::AddPending { comment };
            self.queue_write(slot, ForgeReviewWrite { head_sha, kind }, cx);
        } else {
            let kind = ForgeReviewRequestKind::Comment { comment };
            let request = ForgeReviewRequest { head_sha, kind };
            self.publish(request, (slot, written), cx);
        }
        cx.notify();
    }

    // ---- drawing ----

    /// The number of a line, which chooses it, and over the space after the
    /// numbers the plus that comments on it. `ahead` is the width of the
    /// numbers after this one, and `plus` whether the plus shows on hover.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn line_number(
        &self,
        file: &Rc<ForgeDiffFile>,
        (row, side): (usize, DiffSide),
        line: Option<u32>,
        tint: Option<&Tint>,
        columns: Columns,
        (ahead, foot): (f32, f32),
        plus: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let cell = div()
            .flex_none()
            .w(px(columns.number))
            .pr(px(6.0))
            // A style for hovering would take back an alignment of the text.
            .flex()
            .justify_end()
            .text_color(tint.map_or(p.alias_label_tertiary, |tint| tint.marker))
            .rounded_bl(px(foot))
            .when_some(tint, |cell, tint| cell.bg(tint.gutter))
            .child(line.map(|line| line.to_string()).unwrap_or_default());
        let Some(line) = line.filter(|line| in_hunks(file, side, *line)) else {
            return gpui::unselectable(cell).into_any_element();
        };
        let id = format!("changes-number-{}-{row}-{side:?}", file.path);
        let chosen = self.lines.ends_at(&file.path, side, line);
        let press = |drag: Drag, cx: &mut Context<Self>| {
            let file = file.clone();
            let press = cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                view.press_line(&file, side, line, drag, event, cx);
            });
            Box::new(press) as Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>
        };
        let group = SharedString::from(format!("{id}-row"));
        let button = (chosen || (plus && !self.lines.dragging())).then(|| {
            let button = div()
                .id(SharedString::from(format!("{id}-plus")))
                .flex()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .rounded(px(radius::XS))
                .bg(p.alias_button_primary_fill)
                .cursor_pointer()
                .child(
                    icon("plus-outline")
                        .size(14.0)
                        .color(p.alias_label_primary_foreground),
                );
            let button = if chosen {
                let tip = format!("{id}-tip");
                button
                    .relative()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|view, _, window, cx| view.comment_on_lines(window, cx)))
                    .child(hint(tip, copy.t("review.addComment"), Side::Bottom).delay(500))
            } else {
                button
                    .invisible()
                    .group_hover(group.clone(), |button| button.visible())
                    .on_mouse_down(MouseButton::Left, press(Drag::Plus, cx))
            };
            div()
                .absolute()
                .left(px(columns.number + ahead - 4.0))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(button)
        });
        let ink = p.alias_state_business_primary;
        let number = cell
            .id(SharedString::from(id))
            .debug_selector(|| format!("number-{side:?}{line}"))
            .cursor_pointer()
            .hover(move |number| number.text_color(ink))
            .on_mouse_down(MouseButton::Left, press(Drag::Number, cx));
        gpui::unselectable(
            div()
                .relative()
                .flex()
                .flex_none()
                .child(number)
                .children(button),
        )
        .into_any_element()
    }

    /// The group a row's plus shows with.
    pub(super) fn hover_group(file: &ForgeDiffFile, row: usize, side: DiffSide) -> SharedString {
        format!("changes-number-{}-{row}-{side:?}-row", file.path).into()
    }

    /// What marks a chosen line, under its text.
    pub(super) fn line_mark(&self, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        div()
            .absolute()
            .inset_0()
            .bg(p.alias_interactive_bg_hover)
            .border_1()
            .border_color(p.alias_border_l2)
            .into_any_element()
    }

    /// The form that comments on lines, with where the comment can go.
    pub(super) fn lines_form(
        &self,
        at: usize,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let p = cx.theme().palette;
        let selection = self.lines.form(at)?;
        let slot = slot_of(&selection.comment);
        let writes = &self.threads.writes;
        let busy = writes.busy(&slot);
        let empty = writes.text(&slot, cx).trim().is_empty();
        let rights = self.threads.rights();
        // Only the whole change request takes comments on the code host.
        let whole = self.scope().is_none()
            && self
                .current()
                .is_some_and(|data| data.commits == ShownCommits::All);
        let started = rights.is_some_and(|rights| rights.pending.is_some());
        let joins = whole && rights.is_some_and(|rights| rights.can_review);
        let alone = whole && !started;
        let off = busy || empty;
        let blocked = off || self.review_blocked();

        let view = cx.weak_entity();
        let send = move |joins| -> Press {
            let view = view.clone();
            Rc::new(move |_, cx| {
                let _ = view.update(cx, |view, cx| view.send_lines(at, joins, cx));
            })
        };
        let action = |part, label, variant, off, press, cx: &App| {
            button(
                slot.key(part),
                label,
                variant,
                ButtonSize::Sm,
                None,
                off,
                Some(press),
                cx,
            )
        };
        let view = cx.weak_entity();
        let quote: Press = Rc::new(move |_, cx| {
            let _ = view.update(cx, |view, cx| view.quote_lines(at, cx));
        });
        let variant = if joins {
            ButtonVariant::Outline
        } else {
            ButtonVariant::Primary
        };
        let label = copy.t(self.quote_copy().add);
        let quote = action("quote", label, variant, off, quote, cx);
        let primary = ButtonVariant::Primary;
        let host = if joins {
            let label = copy.t(match (busy, started) {
                (true, _) => "review.publishing",
                (false, true) => "review.queue",
                (false, false) => "review.startReview",
            });
            let main = action("join", label, primary, blocked, send(true), cx);
            Some(if alone {
                let open = Open::Lines(slot.key("menu").to_string());
                let content = (self.open.as_ref() == Some(&open) && !blocked).then(|| {
                    let publish = send(false);
                    let tone = Some(menu::Tone::Normal);
                    let label = copy.t("review.publish");
                    let row = menu::row("lines-publish", "", label, Vec::new(), tone, cx)
                        .on_click(move |_, window, cx| publish(window, cx));
                    menu::surface(cx).child(row).into_any_element()
                });
                let label = self.words("review.hostActions", &[], copy);
                self.split_button(main, slot.key("more"), label, open, blocked, content, cx)
            } else {
                main.into_any_element()
            })
        } else {
            alone.then(|| {
                let label = copy.t("review.publish");
                let publish = action("publish", label, primary, blocked, send(false), cx);
                publish.into_any_element()
            })
        };
        let cancel = self.cancel_button(&slot, copy, cx);
        let range = review_range(&selection.comment);
        Some(
            div()
                .w_full()
                .p(px(12.0))
                .border(hairline())
                .border_color(if writes.focused(&slot) {
                    p.alias_border_l4
                } else {
                    p.alias_border_l3
                })
                .rounded(px(radius::LG))
                .bg(p.alias_bg_layer_2)
                .text_size(px(13.0))
                .line_height(px(20.0))
                .child(
                    div()
                        .mb(px(12.0))
                        .text_color(p.alias_label_secondary)
                        .child(copy.t_with("review.range", &[("range", &range)])),
                )
                .children(
                    writes
                        .field(&slot)
                        .map(|field| field.draw_bare(slot.key("field"), 88.0, busy, cx)),
                )
                .children(self.refusal(&slot, cx).map(|refusal| refusal.mt(px(8.0))))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .items_center()
                        .gap(px(8.0))
                        .mt(px(10.0))
                        .pt(px(10.0))
                        .border_t(hairline())
                        .border_color(p.alias_border_l2)
                        .child(cancel)
                        .child(div().flex_1())
                        .child(quote)
                        .children(host),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::model;
    use super::super::tests::{shown, with_threads};
    use super::super::writes::Rights;
    use super::*;
    use dsh_experimental_client_ui_forge::units::u044::types::{ForgeDiffHunk, ForgePendingReview};
    use gpui::{TestAppContext, size};
    use serde_json::json;

    const R: DiffSide = DiffSide::R;

    fn rights(pending: bool, can_review: bool) -> Rights {
        Rights {
            head: "a".into(),
            pending: pending.then(|| ForgePendingReview {
                id: "review".into(),
                comments: 1,
            }),
            can_review,
            events: Vec::new(),
        }
    }

    fn range(view: &ChangesView) -> Option<String> {
        let chosen = view.lines.chosen.as_ref()?;
        Some(review_range(&chosen.comment))
    }

    #[gpui::test]
    fn lines_are_chosen_within_one_hunk(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        view.update_in(cx, |view, _, _| {
            let mut file = model::tests::file();
            file.hunks.push(ForgeDiffHunk {
                old_start: 40,
                old_lines: 1,
                new_start: 41,
                new_lines: 1,
                lines: vec![" end".into()],
            });
            assert!(!view.choose_lines(&file, R, 1, false), "not a change");
            assert!(view.choose_lines(&file, R, 5, false));
            assert!(view.choose_lines(&file, R, 3, true), "upwards");
            assert_eq!(range(view), Some("R3–5".into()));
            assert!(!view.choose_lines(&file, R, 41, true), "another hunk");
            assert_eq!(range(view), Some("R3–5".into()));
            // The other side begins anew.
            assert!(view.choose_lines(&file, DiffSide::L, 4, true));
            assert_eq!(range(view), Some("L4".into()));
            assert!(view.lines.marked(&file.path, DiffSide::L, 4));
            assert!(!view.lines.marked(&file.path, R, 4));
        });
    }

    /// A press and its release come before the next drawing, and so does a
    /// short selection of text.
    #[gpui::test]
    fn quick_presses_choose_lines(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        cx.simulate_resize(size(px(900.0), px(700.0)));
        cx.run_until_parked();
        let quick = |cx: &mut gpui::VisualTestContext, from, to| {
            cx.update(|window, cx| {
                let down = MouseDownEvent {
                    position: from,
                    click_count: 1,
                    ..Default::default()
                };
                window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
                let drag = MouseMoveEvent {
                    position: to,
                    pressed_button: Some(MouseButton::Left),
                    ..Default::default()
                };
                window.dispatch_event(gpui::PlatformInput::MouseMove(drag), cx);
                let up = gpui::MouseUpEvent {
                    position: to,
                    click_count: 1,
                    ..Default::default()
                };
                window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
            });
            cx.run_until_parked();
        };
        let first = cx.debug_bounds("number-R4").unwrap().center();
        let last = cx.debug_bounds("number-R5").unwrap().center();
        quick(cx, first, first);
        view.update(cx, |view, _| {
            assert_eq!(range(view), Some("R4".into()));
            assert!(!view.lines.dragging(), "released");
        });
        quick(cx, first, last);
        view.update(cx, |view, _| {
            assert_eq!(range(view), Some("R4–5".into()));
        });
        let text = gpui::point(px(60.0), px(0.0));
        quick(cx, first + text, last + text + text);
        view.update(cx, |view, _| {
            assert!(!view.selection.is_empty());
            assert!(view.lines.as_text);
            assert_eq!(range(view), Some("R4–5".into()));
        });
    }

    /// Each form keeps its lines, and the same lines open only one.
    #[gpui::test]
    fn forms_open_once_and_keep_their_text(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        let file = model::tests::file();
        for line in [4, 5, 4] {
            view.update_in(cx, |view, window, cx| {
                assert!(view.choose_lines(&file, R, line, false));
                view.comment_on_lines(window, cx);
            });
            cx.run_until_parked();
        }
        view.update_in(cx, |view, _, _| {
            assert_eq!(view.lines.forms_of(&file.path), [(0, R, 4), (1, R, 5)]);
            assert_eq!(range(view), None);
        });
        cx.simulate_input("why");
        view.update_in(cx, |view, window, cx| {
            view.threads.allow(rights(false, true));
            view.threads.writes.hold();
            let (slot, selection) = view.written_comment(0, cx).unwrap();
            assert_eq!(selection.comment.body, "why");
            view.send_lines(0, true, cx);
            assert!(view.threads.writes.busy(&slot));
            view.settle_form(&slot, Some("no".into()), cx);
            assert_eq!(view.threads.writes.text(&slot, cx), "why");
            // The first form closes, and the second keeps its place.
            view.settle_form(&slot, None, cx);
            assert_eq!(view.lines.forms_of(&file.path), [(0, R, 5)]);
            let second = slot_of(&view.lines.forms[0].comment);
            view.close_form(&second, window, cx);
            assert!(view.lines.forms.is_empty());
        });
    }

    /// A comment alone is refused while an earlier one may have arrived.
    #[gpui::test]
    fn an_unknown_outcome_blocks_a_comment(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        let unknown = json!({ "ok": false, "code": "unknown", "message": "" });
        let unknown = serde_json::from_value(unknown).unwrap();
        let file = model::tests::file();
        view.update_in(cx, |view, window, cx| {
            view.choose_lines(&file, R, 4, false);
            view.comment_on_lines(window, cx);
            view.send_lines(0, false, cx);
            assert!(view.review_blocked());
            let slot = slot_of(&view.lines.forms[0].comment);
            assert!(view.threads.writes.busy(&slot));
            let copy = forge_copy(cx);
            assert!(view.review_notice(copy, cx).is_empty(), "not answered yet");
            let from = Some((slot.clone(), view.lines.forms[0].clone()));
            view.review_published(Ok(unknown), from, cx);
            assert_eq!(view.review_notice(copy, cx).len(), 1);
            view.send_lines(0, false, cx);
            assert!(!view.threads.writes.busy(&slot), "refused at once");
            assert_eq!(view.lines.forms.len(), 1);
        });
    }

    #[gpui::test]
    fn the_forms_and_marks_draw(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        let file = model::tests::file();
        for width in [360.0, 1400.0] {
            cx.simulate_resize(size(px(width), px(900.0)));
            for split in [false, true] {
                for (pending, can_review) in [(false, true), (true, true), (false, false)] {
                    view.update_in(cx, |view, window, cx| {
                        with_threads(view);
                        view.split = split;
                        view.redraw(cx);
                        view.threads.allow(rights(pending, can_review));
                        for line in [4, 6] {
                            view.choose_lines(&file, R, line, false);
                            view.comment_on_lines(window, cx);
                        }
                        view.choose_lines(&file, R, 3, false);
                        assert!(view.lines_form(0, forge_copy(cx), cx).is_some());
                    });
                    cx.run_until_parked();
                }
            }
        }
    }

    fn forge_copy(cx: &App) -> ForgeCopy {
        crate::app::forge_panel::copy(cx)
    }
}
