//! User-owned checkpoint transfer. The dialog identity is distinct from the
//! session follow generation and the immutable projection it was opened on.
use super::*;
use dsh_experimental_timeline::units::u057b::tree_transfer::{
    TreeTransferEvent as Event, TreeTransferMode as Mode, TreeTransferState,
    TreeTransferSubmission as Submission, TreeTransferView as Dialog, import_warning, removal_warning,
};
use dsh_client_ui_primitives::units::{
    u131a::render::{ModalProps, modal},
    u146c::atoms::{ButtonSize, ButtonVariant, button, checkbox},
};
use dsh_experimental_timeline::units::u057b::progress::format_progress;
use dsh_ui_prelude::Localize as _;
use gpui::{App, EntityId, FocusHandle};

pub(super) struct Transfer {
    dialog: Entity<Dialog>,
    scope: Scope,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
    submitting: bool,
}

struct Scope {
    session: String,
    follow: u64,
    target: Option<String>,
    opened: Rc<TimelineView>,
}

impl Scope {
    fn same_session(&self, session: Option<&str>, follow: u64) -> bool {
        session == Some(self.session.as_str()) && follow == self.follow
    }

    /// The protocol has no revision field. Compare the reviewed plan itself,
    /// not just its id or lastTaskUpdate; a replacement can reuse both.
    fn unchanged(&self, current: &TimelineView) -> bool {
        if let Some(id) = &self.target {
            let original = self.opened.trees.iter().find(|tree| &tree.id == id);
            original.is_some()
                && original == current.trees.iter().find(|tree| &tree.id == id)
                && self.opened.annotations == current.annotations
        } else {
            self.opened.trees == current.trees && self.opened.annotations == current.annotations
        }
    }

    fn begin(
        &self,
        dialog: &mut Dialog,
        current: &TimelineView,
        running: bool,
    ) -> Option<Submission> {
        dialog.running = running;
        if !self.unchanged(current) {
            return None;
        }
        match (&self.target, dialog.state.mode) {
            (Some(id), Mode::Remove)
                if dialog
                    .tree
                    .as_ref()
                    .is_some_and(|tree| &tree.id == id && current.trees.contains(tree)) => {}
            (None, Mode::Import) => {}
            _ => return None,
        }
        dialog.begin_submission()
    }
}

fn close_allowed(current: EntityId, requested: EntityId, busy: bool) -> bool {
    current == requested && !busy
}

/// Applying a response belongs to the session that issued it. The source
/// projection may already have advanced as a result of this very edit.
fn apply(state: &mut ViewState, change: Change) -> bool {
    match change {
        Change::Imported {
            tree,
            notify_failed,
        } => {
            state.open(&tree, None);
            notify_failed
        }
        Change::Removed {
            tree,
            notify_failed,
        } => {
            state.forget_tree(&tree);
            notify_failed
        }
    }
}

enum Change {
    Imported { tree: String, notify_failed: bool },
    Removed { tree: String, notify_failed: bool },
}

async fn edit<T: TimelineActionTransport>(
    requester: &TaskRequester<T>,
    session: &str,
    submission: Submission,
) -> TimelineResult<Change> {
    match submission {
        Submission::Import(request) => {
            let proceed = request.continue_work;
            let (tree, _, notified) = requester.import_tree(session, request).await?;
            if tree.is_empty() {
                return Err(TimelineError::new("Invalid Timeline import response"));
            }
            Ok(Change::Imported {
                tree,
                notify_failed: import_warning(proceed, notified),
            })
        }
        Submission::Remove(tree) => {
            let (removed, notified, draft) = requester.remove_tree(session, &tree, false).await?;
            Ok(Change::Removed {
                tree,
                notify_failed: removal_warning(removed, notified, draft),
            })
        }
    }
}

impl Hero {
    fn transfer_message(&mut self, message: Option<String>, cx: &mut Context<Self>) {
        if let Some(panel) = self.timeline.panel.clone() {
            panel.update(cx, |panel, cx| panel.transfer_message(message, cx));
        }
    }

    fn current_transfer(&self, id: EntityId) -> Option<&Transfer> {
        self.timeline.transfer.as_ref().filter(|transfer| {
            transfer.dialog.entity_id() == id
                && transfer
                    .scope
                    .same_session(self.turn.session.as_deref(), self.turn.follow_generation)
        })
    }

