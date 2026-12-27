//! The changes of a Session's own checkout: their reads, the header that names
//! what they are compared with, and the choice between their scopes.

use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_experimental_client_ui_forge::units::u044::types::ForgeLocalDiff;
use dsh_experimental_client_ui_forge::units::u048a::file_tree::{
    changed_file_tree, files_in_tree_order,
};
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use serde_json::json;
use std::collections::HashMap;
use std::rc::Rc;

use super::toolbar::Open;
use super::{ChangesView, Chosen, Data};
use crate::app::forge_panel::{ForgeCopy, Scope, Source, unary};
use crate::app::menu;

/// The scopes in the order of their menu; the last one stands apart.
const SCOPES: [Scope; 4] = [
    Scope::Uncommitted,
    Scope::Unstaged,
    Scope::Staged,
    Scope::Branch,
];

impl ChangesView {
    /// The scope of the shown local changes.
    pub(super) fn scope(&self) -> Option<Scope> {
        match self.source {
            Source::Local(scope) => Some(scope),
            Source::Change(_) => None,
        }
    }

    /// Show the changes of one scope, whatever commits showed before.
    pub(super) fn choose_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        self.open = None;
        if scope != Scope::Branch
            && self
                .head
                .as_ref()
                .is_some_and(|head| head.worktree.is_none())
        {
            cx.notify();
            return;
        }
        if self.source != Source::Local(scope) {
            self.source = Source::Local(scope);
            self.commits.anchor = None;
            self.choose_commits(Chosen::All, cx);
        }
        cx.notify();
    }

    /// Read the files of `scope` unless they were read in the state the
    /// checkout is in now.
    pub(super) fn sync_local(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let Some(session) = &self.session else {
            return;
        };
        if !session.known {
            return;
        }
        let local = session.local.clone();
        let id = session.id.clone();
        let head = self.head.as_ref().map(|head| head.r#ref.clone());
        let base = if scope == Scope::Branch {
            self.base.as_ref().map(|base| base.r#ref.clone())
        } else {
            None
        };
        if scope == Scope::Branch {
            let commit = self
                .checkout(cx)
                .and_then(|checkout| checkout.commit.clone());
            let args = json!({"sessionId": id, "head": &head, "base": &base});
            let revision = format!(
                "{}\n{}\n{}\n{local}",
                head.as_deref().unwrap_or_default(),
                base.as_deref().unwrap_or_default(),
                commit.unwrap_or_default()
            );
            self.read_commits(&revision, ("forgePanel/localCommits", args), cx);
        }
        let key = self.data_key();
        let read = format!("{key}\n{}\n{local}", self.attempt);
        if self.running.as_ref().or(self.finished.as_ref()) == Some(&read) {
            return;
        }
        self.running = Some(read.clone());
        let commits = self.commits.chosen.shown();
        let wire = scope.wire_with(
            head.as_deref(),
            base.as_deref(),
            self.commits.chosen.range(),
        );
        let args = json!({"sessionId": id, "scope": wire});
        cx.spawn(async move |this, cx| {
            let result = unary::<ForgeLocalDiff>("forgePanel/localDiff", args).await;
            let result = result.map(|diff| {
                let data = Data {
                    lens_version: super::filters::version(&diff.files),
                    key: key.clone(),
                    commits,
                    files: files_in_tree_order(&changed_file_tree(&diff.files))
                        .into_iter()
                        .map(Rc::new)
                        .collect(),
                    ahead: 0,
                    head_sha: None,
                    urls: HashMap::new(),
                    base: diff.base,
                    worktree: diff.worktree,
                    omitted: diff.omitted,
                };
                (data, None)
            });
            let _ = this.update(cx, |view, cx| {
                if view.running.as_ref() == Some(&read) {
                    view.received(read, key, 0.0, result, cx);
                }
            });
        })
        .detach();
    }

    /// Identity of the local comparison for the marks this app keeps.
    pub(super) fn local_marks_key(&self, scope: Scope) -> String {
        let base = if scope == Scope::Branch {
            self.base_ref()
        } else {
            None
        };
        let commits = self.commits.chosen.wire();
        match self.head_ref() {
            Some(head) => json!(["local", scope.encode(), base, commits, head]).to_string(),
            None => json!(["local", scope.encode(), base, commits]).to_string(),
        }
    }

    /// What the local changes are compared with: the head picker, and for the
    /// `branch` scope the base picker. A change request can be started here
    /// on the Session's own checkout when it has a repository and no open
    /// request on its branch.
    pub(super) fn local_header(
        &self,
        scope: Scope,
        width: f32,
        copy: ForgeCopy,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let middle = if scope == Scope::Branch {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .flex_none()
                        .text_color(p.alias_label_tertiary)
                        .child("→"),
                )
                .child(self.base_picker(copy, width, window, cx))
                .into_any_element()
        } else {
            let note = copy.t(scope.note_key().unwrap_or_default());
            div()
                .id("changes-scope-note")
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(11.0))
                .text_color(p.alias_label_tertiary)
                .child(truncated(note.clone()))
                .child(
                    hint("changes-scope-note-tip", note, Side::Bottom)
                        .delay(500)
                        .max_width(360.0),
                )
                .into_any_element()
        };
        let view = cx.weak_entity();
        let create = self.creatable(cx).then(|| {
            let press: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)> = Rc::new(move |_, cx| {
                let _ = view.update(cx, |_, cx| {
                    cx.emit(super::ChangesEvent::CreateChangeRequest)
                });
            });
            button(
                "changes-create-request",
                copy.t("changes.local.create"),
                ButtonVariant::Outline,
                ButtonSize::Sm,
                None,
                false,
                Some(press),
                cx,
            )
            .into_any_element()
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .min_h(px(44.0))
            .pl(px(14.0))
            .pr(px(8.0))
            .border_b(hairline())
            .border_color(p.alias_border_l3)
            .child(
                div().flex_none().child(
                    icon("branch-outline")
                        .size(15.0)
                        .color(p.alias_label_secondary),
                ),
            )
            .child(self.head_picker(copy, window, cx))
            .child(middle)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.0))
                    .children((scope == Scope::Branch).then(|| self.commit_trigger(copy, cx)))
                    .children(self.bulk_write(copy, cx))
                    .children(create),
            )
            .into_any_element()
    }

    /// The choice between the scopes, at the start of the toolbar.
    pub(super) fn scope_menu(
        &self,
        scope: Scope,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let content = (self.open == Some(Open::Scope)).then(|| {
            let rows = SCOPES.map(|choice| {
                let row = menu::choice(
                    choice.label_key(),
                    "",
                    copy.t(choice.label_key()),
                    choice == scope,
                    cx,
                )
                .on_click(cx.listener(move |view, _, _, cx| view.choose_scope(choice, cx)));
                let apart = (choice == Scope::Branch).then(|| menu::separator(cx));
                div().children(apart).child(row)
            });
            menu::surface(cx).children(rows).into_any_element()
        });
        let label = copy.t(scope.label_key());
        self.trigger(Open::Scope, label, true, false, false, content, cx)
            .flex_none()
            .into_any_element()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::host::Call;
    use super::super::{ChangesView, tests::shown};
    use super::*;
    use crate::app::changes_view::branches::BranchKind;
    use crate::app::changes_view::toolbar::Open;
    use crate::app::forge_panel::ForgePanel;
    use dsh_experimental_client_ui_forge::units::u044::types::{
        ForgeBaseBranch, ForgeBaseBranches,
    };
    use dsh_experimental_client_ui_forge::units::u048a::changes_store::ChangesHead;
    use dsh_experimental_client_ui_forge::units::u048a::review::{ReviewHead, ReviewSource};
    use gpui::{Entity, TestAppContext, VisualTestContext, WeakEntity};

    /// A view of a Session's own checkout. Its Session is not followed.
    fn local(cx: &mut TestAppContext) -> (Entity<ChangesView>, &mut VisualTestContext) {
        let (page, cx) = shown(cx, None);
        let file = page.read_with(cx, |page, _| page.shown[0].clone());
        let view = cx.update(|window, cx| {
            let panel = cx.new(|cx| ForgePanel::watch(String::new(), cx));
            let source = Source::Local(Scope::Branch);
            cx.new(|cx| {
                let hero = WeakEntity::new_invalid();
                let mut view = ChangesView::of_session(source, panel, hero, window, cx);
                let data = Data {
                    lens_version: String::new(),
                    key: view.data_key(),
                    commits: view.commits.chosen.shown(),
                    files: vec![file],
                    ahead: 0,
                    head_sha: None,
                    urls: HashMap::new(),
                    base: Some("main".into()),
                    worktree: None,
                    omitted: 0,
                };
                view.load(data, None);
                view
            })
        });
        (view, cx)
    }

    /// Lines of the checkout can be quoted, and say what they were compared
    /// with.
    #[gpui::test]
    fn local_lines_name_their_scope(cx: &mut TestAppContext) {
        let (view, cx) = local(cx);
        view.update(cx, |view, cx| {
            assert_eq!(
                view.review_source(),
                Some(ReviewSource::Local {
                    scope: "branch".into(),
                    base: Some("main".into()),
                    base_ref: None,
                    commits: None,
                    head: None,
                })
            );
            view.choose_scope(Scope::Staged, cx);
            assert_eq!(view.source(), &Source::Local(Scope::Staged));
            assert!(view.review_source().is_none(), "nothing of it was read");
        });
    }

    /// A local review source names the chosen head's worktree, its ref identity
    /// and the chosen base ref.
    #[gpui::test]
    fn local_review_source_records_head_and_base_ref(cx: &mut TestAppContext) {
        let (view, cx) = local(cx);
        view.update(cx, |view, _| {
            view.head = Some(head("refs/heads/topic", "topic", Some("/repo/topic")));
            view.base = Some(branch("refs/heads/main", "main"));
            let key = view.data_key();
            if let Some(data) = view.data.as_mut() {
                data.key = key;
                data.base = Some("origin/main".into());
                data.worktree = Some("/repo/topic".into());
            }
            assert_eq!(
                view.review_source(),
                Some(ReviewSource::Local {
                    scope: "branch".into(),
                    base: Some("origin/main".into()),
                    base_ref: Some("refs/heads/main".into()),
                    commits: None,
                    head: Some(ReviewHead {
                        key: "refs/heads/topic".into(),
                        name: "topic".into(),
                        root: Some("/repo/topic".into()),
                    }),
                })
            );
            assert!(
                view.local_marks_key(Scope::Branch)
                    .contains("refs/heads/topic")
            );
            assert!(
                view.local_marks_key(Scope::Branch)
                    .contains("refs/heads/main")
            );
        });
    }

    /// The same call goes to the page's method, or to the Session's with its id.
    #[gpui::test]
    fn calls_follow_the_place_of_the_view(cx: &mut TestAppContext) {
        let (page, cx) = shown(cx, None);
        page.read_with(cx, |page, _| {
            let (method, args) = page.remote(Call::Threads, json!({"url": "u"}));
            assert_eq!(method, "forgePanel/reviewThreads");
            assert_eq!(args, json!({"url": "u"}));
        });
    }

    #[gpui::test]
    fn a_session_is_named_in_its_calls(cx: &mut TestAppContext) {
        let (view, cx) = local(cx);
        view.update(cx, |view, _| {
            view.head = Some(head("refs/heads/topic", "topic", Some("/repo/topic")));
            view.base = Some(branch("refs/remotes/origin/main", "origin/main"));
        });
        view.read_with(cx, |view, _| {
            let (method, args) = view.remote(Call::Threads, json!({"url": "u"}));
            assert_eq!(method, "forgePanel/changeRequestReview");
            assert_eq!(args, json!({"url": "u", "sessionId": ""}));
            let (method, args) = view.text_request("a.rs").unwrap();
            assert_eq!(method, "forgePanel/localText");
            let scope = json!({
                "kind": "branch",
                "head": "refs/heads/topic",
                "base": "refs/remotes/origin/main",
                "commits": null,
            });
            assert_eq!(args["scope"], scope);
        });
    }

    /// A drawable view of a Session's own checkout in its own test window.
    pub(in super::super) fn local_window(
        cx: &mut TestAppContext,
    ) -> (Entity<ChangesView>, &mut VisualTestContext) {
        window_with_head(cx, None)
    }

    fn window_with_head(
        cx: &mut TestAppContext,
        initial: Option<ChangesHead>,
    ) -> (Entity<ChangesView>, &mut VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (view, cx) = cx.add_window_view(|window, cx| {
            let panel = cx.new(|cx| ForgePanel::watch(String::new(), cx));
            let mut view = ChangesView::of_session(
                Source::Local(Scope::Branch),
                panel,
                WeakEntity::new_invalid(),
                window,
                cx,
            );
            view.head = initial;
            let data = Data {
                lens_version: String::new(),
                key: view.data_key(),
                commits: view.commits.chosen.shown(),
                files: vec![std::rc::Rc::new(super::super::model::tests::file())],
                ahead: 0,
                head_sha: None,
                urls: HashMap::new(),
                base: Some("main".into()),
                worktree: None,
                omitted: 0,
            };
            view.load(data, None);
            view
        });
        cx.simulate_resize(gpui::size(px(900.0), px(700.0)));
        (view, cx)
    }

    fn head(reference: &str, name: &str, worktree: Option<&str>) -> ChangesHead {
        ChangesHead {
            r#ref: reference.into(),
            name: name.into(),
            worktree: worktree.map(str::to_owned),
        }
    }

    fn branch(reference: &str, name: &str) -> ForgeBaseBranch {
        ForgeBaseBranch {
            r#ref: reference.into(),
            name: name.into(),
            worktree: None,
        }
    }

    fn range(from: &str, to: &str) -> crate::app::forge_panel::model::CommitRange {
        crate::app::forge_panel::model::CommitRange {
            from: from.into(),
            to: to.into(),
        }
    }

    /// Choosing a head clears the base and commits and returns to `branch`
    /// when no worktree has the head; choosing a base clears commits.
    #[gpui::test]
    fn branch_choices_reset_dependent_choices(cx: &mut TestAppContext) {
        let (view, cx) = local(cx);
        view.update(cx, |view, cx| {
            view.base = Some(branch("refs/remotes/origin/main", "origin/main"));
            view.commits.chosen = Chosen::Range(range("a", "b"));
            view.head = Some(head("refs/heads/old", "old", Some("/wt")));
            view.source = Source::Local(Scope::Unstaged);
            view.choose_head(Some(head("refs/heads/topic", "topic", None)), cx);
            assert_eq!(view.head.as_ref().unwrap().name, "topic");
            assert!(view.base.is_none());
            assert_eq!(view.commits.chosen, Chosen::All);
            assert_eq!(view.source, Source::Local(Scope::Branch));

            view.commits.chosen = Chosen::Range(range("a", "b"));
            view.choose_base(Some(branch("refs/heads/main", "main")), cx);
            assert_eq!(view.base.as_ref().unwrap().name, "main");
            assert_eq!(view.commits.chosen, Chosen::All);

            view.choose_scope(Scope::Unstaged, cx);
            assert_eq!(view.source, Source::Local(Scope::Branch));
            view.choose_head(None, cx);
            view.choose_scope(Scope::Unstaged, cx);
            view.commits.chosen = Chosen::Range(range("a", "b"));
            view.choose_head(Some(head("refs/heads/wt", "wt", Some("/wt"))), cx);
            assert_eq!(view.source, Source::Local(Scope::Unstaged));
            assert!(view.base.is_none());
            assert_eq!(view.commits.chosen, Chosen::All);
        });
    }

    /// A diff whose worktree differs updates the chosen head; a missing
    /// worktree drops the data and falls back to the branch's commits.
    #[gpui::test]
    fn missing_or_moved_worktree_updates_the_chosen_head(cx: &mut TestAppContext) {
        let (view, cx) = local(cx);
        view.update(cx, |view, cx| {
            view.head = Some(head("refs/heads/topic", "topic", Some("/old")));
            let mut data = Data {
                lens_version: String::new(),
                key: view.data_key(),
                commits: view.commits.chosen.shown(),
                files: Vec::new(),
                ahead: 0,
                head_sha: None,
                urls: HashMap::new(),
                base: None,
                worktree: Some("/new".into()),
                omitted: 0,
            };
            assert!(!view.shown_head_changed(&data));
            assert_eq!(
                view.head.as_ref().unwrap().worktree.as_deref(),
                Some("/new")
            );
            view.source = Source::Local(Scope::Unstaged);
            data.worktree = None;
            view.load(data, None);
            assert!(view.data.is_some());
            view.received(
                "read".into(),
                view.data_key(),
                0.0,
                Err(crate::app::forge_panel::ReadFailure {
                    code: Some("forgePanel/no-working-tree".into()),
                    message: "gone".into(),
                }),
                cx,
            );
            assert!(view.data.is_none());
            assert_eq!(view.source, Source::Local(Scope::Branch));
            assert_eq!(view.head.as_ref().unwrap().worktree, None);
            assert!(view.failure.is_none());
        });
    }

    /// Failures of a chosen base or head name that branch and offer the
    /// recovery action the original uses.
    #[gpui::test]
    fn branch_failures_name_the_choice(cx: &mut TestAppContext) {
        let (view, cx) = local(cx);
        view.update(cx, |view, _| {
            let copy = ForgeCopy::new(dsh_ui_prelude::Locale::En);
            view.base = Some(branch("refs/heads/main", "main"));
            view.failure = Some((
                view.data_key(),
                crate::app::forge_panel::model::ChangesFailure::BaseMissing,
            ));
            assert!(view.base_failed());
            assert!(!view.head_missing());
            assert_eq!(
                view.failure_text(
                    crate::app::forge_panel::model::ChangesFailure::BaseMissing,
                    copy
                ),
                "The base branch main was not found; it may have been deleted"
            );
            assert_eq!(
                view.failure_text(
                    crate::app::forge_panel::model::ChangesFailure::NoForkPoint,
                    copy
                ),
                "main shares no history with HEAD"
            );
            view.base = None;
            view.head = Some(head("refs/heads/gone", "gone", None));
            view.failure = Some((
                view.data_key(),
                crate::app::forge_panel::model::ChangesFailure::HeadMissing,
            ));
            assert!(view.head_missing());
            assert!(!view.base_failed());
            assert_eq!(
                view.failure_text(
                    crate::app::forge_panel::model::ChangesFailure::HeadMissing,
                    copy
                ),
                "gone was not found; it may have been deleted"
            );
        });
    }

    /// The create button only shows on the own checkout with a repository and
    /// no open change request whose head is the checked-out branch.
    #[gpui::test]
    fn create_change_request_follows_repository_and_open_requests(cx: &mut TestAppContext) {
        let (view, cx) = local(cx);
        view.update(cx, |view, cx| {
            assert!(!view.creatable(cx), "no repository state yet");
            let state: crate::app::forge_panel::model::PanelState = serde_json::from_value(
                json!({
                    "directory": "/repo",
                    "checkout": {
                        "state": "ready",
                        "checkout": {
                            "root": "/repo",
                            "branch": "feature",
                            "linked": false,
                            "commit": "abc1234",
                        },
                    },
                    "repository": {
                        "forge": "github",
                        "host": "github.com",
                        "owner": "o",
                        "name": "r",
                    },
                }),
            )
            .unwrap();
            let panel = view.session.as_ref().unwrap().panel.clone();
            panel.update(cx, |panel, _| panel.state = Some(state));
            assert!(view.creatable(cx));
            let mut with_open: crate::app::forge_panel::model::PanelState =
                serde_json::from_value(json!({
                    "directory": "/repo",
                    "checkout": {
                        "state": "ready",
                        "checkout": {"root": "/repo", "branch": "feature", "linked": false, "commit": "abc"},
                    },
                    "repository": {"forge": "github", "host": "github.com", "owner": "o", "name": "r"},
                    "changeRequests": [{
                        "url": "https://github.com/o/r/pull/7",
                        "snapshot": {
                            "url": "https://github.com/o/r/pull/7",
                            "title": "Open",
                            "state": "open",
                            "mergeability": "mergeable",
                            "headBranch": "feature",
                        },
                    }],
                }))
                .unwrap();
            panel.update(cx, |panel, _| panel.state = Some(with_open.clone()));
            assert!(!view.creatable(cx), "an open request is already bound");
            with_open.change_requests.clear();
            panel.update(cx, |panel, _| panel.state = Some(with_open));
            assert!(view.creatable(cx));
            view.head = Some(head("refs/heads/topic", "topic", None));
            assert!(!view.creatable(cx), "not the own checkout");
        });
    }

    // GPUI retains debug bounds across frames. Check absence on a fresh window.
    #[gpui::test]
    fn committed_head_hides_scope_menu(cx: &mut TestAppContext) {
        let (_view, cx) = window_with_head(cx, Some(head("refs/heads/topic", "topic", None)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("changes-head-trigger").is_some());
        assert!(cx.debug_bounds("changes-menu-scope").is_none());
    }

    #[gpui::test]
    fn checkout_and_worktree_show_scope_menu(cx: &mut TestAppContext) {
        let (view, cx) = local_window(cx);
        cx.run_until_parked();
        assert!(cx.debug_bounds("changes-menu-scope").is_some());
        view.update(cx, |view, cx| {
            view.choose_head(
                Some(head("refs/heads/topic", "topic", Some("/repo/topic"))),
                cx,
            )
        });
        cx.run_until_parked();
        let button = cx.debug_bounds("changes-menu-scope").unwrap();
        cx.simulate_click(button.center(), gpui::Modifiers::default());
        view.read_with(cx, |view, _| assert!(view.open == Some(Open::Scope)));
    }

    /// The base picker draws the automatic choice and branch groups, and
    /// choosing a branch clears the selected commits.
    #[gpui::test]
    fn base_picker_draws_and_chooses_a_branch(cx: &mut TestAppContext) {
        let (view, cx) = local_window(cx);
        view.update_in(cx, |view, window, cx| {
            view.head = Some(head("refs/heads/topic", "topic", Some("/repo/topic")));
            view.commits.chosen = Chosen::Range(range("a", "b"));
            view.toggle_branch_menu(BranchKind::Base, window, cx);
            assert_eq!(view.open, Some(Open::Base));
            let listing: ForgeBaseBranches = serde_json::from_value(json!({
                "automatic": {"name": "origin/main", "worktree": false},
                "remote": [
                    {"ref": "refs/remotes/origin/main", "name": "origin/main"},
                    {"ref": "refs/remotes/origin/next", "name": "origin/next"}
                ],
                "local": [{"ref": "refs/heads/main", "name": "main"}],
            }))
            .unwrap();
            view.base_menu.as_mut().unwrap().listing = Some(Ok(listing));
        });
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("changes-base-option-default").is_some(),
            "the automatic base row is drawn"
        );
        // The automatic fork point of a host default branch is the same
        // comparison, so the remote row with its name is left out.
        assert!(
            cx.debug_bounds("changes-base-option-refs/remotes/origin/main")
                .is_none()
        );
        let row = cx
            .debug_bounds("changes-base-option-refs/heads/main")
            .expect("the local base row is drawn");
        cx.simulate_click(row.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        view.update(cx, |view, _| {
            let chosen = view.base.as_ref().expect("the base was chosen");
            assert_eq!(chosen.name, "main");
            assert_eq!(view.commits.chosen, Chosen::All);
            assert!(view.base_menu.is_none());
        });
    }

    /// The head picker draws its searchable grouped rows and choosing one
    /// switches the local scope.
    #[gpui::test]
    fn head_picker_draws_and_chooses_a_branch(cx: &mut TestAppContext) {
        let (view, cx) = local_window(cx);
        view.update_in(cx, |view, window, cx| {
            view.toggle_branch_menu(BranchKind::Head, window, cx);
            assert_eq!(view.open, Some(Open::Head));
            let listing: ForgeBaseBranches = serde_json::from_value(json!({
                "automatic": null,
                "remote": [{"ref": "refs/remotes/origin/main", "name": "origin/main"}],
                "local": [{
                    "ref": "refs/heads/topic",
                    "name": "topic",
                    "worktree": "/repo/topic"
                }],
            }))
            .unwrap();
            view.head_menu.as_mut().unwrap().listing = Some(Ok(listing));
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("changes-head-trigger").is_some());
        assert!(
            cx.debug_bounds("changes-branch-menu").is_some(),
            "the open picker menu is drawn"
        );
        assert!(
            cx.debug_bounds("changes-branch-loading").is_none(),
            "listing arrived"
        );
        assert!(
            cx.debug_bounds("changes-branch-empty").is_none(),
            "matching branches are shown"
        );
        assert!(
            cx.debug_bounds("changes-head-option-default").is_some(),
            "the own-checkout row is drawn"
        );
        let row = cx
            .debug_bounds("changes-head-option-refs/heads/topic")
            .expect("the local branch row is drawn");
        cx.simulate_click(row.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        view.update(cx, |view, _| {
            let chosen = view.head.as_ref().expect("the branch was chosen");
            assert_eq!(chosen.name, "topic");
            assert_eq!(chosen.worktree.as_deref(), Some("/repo/topic"));
            assert!(view.base.is_none());
            assert_eq!(view.commits.chosen, Chosen::All);
            assert!(view.head_menu.is_none());
        });
    }
}
