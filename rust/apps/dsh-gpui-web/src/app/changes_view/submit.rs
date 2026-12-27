//! The form that submits a review of the change request, and the discarding of
//! one that was not submitted.
//!
//! Port of SubmitReview.tsx and of the submitting parts of ChangesTab.tsx.

#[cfg(test)]
use dsh_experimental_client_ui_forge::units::u048a::review_queue::MemoryStore as Saved;
use std::rc::Rc;

use dsh_client_ui_primitives::units::u131a::render::{ModalProps, modal};
use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_experimental_client_ui_forge::units::u044::types::{
    ForgeLineComment, ForgePendingReview, ForgeReviewEvent, ForgeReviewRequest,
    ForgeReviewRequestKind, ForgeReviewResult, ForgeReviewWrite, ForgeReviewWriteKind,
    ReviewWriteFailureCode,
};
use dsh_experimental_client_ui_forge::units::u048a::review::ReviewSelection;
#[cfg(not(test))]
use dsh_experimental_client_ui_forge::units::u048a::review_queue::KeyValueStore;
use dsh_experimental_client_ui_forge::units::u048a::review_queue::{
    ReviewQueue, ReviewQueueErrorSerde,
};
use dsh_experimental_client_ui_forge::units::u054c::model::WriteRefusal;
use dsh_experimental_client_ui_forge::units::u067b::submit_review::{
    allowed_event, submit_review_decision,
};
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::metrics::radius;
use gpui::{
    AnyElement, App, Context, SharedString, Window, anchored, deferred, div, point, prelude::*, px,
};
use serde_json::json;

use super::host::Call;
use super::text_field::TextField;
use super::toolbar::strip;
use super::writes::Slot;
use super::{ChangesEvent, ChangesView, ShownCommits};
use crate::app::forge_panel::{self, ForgeCopy, ReadFailure, Source, unary};

/// The app's storage of small values.
#[cfg(not(test))]
pub(super) struct Saved;

#[cfg(not(test))]
impl KeyValueStore for Saved {
    fn get(&self, key: &str) -> Option<String> {
        crate::platform::local_storage()?
            .get_item(key)
            .ok()
            .flatten()
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let storage = crate::platform::local_storage().ok_or("no storage")?;
        storage
            .set_item(key, value)
            .map_err(|error| format!("{error:?}"))
    }

    fn remove(&mut self, key: &str) -> Result<(), String> {
        let storage = crate::platform::local_storage().ok_or("no storage")?;
        storage
            .remove_item(key)
            .map_err(|error| format!("{error:?}"))
    }
}

/// What the form is waiting for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    /// A review without one on the code host.
    Publish,
    /// The review the code host keeps.
    Submit,
    Discard,
}

pub(super) struct Submission {
    /// The summary and decision, and the submission whose outcome is not known.
    pub(super) queue: ReviewQueue<Saved>,
    /// Name the queue is stored under.
    key: String,
    open: bool,
    /// The reader is asked whether to discard the review.
    confirming: bool,
    sent: Option<Sent>,
    error: Option<SharedString>,
    summary: Option<TextField>,
}

impl Submission {
    /// The review the reader writes on the review page.
    pub(super) fn of_page(url: &str) -> Self {
        Self::new(format!("dsh.forge-review.page.v1.{}", json!(url)))
    }

    /// The comments the reader keeps in one tab of a Session.
    pub(super) fn of_tab(session: &str, tab: &str) -> Self {
        Self::new(format!("dsh.forge-review.tab.v1.{}", json!([session, tab])))
    }

    fn new(key: String) -> Self {
        #[cfg(not(test))]
        let store = Saved;
        #[cfg(test)]
        let store = Saved(Default::default());
        Self {
            queue: ReviewQueue::new(key.clone(), store),
            key,
            open: false,
            confirming: false,
            sent: None,
            error: None,
            summary: None,
        }
    }
}

const DECISIONS: [(ForgeReviewEvent, &str); 3] = [
    (ForgeReviewEvent::Comment, "review.commentOnly"),
    (ForgeReviewEvent::Approve, "review.approve"),
    (ForgeReviewEvent::RequestChanges, "review.requestChanges"),
];

impl ChangesView {
    /// Drop the comments the closing tab kept.
    pub(in crate::app) fn forget(&mut self) {
        if !self.submission.queue.close() {
            log::warn!("forge comments of a closed tab stay stored");
        }
    }