    pub(super) fn open_tree_transfer(
        &mut self,
        tree: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.timeline.transfer.is_some()
            || self.timeline.removing
            || self.turn.running()
            || !self.timeline_tab_open()
        {
            return;
        }
        let Some(session) = self
            .turn
            .session
            .clone()
            .filter(|s| self.timeline.session.as_ref() == Some(s))
        else {
            return;
        };
        let Some(opened) = self.timeline_view() else {
            return;
        };
        let selected = match tree.as_ref() {
            Some(id) => {
                let Some(plan) = opened.trees.iter().find(|t| &t.id == id) else {
                    return;
                };
                let shown = self
                    .timeline
                    .panel
                    .as_ref()
                    .and_then(|p| p.read(cx).view.as_ref());
                if !shown.is_some_and(|view| view.trees.contains(plan)) {
                    return;
                }
                Some(plan.clone())
            }
            None => None,
        };
        let scope = Scope {
            session,
            follow: self.turn.follow_generation,
            target: tree,
            opened,
        };
        let language = Self::timeline_language(cx);
        let mode = if selected.is_some() {
            Mode::Remove
        } else {
            Mode::Import
        };
        let dialog = cx.new(|_| {
            let mut dialog = Dialog::new(mode, selected, language);
            dialog.decimals = u32::from(self.timeline.settings.decimals);
            dialog.segmented = self.timeline.settings.segmented;
            dialog
        });
        cx.observe_in(&dialog, window, |hero, dialog, window, cx| {
            let events = dialog.update(cx, |dialog, _| dialog.take_events());
            for event in events {
                hero.transfer_event(dialog.entity_id(), event, window, cx);
            }
        })
        .detach();
        let restore = window.focused(cx);
        let focus = cx.focus_handle();
        focus.focus(window);
        self.timeline.transfer = Some(Transfer {
            scope,
            dialog,
            focus,
            restore,
            submitting: false,
        });
        self.transfer_message(None, cx);
        cx.notify();
    }

