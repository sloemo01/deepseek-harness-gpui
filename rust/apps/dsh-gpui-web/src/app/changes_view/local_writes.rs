//! Local index edits and the one destructive action, from local-writes.ts.
use super::*;
use crate::app::{
    forge_panel::{ForgeCopy, Scope},
    menu,
};
use dsh_client_ui_primitives::units::{
    u131a::render::{ModalProps, ModalTone, modal},
    u146c::atoms::{ButtonSize, ButtonVariant, button},
};
use dsh_experimental_client_ui_forge::units::u044::types::ForgeDiffStatus;
use dsh_ui_prelude::hint::{Side, hint};
use gpui::{AnyElement, anchored, deferred, point};

#[derive(Default)]
pub(super) struct LocalWrites {
    pub(super) hover: Option<SharedString>,
    pub(super) asked: Option<Rc<ForgeDiffFile>>,
    pending: Option<Edit>,
    #[cfg(test)]
    sent: Vec<Value>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Stage,
    Unstage,
    Restore,
}
use Kind::*;

fn restorable(file: &ForgeDiffFile) -> bool {
    !file.submodule
        && (file.untracked
            || matches!(
                file.status,
                ForgeDiffStatus::Modified | ForgeDiffStatus::Deleted
            ))
}

fn paths(files: &[Rc<ForgeDiffFile>]) -> Vec<String> {
    files
        .iter()
        .flat_map(|f| f.previous_path.iter().chain(std::iter::once(&f.path)))
        .cloned()
        .collect()
}

enum Edit {
    Files(Kind, Vec<Rc<ForgeDiffFile>>),
    Reindex(String, Vec<String>),
}
impl Edit {
    fn wire(&self) -> Value {
        match self {
            Self::Reindex(tree, paths) => json!({"kind":"reindex","tree":tree,"paths":paths}),
            Self::Files(Unstage, files) => json!({"kind":"unstage","paths":paths(files)}),
            Self::Files(kind, files) => {
                json!({"kind":if *kind==Stage {"stage"} else {"restore"},"files":files.iter().map(|f|json!({"path":f.path,"digest":f.digest})).collect::<Vec<_>>()})
            }
        }
    }
}

#[derive(serde::Deserialize)]
struct Receipt {
    undo: Option<String>,
}

fn refusal(code: Option<&str>) -> &'static str {
    match code {
        Some("forgePanel/local-stale") => "toast.writeStale",
        Some("forgePanel/local-path-replaced") => "toast.writeReplaced",
        _ => "toast.writeFailed",
    }
}

impl ChangesView {
    fn write_side(&self) -> Option<Kind> {
        self.session.as_ref()?;
        self.current()?;
        if self.head.is_some() {
            return None;
        }
        match self.scope()? {
            Scope::Unstaged => Some(Stage),
            Scope::Staged => Some(Unstage),
            _ => None,
        }
    }
    fn writing(&self) -> bool {
        self.attempt != self.attempted
            || self.local_writes.pending.is_some()
            || self.running.is_some()
            || self.local_writes.asked.is_some()
    }

    fn request_edit(&mut self, kind: Kind, files: Vec<Rc<ForgeDiffFile>>, cx: &mut Context<Self>) {
        if self.writing() || files.is_empty() {
            return;
        }
        if kind == Restore {
            if self.write_side() == Some(Stage) && restorable(&files[0]) {
                self.local_writes.asked = Some(files[0].clone());
                cx.notify();
            }
        } else {
            self.send_edit(Edit::Files(kind, files), cx);
        }
    }

    fn confirm_restore(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = self.local_writes.asked.take() {
            self.send_edit(Edit::Files(Restore, vec![file]), cx);
            cx.notify();
        }
    }

