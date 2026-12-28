//! Comments that were added to the chat or published alone, kept at the lines
//! they were written on.
//!
//! Port of ReviewThread.tsx and of OrphanReviews in ChangesTab.tsx. The browser
//! drafts of older versions are not ported: nothing writes them.

use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::atoms::{
    ButtonSize, ButtonVariant, TagTone, button, tag,
};
use dsh_experimental_client_ui_forge::units::u044::types::{DiffSide, ForgeDiffFile};
use dsh_experimental_client_ui_forge::units::u048a::review::{ReviewSelection, review_range};
use dsh_experimental_client_ui_forge::units::u048a::review_place::{ReviewPlacement, place_review};
use dsh_experimental_client_ui_forge::units::u048a::review_queue::{ReviewRecord, same_source};
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};

use super::toolbar::{Open, glyph_button};
use super::{ChangesEvent, ChangesView, Quote};
use crate::app::forge_panel::{self, ForgeCopy};
use crate::app::menu;
use crate::app::toast::Undo;

/// About how tall a card is, before it was laid out.
pub(super) const HEIGHT: f32 = 110.0;

/// A record and where it stands now.
pub(super) struct Placed {
    /// Its place among all records.
    record: usize,
    /// The line it follows, or `None` when its file has no changes.
    line: Option<u32>,
    outdated: bool,
}

#[derive(Default)]
pub(super) struct Records {
    /// The records laid out among the files.
    placed: Vec<Placed>,
    /// Why the last action on a record failed.
    error: Option<(usize, SharedString)>,
}

type Press = Rc<dyn Fn(&mut Window, &mut App)>;

impl ChangesView {
    fn records(&self) -> &[ReviewRecord] {
        &self.submission.queue.snapshot().records
    }

    /// The records of the changes that show, by their places among all.
    fn own_records(&self) -> Vec<(usize, &ReviewSelection)> {
        let Some(source) = self.review_source() else {
            return Vec::new();
        };
        let records = self.records().iter().map(ReviewRecord::selection);
        records
            .enumerate()
            .filter(|(_, selection)| same_source(&selection.source, &source))
            .collect()
    }

    /// Begin to lay the files out: every record finds its place again.
    pub(super) fn forget_places(&mut self) {
        self.records.placed.clear();
    }

    /// Place the records of a file, in the order of the lines they follow.
    /// Gives each card's number with its side and line.
    pub(super) fn place_records(&mut self, file: &ForgeDiffFile) -> Vec<(usize, DiffSide, u32)> {
        let context = self.contexts.get(&file.path);
        let text = context.and_then(|context| context.lines());
        let mut found: Vec<_> = self
            .own_records()
            .into_iter()
            .filter(|(_, selection)| selection.comment.path == file.path)
            .map(|(record, selection)| {
                let place = place_review(&selection.comment, file, text);
                let comment = &selection.comment;
                (place, comment.end_line, comment.side, record)
            })
            .collect();
        found.sort_by_key(|(place, written, ..)| (place.line, *written));
        let placed = &mut self.records.placed;
        let place = |(place, _, side, record): (ReviewPlacement, u32, DiffSide, usize)| {
            placed.push(Placed {
                record,
                line: Some(place.line),
                outdated: place.outdated,
            });
            (placed.len() - 1, side, place.line)
        };
        found.into_iter().map(place).collect()
    }

    /// The records whose files the changes do not have, by file.
    pub(super) fn place_orphans(&mut self) -> Vec<(String, Vec<usize>)> {
        let Some(data) = &self.data else {
            return Vec::new();
        };
        let held = |path: &str| data.files.iter().any(|file| file.path == path);
        let absent: Vec<_> = self
            .own_records()
            .into_iter()
            .filter(|(_, selection)| !held(&selection.comment.path))
            .map(|(record, selection)| (record, selection.comment.path.clone()))
            .collect();
        let mut files: Vec<(String, Vec<usize>)> = Vec::new();
        for (record, path) in absent {
            self.records.placed.push(Placed {
                record,
                line: None,
                outdated: true,
            });
            let card = self.records.placed.len() - 1;
            match files.iter_mut().find(|(of, _)| *of == path) {
                Some((_, cards)) => cards.push(card),
                None => files.push((path, vec![card])),
            }
        }
        files
    }