    #[cfg(test)]
    pub(in crate::app) fn comments_for_test(&self) -> usize {
        self.submission.queue.snapshot().comments.len()
    }

    #[cfg(test)]
    pub(in crate::app) fn add_comment_for_test(&mut self, selection: ReviewSelection) {
        self.submission.queue.add(selection);
    }

    /// The head commit a review addresses, whatever commits show.
    fn review_head(&self) -> Option<String> {
        let data = self.data.as_ref()?;
        let head = match data.commits {
            ShownCommits::All => data.head_sha.clone(),
            _ => self.head(),
        };
        head.filter(|head| !head.is_empty())
    }

    fn pending_review(&self) -> Option<&ForgePendingReview> {
        self.threads.rights()?.pending.as_ref()
    }

    /// The button that opens the form, with the number of comments that wait.
    pub(super) fn review_button(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let kept = self.submission.queue.snapshot().comments.len() as u64;
        let count = self.pending_review().map_or(0, |review| review.comments) + kept;
        let mut label = copy.t("review.submit").to_string();
        if count > 0 {
            label.push_str(&format!(" ({count})"));
        }
        let off = self.review_head().is_none();
        button(
            "changes-submit-review",
            label,
            ButtonVariant::Outline,
            ButtonSize::Sm,
            None,
            off,
            None,
            cx,
        )
        .when(!off, |button| {
            button.on_click(cx.listener(|view, _, window, cx| view.open_review(window, cx)))
        })
        .into_any_element()
    }

