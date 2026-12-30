use super::*;
use gpui::{KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, point, size};

mod list_baseline;

/// A task an agent made, before its first run.
fn task(id: &str) -> ScheduleCatalogEntry {
    serde_json::from_value(json!({
        "id": id, "kind": "rrule", "title": "Morning summary", "prompt": "Summarize the news",
        "rrule": "DTSTART;TZID=Asia/Calcutta:20990105T090000\nRRULE:FREQ=DAILY",
        "scheduledAt": "2099-01-05T03:30:00.000Z",
        "target": {
            "kind": "new_once", "sessionId": "session-later",
            "create": { "cwd": "/work", "agentPreset": "standard" },
        },
        "involvedSessionIds": ["session-later"], "status": "active",
        "createdAt": "2098-01-01T00:00:00.000Z", "updatedAt": "2098-01-01T00:00:01.000Z",
    }))
    .unwrap()
}

/// The page with tasks "one" and "two", the first of them open.
fn page(cx: &mut TestAppContext) -> (Entity<AutomationPage>, &mut VisualTestContext) {
    cx.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
    let (page, cx) = cx.add_window_view(|window, cx| AutomationPage::new(Vec::new(), window, cx));
    cx.simulate_resize(size(px(1000.0), px(860.0)));
    cx.run_until_parked();
    page.update(cx, |page, cx| {
        page.records = vec![task("one"), task("two")];
        page.state = CatalogState::Ready;
        page.open_task("one".to_owned(), cx);
    });
    cx.run_until_parked();
    (page, cx)
}

fn open_menu(page: &Entity<AutomationPage>, cx: &mut VisualTestContext) {
    page.update(cx, |page, cx| {
        page.detail.as_mut().unwrap().menu = true;
        cx.notify();
    });
    cx.run_until_parked();
}