    fn finish_transfer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(transfer) = self.timeline.transfer.take()
            && transfer.focus.contains_focused(window, cx)
            && let Some(restore) = transfer.restore
        {
            restore.focus(window);
        }
        cx.notify();
    }

    /// Escape: close the dialog unless it is working.
    pub(super) fn dismiss_timeline_transfer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.timeline.transfer.as_ref().map(|transfer| transfer.dialog.entity_id()) {
            self.cancel_transfer(id, window, cx);
        }
    }

    fn cancel_transfer(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(transfer) = self.timeline.transfer.as_ref() else {
            return;
        };
        if close_allowed(
            transfer.dialog.entity_id(),
            id,
            transfer.dialog.read(cx).state.busy,
        ) {
            self.finish_transfer(window, cx);
        }
    }

    fn transfer_event(
        &mut self,
        id: EntityId,
        event: Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(transfer) = self.current_transfer(id) else {
            return;
        };
        let dialog = transfer.dialog.clone();
        if dialog.read(cx).state.busy {
            return;
        }
        if matches!(event, Event::Close | Event::Cancel) {
            self.cancel_transfer(id, window, cx);
            return;
        }
        let Some(view) = self.timeline_view() else {
            return;
        };
        if !self.timeline_tab_open() || !transfer.scope.unchanged(&view) {
            self.finish_transfer(window, cx);
            self.transfer_message(
                Some(copy::translate(
                    &Self::timeline_language(cx),
                    "treeTransferFailed",
                    &[],
                )),
                cx,
            );
            return;
        }
        match event {
            Event::ChooseFile => {
                let Some(version) = dialog.update(cx, |v, cx| {
                    let version = v.state.begin_read();
                    cx.notify();
                    version
                }) else {
                    return;
                };
                let picking = files::choose(&Self::timeline_language(cx), cx);
                cx.spawn_in(window, async move |hero, cx| {
                    let result = picking.await;
                    let _ = hero.update_in(cx, |hero, _, cx| {
                        let Some(transfer) = hero.current_transfer(id) else {
                            return;
                        };
                        transfer.dialog.update(cx, |view, cx| {
                            match result {
                                Ok(Some((name, content))) => {
                                    let size = content.len();
                                    let _ =
                                        view.state.read_checkpoint(name, content, size, version);
                                }
                                Ok(None) => view.state.finish_read_error(version, None),
                                Err(error) => view.state.finish_read_error(version, Some(error)),
                            }
                            cx.notify();
                        });
                    });
                })
                .detach();
            }
            Event::Export => {
                if let Some(tree) = transfer.scope.target.clone() {
                    self.export_timeline_tree(tree, Some(id), window, cx);
                }
            }
            Event::Submit => {
                let running = self.turn.running() || self.timeline.removing;
                let session = transfer.scope.session.clone();
                let Some(submission) = dialog.update(cx, |v, cx| {
                    let submission = transfer.scope.begin(v, &view, running);
                    cx.notify();
                    submission
                }) else {
                    return;
                };
                self.timeline.transfer.as_mut().unwrap().submitting = true;
                cx.spawn_in(window, async move |hero, cx| {
                    // Check again after scheduling: another session or a run
                    // could have started between the click and the dispatch.
                    let Ok(Some(requester)) = hero.update_in(cx, |hero, window, cx| {
                        let transfer = hero.current_transfer(id)?;
                        if hero.turn.running()
                            || !hero.timeline_tab_open()
                            || !hero
                                .timeline_view()
                                .is_some_and(|v| transfer.scope.unchanged(&v))
                        {
                            hero.settle_transfer(id, Err(TimelineError::new("")), window, cx);
                            return None;
                        }
                        Some(hero.timeline_requester(cx))
                    }) else {
                        return;
                    };
                    let result = edit(&requester, &session, submission).await;
                    let _ = hero.update_in(cx, |hero, window, cx| {
                        hero.settle_transfer(id, result, window, cx)
                    });
                })
                .detach();
            }
            Event::Cancel | Event::Close => {}
        }
    }

    fn settle_transfer(
        &mut self,
        id: EntityId,
        result: TimelineResult<Change>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(transfer) = self.current_transfer(id).filter(|t| t.submitting) else {
            return;
        };
        transfer.dialog.update(cx, |v, cx| {
            v.state.finish_submit(
                result.as_ref().map(|_| ()).map_err(|e| e.to_string()),
                &v.language,
            );
            cx.notify();
        });
        self.timeline.transfer.as_mut().unwrap().submitting = false;
        if let Ok(change) = result {
            let mut state = self.panel_state(cx);
            let warning = apply(&mut state, change);
            self.timeline.state = state.clone();
            if let Some(panel) = &self.timeline.panel {
                panel.update(cx, |panel, _| panel.state = state);
            }
            self.transfer_message(
                warning.then(|| {
                    copy::translate(&Self::timeline_language(cx), "treeNotifyUnknown", &[])
                }),
                cx,
            );
            self.finish_transfer(window, cx);
            self.refresh_projections(window, cx);
        }
        cx.notify();
    }

    pub(super) fn export_timeline_tree(
        &mut self,
        tree: String,
        source: Option<EntityId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.timeline_tab_open()
            || self
                .timeline
                .transfer
                .as_ref()
                .map(|t| t.dialog.entity_id())
                != source
        {
            return;
        }
        let Some(session) = self
            .turn
            .session
            .clone()
            .filter(|s| self.timeline.session.as_ref() == Some(s))
        else {
            return;
        };
        let Some(view) = self.timeline_view() else {
            return;
        };
        let Some(plan) = view.trees.iter().find(|t| t.id == tree) else {
            return;
        };
        // The nested menu may have fired just before a projection was replaced.
        if !self
            .timeline
            .panel
            .as_ref()
            .and_then(|panel| panel.read(cx).view.as_ref())
            .is_some_and(|shown| {
                shown.trees.contains(plan) && shown.annotations == view.annotations
            })
        {
            self.transfer_message(
                Some(copy::translate(
                    &Self::timeline_language(cx),
                    "treeTransferFailed",
                    &[],
                )),
                cx,
            );
            return;
        }
        let follow = self.turn.follow_generation;
        let language = Self::timeline_language(cx);
        if let Some(transfer) = &self.timeline.transfer {
            transfer.dialog.update(cx, |dialog, cx| {
                dialog.state.busy = true;
                dialog.state.error = None;
                cx.notify();
            });
        } else {
            self.transfer_message(None, cx);
        }
        let saving = files::save(plan, &view.annotations, &session, &language, cx);
        cx.spawn_in(window, async move |hero, cx| {
            let result = saving.await;
            let _ = hero.update_in(cx, |hero, window, cx| {
                // The window shows the file in the Finder.
                if cfg!(target_arch = "wasm32") && result.is_ok() {
                    let text = cx.t("fileActions", "menu.downloadStarted");
                    hero.show_success_toast(text, window, cx);
                }
                if hero.turn.session.as_ref() != Some(&session)
                    || hero.turn.follow_generation != follow
                {
                    return;
                }
                if let Some(id) = source {
                    if let Some(transfer) = hero.current_transfer(id) {
                        transfer.dialog.update(cx, |dialog, cx| {
                            dialog.state.busy = false;
                            dialog.state.error = result.err();
                            cx.notify();
                        });
                    }
                } else if let Err(error) = result
                    && hero.timeline.transfer.is_none()
                {
                    hero.transfer_message(Some(error), cx);
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn timeline_transfer_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let transfer = self.timeline.transfer.as_ref()?;
        let id = transfer.dialog.entity_id();
        if self.current_transfer(id).is_none()
            || (!transfer.submitting
                && (!self.timeline_tab_open() || self.timeline_view().is_none()))
        {
            self.timeline.transfer = None;
            return None;
        }
        let running = self.turn.running();
        if transfer.dialog.read(cx).running != running {
            transfer.dialog.update(cx, |v, cx| {
                v.running = running;
                cx.notify();
            });
        }
        crate::app::plugin_bridge::set_modal(true);
        let transfer = self.timeline.transfer.as_ref()?;
        Some(modal_shell(transfer, Self::cancel_transfer, window, cx))
    }
}

type Action = Rc<dyn Fn(&mut Window, &mut App)>;

/// The dialog over the whole window, drawn like the original's `TreeTransfer.tsx`.
fn modal_shell<T: 'static>(
    transfer: &Transfer,
    cancel: fn(&mut T, EntityId, &mut Window, &mut Context<T>),
    window: &mut Window,
    cx: &mut Context<T>,
) -> AnyElement {
    let id = transfer.dialog.entity_id();
    let owner = cx.weak_entity();
    let close: Action = Rc::new(move |window, cx| {
        let _ = owner.update(cx, |owner, cx| cancel(owner, id, window, cx));
    });
    let dialog = transfer.dialog.read(cx);
    let state = &dialog.state;
    let text = |key: &str| copy::translate(&dialog.language, key, &[]);
    let p = cx.theme().palette;
    let busy = state.busy;
    let send = |event: Event| -> Action {
        let dialog = transfer.dialog.clone();
        Rc::new(move |_, cx| {
            dialog.update(cx, |dialog, cx| {
                dialog.events.push(event.clone());
                cx.notify();
            });
        })
    };
    let plain = |id: &'static str, key: &str, run: Action| {
        button(
            id,
            text(key),
            ButtonVariant::Outline,
            ButtonSize::Md,
            None,
            busy,
            Some(run),
            cx,
        )
    };
    let choice = |id: &'static str, key: &str, checked: bool, set: fn(&mut TreeTransferState, bool)| {
        let dialog = transfer.dialog.clone();
        let change = Rc::new(move |next: bool, _: &mut Window, cx: &mut App| {
            dialog.update(cx, |dialog, cx| {
                set(&mut dialog.state, next);
                cx.notify();
            });
        });
        let label = div().flex_1().min_w_0().child(text(key));
        checkbox(id, checked, label, busy, false, change, cx)
    };
    let remove = dialog.tree.as_ref().filter(|_| state.mode == Mode::Remove);
    let body = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .when(remove.is_none(), |body| {
            body.child(div().flex().child(plain(
                "timeline-transfer-choose",
                "chooseCheckpoint",
                send(Event::ChooseFile),
            )))
            .children(state.file.as_ref().map(|file| {
                let count = file.checkpoint.tasks.len().to_string();
                let count = copy::translate(&dialog.language, "taskCount", &[("count", &count)]);
                let percent = format_progress(state.import_progress(dialog.segmented), dialog.decimals);
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(file.checkpoint.to_json().title.to_string()),
                    )
                    .child(div().text_color(p.alias_label_secondary).child(file.name.clone()))
                    .child(format!("{count} · {percent}%"))
            }))
            .child(choice(
                "timeline-transfer-continue",
                "continueCheckpoint",
                state.proceed,
                TreeTransferState::set_proceed,
            ))
            .child(choice(
                "timeline-transfer-copy",
                "copyCheckpoint",
                state.copy,
                TreeTransferState::set_copy,
            ))
        })
        .when(dialog.running, |body| {
            body.child(
                div()
                    .text_color(p.alias_label_secondary)
                    .child(text("treeIdleRequired")),
            )
        })
        .children(
            state
                .error
                .clone()
                .map(|error| div().text_color(p.alias_state_error_primary).child(error)),
        );
    let label = if busy {
        "saving"
    } else if remove.is_some() {
        "deleteTree"
    } else {
        "importTree"
    };
    let submit = button(
        "timeline-transfer-submit",
        text(label),
        if remove.is_some() { ButtonVariant::Outline } else { ButtonVariant::Primary },
        ButtonSize::Md,
        None,
        !dialog.can_submit(),
        Some(send(Event::Submit)),
        cx,
    )
    .when(remove.is_some(), |submit| submit.text_color(p.alias_state_error_primary));
    let footer = div()
        .flex()
        .flex_1()
        .flex_wrap()
        .justify_end()
        .gap(px(8.0))
        .children(
            remove.map(|_| plain("timeline-transfer-export", "exportTree", send(Event::Export))),
        )
        .child(plain("timeline-transfer-cancel", "cancel", close.clone()))
        .child(submit);
    let empty = remove.is_some() && !dialog.running && state.error.is_none();
    let view = modal(
        &ModalProps {
            title: text(if remove.is_some() { "deleteTree" } else { "importTree" }),
            close_label: Some(text("cancel")),
            description: Some(match remove {
                Some(tree) => copy::translate(&dialog.language, "deleteTreeHint", &[("title", &tree.title)]),
                None => text("checkpointHint"),
            }),
            width: Some(440.0),
            ..ModalProps::default()
        },
        (!empty).then(|| body.into_any_element()),
        Some(footer.into_any_element()),
        close,
        cx,
    )
    .track_focus(&transfer.focus);
    let viewport = window.viewport_size();
    gpui::deferred(
        gpui::anchored()
            .position(gpui::point(px(0.0), px(0.0)))
            .child(div().relative().w(viewport.width).h(viewport.height).child(view)),
    )
    .with_priority(3)
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_experimental_timeline::units::u053b::records::Tree;
    use gpui::{Render, TestAppContext};
    use std::sync::Mutex;

    fn fixture(target: Option<&str>) -> Scope {
        let tree = Tree {
            id: "plan".into(),
            title: "Plan".into(),
            description: String::new(),
            tasks: vec![],
            created_at: 1.,
            last_task_update: Some(2.),
        };
        Scope {
            session: "one".into(),
            follow: 7,
            target: target.map(str::to_owned),
            opened: Rc::new(TimelineView {
                trees: vec![tree],
                active_tree_id: Some("plan".into()),
                ..Default::default()
            }),
        }
    }

    #[test]
    fn stale_session_generation_replacement_and_running_turn_are_rejected() {
        let scope = fixture(Some("plan"));
        assert!(scope.same_session(Some("one"), 7));
        assert!(!scope.same_session(Some("two"), 7));
        assert!(!scope.same_session(None, 7));
        assert!(!scope.same_session(Some("one"), 8));
        let mut dialog = Dialog::new(Mode::Remove, Some(scope.opened.trees[0].clone()), "en");
        let mut replaced = (*scope.opened).clone();
        replaced.trees[0].title = "Different plan".into();
        assert!(scope.begin(&mut dialog, &replaced, false).is_none());
        replaced.trees.clear();
        assert!(scope.begin(&mut dialog, &replaced, false).is_none());
        assert!(scope.begin(&mut dialog, &scope.opened, true).is_none());
        dialog.tree.as_mut().unwrap().id = "unreviewed".into();
        assert!(scope.begin(&mut dialog, &scope.opened, false).is_none());
        assert!(!dialog.state.busy);
    }

    #[derive(Default)]
    struct Edits(Mutex<Vec<UserEdit>>);
    #[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
    #[cfg_attr(target_arch="wasm32",async_trait::async_trait(?Send))]
    impl TimelineActionTransport for Edits {
        async fn session_snapshot(&self, _: &str) -> TimelineResult<SessionActionSnapshot> {
            Ok(SessionActionSnapshot {
                removed: false,
                open: true,
                running: false,
            })
        }
        async fn prompt(&self, _: &str, _: &str, _: PromptMode) -> TimelineResult<()> {
            panic!("transfers must not prompt")
        }
        async fn edit(&self, value: UserEdit) -> TimelineResult<UserEditResult> {
            let reply = match &value {
                UserEdit::Remove { .. } => UserEditResult::Remove {
                    removed: true,
                    notified: false,
                    draft: false,
                },
                UserEdit::Import { .. } => UserEditResult::Import {
                    tree: "new".into(),
                    reused: false,
                    notified: false,
                },
                _ => panic!("wrong operation"),
            };
            self.0.lock().unwrap().push(value);
            Ok(reply)
        }
    }

    #[test]
    fn confirmed_edits_submit_once_and_update_the_shared_selection_and_warnings() {
        let host = Arc::new(Edits::default());
        let requester = TaskRequester::new(host.clone(), "en");
        let mut state = ViewState::default();
        state.open(&"plan".into(), Some(&"task".into()));
        let scope = fixture(Some("plan"));
        let mut dialog = Dialog::new(Mode::Remove, Some(scope.opened.trees[0].clone()), "en");
        assert!(host.0.lock().unwrap().is_empty());
        let confirmed = scope.begin(&mut dialog, &scope.opened, false).unwrap();
        assert!(scope.begin(&mut dialog, &scope.opened, false).is_none());
        let removed =
            futures::executor::block_on(edit(&requester, &scope.session, confirmed)).unwrap();
        assert!(apply(&mut state, removed));
        assert!(state.tree.is_none() && state.details.tasks.is_empty());
        let scope = fixture(None);
        let mut dialog = Dialog::new(Mode::Import, None, "en");
        assert!(scope.begin(&mut dialog, &scope.opened, false).is_none());
        let text = r#"{"format":"dsh-timeline-tree","version":1,"title":"Fixture","tasks":[]}"#;
        let read = dialog.state.begin_read().unwrap();
        dialog
            .state
            .read_checkpoint("fixture.json", text.into(), text.len(), read)
            .unwrap();
        dialog.state.set_copy(true);
        dialog.state.set_proceed(true);
        let confirmed = scope.begin(&mut dialog, &scope.opened, false).unwrap();
        assert!(scope.begin(&mut dialog, &scope.opened, false).is_none());
        let imported =
            futures::executor::block_on(edit(&requester, &scope.session, confirmed)).unwrap();
        assert!(apply(&mut state, imported));
        assert_eq!(state.tree.as_deref(), Some("new"));
        assert_eq!(state.tab, TimelineTab::Tasks);
        let edits = host.0.lock().unwrap();
        assert_eq!(edits.len(), 2);
        assert!(
            matches!(&edits[0],UserEdit::Remove{session_id,tree,draft:None} if session_id=="one" && tree=="plan")
        );
        assert!(
            matches!(&edits[1],UserEdit::Import{session_id,copy:true,continue_work:true,content,id} if session_id=="one" && content==text && id==&dialog.state.request_id)
        );
    }

    struct Shell(Option<Transfer>);
    impl Shell {
        fn cancel(&mut self, id: EntityId, _: &mut Window, cx: &mut Context<Self>) {
            if let Some(t) = &self.0
                && close_allowed(t.dialog.entity_id(), id, t.dialog.read(cx).state.busy)
            {
                self.0 = None;
                cx.notify();
            }
        }
    }
    impl Render for Shell {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .relative()
                .children(self.0.as_ref().map(|t| modal_shell(t, Self::cancel, window, cx)))
        }
    }

    #[gpui::test]
    fn escape_only_dismisses_current_idle_confirmation(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::init(
                cx,
                dsh_ui_prelude::Appearance::Dark,
                dsh_ui_prelude::Locale::En,
            )
        });
        let (shell, cx) = cx.add_window_view(|window, cx| {
            let scope = fixture(Some("plan"));
            let dialog =
                cx.new(|_| Dialog::new(Mode::Remove, Some(scope.opened.trees[0].clone()), "en"));
            let focus = cx.focus_handle();
            focus.focus(window);
            Shell(Some(Transfer {
                dialog,
                scope,
                focus,
                restore: None,
                submitting: false,
            }))
        });
        cx.simulate_resize(gpui::size(px(700.), px(480.)));
        cx.run_until_parked();
        shell.update(cx, |shell, cx| {
            let dialog = &shell.0.as_ref().unwrap().dialog;
            assert!(!close_allowed(
                dialog.entity_id(),
                cx.entity().entity_id(),
                false
            ));
            dialog.update(cx, |v, cx| {
                v.state.busy = true;
                cx.notify();
            });
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        shell.update(cx, |shell, cx| {
            shell.0.as_ref().unwrap().dialog.update(cx, |v, cx| {
                v.state.busy = false;
                cx.notify();
            });
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        shell.update(cx, |shell, _| assert!(shell.0.is_none()));
    }
}