    /// Keep a comment the chat took at its lines.
    pub(super) fn record_quote(&mut self, selection: ReviewSelection, cx: &mut Context<Self>) {
        if !self.submission.queue.record_agent(selection) {
            self.notice("review.saveFailed", &[], false, cx);
        }
    }

    /// The chat took the quote of a record again, or could not.
    pub(super) fn record_quoted(&mut self, record: usize, taken: bool, cx: &mut Context<Self>) {
        let failed = forge_panel::copy(cx).t(self.quote_copy().failed);
        self.records.error = (!taken).then_some((record, failed));
        cx.notify();
    }

    /// Lay the files out again with the records as they are now.
    pub(super) fn records_changed(&mut self, cx: &mut Context<Self>) {
        self.records.error = None;
        self.selection.clear();
        self.arrange();
        cx.notify();
    }

    fn remove_record(&mut self, index: usize, cx: &mut Context<Self>) {
        self.close_menu(cx);
        let copy = forge_panel::copy(cx);
        let Some(record) = self.submission.queue.remove_record(index) else {
            self.records.error = Some((index, copy.t("review.saveFailed")));
            cx.notify();
            return;
        };
        self.records_changed(cx);
        let view = cx.weak_entity();
        let undo = Undo::new(move |_, cx| {
            let record = record.clone();
            let _ = view.update(cx, |view, cx| view.restore_record(index, record, cx));
        });
        let text = copy.t("review.recordRemoved");
        cx.emit(ChangesEvent::Removed { text, undo });
    }

    fn restore_record(&mut self, index: usize, record: ReviewRecord, cx: &mut Context<Self>) {
        if self.submission.queue.restore_record(index, record) {
            self.records_changed(cx);
        } else {
            self.notice("toast.undoFailed", &[], false, cx);
        }
    }

    // ---- drawing ----