    fn send_edit(&mut self, edit: Edit, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        // Recheck at dispatch, including clicks queued before a redraw and
        // confirmations that stayed open across a checkout refresh.
        match &edit {
            Edit::Reindex(..) if self.writing() => {
                self.notice("toast.undoFailed", &[], false, cx);
                return;
            }
            Edit::Files(kind, files) => {
                let expected = if *kind == Unstage { Unstage } else { Stage };
                if self.writing()
                    || self.write_side() != Some(expected)
                    || files.is_empty()
                    || (*kind == Restore && (files.len() != 1 || !restorable(&files[0])))
                {
                    return;
                }
                let shown: HashSet<_> = self.shown.iter().map(Rc::as_ptr).collect();
                if files.iter().any(|f| !shown.contains(&Rc::as_ptr(f))) {
                    self.notice("toast.writeStale", &[], false, cx);
                    return;
                }
            }
            _ => {}
        }
        let args = json!({"sessionId":session.id,"write":edit.wire()});
        self.local_writes.pending = Some(edit);
        cx.notify();
        #[cfg(test)]
        self.local_writes.sent.push(args);
        #[cfg(not(test))]
        cx.spawn(async move |this, cx| {
            let result = unary::<Receipt>("forgePanel/localWrite", args).await;
            let _ = this.update(cx, |view, cx| view.edit_settled(result, cx));
        })
        .detach();
    }

