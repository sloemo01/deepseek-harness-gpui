//! Replies, edits and decisions the reader sends to review threads.
//!
//! Port of the writing parts of ReviewThreads.tsx and of `sendWrite` in
//! ChangesTab.tsx.

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_experimental_client_ui_forge::units::u044::types::{
    ForgePendingReview, ForgeReviewComment, ForgeReviewEvent, ForgeReviewThread, ForgeReviewWrite,
    ForgeReviewWriteKind, ForgeReviewWriteResult, ReviewWriteFailureCode,
};
use dsh_experimental_client_ui_forge::units::u054c::model::{
    RemoteFailure, RemoteResult, write_refusal_of,
};
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{AnyElement, App, Context, Div, SharedString, Window, div, prelude::*, px};
use serde_json::json;

use super::ChangesView;
use super::host::Call;
use super::text_field::TextField;
use super::toolbar::{Open, glyph_button};
use crate::app::forge_panel::{self, ForgeCopy, Source, unary};
use crate::app::menu;

/// What the signed-in user can do with the threads that show.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Rights {
    /// The head commit the threads were read at.
    pub(super) head: String,
    /// The review the user has not submitted yet, which every reply joins.
    pub(super) pending: Option<ForgePendingReview>,
    pub(super) can_review: bool,
    /// The decisions a review of the user can record.
    pub(super) events: Vec<ForgeReviewEvent>,
}

/// One place of a card that writes to the code host, by thread or comment.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Slot {
    Reply(String),
    Edit(String),
    Delete(String),
    Resolve(String),
    /// A comment on lines of a file.
    Lines(String),
    /// The review the user has not submitted yet.
    Review,
}

impl Slot {
    pub(super) fn key(&self, part: &str) -> SharedString {
        let (kind, id) = match self {
            Self::Reply(id) => ("reply", id),
            Self::Edit(id) => ("edit", id),
            Self::Delete(id) => ("delete", id),
            Self::Resolve(id) => ("resolve", id),
            Self::Lines(id) => ("lines", id),
            Self::Review => return format!("review-{part}").into(),
        };
        format!("thread-{kind}-{id}-{part}").into()
    }
}

struct Field {
    /// The thread the text belongs to, which stays unfolded meanwhile.
    thread: String,
    text: TextField,
}

#[derive(Default)]
struct Form {
    field: Option<Field>,
    busy: bool,
    failure: Option<SharedString>,
}

/// The forms that are open and the writes under way.
#[derive(Default)]
pub(super) struct Writes {
    forms: HashMap<Slot, Form>,
    /// Writes reach the code host one after another, so that one that starts a
    /// review is settled before the next one looks for it.
    waiting: VecDeque<(Slot, ForgeReviewWrite)>,
    sending: bool,
    /// Counts the writes that may have changed the threads.
    pub(super) revision: u64,
}

impl Writes {
    #[cfg(test)]
    pub(super) fn hold(&mut self) {
        self.sending = true;
    }

    /// Whether the reader writes a text in `thread`.
    pub(super) fn drafts(&self, thread: &str) -> bool {
        let mut fields = self.forms.values().filter_map(|form| form.field.as_ref());
        fields.any(|field| field.thread == thread)
    }

    /// Whether the keyboard is in one of the texts.
    pub(super) fn typing(&self, window: &Window, cx: &App) -> bool {
        let mut fields = self.forms.values().filter_map(|form| form.field.as_ref());
        fields.any(|field| field.text.has_keyboard(window, cx))
    }

    pub(super) fn busy(&self, slot: &Slot) -> bool {
        self.forms.get(slot).is_some_and(|form| form.busy)
    }

    fn failure(&self, slot: &Slot) -> Option<SharedString> {
        self.forms.get(slot)?.failure.clone()
    }

    pub(super) fn field(&self, slot: &Slot) -> Option<&TextField> {
        Some(&self.forms.get(slot)?.field.as_ref()?.text)
    }