fn retitle(page: &Entity<AutomationPage>, title: &str, cx: &mut VisualTestContext) {
    let title = title.to_owned();
    page.update(cx, |page, cx| {
        page.detail_apply(TaskEditorGesture::Title(title), cx)
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_actions_menu_is_walked_with_the_keys(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    cx.update(|window, cx| {
        let search = page.read(cx).search_input.focus_handle(cx);
        search.focus(window);
    });
    open_menu(&page, cx);
    let marked = |cx: &mut VisualTestContext| page.read_with(cx, |page, _| page.marked_action());
    assert_eq!(marked(cx), None);
    cx.simulate_keystrokes("down");
    assert_eq!(marked(cx), Some(MenuAction::Run));
    cx.simulate_keystrokes("down");
    assert_eq!(marked(cx), Some(MenuAction::Delete));
    cx.simulate_keystrokes("down");
    assert_eq!(marked(cx), Some(MenuAction::Run), "the rows go round");
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        let page = page.read(cx);
        assert!(page.menu_actions().is_empty());
        assert!(
            page.search_input.focus_handle(cx).is_focused(window),
            "the keyboard goes back"
        );
    });
    open_menu(&page, cx);
    cx.simulate_keystrokes("up enter");
    // Letting go of Enter must not press the dialog's focused button.
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    page.read_with(cx, |page, _| {
        assert_eq!(page.delete_confirm.as_deref(), Some("one"));
        assert!(page.menu_actions().is_empty());
    });
}

#[gpui::test]
fn a_deletion_is_confirmed_first(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let ask = |cx: &mut VisualTestContext| {
        open_menu(&page, cx);
        page.update(cx, |page, cx| page.pick(MenuAction::Delete, cx));
        cx.run_until_parked();
        assert!(asked(&page, cx));
    };
    fn asked(page: &Entity<AutomationPage>, cx: &mut VisualTestContext) -> bool {
        page.read_with(cx, |page, _| page.delete_confirm.is_some())
    }
    let deleting = |cx: &mut VisualTestContext| {
        page.read_with(cx, |page, _| {
            page.detail.as_ref().unwrap().pending == Some(DetailAction::Delete)
        })
    };
    // Enter is on Cancel at first.
    for cancel in ["enter", "escape", "tab tab enter"] {
        ask(cx);
        cx.simulate_keystrokes(cancel);
        cx.run_until_parked();
        assert!(!asked(&page, cx) && !deleting(cx), "{cancel}");
    }
    ask(cx);
    cx.simulate_click(point(px(8.0), px(8.0)), gpui::Modifiers::default());
    assert!(!asked(&page, cx) && !deleting(cx), "a press outside");
    ask(cx);
    cx.simulate_keystrokes("tab enter");
    cx.run_until_parked();
    assert!(!asked(&page, cx) && deleting(cx));
    page.update(cx, |page, cx| {
        let answer = json!({ "id": "one", "deleted": true });
        page.edit_answered("one", DetailAction::Delete, Ok(answer), cx);
        assert!(page.detail.is_none() && page.task("one").is_none() && page.task("two").is_some());
    });
}

#[gpui::test]
fn unsaved_edits_hold_the_actions_and_stay_with_their_task(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    retitle(&page, "Evening summary", cx);
    page.update(cx, |page, cx| {
        let state = page.detail_state().unwrap();
        assert!(state.save && state.discard && !state.delete && !state.run && !state.toggle);
        page.detail.as_mut().unwrap().menu = true;
        page.pick(MenuAction::Delete, cx);
        assert_eq!(page.delete_confirm, None, "a held row does nothing");
        page.open_task("two".to_owned(), cx);
        assert!(page.detail_state().unwrap().delete);
        page.open_task("one".to_owned(), cx);
        assert_eq!(page.detail_draft().unwrap().title, "Evening summary");
        page.discard_detail(cx);
        assert_eq!(page.detail_draft().unwrap().title, "Morning summary");
        assert!(page.detail_state().unwrap().delete);
    });
}

#[gpui::test]
fn edits_of_a_removed_task_stay_until_they_are_discarded(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    retitle(&page, "Evening summary", cx);
    page.update(cx, |page, cx| {
        page.records.clear();
        page.drop_removed();
        assert!(page.detail_state().unwrap().missing);
        assert_eq!(page.detail_draft().unwrap().title, "Evening summary");
        page.discard_detail(cx);
        assert!(page.detail.is_none());

        page.records = vec![task("one")];
        page.open_task("one".to_owned(), cx);
        page.records.clear();
        page.drop_removed();
        assert!(
            page.detail.is_none(),
            "without edits the detail closes at once"
        );
    });
}

#[gpui::test]
fn an_answer_does_not_reach_another_task(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update(cx, |page, cx| {
        page.toggle_active(cx);
        assert_eq!(
            page.detail.as_ref().unwrap().pending,
            Some(DetailAction::Toggle)
        );
        page.open_task("two".to_owned(), cx);
        let failure = || Err(transport::UnaryFailure::Transport("gone".into()));
        page.edit_answered("one", DetailAction::Toggle, failure(), cx);
        assert_eq!(page.detail.as_ref().unwrap().failure, None);
        page.edit_answered("two", DetailAction::Toggle, failure(), cx);
        assert_eq!(
            page.detail.as_ref().unwrap().failure,
            Some("host.saveError")
        );
    });
}

#[gpui::test]
fn a_saved_task_shows_at_once_and_a_refused_one_keeps_its_edits(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    retitle(&page, "Evening summary", cx);
    page.update(cx, |page, cx| {
        page.save_detail(cx);
        assert!(page.detail_state().unwrap().busy);
        page.detail_apply(TaskEditorGesture::Title("Late".into()), cx);
        assert_eq!(
            page.detail_draft().unwrap().title,
            "Evening summary",
            "locked while it is saved"
        );
        let refused =
            json!({ "code": "schedule/input-invalid", "details": { "code": "not_future" } });
        page.edit_answered(
            "one",
            DetailAction::Save,
            Err(transport::UnaryFailure::Remote(refused)),
            cx,
        );
        let state = page.detail_state().unwrap();
        assert!(state.save && state.discard && state.failure == Some("host.notFuture"));

        page.save_detail(cx);
        let conflict = json!({ "id": "one", "code": "schedule_conflict" });
        page.edit_answered("one", DetailAction::Save, Ok(conflict), cx);
        assert!(!page.detail_state().unwrap().save && page.detail_state().unwrap().reapply);
        page.reapply_detail(cx);
        page.save_detail(cx);
        let mut saved = serde_json::to_value(task("one")).unwrap();
        saved["title"] = json!("Evening summary");
        page.edit_answered("one", DetailAction::Save, Ok(saved), cx);
        let state = page.detail_state().unwrap();
        assert!(!state.dirty && !state.save && !state.discard && state.failure.is_none());
        assert_eq!(page.task("one").unwrap().title(), "Evening summary");
    });
}

/// Every line the page can report about a task is in the copy.
#[gpui::test]
fn failures_have_their_own_text(cx: &mut TestAppContext) {
    let (_, cx) = page(cx);
    cx.update(|_, cx| {
        let t = copy(cx);
        for key in [
            "host.saveError",
            "host.runError",
            "host.createError",
            "host.notFuture",
            "host.invalidRule",
            "list.error",
            "list.retry",
            "host.reapply",
            CONFLICT,
            MISSING,
            EXECUTION_PENDING,
        ] {
            assert_ne!(t.t_key(key, None), key);
        }
    });
}

/// The heading stands below the strip of the macOS window buttons.
#[cfg(target_os = "macos")]
#[gpui::test]
fn the_new_button_stands_below_the_window_buttons(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update(cx, |page, cx| page.gesture(TaskManagerGesture::CloseDetails, cx));
    cx.run_until_parked();
    let asked = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = asked.clone();
    cx.update(|_, cx| {
        cx.subscribe(&page, move |_, event: &AutomationEvent, _| {
            seen.set(seen.get() || matches!(event, AutomationEvent::StartSession(_)));
        })
        .detach();
    });
    cx.simulate_click(point(px(900.0), px(92.0)), gpui::Modifiers::default());
    assert!(asked.get());
}

#[gpui::test]
fn a_task_names_its_workspace_by_id(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let workspaces = vec![("w-work".to_owned(), "/work".to_owned(), "Work".to_owned())];
    page.update(cx, |page, cx| {
        page.set_workspaces(workspaces, true, cx);
        // The task's folder is already shown as this Workspace.
        page.detail_apply(TaskEditorGesture::Project("w-work".to_owned()), cx);
        assert!(!page.detail_state().unwrap().dirty);
        page.set_workspaces(vec![("w-other".to_owned(), "/other".to_owned(), "Other".to_owned())], true, cx);
        page.detail_apply(TaskEditorGesture::Project("w-other".to_owned()), cx);
        let draft = page.detail_draft().unwrap();
        assert_eq!(draft.workspace_id, "w-other");
        assert!(page.detail_state().unwrap().dirty);
    });
}