    fn open_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        let placeholder = forge_panel::copy(cx).t("review.summary");
        let text = self.submission.queue.snapshot().body.clone();
        let changed = |view: &mut Self, cx: &mut Context<Self>| {
            let submission = &mut view.submission;
            if let Some(summary) = &submission.summary {
                let event = submission.queue.snapshot().event;
                submission.queue.summarize(summary.text(cx), event);
            }
        };
        let summary = TextField::open(&text, placeholder, changed, window, cx);
        self.submission.summary = Some(summary);
        self.submission.open = true;
        self.submission.confirming = false;
        cx.notify();
    }

    fn close_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hide_review(cx);
        window.focus(&self.focus);
    }

    fn hide_review(&mut self, cx: &mut Context<Self>) {
        self.submission.open = false;
        self.submission.summary = None;
        cx.notify();
    }

    fn fail_review(&mut self, message: SharedString, cx: &mut Context<Self>) {
        self.submission.error = Some(message);
        cx.notify();
    }

    /// Submit the review the code host keeps, or publish the summary as one.
    /// The submission is kept until the code host answered, so that one with an
    /// unknown outcome blocks another.
    fn submit_review(&mut self, cx: &mut Context<Self>) {
        let (Source::Change(url), Some(head_sha)) = (&self.source, self.review_head()) else {
            return;
        };
        if self.submission.sent.is_some() {
            return;
        }
        let url = url.clone();
        let pending = self.pending_review().map(|review| review.id.clone());
        let state = self.submission.queue.snapshot();
        let (event, body) = (state.event, state.body.clone());
        let comments = match pending {
            Some(_) => Vec::new(),
            None => state
                .comments
                .iter()
                .map(|item| ForgeLineComment {
                    path: item.comment.path.clone(),
                    side: item.comment.side,
                    start_line: item.comment.start_line,
                    end_line: item.comment.end_line,
                    body: item.comment.body.clone(),
                })
                .collect(),
        };
        let request = ForgeReviewRequest {
            head_sha: head_sha.clone(),
            kind: ForgeReviewRequestKind::Review {
                event,
                body: body.clone(),
                comments,
            },
        };
        self.submission.error = None;
        if !self.submission.queue.begin(request.clone()) {
            let message = forge_panel::copy(cx).t("review.saveFailed");
            self.fail_review(message, cx);
            return;
        }
        if let Some(review) = pending {
            self.submission.sent = Some(Sent::Submit);
            let kind = ForgeReviewWriteKind::SubmitPending {
                review,
                event,
                body,
            };
            self.queue_write(Slot::Review, ForgeReviewWrite { head_sha, kind }, cx);
            cx.notify();
            return;
        }
        self.send_review(url, request, None, cx);
    }

    /// Whether the outcome of an earlier submission is not known.
    pub(super) fn review_blocked(&self) -> bool {
        self.submission.queue.snapshot().uncertain.is_some()
    }

    /// Publish the comment of a form without a review.
    pub(super) fn publish(
        &mut self,
        request: ForgeReviewRequest,
        from: (Slot, ReviewSelection),
        cx: &mut Context<Self>,
    ) {
        let Source::Change(url) = &self.source else {
            return;
        };
        let url = url.clone();
        let free = self.submission.sent.is_none();
        if free && self.submission.queue.begin(request.clone()) {
            self.submission.error = None;
            self.send_review(url, request, Some(from), cx);
        } else {
            let message = forge_panel::copy(cx).t("review.saveFailed");
            self.settle_form(&from.0, Some(message), cx);
        }
    }

    fn send_review(
        &mut self,
        url: String,
        request: ForgeReviewRequest,
        from: Option<(Slot, ReviewSelection)>,
        cx: &mut Context<Self>,
    ) {
        self.submission.sent = Some(Sent::Publish);
        let args = json!({ "url": url, "request": request });
        let (method, args) = self.remote(Call::Submit, args);
        cx.spawn(async move |this, cx| {
            let result = unary::<ForgeReviewResult>(method, args).await;
            let _ = this.update(cx, |view, cx| view.review_published(result, from, cx));
        })
        .detach();
        cx.notify();
    }

    pub(super) fn review_published(
        &mut self,
        result: Result<ForgeReviewResult, ReadFailure>,
        from: Option<(Slot, ReviewSelection)>,
        cx: &mut Context<Self>,
    ) {
        self.submission.sent = None;
        let copy = forge_panel::copy(cx);
        let refusal = match result {
            // A comment alone leaves the summary of the review as it is.
            Ok(ForgeReviewResult::Ok { url }) if let Some((slot, lines)) = &from => {
                if self.submission.queue.published(lines.clone(), url) {
                    self.settle_form(slot, None, cx);
                    self.records_changed(cx);
                    let published = self.words("review.published", &[], copy);
                    cx.emit(ChangesEvent::Notice {
                        text: published,
                        success: true,
                    });
                    self.threads.writes.revision += 1;
                    self.read_threads(cx);
                    return;
                }
                self.words("review.unknown", &[], copy)
            }
            Ok(ForgeReviewResult::Ok { url }) => {
                if self.submission.queue.finish(true, Some(&url)) {
                    self.review_done("review.submitted", cx);
                    return;
                }
                self.words("review.unknown", &[], copy)
            }
            Ok(ForgeReviewResult::Failure { code, message })
                if code != ReviewWriteFailureCode::Unknown =>
            {
                self.submission.queue.finish(false, None);
                match code {
                    ReviewWriteFailureCode::Stale => self.words("review.stale", &[], copy),
                    ReviewWriteFailureCode::Unsupported => {
                        self.words("review.unsupported", &[], copy)
                    }
                    _ => self.words("review.failed", &[("message", &message)], copy),
                }
            }
            _ => self.words("review.unknown", &[], copy),
        };
        log::warn!("forge review refused: {refusal}");
        if let Some((slot, _)) = &from {
            self.settle_form(slot, Some(refusal.clone()), cx);
        }
        self.fail_review(refusal, cx);
    }

    fn discard_review(&mut self, cx: &mut Context<Self>) {
        let review = self.pending_review().map(|review| review.id.clone());
        let (Some(review), Some(head_sha)) = (review, self.review_head()) else {
            return;
        };
        if self.submission.sent.is_some() {
            return;
        }
        self.submission.sent = Some(Sent::Discard);
        self.submission.error = None;
        let kind = ForgeReviewWriteKind::DiscardPending { review };
        self.queue_write(Slot::Review, ForgeReviewWrite { head_sha, kind }, cx);
        cx.notify();
    }

    /// The code host answered the submission or discarding of its review.
    pub(super) fn review_written(&mut self, refusal: Option<WriteRefusal>, cx: &mut Context<Self>) {
        let Some(sent) = self.submission.sent.take() else {
            return;
        };
        let queue = &mut self.submission.queue;
        match refusal {
            None if sent == Sent::Discard => self.review_done("review.discarded", cx),
            None => {
                let saved = queue.finish(true, None);
                self.review_done("review.submitted", cx);
                if !saved {
                    self.notice("review.saveFailed", &[], false, cx);
                }
            }
            Some(refusal) => {
                if sent == Sent::Submit && !refusal.unknown {
                    queue.finish(false, None);
                }
                self.fail_review(refusal.message.into(), cx);
            }
        }
    }

    fn review_done(&mut self, notice: &str, cx: &mut Context<Self>) {
        self.hide_review(cx);
        self.notice(notice, &[], true, cx);
    }

    // ---- drawing ----

    /// The ways on from a submission whose outcome is not known: look at the
    /// code host, and then allow another.
    fn reconcile(
        &self,
        id: &'static str,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<[AnyElement; 2]> {
        let Source::Change(url) = &self.source else {
            return None;
        };
        let url = url.clone();
        let view = cx.weak_entity();
        let choice = |key: &str, label, run: Rc<dyn Fn(&mut Window, &mut App)>| {
            let id = SharedString::from(format!("{id}-{key}"));
            let (variant, size) = (ButtonVariant::Outline, ButtonSize::Sm);
            button(id, label, variant, size, None, false, Some(run), cx).into_any_element()
        };
        let check = choice(
            "recheck",
            copy.t_with("review.recheck", &[("forge", &self.forge(copy))]),
            Rc::new(move |_, _| crate::platform::open_url(&url)),
        );
        let retry = choice(
            "retry",
            copy.t("review.confirmRetry"),
            Rc::new(move |_, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.submission.queue.finish(false, None);
                    view.submission.error = None;
                    cx.notify();
                });
            }),
        );
        Some([check, retry])
    }

    /// What became of a submission, above the files while the dialog is
    /// closed.
    pub(super) fn review_notice(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.submission.open {
            return Vec::new();
        }
        let p = cx.theme().palette;
        let state = self.submission.queue.snapshot();
        let failed = state.error.as_ref().map(|error| match error {
            ReviewQueueErrorSerde::Load => copy.t("review.loadFailed"),
            _ => copy.t("review.saveFailed"),
        });
        let mut notices = Vec::new();
        if let Some(text) = failed {
            notices.push(strip(text, p).into_any_element());
        }
        match &state.uncertain {
            Some(request) if self.submission.sent.is_none() => {
                let quote = match &request.kind {
                    ForgeReviewRequestKind::Comment { comment } => Some(comment.body.clone()),
                    _ => None,
                };
                let notice = div()
                    .flex()
                    .flex_none()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .w_full()
                    .p(px(10.0))
                    .child(self.words("review.unknown", &[], copy))
                    .children(quote.map(|quote| {
                        div()
                            .min_w_0()
                            .text_color(p.alias_label_secondary)
                            .child(quote)
                    }))
                    .children(
                        self.reconcile("review-notice", copy, cx)
                            .into_iter()
                            .flatten(),
                    );
                notices.push(notice.into_any_element());
            }
            None => notices.extend(
                self.submission
                    .error
                    .clone()
                    .map(|error| strip(error, p).into_any_element()),
            ),
            _ => {}
        }
        notices
    }

    pub(super) fn review_dialog(
        &self,
        copy: ForgeCopy,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let submission = &self.submission;
        let head = self.review_head()?;
        let Source::Change(url) = &self.source else {
            return None;
        };
        let summary = submission.summary.as_ref().filter(|_| submission.open)?;
        let p = cx.theme().palette;
        let state = submission.queue.snapshot();
        let busy = submission.sent.is_some();
        let pending = self.pending_review();
        let events = self.threads.rights().map(|rights| rights.events.as_slice());
        let confirming = submission.confirming && pending.is_some();
        let decision = submit_review_decision(state, url, &head, pending, events, busy, confirming);
        let count = decision.count.to_string();
        let drafts = state.comments.len().to_string();
        let notice = match &state.error {
            Some(ReviewQueueErrorSerde::Load) => Some(copy.t("review.loadFailed")),
            Some(_) => Some(copy.t("review.saveFailed")),
            None if decision.blocked => {
                Some(copy.t_with("review.browserDrafts", &[("count", &drafts)]))
            }
            None if decision.stale => Some(self.words("review.stale", &[], copy)),
            None => submission.error.clone(),
        };
        let quiet = |text: SharedString| div().text_color(p.alias_label_secondary).child(text);

        let decisions = DECISIONS.map(|(event, label)| {
            let off = decision.locked || !allowed_event(events, event);
            self.decision(event, copy.t(label), state.event == event, off, cx)
        });
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .min_w_0()
            .text_size(px(13.0))
            .line_height(px(20.0))
            .child(quiet(copy.t_with("review.drafts", &[("count", &count)])))
            .when(confirming, |body| {
                body.child(self.discard_question(&count, busy, copy, cx))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(summary.draw("review-summary".into(), 112.0, decision.locked, cx))
                    .when(decision.requires_summary, |column| {
                        column.child(quiet(copy.t("review.summaryRequired")))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(20.0))
                    .gap_y(px(8.0))
                    .children(decisions),
            )
            .when(decision.comment_only, |body| {
                body.child(quiet(copy.t("review.decisionsLimited")))
            })
            .children(
                notice.map(|notice| div().text_color(p.alias_state_error_primary).child(notice)),
            )
            .when(decision.show_reconcile, |body| {
                let row = div().flex().flex_wrap().gap(px(8.0));
                body.child(row.children(self.reconcile("review", copy, cx).into_iter().flatten()))
            });

        let view = cx.weak_entity();
        let close: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |window, cx| {
            let _ = view.update(cx, |view, cx| view.close_review(window, cx));
        });
        let footer = div()
            .flex()
            .flex_1()
            .gap(px(8.0))
            .when(pending.is_some(), |footer| {
                let off = decision.locked || confirming;
                let discard = button(
                    "review-discard",
                    copy.t("review.discard"),
                    ButtonVariant::Outline,
                    ButtonSize::Md,
                    None,
                    off,
                    None,
                    cx,
                );
                footer.child(discard.when(!off, |discard| {
                    discard.on_click(cx.listener(|view, _, _, cx| {
                        view.submission.confirming = true;
                        cx.notify();
                    }))
                }))
            })
            .child(div().flex_1())
            .child(button(
                "review-cancel",
                copy.t("review.cancel"),
                ButtonVariant::Outline,
                ButtonSize::Md,
                None,
                false,
                Some(close.clone()),
                cx,
            ))
            .child({
                let off = decision.submit_disabled;
                let label = copy.t(if busy && !confirming {
                    "review.submitting"
                } else {
                    "review.submit"
                });
                button(
                    "review-submit",
                    label,
                    ButtonVariant::Primary,
                    ButtonSize::Md,
                    None,
                    off,
                    None,
                    cx,
                )
                .when(!off, |submit| {
                    submit.on_click(cx.listener(|view, _, _, cx| view.submit_review(cx)))
                })
            });
        let props = ModalProps {
            title: copy.t("review.submit").to_string(),
            close_label: Some(copy.t("review.close").to_string()),
            width: Some(520.0),
            ..ModalProps::default()
        };
        let dialog = modal(
            &props,
            Some(body.into_any_element()),
            Some(footer.into_any_element()),
            close,
            cx,
        );
        let viewport = window.viewport_size();
        let whole = div()
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .child(dialog);
        Some(
            deferred(anchored().position(point(px(0.0), px(0.0))).child(whole))
                .with_priority(3)
                .into_any_element(),
        )
    }

    fn decision(
        &self,
        event: ForgeReviewEvent,
        label: SharedString,
        chosen: bool,
        off: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        div()
            .id(SharedString::from(format!("review-decision-{event:?}")))
            .flex()
            .items_center()
            .gap(px(6.0))
            .min_h(px(28.0))
            .child(
                div()
                    .flex_none()
                    .size(px(16.0))
                    .rounded_full()
                    .border(px(if chosen { 5.0 } else { 1.0 }))
                    .border_color(if chosen {
                        p.alias_brand_primary
                    } else {
                        p.alias_label_tertiary
                    })
                    .bg(p.alias_bg_layer_1),
            )
            .child(label)
            .when(off, |option| option.opacity(0.5))
            .when(!off, |option| {
                option
                    .cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        let body = view.submission.queue.snapshot().body.clone();
                        view.submission.queue.summarize(body, event);
                        cx.notify();
                    }))
            })
            .into_any_element()
    }

    fn discard_question(
        &self,
        count: &str,
        busy: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let question = copy.t_with("review.discardConfirm", &[("count", count)]);
        let answer = |id, label, variant, cx: &App| {
            button(
                id,
                copy.t(label),
                variant,
                ButtonSize::Sm,
                None,
                busy,
                None,
                cx,
            )
        };
        let keep = answer(
            "review-discard-cancel",
            "review.cancel",
            ButtonVariant::Outline,
            cx,
        );
        let label = if busy {
            "review.discarding"
        } else {
            "review.discard"
        };
        let discard = answer("review-discard-confirm", label, ButtonVariant::Primary, cx);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(10.0))
            .border(hairline())
            .border_color(p.alias_border_l3)
            .rounded(px(radius::MD))
            .bg(p.alias_bg_layer_2)
            .child(div().flex_1().min_w(px(160.0)).child(question))
            .child(keep.when(!busy, |keep| {
                keep.on_click(cx.listener(|view, _, _, cx| {
                    view.submission.confirming = false;
                    cx.notify();
                }))
            }))
            .child(discard.when(!busy, |discard| {
                discard.on_click(cx.listener(|view, _, _, cx| view.discard_review(cx)))
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{shown, with_threads};
    use super::super::writes::Rights;
    use super::*;
    use gpui::{TestAppContext, size};

    fn reviewed(view: &mut ChangesView, comments: Option<u64>) {
        with_threads(view);
        view.threads.allow(Rights {
            head: "a".into(),
            pending: comments.map(|comments| ForgePendingReview {
                id: "review".into(),
                comments,
            }),
            can_review: true,
            events: DECISIONS.map(|(event, _)| event).to_vec(),
        });
        // As if an earlier write was on its way, so that nothing is sent.
        view.threads.writes.hold();
    }

    /// A summary and decision stay until the review is submitted, also when
    /// the form closes or the code host refuses it.
    #[gpui::test]
    fn a_refused_review_keeps_its_summary(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        view.update_in(cx, |view, window, cx| {
            reviewed(view, Some(2));
            let queue = &mut view.submission.queue;
            queue.summarize("Looks good".into(), ForgeReviewEvent::Approve);
            view.open_review(window, cx);
            view.submit_review(cx);
            assert_eq!(view.submission.sent, Some(Sent::Submit));
            let refusal = WriteRefusal {
                message: "no".into(),
                unknown: false,
            };
            view.review_written(Some(refusal), cx);
            assert!(view.submission.open);
            assert_eq!(view.submission.error, Some("no".into()));
            view.close_review(window, cx);
            let state = view.submission.queue.snapshot();
            assert_eq!(state.body, "Looks good");
            assert_eq!(state.event, ForgeReviewEvent::Approve);
            assert!(state.uncertain.is_none());
        });
    }

    /// A review that may have been submitted is not sent again before the
    /// reader looked.
    #[gpui::test]
    fn an_unknown_outcome_blocks_another_review(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        view.update_in(cx, |view, window, cx| {
            reviewed(view, Some(1));
            view.open_review(window, cx);
            view.submit_review(cx);
            let refusal = WriteRefusal {
                message: "unknown".into(),
                unknown: true,
            };
            view.review_written(Some(refusal), cx);
            assert!(view.submission.queue.snapshot().uncertain.is_some());
            view.submit_review(cx);
            assert_eq!(view.submission.sent, None);
            view.submission.queue.finish(false, None);
            view.submit_review(cx);
            assert_eq!(view.submission.sent, Some(Sent::Submit));
            view.review_written(None, cx);
            assert!(!view.submission.open);
            assert!(view.submission.queue.snapshot().uncertain.is_none());
        });
    }

    /// The form draws in every state, also in a narrow window.
    #[gpui::test]
    fn the_form_draws(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        for width in [360.0, 1200.0] {
            cx.simulate_resize(size(px(width), px(800.0)));
            for (pending, confirming, sent) in [
                (None, false, None),
                (Some(1), true, None),
                (Some(1), true, Some(Sent::Discard)),
                (Some(1), false, Some(Sent::Submit)),
            ] {
                view.update_in(cx, |view, window, cx| {
                    reviewed(view, pending);
                    view.open_review(window, cx);
                    view.submission.confirming = confirming;
                    view.submission.sent = sent;
                    view.submission.error = Some("no".into());
                    let copy = forge_panel::copy(cx);
                    assert!(view.review_dialog(copy, window, cx).is_some());
                });
                cx.run_until_parked();
            }
        }
    }
}