    pub(super) fn text(&self, slot: &Slot, cx: &App) -> String {
        let field = self.field(slot);
        field.map_or_else(String::new, |field| field.text(cx))
    }

    pub(super) fn focused(&self, slot: &Slot) -> bool {
        self.field(slot).is_some_and(TextField::focused)
    }

    /// Put the keyboard in the text of an open form.
    pub(super) fn focus(&self, slot: &Slot, window: &mut Window, cx: &mut App) -> bool {
        let field = self.field(slot);
        if let Some(field) = field {
            field.focus(window, cx);
        }
        field.is_some()
    }

    /// Lock a form while its text is on its way, unless it already is.
    pub(super) fn start(&mut self, slot: &Slot) -> bool {
        let form = self.forms.entry(slot.clone()).or_default();
        if form.busy {
            return false;
        }
        form.busy = true;
        form.failure = None;
        true
    }
}

/// Whether the threads can be different after this answer.
fn reads_again(result: &RemoteResult<ForgeReviewWriteResult>) -> bool {
    match result {
        Err(failure) => failure.code != "forgePanel/not-bound",
        Ok(ForgeReviewWriteResult::Ok) => true,
        Ok(ForgeReviewWriteResult::Failure { code, .. }) => matches!(
            code,
            ReviewWriteFailureCode::Failed | ReviewWriteFailureCode::Unknown
        ),
    }
}

type Press = Rc<dyn Fn(&mut Window, &mut App)>;

impl ChangesView {
    /// Open the form of `slot` with `text` and put the keyboard in it.
    pub(super) fn write_text(
        &mut self,
        slot: Slot,
        thread: String,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placeholder = forge_panel::copy(cx).t(match slot {
            Slot::Edit(_) => "thread.editAria",
            Slot::Lines(_) => "review.comment",
            _ => "thread.replyPlaceholder",
        });
        let text = TextField::open(text, placeholder, |_, _| {}, window, cx);
        let field = Field { thread, text };
        let form = Form {
            field: Some(field),
            ..Form::default()
        };
        self.threads.writes.forms.insert(slot, form);
        cx.notify();
    }

    pub(super) fn close_form(&mut self, slot: &Slot, window: &mut Window, cx: &mut Context<Self>) {
        self.threads.writes.forms.remove(slot);
        self.forget_lines(slot);
        window.focus(&self.focus);
        cx.notify();
    }

    /// Send a write after the earlier ones. Its form waits for the answer.
    fn send_write(&mut self, slot: Slot, kind: ForgeReviewWriteKind, cx: &mut Context<Self>) {
        let Some(head_sha) = self.threads.rights().map(|rights| rights.head.clone()) else {
            return;
        };
        if !self.threads.writes.start(&slot) {
            return;
        }
        self.queue_write(slot, ForgeReviewWrite { head_sha, kind }, cx);
        cx.notify();
    }

    pub(super) fn queue_write(
        &mut self,
        slot: Slot,
        write: ForgeReviewWrite,
        cx: &mut Context<Self>,
    ) {
        self.threads.writes.waiting.push_back((slot, write));
        self.send_next(cx);
    }

    fn send_next(&mut self, cx: &mut Context<Self>) {
        let Source::Change(url) = &self.source else {
            return;
        };
        let writes = &mut self.threads.writes;
        if writes.sending {
            return;
        }
        let Some((slot, write)) = writes.waiting.pop_front() else {
            return;
        };
        writes.sending = true;
        let args = json!({ "url": url, "write": write });
        let (method, args) = self.remote(Call::WriteThread, args);
        cx.spawn(async move |this, cx| {
            let result = unary::<ForgeReviewWriteResult>(method, args).await;
            let result = result.map_err(|failure| RemoteFailure {
                code: failure.code.unwrap_or_default(),
                message: failure.message,
            });
            let _ = this.update(cx, |view, cx| {
                view.threads.writes.sending = false;
                view.written(&slot, result, cx);
                view.send_next(cx);
            });
        })
        .detach();
    }