    fn edit_settled(&mut self, result: Result<Receipt, ReadFailure>, cx: &mut Context<Self>) {
        let Some(edit) = self.local_writes.pending.take() else {
            return;
        };
        // Even a refusal can follow a partial write. Render starts the read
        // when visible; invalidate the previous snapshot immediately.
        self.attempt += 1;
        self.finished = None;
        self.running = None;
        cx.notify();
        let Edit::Files(kind, files) = edit else {
            if result.is_err() {
                self.notice("toast.undoFailed", &[], false, cx);
            }
            return;
        };
        let receipt = match result {
            Ok(r) => r,
            Err(error) => {
                self.notice(
                    refusal(error.code.as_deref()),
                    &[("message", &error.message)],
                    false,
                    cx,
                );
                return;
            }
        };
        let first = &files[0];
        let name = first.path.rsplit('/').next().unwrap_or_default();
        let label = match kind {
            Restore if first.untracked => "toast.fileDeleted",
            Restore => "toast.fileRestored",
            Stage if files.len() == 1 => "toast.staged",
            Stage => "toast.stagedMany",
            Unstage if files.len() == 1 => "toast.unstaged",
            Unstage => "toast.unstagedMany",
        };
        let text = forge_panel::copy(cx).t_with(
            label,
            &[("name", name), ("count", &files.len().to_string())],
        );
        if kind != Restore
            && let Some(tree) = receipt.undo
        {
            let paths = paths(&files);
            let view = cx.weak_entity();
            let undo = Undo::new(move |_, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.send_edit(Edit::Reindex(tree.clone(), paths.clone()), cx)
                });
            });
            cx.emit(ChangesEvent::Removed { text, undo });
        } else {
            cx.emit(ChangesEvent::Notice {
                text,
                success: true,
            });
        }
    }

    pub(super) fn bulk_write(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> Option<AnyElement> {
        let kind = self.write_side()?;
        let off = self.writing() || self.shown.is_empty();
        let label = copy.t(if kind == Stage {
            "diff.stageAll"
        } else {
            "diff.unstageAll"
        });
        let files = self.shown.clone();
        Some(
            button(
                "changes-bulk",
                label,
                ButtonVariant::Outline,
                ButtonSize::Sm,
                None,
                off,
                None,
                cx,
            )
            .debug_selector(|| "changes-bulk".into())
            .on_click(cx.listener(move |view, _, _, cx| view.request_edit(kind, files.clone(), cx)))
            .into_any_element(),
        )
    }

    fn actions(&self, file: &ForgeDiffFile) -> impl Iterator<Item = Kind> {
        let side = self.write_side();
        side.into_iter()
            .chain((side == Some(Stage) && restorable(file)).then_some(Restore))
    }
    pub(super) fn write_rows(
        &self,
        file: &Rc<ForgeDiffFile>,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        self.actions(file)
            .map(|kind| {
                let label = match kind {
                    Stage => "diff.stageFile",
                    Unstage => "diff.unstageFile",
                    Restore => "diff.restoreFileMenu",
                };
                let file = file.clone();
                menu::row(
                    label,
                    "",
                    copy.t(label),
                    vec![],
                    (!self.writing()).then_some(menu::Tone::Normal),
                    cx,
                )
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.close_menu(cx);
                    view.request_edit(kind, vec![file.clone()], cx);
                }))
                .into_any_element()
            })
            .collect()
    }
    pub(super) fn write_tools(
        &self,
        file: &Rc<ForgeDiffFile>,
        group: SharedString,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.write_side()?;
        if self.width.get() <= 380.0 && self.local_writes.hover.as_ref() != Some(&group) {
            return None;
        }
        let p = cx.theme().palette;
        let tools = self
            .actions(file)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|kind| {
                let (mark, label) = match kind {
                    Stage => ("+", "diff.stageFile"),
                    Unstage => ("−", "diff.unstageFile"),
                    Restore => ("↶", "diff.restoreFile"),
                };
                let id = format!("{group}-{label}");
                let file = file.clone();
                div()
                    .id(SharedString::from(id.clone()))
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(24.))
                    .text_size(px(16.))
                    .rounded(px(dsh_ui_prelude::metrics::radius::SM))
                    .when(self.writing(), |b| b.opacity(0.45))
                    .when(!self.writing(), |b| {
                        b.cursor_pointer()
                            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    })
                    .child(mark)
                    .child(hint(format!("{id}-tip"), copy.t(label), Side::Bottom).delay(500))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.request_edit(kind, vec![file.clone()], cx)
                    }))
            });
        Some(div().flex().flex_none().children(tools).into_any_element())
    }

    pub(super) fn restore_dialog(
        &self,
        copy: ForgeCopy,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let f = self.local_writes.asked.as_ref()?;
        let label = if f.untracked {
            "diff.restore.untracked"
        } else if f.status == ForgeDiffStatus::Deleted {
            "diff.restore.deleted"
        } else {
            "diff.restore.modified"
        };
        let view = cx.weak_entity();
        let close: Rc<dyn Fn(&mut Window, &mut gpui::App)> = Rc::new(move |_, cx| {
            let _ = view.update(cx, |view, cx| {
                view.local_writes.asked = None;
                cx.notify();
            });
        });
        let footer = div()
            .flex()
            .gap(px(8.))
            .child(button(
                "restore-cancel",
                copy.t("review.cancel"),
                ButtonVariant::Outline,
                ButtonSize::Md,
                None,
                false,
                Some(close.clone()),
                cx,
            ))
            .child(
                button(
                    "restore-confirm",
                    copy.t("diff.restore.confirm"),
                    ButtonVariant::Primary,
                    ButtonSize::Md,
                    None,
                    self.running.is_some(),
                    None,
                    cx,
                )
                .on_click(cx.listener(|view, _, _, cx| view.confirm_restore(cx))),
            );
        let props = ModalProps {
            title: copy.t("diff.restore.title").to_string(),
            tone: ModalTone::Warning,
            close_label: Some(copy.t("review.close").to_string()),
            ..Default::default()
        };
        let body = div().child(copy.t_with(label, &[("path", &f.path)]));
        let dialog = modal(
            &props,
            Some(body.into_any_element()),
            Some(footer.into_any_element()),
            close,
            cx,
        );
        let size = window.viewport_size();
        Some(
            deferred(
                anchored()
                    .position(point(px(0.), px(0.)))
                    .child(div().relative().w(size.width).h(size.height).child(dialog)),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::{local::tests::local_window, model::tests::file};
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    fn unstaged(cx: &mut TestAppContext) -> (Entity<ChangesView>, &mut VisualTestContext) {
        let (view, cx) = local_window(cx);
        view.update(cx, |v, cx| {
            v.source = Source::Local(Scope::Unstaged);
            let key = v.data_key();
            v.data.as_mut().unwrap().key = key;
            cx.notify();
        });
        cx.run_until_parked();
        (view, cx)
    }
    #[test]
    fn writes_protect_content_and_name_both_sides_of_a_rename() {
        let mut f = file();
        f.previous_path = Some("old.ts".into());
        f.digest = "seen".into();
        let files = vec![Rc::new(f)];
        assert_eq!(
            Edit::Files(Stage, files.clone()).wire(),
            json!({"kind":"stage","files":[{"path":"src/greet.ts","digest":"seen"}]})
        );
        assert_eq!(
            Edit::Files(Unstage, files.clone()).wire(),
            json!({"kind":"unstage","paths":["old.ts","src/greet.ts"]})
        );
        assert_eq!(
            Edit::Reindex("tree".into(), paths(&files)).wire(),
            json!({"kind":"reindex","tree":"tree","paths":["old.ts","src/greet.ts"]})
        );
    }
    #[test]
    fn restore_excludes_intent_to_add_and_submodules() {
        let mut f = file();
        assert!(restorable(&f));
        f.status = ForgeDiffStatus::Added;
        assert!(!restorable(&f));
        f.untracked = true;
        assert!(restorable(&f));
        f.submodule = true;
        assert!(!restorable(&f));
        assert_eq!(refusal(Some("forgePanel/local-stale")), "toast.writeStale");
        assert_eq!(
            refusal(Some("forgePanel/local-path-replaced")),
            "toast.writeReplaced"
        );
        assert_eq!(refusal(None), "toast.writeFailed");
    }
    #[gpui::test]
    fn restore_requires_confirmation_and_refusal_invalidates_the_diff(cx: &mut TestAppContext) {
        let (view, cx) = unstaged(cx);
        view.update_in(cx,|v,window,cx|{
            let files=v.shown.clone();
            v.request_edit(Restore,files.clone(),cx);
            assert!(v.restore_dialog(forge_panel::copy(cx),window,cx).is_some());
            assert!(v.escape(cx));
            v.confirm_restore(cx);
            assert!(v.local_writes.sent.is_empty());
            v.request_edit(Restore,files.clone(),cx);
            v.confirm_restore(cx);
            v.request_edit(Stage,files.clone(),cx);
            assert_eq!(v.local_writes.sent.len(),1);
            assert_eq!(v.local_writes.sent[0],json!({"sessionId":"","write":{"kind":"restore","files":[{"path":files[0].path,"digest":files[0].digest}]}}));
            let before=v.attempt;
            v.edit_settled(Err(ReadFailure{code:Some("forgePanel/local-stale".into()),message:"stale".into()}),cx);
            assert_eq!(v.attempt,before+1);
            v.request_edit(Stage,files,cx);
            assert_eq!(v.local_writes.sent.len(),1);
        });
    }
    #[gpui::test]
    fn stage_all_offers_undo_after_refresh(cx: &mut TestAppContext) {
        let (view, cx) = unstaged(cx);
        let undo = Rc::new(RefCell::new(None));
        let kept = undo.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event, _| {
                if let ChangesEvent::Removed { undo, .. } = event {
                    kept.replace(Some(undo.clone()));
                }
            })
            .detach()
        });
        let bulk = cx.debug_bounds("changes-bulk").unwrap();
        cx.simulate_click(bulk.center(), gpui::Modifiers::default());
        view.update(cx, |v, cx| {
            assert_eq!(v.local_writes.sent[0]["write"]["kind"], "stage");
            v.edit_settled(
                Ok(Receipt {
                    undo: Some("before".into()),
                }),
                cx,
            );
            assert!(v.writing());
            v.attempted = v.attempt;
        });
        cx.update(|window, cx| undo.take().unwrap().run(window, cx));
        view.read_with(cx, |v, _| {
            assert_eq!(
                v.local_writes.sent[1]["write"],
                json!({"kind":"reindex","tree":"before","paths":["src/greet.ts"]})
            )
        });
    }
    #[gpui::test]
    fn no_writes_for_other_heads_or_during_reads(cx: &mut TestAppContext) {
        let (view, cx) = unstaged(cx);
        view.update(cx, |v, cx| {
            v.running = Some("read".into());
            v.request_edit(Stage, v.shown.clone(), cx);
            v.running = None;
            v.head = Some(ChangesHead {
                r#ref: "topic".into(),
                name: "topic".into(),
                worktree: Some("/other".into()),
            });
            let key = v.data_key();
            v.data.as_mut().unwrap().key = key;
            assert!(v.bulk_write(forge_panel::copy(cx), cx).is_none());
            v.request_edit(Stage, v.shown.clone(), cx);
            assert!(v.local_writes.sent.is_empty());
        });
    }
}