    /// A file that the changes do not have, with the comments left on it.
    pub(super) fn orphan(&self, at: usize, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let Some((path, cards)) = self.orphans.get(at) else {
            return div().into_any_element();
        };
        let cards: Vec<_> = cards
            .iter()
            .map(|card| self.record_card(*card, copy, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .w_full()
            .px(px(10.0))
            .py(px(12.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(path.clone()),
            )
            .children(
                cards
                    .into_iter()
                    .map(|card| div().w_full().max_w(px(super::threads::WIDEST)).child(card)),
            )
            .into_any_element()
    }

    pub(super) fn record_card(
        &self,
        card: usize,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(placed) = self.records.placed.get(card) else {
            return div().into_any_element();
        };
        let Some(record) = self.records().get(placed.record) else {
            return div().into_any_element();
        };
        let p = cx.theme().palette;
        let index = placed.record;
        let selection = record.selection();
        let comment = &selection.comment;
        // Lines that read as written are named by their numbers now.
        let range = match placed.line.filter(|_| !placed.outdated) {
            Some(end) => {
                let mut moved = comment.clone();
                moved.start_line = end.saturating_sub(comment.end_line - comment.start_line);
                moved.end_line = end;
                review_range(&moved)
            }
            None => review_range(comment),
        };
        let status = match record {
            ReviewRecord::Agent { .. } => copy.t(self.quote_copy().added),
            ReviewRecord::Published { .. } => self.words("review.published", &[], copy),
        };
        let action = |part: &str, label, press: Press, cx: &App| {
            let id = SharedString::from(format!("changes-record-{index}-{part}"));
            let (variant, size) = (ButtonVariant::Ghost, ButtonSize::Sm);
            button(id, label, variant, size, None, false, Some(press), cx)
        };
        let (view, lines) = (cx.weak_entity(), Box::new(selection.clone()));
        let quote: Press = Rc::new(move |_, cx| {
            let quote = Quote::Lines {
                lines: lines.clone(),
                record: Some(index),
            };
            let _ = view.update(cx, |_, cx| cx.emit(ChangesEvent::Quote(quote)));
        });
        let quote = action("quote", copy.t(self.quote_copy().add), quote, cx);
        let page = match record {
            ReviewRecord::Published { url, .. } => {
                let url = url.clone();
                let open: Press = Rc::new(move |_, _| crate::platform::open_url(&url));
                let label = self.words("review.recheck", &[], copy);
                Some(action("page", label, open, cx))
            }
            ReviewRecord::Agent { .. } => None,
        };
        let error = self.records.error.as_ref();
        let error = error.filter(|(of, _)| *of == index);
        div()
            .w_full()
            .px(px(12.0))
            .py(px(10.0))
            .border(hairline())
            .border_color(p.alias_border_l3)
            .rounded(px(radius::MD))
            .bg(p.alias_bg_layer_1)
            .font_family(cx.theme().typography.text_family.clone())
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(6.0))
                    .w_full()
                    .mb(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .min_h(px(20.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(p.alias_label_secondary)
                                    .child(range.clone()),
                            )
                            .child(tag(TagTone::Neutral, status, cx))
                            .when(placed.outdated, |info| {
                                let updated = copy.t("review.outdated");
                                info.child(tag(TagTone::Neutral, updated, cx))
                            }),
                    )
                    .child(self.record_menu(index, &range, copy, cx)),
            )
            .child(div().w_full().child(comment.body.clone()))
            .children(error.map(|(_, error)| {
                div()
                    .mt(px(8.0))
                    .text_color(p.alias_state_error_primary)
                    .child(error.clone())
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.0))
                    .mt(px(10.0))
                    .mx(px(-8.0))
                    .mb(px(-4.0))
                    .child(quote)
                    .children(page),
            )
            .into_any_element()
    }

    fn record_menu(
        &self,
        index: usize,
        range: &str,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = Open::Record(index);
        let content = (self.open.as_ref() == Some(&open)).then(|| {
            let tone = Some(menu::Tone::Normal);
            let label = copy.t("review.removeRecord");
            let row = menu::row("changes-record-remove", "", label, Vec::new(), tone, cx)
                .on_click(cx.listener(move |view, _, _, cx| view.remove_record(index, cx)));
            menu::surface(cx).child(row).into_any_element()
        });
        let shown = content.is_some();
        let content = content.map(|content| self.dropdown(&open, true, content, cx));
        let label = copy.t_with("review.recordActions", &[("range", range)]);
        let id = format!("changes-record-{index}-menu");
        let tip = format!("{id}-tip");
        glyph_button(id.into(), "ellipsis-outline", shown, cx)
            .size(px(20.0))
            .rounded(px(radius::XS))
            .on_click(cx.listener(move |view, event, _, cx| {
                view.toggle_menu(open.clone(), event, cx);
            }))
            .when(!shown, |tool| {
                tool.child(hint(tip, label, Side::Bottom).delay(500).align_end())
            })
            .children(content)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::super::model::{self, Between, Card, Item};
    use super::super::tests::shown;
    use super::*;
    use dsh_experimental_client_ui_forge::units::u048a::review::select_review_lines;
    use gpui::{TestAppContext, size};

    const R: DiffSide = DiffSide::R;

    /// A comment on one line of the file, as it was when it was written.
    fn written(view: &ChangesView, line: u32, body: &str) -> ReviewSelection {
        let file = model::tests::file();
        let mut comment = select_review_lines(&file, R, line, line).unwrap();
        comment.body = body.into();
        let source = view.review_source().unwrap();
        ReviewSelection { source, comment }
    }

    fn bodies(view: &ChangesView) -> Vec<&str> {
        let records = view.records().iter();
        records
            .map(|record| record.selection().comment.body.as_str())
            .collect()
    }

    /// The cards among the lines, from the top.
    fn cards(view: &ChangesView) -> Vec<Card> {
        let notes = view.items.iter().filter_map(|item| match item {
            Item::Note(_, note) => Some(&*view.notes[*note]),
            _ => None,
        });
        notes
            .flat_map(|note| match note {
                Between::Card(card) => vec![*card],
                Between::Sides { left, right, .. } => [&left[..], &right[..]].concat(),
                Between::Outdated(_) => Vec::new(),
            })
            .collect()
    }

    #[gpui::test]
    fn a_quoted_comment_stays_at_its_lines(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        view.update(cx, |view, cx| {
            for (line, body) in [(5, "second"), (4, "first")] {
                let lines = written(view, line, body);
                view.lines_quoted(&lines, None, false, cx);
                view.lines_quoted(&lines, None, true, cx);
            }
            assert_eq!(bodies(view), ["second", "first"], "only those taken");
            assert_eq!(cards(view), [Card::Record(0), Card::Record(1)]);
            let placed = view.records.placed.iter();
            let placed: Vec<_> = placed.map(|at| (at.record, at.line, at.outdated)).collect();
            assert_eq!(placed, [(1, Some(4), false), (0, Some(5), false)]);
            // A record that is quoted again makes no other.
            let lines = written(view, 4, "first");
            view.lines_quoted(&lines, Some(1), false, cx);
            assert_eq!(view.records.error.as_ref().unwrap().0, 1);
            view.lines_quoted(&lines, Some(1), true, cx);
            assert!(view.records.error.is_none());
            assert_eq!(view.records().len(), 2);
        });
    }

    #[gpui::test]
    fn a_removed_comment_can_come_back(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        let undo = Rc::new(RefCell::new(None));
        let kept = undo.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event, _| {
                if let ChangesEvent::Removed { undo, .. } = event {
                    kept.replace(Some(undo.clone()));
                }
            })
            .detach();
        });
        view.update(cx, |view, cx| {
            for body in ["one", "two", "three"] {
                view.record_quote(written(view, 4, body), cx);
            }
            view.records_changed(cx);
            view.remove_record(1, cx);
            assert_eq!(bodies(view), ["one", "three"]);
            assert_eq!(cards(view).len(), 2);
        });
        let undo = undo.take().unwrap();
        cx.update(|window, cx| undo.run(window, cx));
        view.update(cx, |view, _| {
            assert_eq!(bodies(view), ["one", "two", "three"]);
            assert_eq!(cards(view).len(), 3);
        });
    }

    /// Comments on files that the changes lost stand above the others.
    #[gpui::test]
    fn comments_outlive_their_files(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        for width in [360.0, 1400.0] {
            cx.simulate_resize(size(px(width), px(900.0)));
            view.update(cx, |view, cx| {
                let mut gone = written(view, 4, "gone");
                gone.comment.path = "src/gone.ts".into();
                view.record_quote(gone, cx);
                view.record_quote(written(view, 4, "here"), cx);
                let url = "https://code.example.com/1".to_owned();
                let published = written(view, 5, "published");
                assert!(view.submission.queue.published(published, url));
                view.records_changed(cx);
                assert_eq!(view.items[0], Item::Orphan(0));
                assert_eq!(view.orphans.len(), 1);
                assert_eq!(view.at_top(), None);
            });
            cx.run_until_parked();
        }
        view.update(cx, |view, cx| {
            view.data.as_mut().unwrap().files.clear();
            view.records_changed(cx);
            assert_eq!(view.orphans.len(), 2);
        });
        cx.run_until_parked();
    }
}