    /// Close the form whose write the code host took, or say why it did not.
    fn written(
        &mut self,
        slot: &Slot,
        result: RemoteResult<ForgeReviewWriteResult>,
        cx: &mut Context<Self>,
    ) {
        let copy = forge_panel::copy(cx);
        let again = reads_again(&result);
        let refusal = write_refusal_of(result, &|key: &str, params: &[(&str, &str)]| {
            self.words(key, params, copy).to_string()
        });
        if let Some(refusal) = &refusal {
            log::warn!("forge thread write refused: {}", refusal.message);
        }
        if again {
            self.threads.writes.revision += 1;
        }
        if *slot == Slot::Review {
            self.review_written(refusal, cx);
        } else {
            self.settle_form(slot, refusal.map(|refusal| refusal.message.into()), cx);
        }
        self.read_threads(cx);
    }

    /// Close a form whose text was taken, or say in it why it was not.
    pub(super) fn settle_form(
        &mut self,
        slot: &Slot,
        failure: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let forms = &mut self.threads.writes.forms;
        if failure.is_none() {
            forms.remove(slot);
            self.forget_lines(slot);
        } else if let Some(form) = forms.get_mut(slot) {
            form.busy = false;
            form.failure = failure;
        }
        cx.notify();
    }

    // ---- drawing ----

    pub(super) fn refusal(&self, slot: &Slot, cx: &App) -> Option<Div> {
        let failure = self.threads.writes.failure(slot)?;
        let ink = cx.theme().palette.alias_state_error_primary;
        Some(div().w_full().min_w_0().text_color(ink).child(failure))
    }

    /// The text of `slot` with Cancel and `send`.
    fn text_form(
        &self,
        slot: &Slot,
        send: AnyElement,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let form = self.threads.writes.forms.get(slot)?;
        let field = form.field.as_ref()?;
        let cancel = self.cancel_button(slot, copy, cx);
        Some(
            div()
                .w_full()
                .mt(px(10.0))
                .child(field.text.draw(slot.key("field"), 88.0, form.busy, cx))
                .children(self.refusal(slot, cx).map(|refusal| refusal.mt(px(8.0))))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .items_center()
                        .gap(px(8.0))
                        .mt(px(8.0))
                        .child(cancel)
                        .child(div().flex_1())
                        .child(send),
                )
                .into_any_element(),
        )
    }

    pub(super) fn cancel_button(
        &self,
        slot: &Slot,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = self.threads.writes.busy(slot);
        let slot = slot.clone();
        button(
            slot.key("cancel"),
            copy.t("review.cancel"),
            ButtonVariant::Ghost,
            ButtonSize::Sm,
            None,
            busy,
            None,
            cx,
        )
        .when(!busy, |cancel| {
            cancel.on_click(cx.listener(move |view, _, window, cx| {
                view.close_form(&slot, window, cx);
            }))
        })
        .into_any_element()
    }

    /// The field that replies to a thread. Without a review under way it
    /// replies at once, and its menu starts a review with the reply.
    pub(super) fn reply(
        &self,
        thread: &ForgeReviewThread,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let rights = self.threads.rights()?;
        if !thread.viewer_can_reply {
            return None;
        }
        let p = cx.theme().palette;
        let slot = Slot::Reply(thread.id.clone());
        if !self.threads.writes.forms.contains_key(&slot) {
            let id = thread.id.clone();
            return Some(
                div()
                    .id(slot.key("prompt"))
                    .w_full()
                    .min_h(px(32.0))
                    .mt(px(10.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .border(hairline())
                    .border_color(p.alias_border_l4)
                    .rounded(px(radius::MD))
                    .bg(p.alias_bg_layer_3)
                    .text_color(p.alias_label_dimmed)
                    .cursor_text()
                    .child(copy.t("thread.replyPlaceholder"))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.write_text(slot.clone(), id.clone(), "", window, cx);
                    }))
                    .into_any_element(),
            );
        }
        let busy = self.threads.writes.busy(&slot);
        let off = busy || self.threads.writes.text(&slot, cx).trim().is_empty();
        let view = cx.weak_entity();
        let (sent, id) = (slot.clone(), thread.id.clone());
        let send = move |pending| -> Press {
            let (view, slot, thread) = (view.clone(), sent.clone(), id.clone());
            Rc::new(move |_, cx| {
                let _ = view.update(cx, |view, cx| {
                    let kind = ForgeReviewWriteKind::Reply {
                        thread: thread.clone(),
                        body: view.threads.writes.text(&slot, cx),
                        pending,
                    };
                    view.close_menu(cx);
                    view.send_write(slot.clone(), kind, cx);
                });
            })
        };
        let started = rights.pending.is_some();
        let label = copy.t(match (busy, started) {
            (true, _) => "review.publishing",
            (false, true) => "review.queue",
            (false, false) => "thread.reply",
        });
        let main = button(
            slot.key("send"),
            label,
            ButtonVariant::Primary,
            ButtonSize::Sm,
            None,
            off,
            Some(send(started)),
            cx,
        );
        let send = if started || !rights.can_review {
            main.into_any_element()
        } else {
            let open = Open::Reply(thread.id.clone());
            let content = (self.open.as_ref() == Some(&open) && !off).then(|| {
                let start = send(true);
                let label = copy.t("review.startReview");
                let tone = Some(menu::Tone::Normal);
                let row = menu::row("thread-start-review", "", label, Vec::new(), tone, cx)
                    .on_click(move |_, window, cx| start(window, cx));
                menu::surface(cx).child(row).into_any_element()
            });
            let label = copy.t("thread.replyActions");
            self.split_button(main, slot.key("more"), label, open, off, content, cx)
        };
        self.text_form(&slot, send, copy, cx)
    }

    /// `main` with a narrow button beside it that opens `menu`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn split_button(
        &self,
        main: gpui::Stateful<Div>,
        id: SharedString,
        label: SharedString,
        menu: Open,
        off: bool,
        content: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ink = cx.theme().palette.alias_label_primary_foreground;
        let mut seam = gpui::Hsla::from(ink);
        seam.a *= 0.25;
        let content = content.map(|content| self.dropdown(&menu, true, content, cx));
        let tip = format!("{id}-tip");
        let closed = content.is_none();
        let arrow = button(
            id,
            icon("chevron-down-outline").size(14.0).color(ink),
            ButtonVariant::Primary,
            ButtonSize::Sm,
            None,
            off,
            None,
            cx,
        )
        .relative()
        .w(px(30.0))
        .px_0()
        .rounded_l(px(0.0))
        .border_l(hairline())
        .border_color(seam)
        .when(!off, |arrow| {
            arrow
                .on_click(cx.listener(move |view, event, _, cx| {
                    view.toggle_menu(menu.clone(), event, cx);
                }))
                .when(closed, |arrow| {
                    arrow.child(hint(tip, label, Side::Bottom).delay(500).align_end())
                })
        })
        .children(content);
        div()
            .flex()
            .flex_none()
            .child(main.rounded_r(px(0.0)))
            .child(arrow)
            .into_any_element()
    }

    /// The menu that ends a comment's header, unless the comment is being
    /// edited or deleted.
    pub(super) fn comment_menu(
        &self,
        thread: &str,
        comment: &ForgeReviewComment,
        login: &str,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.threads.rights()?;
        let (edit, delete) = (
            Slot::Edit(comment.id.clone()),
            Slot::Delete(comment.id.clone()),
        );
        let forms = &self.threads.writes.forms;
        let offers = comment.viewer_can_edit || comment.viewer_can_delete;
        if !offers || forms.contains_key(&edit) || forms.contains_key(&delete) {
            return None;
        }
        let open = Open::Comment(comment.id.clone());
        let id = edit.key("menu");
        let content = (self.open.as_ref() == Some(&open)).then(|| {
            let tone = Some(menu::Tone::Normal);
            let (thread, body) = (thread.to_owned(), comment.body.clone());
            menu::surface(cx)
                .when(comment.viewer_can_edit, |surface| {
                    let label = copy.t("review.edit");
                    surface.child(
                        menu::row("thread-comment-edit", "", label, Vec::new(), tone, cx).on_click(
                            cx.listener(move |view, _, window, cx| {
                                view.close_menu(cx);
                                view.write_text(edit.clone(), thread.clone(), &body, window, cx);
                            }),
                        ),
                    )
                })
                .when(comment.viewer_can_delete, |surface| {
                    let label = copy.t("review.remove");
                    surface.child(
                        menu::row("thread-comment-delete", "", label, Vec::new(), tone, cx)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.close_menu(cx);
                                let forms = &mut view.threads.writes.forms;
                                forms.insert(delete.clone(), Form::default());
                            })),
                    )
                })
                .into_any_element()
        });
        let shown = content.is_some();
        let content = content.map(|content| self.dropdown(&open, true, content, cx));
        let label = copy.t_with("thread.commentActions", &[("author", login)]);
        let tip = format!("{id}-tip");
        Some(
            glyph_button(id, "ellipsis-outline", shown, cx)
                .size(px(20.0))
                .rounded(px(radius::XS))
                .on_click(cx.listener(move |view, event, _, cx| {
                    view.toggle_menu(open.clone(), event, cx);
                }))
                .when(!shown, |tool| {
                    tool.child(hint(tip, label, Side::Bottom).delay(500).align_end())
                })
                .children(content)
                .into_any_element(),
        )
    }

    /// The text of a comment being edited.
    pub(super) fn comment_editor(
        &self,
        comment: &ForgeReviewComment,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let slot = Slot::Edit(comment.id.clone());
        self.threads.writes.forms.get(&slot)?;
        let busy = self.threads.writes.busy(&slot);
        let text = self.threads.writes.text(&slot, cx);
        let off = busy || text.trim().is_empty() || text == comment.body;
        let (view, saved, id) = (cx.weak_entity(), slot.clone(), comment.id.clone());
        let save: Press = Rc::new(move |_, cx| {
            let _ = view.update(cx, |view, cx| {
                let kind = ForgeReviewWriteKind::EditComment {
                    comment: id.clone(),
                    body: view.threads.writes.text(&saved, cx),
                };
                view.send_write(saved.clone(), kind, cx);
            });
        });
        let send = button(
            slot.key("save"),
            copy.t(if busy { "thread.saving" } else { "thread.save" }),
            ButtonVariant::Primary,
            ButtonSize::Sm,
            None,
            off,
            Some(save),
            cx,
        );
        self.text_form(&slot, send.into_any_element(), copy, cx)
    }

    /// The question before a comment is deleted. The comment stays readable
    /// above it.
    pub(super) fn delete_question(
        &self,
        comment: &ForgeReviewComment,
        last: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let slot = Slot::Delete(comment.id.clone());
        self.threads.writes.forms.get(&slot)?;
        let busy = self.threads.writes.busy(&slot);
        let (kept, deleted, id) = (slot.clone(), slot.clone(), comment.id.clone());
        let answer = |part, label, variant, cx: &App| {
            button(
                slot.key(part),
                copy.t(label),
                variant,
                ButtonSize::Sm,
                None,
                busy,
                None,
                cx,
            )
        };
        let cancel = answer("cancel", "review.cancel", ButtonVariant::Ghost, cx);
        let confirm = if busy {
            "thread.deleting"
        } else {
            "review.remove"
        };
        let confirm = answer("confirm", confirm, ButtonVariant::Primary, cx);
        let question = copy.t(if last {
            "thread.deleteLast"
        } else {
            "thread.deleteConfirm"
        });
        let ink = cx.theme().palette.alias_label_secondary;
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .mt(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(120.0))
                        .text_color(ink)
                        .child(question),
                )
                .child(cancel.when(!busy, |cancel| {
                    cancel.on_click(cx.listener(move |view, _, window, cx| {
                        view.close_form(&kept, window, cx);
                    }))
                }))
                .child(confirm.when(!busy, |confirm| {
                    confirm.on_click(cx.listener(move |view, _, _, cx| {
                        let comment = id.clone();
                        let kind = ForgeReviewWriteKind::DeleteComment { comment };
                        view.send_write(deleted.clone(), kind, cx);
                    }))
                }))
                .children(self.refusal(&slot, cx))
                .into_any_element(),
        )
    }

    /// The button that resolves a thread or opens it again, and why the code
    /// host refused that.
    pub(super) fn resolution(
        &self,
        thread: &ForgeReviewThread,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, Option<Div>)> {
        self.threads.rights()?;
        if !thread.viewer_can_resolve {
            return None;
        }
        let slot = Slot::Resolve(thread.id.clone());
        let busy = self.threads.writes.busy(&slot);
        let label = copy.t(if thread.resolved {
            "thread.unresolve"
        } else {
            "thread.resolve"
        });
        let refusal = self.refusal(&slot, cx).map(|refusal| refusal.px(px(8.0)));
        let (id, resolved) = (thread.id.clone(), !thread.resolved);
        let press = button(
            slot.key("press"),
            label,
            ButtonVariant::Ghost,
            ButtonSize::Sm,
            None,
            busy,
            None,
            cx,
        )
        .when(!busy, |press| {
            press.on_click(cx.listener(move |view, _, _, cx| {
                let thread = id.clone();
                let kind = ForgeReviewWriteKind::Resolve { thread, resolved };
                view.send_write(slot.clone(), kind, cx);
            }))
        });
        Some((press.into_any_element(), refusal))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{shown, with_threads};
    use super::*;
    use dsh_experimental_client_ui_forge::units::u054c::model::ViewedState;
    use gpui::{TestAppContext, size};

    #[test]
    fn threads_are_read_again_when_a_write_may_have_changed_them() {
        let failed = |code| {
            Ok(ForgeReviewWriteResult::Failure {
                code,
                message: String::new(),
            })
        };
        let remote = |code: &str| {
            Err(RemoteFailure {
                code: code.into(),
                message: String::new(),
            })
        };
        assert!(reads_again(&Ok(ForgeReviewWriteResult::Ok)));
        assert!(reads_again(&failed(ReviewWriteFailureCode::Failed)));
        assert!(reads_again(&failed(ReviewWriteFailureCode::Unknown)));
        assert!(!reads_again(&failed(ReviewWriteFailureCode::Stale)));
        assert!(!reads_again(&failed(ReviewWriteFailureCode::Unsupported)));
        assert!(reads_again(&remote("")));
        assert!(!reads_again(&remote("forgePanel/not-bound")));
    }

    /// Threads the user can reply to, resolve and edit.
    fn writable(view: &mut ChangesView) {
        with_threads(view);
        let mut placed = (*view.threads.placed).clone();
        for entry in &mut placed.entries {
            entry.thread.viewer_can_reply = true;
            entry.thread.viewer_can_resolve = true;
            for comment in &mut entry.thread.comments {
                comment.viewer_can_edit = true;
                comment.viewer_can_delete = true;
            }
        }
        view.threads.placed = Rc::new(placed);
        view.threads.allow(Rights {
            head: "a".into(),
            pending: None,
            can_review: true,
            events: vec![ForgeReviewEvent::Comment],
        });
        view.arrange();
    }

    fn reply(body: &str) -> ForgeReviewWriteKind {
        ForgeReviewWriteKind::Reply {
            thread: "line".into(),
            body: body.into(),
            pending: false,
        }
    }

    /// The keys that act on the files are letters while a reply is written.
    #[gpui::test]
    fn a_reply_takes_the_keyboard(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        cx.simulate_resize(size(px(900.0), px(1600.0)));
        let slot = Slot::Reply("line".into());
        view.update_in(cx, |view, window, cx| {
            writable(view);
            window.activate_window();
            view.write_text(slot.clone(), "line".into(), "", window, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("v");
        view.update_in(cx, |view, window, cx| {
            assert_eq!(view.threads.writes.text(&slot, cx), "v");
            assert_eq!(view.state_of(&view.shown[0]), ViewedState::Unviewed);
            assert!(view.threads.writes.typing(window, cx));
        });
        view.update_in(cx, |view, window, cx| view.close_form(&slot, window, cx));
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            assert!(!view.threads.writes.typing(window, cx));
        });
    }

    /// Every form lays out in a wide and in a narrow view.
    #[gpui::test]
    fn the_forms_draw(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        view.update_in(cx, |view, window, cx| {
            writable(view);
            let ids: Vec<_> = view
                .threads
                .placed
                .entries
                .iter()
                .map(|entry| (entry.thread.id.clone(), entry.thread.comments[0].id.clone()))
                .collect();
            let (line, comment) = ids[1].clone();
            view.write_text(Slot::Reply(line.clone()), line.clone(), "a", window, cx);
            view.write_text(Slot::Edit(comment), line.clone(), "b", window, cx);
            let (file, comment) = ids[3].clone();
            let forms = &mut view.threads.writes.forms;
            forms.insert(Slot::Delete(comment), Form::default());
            let refused = Form {
                failure: Some("The code host refused this".into()),
                ..Form::default()
            };
            forms.insert(Slot::Resolve(file), refused);
            view.open = Some(Open::Reply(line));
        });
        for width in [300.0, 700.0, 1200.0] {
            cx.simulate_resize(size(px(width), px(2400.0)));
            view.update(cx, |view, cx| view.redraw(cx));
            cx.run_until_parked();
            view.read_with(cx, |view, _| {
                let last = view.items.len() - 1;
                assert!(view.list.bounds_for_item(last).is_some(), "{width}");
            });
        }
    }

    /// A text stays until the code host took it. Writes wait for each other.
    #[gpui::test]
    fn a_refused_reply_keeps_its_text(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        let slot = Slot::Reply("line".into());
        view.update_in(cx, |view, window, cx| {
            writable(view);
            view.write_text(slot.clone(), "line".into(), "Why?", window, cx);
            // As if an earlier write was on its way.
            view.threads.writes.sending = true;
            view.send_write(slot.clone(), reply("Why?"), cx);
            view.send_write(slot.clone(), reply("Why?"), cx);
            assert_eq!(view.threads.writes.waiting.len(), 1, "it is sent once");
            assert!(view.threads.writes.busy(&slot));
            let refused = ForgeReviewWriteResult::Failure {
                code: ReviewWriteFailureCode::Failed,
                message: "no".into(),
            };
            view.written(&slot, Ok(refused), cx);
            let writes = &view.threads.writes;
            assert!(!writes.busy(&slot));
            assert!(writes.failure(&slot).is_some_and(|why| why.contains("no")));
            assert_eq!(writes.text(&slot, cx), "Why?");
            view.written(&slot, Ok(ForgeReviewWriteResult::Ok), cx);
            assert!(!view.threads.writes.forms.contains_key(&slot));
            assert_eq!(view.threads.writes.revision, 2);
        });
    }

    /// A resolved thread stays whole while a reply to it is written.
    #[gpui::test]
    fn a_reply_keeps_its_thread_open(cx: &mut TestAppContext) {
        let (view, cx) = shown(cx, None);
        view.update_in(cx, |view, window, cx| {
            writable(view);
            assert!(!view.threads.writes.drafts("resolved"));
            let slot = Slot::Reply("resolved".into());
            view.write_text(slot, "resolved".into(), "", window, cx);
            assert!(view.threads.writes.drafts("resolved"));
        });
    }
}
