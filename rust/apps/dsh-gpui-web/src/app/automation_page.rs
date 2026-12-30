//! The Automation tasks page (oracle `ui-schedule` `TaskManagerPage` with its
//! `TaskDetail`): the Host task catalog with status filters and search, the
//! create menu, manual creation, and the selected task's detail with pause,
//! resume, run now, delete, rule editing and delivery records.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use dsh_client_ui_schedule::units::u148a::model::{
    CatalogStatus, ScheduleCatalogEntry, ScheduleDeliveryHistoryPage,
};
use dsh_client_ui_schedule::units::u148a::schedule_format::{format_available_at, next_run_parts};
use dsh_client_ui_schedule::units::u148a::task_record::{TaskView, task_session_id};
use dsh_client_ui_schedule::units::u148d::TaskManagerCopy;
use dsh_client_ui_schedule::units::u149a::delivery_history::DeliveryHistoryViewInput;
use dsh_client_ui_schedule::units::u149a::{
    CreateFlowGesture, DeliveryHistoryEffect, DeliveryHistoryEvent, DeliveryHistoryGesture,
    DeliveryHistoryReducer, DeliveryHistoryResult, DetailAction, DetailInput, DetailState,
    DraftTargetKind, ManualCreatePanelGesture, ProjectChoices, RemoteResult,
    ScheduleDeliveryHistoryMiss, StatusFilter, TaskEdit, TaskEditorDraft,
    TaskEditorGesture, TaskManagerGesture, WorkspaceChoiceInput, apply_clock_pick, apply_date_pick,
    change_frequency, change_target, create_request_from_draft, create_submission_ready,
    ended_count, manual_create_dirty, new_task_draft, page_inline_inset, project_choices,
    refusal_key, render_create_method_menu, render_delivery_history, render_manual_create_panel,
    render_task_editor_fields_with, render_task_manager_list_with_search, shown_draft, task_draft,
    task_draft_patch, task_name, toggle_weekday,
};
use dsh_client_ui_schedule::units::u149a::detail_state::{CONFLICT, EXECUTION_PENDING, MISSING};
use dsh_client_ui_schedule::units::u149b::task_menu::{WalkKey, walk_step};
use dsh_ui_prelude::{
    ActiveTheme, Elevation, FocusRing as _,
    composer::{ComposerInput, ComposerInputEvent, Draft},
    hint::{Side, hint},
    icons::icon,
    locale::Catalog,
    metrics::radius,
    scrollbar::Scrollbar,
};
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    FontWeight, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, ScrollHandle,
    SharedString, Styled, Subscription, Window, div, prelude::*, px, relative,
};
use serde_json::{Value, json};

use crate::transport;

mod editor;
mod workspace_target;
#[cfg(test)]
mod tests;

/// Requests the page hands to the shell.
pub(super) enum AutomationEvent {
    /// Start a new Session with this request in the draft.
    StartSession(String),
    /// Open a linked Session.
    OpenSession(String),
    /// Report how a deletion ended.
    Notice(Tone, String),
}

/// How a [`AutomationEvent::Notice`] is marked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Plain,
    Success,
    Warning,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CatalogState {
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailTab {
    Rule,
    Records,
}

/// The selected task's view and its running action.
struct Detail {
    id: String,
    tab: DetailTab,
    menu: bool,
    pending: Option<DetailAction>,
    failure: Option<&'static str>,
    history: DeliveryHistoryReducer,
    expanded: BTreeSet<String>,
    retention_open: bool,
}

/// The unsaved edits of one task. They stay when another task or page shows.
struct Unsaved {
    edit: TaskEdit,
    saving: bool,
    failure: Option<&'static str>,
}

/// Narrower than this the shell has no sidebar column and pads the page itself.
const SHELL_PADS_BELOW: f32 = 768.0;
/// The list scrollbar's gutter, which the oracle's column always leaves free.
const LIST_GUTTER: f32 = 9.0;

/// Room the oracle leaves above the page heading for the macOS window buttons.
fn heading_clearance(window: &Window) -> f32 {
    if crate::platform::darwin_frame() && window.viewport_size().width >= px(SHELL_PADS_BELOW) {
        super::shell::FRAME_TOP_CLEARANCE
    } else {
        0.0
    }
}

const CREATE_MENU: &str = "automation-create";
const CLEAR_MENU: &str = "automation-clear";
const DETAIL_MENU: &str = "automation-detail";

/// The shortest time between two tasks that each start a new session.
#[derive(Clone, Copy, PartialEq)]
enum Limit {
    Unread,
    Loading,
    Failed,
    Seconds(u64),
}

pub(super) struct AutomationPage {
    records: Vec<ScheduleCatalogEntry>,
    state: CatalogState,
    filter: StatusFilter,
    search: String,
    search_input: Entity<ComposerInput>,
    list_scroll: ScrollHandle,
    list_scrollbar: Scrollbar,
    detail: Option<Detail>,
    unsaved: BTreeMap<String, Unsaved>,
    create_menu: bool,
    manual: Option<(TaskEditorDraft, bool, Option<&'static str>)>,
    clear_menu: bool,
    clear_confirm: bool,
    clearing: bool,
    delete_confirm: Option<String>,
    menu_focus: FocusHandle,
    /// The row of the open menu the keyboard is on, counting the available ones.
    menu_row: Option<usize>,
    /// Cancel and the confirming button of the open dialog.
    dialog_focus: [FocusHandle; 2],
    /// What had the keyboard before a menu or dialog took it.
    focus_before: Option<FocusHandle>,
    /// When the detail is drawn again because Run now becomes available.
    run_wake: Option<i64>,
    workspaces: Vec<(String, String, String)>,
    /// The Host has sent `workspaces`; until then a missing one may only be late.
    workspaces_loaded: bool,
    /// Titles of the sessions that can be opened.
    sessions: BTreeMap<String, String>,
    new_session_limit: Limit,
    read: u64,
    fields: Option<editor::Fields>,
    popover: Option<editor::Open>,
    _search: Subscription,
    #[cfg(test)]
    fixture_now: Option<i64>,
}

impl EventEmitter<AutomationEvent> for AutomationPage {}

fn copy(cx: &App) -> TaskManagerCopy {
    TaskManagerCopy::new(cx.global::<Catalog>().locale())
}

fn system_zone() -> String {
    crate::platform::system_zone_name()
}

/// A whole number of hours, minutes or seconds in the locale's own words.
fn interval_text(seconds: u64, locale: &str) -> String {
    let (unit, size) = if seconds % 3600 == 0 {
        ("hour", 3600)
    } else if seconds % 60 == 0 {
        ("minute", 60)
    } else {
        ("second", 1)
    };
    crate::platform::unit_text(seconds / size, unit, locale)
}

trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
impl<T> Pipe for T {}

/// `schedule/*` result that names a refusal rather than a task.
fn refusal(value: &Value) -> Option<&str> {
    value.get("code").and_then(Value::as_str)
}

/// Call one `schedule` method, keeping the Host's reason when it fails.
async fn call(method: &'static str, request: Value) -> Result<Value, transport::UnaryFailure> {
    transport::unary_result::<Value>(method, json!({ "request": request }))
        .await?
        .ok_or_else(|| transport::UnaryFailure::Transport(format!("{method}: no answer")))
}

/// Copy key for a call that failed; `other` when the Host names no field.
fn failure_key(error: &transport::UnaryFailure, other: &'static str) -> &'static str {
    match error {
        transport::UnaryFailure::Remote(error) => refusal_key(
            error["code"].as_str(),
            error["details"]["code"].as_str(),
            other,
        ),
        transport::UnaryFailure::Transport(_) => other,
    }
}

impl AutomationPage {
    pub(super) fn new(
        workspaces: Vec<(String, String, String)>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self::unloaded(workspaces, cx);
        page.refresh(cx);
        page
    }

    fn unloaded(
        workspaces: Vec<(String, String, String)>,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = copy(cx).t_key("search.placeholder", None);
        let search_input = cx.new(|cx| {
            let mut input = ComposerInput::new(Draft::new(""), placeholder, cx);
            input.placeholder_color(|palette| palette.alias_label_tertiary);
            input
        });
        let subscription = cx.subscribe(&search_input, |page, input, event, cx| {
            if matches!(event, ComposerInputEvent::DraftChanged) {
                page.search = input.read(cx).draft().text().to_owned();
                cx.notify();
            }
        });
        Self {
            records: Vec::new(),
            state: CatalogState::Loading,
            filter: StatusFilter::Active,
            search: String::new(),
            search_input,
            list_scroll: ScrollHandle::new(),
            list_scrollbar: Scrollbar::default(),
            detail: None,
            unsaved: BTreeMap::new(),
            create_menu: false,
            manual: None,
            clear_menu: false,
            clear_confirm: false,
            clearing: false,
            delete_confirm: None,
            menu_focus: cx.focus_handle(),
            menu_row: None,
            dialog_focus: [cx.focus_handle(), cx.focus_handle()],
            focus_before: None,
            run_wake: None,
            workspaces,
            workspaces_loaded: false,
            sessions: BTreeMap::new(),
            new_session_limit: Limit::Unread,
            read: 0,
            fields: None,
            popover: None,
            _search: subscription,
            #[cfg(test)]
            fixture_now: None,
        }
    }

    fn now(&self) -> i64 {
        #[cfg(test)]
        if let Some(now) = self.fixture_now {
            return now;
        }
        crate::platform::date_now() as i64
    }

    fn list_zone(&self) -> String {
        #[cfg(test)]
        if self.fixture_now.is_some() {
            return "UTC".into();
        }
        system_zone()
    }

    pub(super) fn set_sessions(
        &mut self,
        sessions: BTreeMap<String, String>,
        cx: &mut Context<Self>,
    ) {
        if self.sessions != sessions {
            self.sessions = sessions;
            cx.notify();
        }
    }

    pub(super) fn set_workspaces(
        &mut self,
        workspaces: Vec<(String, String, String)>,
        loaded: bool,
        cx: &mut Context<Self>,
    ) {
        if self.workspaces != workspaces || self.workspaces_loaded != loaded {
            self.workspaces = workspaces;
            self.workspaces_loaded = loaded;
            cx.notify();
        }
    }

    /// Close the topmost menu or dialog. Returns whether one was open.
    pub(super) fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.popover.take().is_some() {
        } else if self.delete_confirm.is_some() || self.clear_confirm {
            self.close_confirm(cx);
        } else if self.create_menu {
            self.create_menu = false;
        } else if !self.menu_actions().is_empty() {
            self.close_menus();
        } else {
            return false;
        }
        cx.notify();
        true
    }

    fn read_new_session_limit(&mut self, cx: &mut Context<Self>) {
        self.new_session_limit = Limit::Loading;
        cx.spawn(async move |page, cx| {
            let result = transport::unary::<Value>("schedule/deliveryLimits", json!({})).await;
            let _ = page.update(cx, |page, cx| {
                page.new_session_limit = result
                    .ok()
                    .and_then(|limits| limits["newSessionIntervalSeconds"].as_u64())
                    .map_or(Limit::Failed, Limit::Seconds);
                cx.notify();
            });
        })
        .detach();
    }

    /// The line below a form whose every run starts a new session.
    fn new_session_limit(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.new_session_limit == Limit::Unread {
            self.read_new_session_limit(cx);
        }
        let t = copy(cx);
        let p = cx.theme().palette;
        let line = div()
            .mt(px(20.0))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_tertiary);
        match self.new_session_limit {
            Limit::Unread | Limit::Loading => line
                .child(t.t_key("host.limitsLoading", None))
                .into_any_element(),
            Limit::Failed => line
                .flex()
                .items_center()
                .gap(px(9.0))
                .child(div().flex_1().child(t.t_key("host.limitsError", None)))
                .child(
                    button(
                        "new-session-limit-retry",
                        t.t_key("list.retry", None).into(),
                        false,
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.read_new_session_limit(cx);
                        cx.notify();
                    })),
                )
                .into_any_element(),
            Limit::Seconds(seconds) => {
                let interval = interval_text(seconds, &t.t_key("time.locale", None));
                line.child(t.t_key("host.newSessionInterval", Some(&[("interval", &interval)])))
                    .into_any_element()
            }
        }
    }

    /// Re-read the Host catalog.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.read += 1;
        let read = self.read;
        if self.records.is_empty() {
            self.state = CatalogState::Loading;
        }
        cx.spawn(async move |page, cx| {
            let result =
                transport::unary::<Vec<ScheduleCatalogEntry>>("schedule/catalog", json!({})).await;
            let _ = page.update(cx, |page, cx| {
                if read != page.read {
                    return;
                }
                match result {
                    Ok(records) => {
                        super::pages::set_schedule_tasks(Some(records.len()));
                        page.records = records;
                        page.state = CatalogState::Ready;
                        page.drop_removed();
                    }
                    Err(error) => {
                        log::warn!("schedule/catalog: {error}");
                        page.state = CatalogState::Failed;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn projects(&self, cx: &App) -> ProjectChoices {
        let inputs: Vec<WorkspaceChoiceInput> = self
            .workspaces
            .iter()
            .map(|(id, path, title)| WorkspaceChoiceInput {
                id: id.clone(),
                title: title.clone(),
                path: path.clone(),
            })
            .collect();
        let mut choices = project_choices(&inputs, &copy(cx).t_key("host.defaultProject", None));
        choices.loaded = self.workspaces_loaded;
        choices
    }

    fn task(&self, id: &str) -> Option<&ScheduleCatalogEntry> {
        self.records.iter().find(|row| row.id() == id)
    }

    /// Forget the tasks the Host no longer has. The open one stays while it
    /// has edits, so that they are not lost without a word.
    fn drop_removed(&mut self) {
        let Self { records, unsaved, detail, .. } = self;
        let listed = |id: &str| records.iter().any(|row| row.id() == id);
        let open = detail.as_ref().map(|detail| detail.id.as_str());
        unsaved.retain(|id, unsaved| {
            listed(id) || open == Some(id.as_str()) && unsaved.edit.dirty()
        });
        if open.is_some_and(|id| !listed(id) && !unsaved.contains_key(id)) {
            *detail = None;
        }
    }

    /// The task the detail shows; for one the Host no longer has, the revision
    /// its edits started from.
    fn shown_task(&self) -> Option<&ScheduleCatalogEntry> {
        let id = &self.detail.as_ref()?.id;
        self.task(id)
            .or_else(|| Some(&self.unsaved.get(id)?.edit.base))
    }

    fn detail_state(&self) -> Option<DetailState> {
        let detail = self.detail.as_ref()?;
        let unsaved = self.unsaved.get(&detail.id);
        let saving = unsaved.is_some_and(|unsaved| unsaved.saving);
        Some(DetailState::of(DetailInput {
            listed: self.task(&detail.id),
            edit: unsaved.map(|unsaved| &unsaved.edit),
            pending: detail.pending.or(saving.then_some(DetailAction::Save)),
            failure: detail.failure.or_else(|| unsaved?.failure),
            archived: false,
            now: self.now(),
        }))
    }

    /// The fields the detail's editor shows.
    fn detail_draft(&self) -> Option<TaskEditorDraft> {
        let task = self.shown_task()?;
        let unsaved = self.unsaved.get(task.id());
        Some(shown_draft(unsaved.map(|unsaved| &unsaved.edit), task))
    }

    fn gesture(&mut self, gesture: TaskManagerGesture, cx: &mut Context<Self>) {
        match gesture {
            TaskManagerGesture::CreateMenu => self.create_menu = !self.create_menu,
            TaskManagerGesture::ChatCreate => {
                self.create_menu = false;
                let prompt = copy(cx).t_key("host.createPrompt", None);
                cx.emit(AutomationEvent::StartSession(prompt));
            }
            TaskManagerGesture::ManualCreate => {
                self.create_menu = false;
                self.detail = None;
                self.manual = Some((new_task_draft(), false, None));
            }
            TaskManagerGesture::Status(filter) => {
                self.close_menus();
                self.filter = filter;
            }
            TaskManagerGesture::Search(text) => self.search = text,
            TaskManagerGesture::ClearSearch => {
                self.search.clear();
                self.search_input
                    .update(cx, |input, cx| input.set_draft(Draft::new(""), cx));
            }
            TaskManagerGesture::ClearMenu => {
                let open = self.clear_menu;
                self.close_menus();
                self.clear_menu = !open;
            }
            TaskManagerGesture::ConfirmClear => self.clear_ended(cx),
            TaskManagerGesture::RetryCatalog => self.refresh(cx),
            TaskManagerGesture::OpenTask(id) => {
                self.manual = None;
                self.open_task(id, cx);
            }
            TaskManagerGesture::CloseDetails => {
                self.detail = None;
                self.manual = None;
            }
            TaskManagerGesture::UseRecommendation(prompt) => {
                cx.emit(AutomationEvent::StartSession(prompt));
            }
        }
        cx.notify();
    }

    fn open_task(&mut self, id: String, cx: &mut Context<Self>) {
        let history = DeliveryHistoryReducer::new(id.clone());
        self.detail = Some(Detail {
            id,
            tab: DetailTab::Rule,
            menu: false,
            pending: None,
            failure: None,
            history,
            expanded: BTreeSet::new(),
            retention_open: false,
        });
        cx.notify();
    }

    fn clear_ended(&mut self, cx: &mut Context<Self>) {
        if self.clearing {
            return;
        }
        self.clearing = true;
        cx.spawn(async move |page, cx| {
            let result = transport::unary::<Value>("schedule/deleteInactive", json!({})).await;
            if let Err(error) = &result {
                log::warn!("schedule/deleteInactive: {error}");
            }
            let _ = page.update(cx, |page, cx| {
                page.clearing = false;
                page.clear_confirm = false;
                let count = result.ok().and_then(|removed| removed["deleted"].as_u64());
                let (tone, key) = match count {
                    None => (Tone::Warning, "toast.clearFailed"),
                    Some(0) => (Tone::Plain, "toast.clearedNone"),
                    Some(1) => (Tone::Success, "toast.cleared.one"),
                    Some(_) => (Tone::Success, "toast.cleared.other"),
                };
                let count = count.unwrap_or_default().to_string();
                let text = copy(cx).t_key(key, Some(&[("count", &count)]));
                cx.emit(AutomationEvent::Notice(tone, text));
                page.refresh(cx);
            });
        })
        .detach();
    }

    /// Pause or resume the selected task.
    fn toggle_active(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.detail_state() else { return };
        // The button keeps its look while a request runs; the press does nothing.
        if !state.toggle || state.locked {
            return;
        }
        let Some(task) = self.shown_task() else { return };
        let id = task.id().to_owned();
        let request = json!({
            "action": "update",
            "id": id,
            "patch": { "active": task.status != CatalogStatus::Active },
            "expectedUpdatedAt": task.updated_at,
        });
        self.edit(id, DetailAction::Toggle, request, cx);
    }

    /// Mark `action` as running in the detail of `id`, or as ended.
    fn set_pending(
        &mut self,
        id: &str,
        action: Option<DetailAction>,
        failure: Option<&'static str>,
    ) {
        if let Some(detail) = self.detail.as_mut().filter(|detail| detail.id == id) {
            detail.pending = action;
            detail.failure = failure;
        }
    }

    /// Send one change of task `id`. Its answer belongs to that task, whichever
    /// one the page shows by then.
    fn edit(&mut self, id: String, action: DetailAction, request: Value, cx: &mut Context<Self>) {
        if action != DetailAction::Save {
            self.set_pending(&id, Some(action), None);
        }
        cx.notify();
        let folder = workspace_target::folder_of(&request, &self.projects(cx));
        cx.spawn(async move |page, cx| {
            let result = workspace_target::call_with_folder("schedule/edit", request, folder).await;
            let _ = page.update(cx, |page, cx| {
                page.edit_answered(&id, action, result, cx);
                page.refresh(cx);
            });
        })
        .detach();
    }

    fn edit_answered(
        &mut self,
        id: &str,
        action: DetailAction,
        result: Result<Value, transport::UnaryFailure>,
        cx: &mut Context<Self>,
    ) {
        let failure = match &result {
            Ok(value) => refusal(value).map(|code| match code {
                "schedule_conflict" => CONFLICT,
                _ => MISSING,
            }),
            Err(error) => {
                log::warn!("schedule/edit: {error:?}");
                Some(failure_key(error, "host.saveError"))
            }
        };
        match action {
            DetailAction::Delete => {
                let deleted = result.as_ref().is_ok_and(|value| value["deleted"] == true);
                self.deleted(id, deleted, cx);
            }
            DetailAction::Save if failure.is_none() => {
                self.unsaved.remove(id);
            }
            DetailAction::Save => {
                if let Some(unsaved) = self.unsaved.get_mut(id) {
                    unsaved.saving = false;
                    unsaved.failure = failure;
                }
            }
            _ => self.set_pending(id, None, failure),
        }
        if let (None, Ok(value)) = (failure, result) {
            self.changed(value);
        }
    }

    /// Show a changed task before the catalog is read again.
    fn changed(&mut self, value: Value) {
        if let Ok(changed) = serde_json::from_value::<ScheduleCatalogEntry>(value)
            && let Some(row) = self.records.iter_mut().find(|row| row.id() == changed.id())
        {
            *row = changed;
        }
    }

    /// Report how the deletion of `id` ended.
    fn deleted(&mut self, id: &str, deleted: bool, cx: &mut Context<Self>) {
        let (tone, key) = if deleted {
            (Tone::Success, "toast.deleted")
        } else {
            (Tone::Warning, "toast.deleteFailed")
        };
        let text = copy(cx).t_key(key, None);
        cx.emit(AutomationEvent::Notice(tone, text));
        self.set_pending(id, None, None);
        if deleted {
            self.unsaved.remove(id);
            self.records.retain(|row| row.id() != id);
            self.drop_removed();
        }
    }

    fn run_now(&mut self, cx: &mut Context<Self>) {
        if !self.detail_state().is_some_and(|state| state.run) {
            return;
        }
        let Some(detail) = &self.detail else { return };
        let id = detail.id.clone();
        self.set_pending(&id, Some(DetailAction::Run), None);
        cx.notify();
        cx.spawn(async move |page, cx| {
            let result =
                transport::unary::<Value>("schedule/run", json!({ "request": { "id": id } })).await;
            let failure = match &result {
                Ok(value) => refusal(value).map(|code| match code {
                    "schedule_execution_pending" => EXECUTION_PENDING,
                    _ => MISSING,
                }),
                Err(error) => {
                    log::warn!("schedule/run: {error}");
                    Some("host.runError")
                }
            };
            let _ = page.update(cx, |page, cx| {
                page.set_pending(&id, None, failure);
                page.refresh(cx);
            });
        })
        .detach();
    }

    fn delete_task(&mut self, id: String, cx: &mut Context<Self>) {
        self.delete_confirm = None;
        let request = json!({ "action": "delete", "id": id });
        self.edit(id, DetailAction::Delete, request, cx);
    }

    fn save_detail(&mut self, cx: &mut Context<Self>) {
        if !self.detail_state().is_some_and(|state| state.save) {
            return;
        }
        let Some(detail) = &mut self.detail else { return };
        let Some(unsaved) = self.unsaved.get_mut(&detail.id) else {
            return;
        };
        detail.failure = None;
        unsaved.failure = None;
        unsaved.saving = true;
        let TaskEdit { base, draft } = &unsaved.edit;
        let id = base.id().to_owned();
        let request = json!({
            "action": "update",
            "id": id,
            "patch": task_draft_patch(draft, base, true),
            "expectedUpdatedAt": base.updated_at,
        });
        self.edit(id, DetailAction::Save, request, cx);
    }

    /// Give up the edits, or put away the last failure. A task the Host no
    /// longer has closes with them.
    fn discard_detail(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else { return };
        detail.failure = None;
        self.unsaved.remove(&detail.id);
        self.drop_removed();
        cx.notify();
    }

    /// Put the edits on top of what the task has become since.
    fn reapply_detail(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else { return };
        if let Some(latest) = self.records.iter().find(|row| row.id() == detail.id)
            && let Some(unsaved) = self.unsaved.get_mut(&detail.id)
        {
            detail.failure = None;
            unsaved.failure = None;
            unsaved.edit = unsaved.edit.reapplied(latest);
        }
        cx.notify();
    }

    fn create_manual(&mut self, cx: &mut Context<Self>) {
        let projects = self.projects(cx);
        let Some((draft, busy, _)) = &mut self.manual else {
            return;
        };
        if *busy {
            return;
        }
        *busy = true;
        let request = json!(create_request_from_draft(draft, &projects));
        let folder = workspace_target::folder_of(&request, &projects);
        cx.spawn(async move |page, cx| {
            let result = workspace_target::call_with_folder("schedule/create", request, folder).await;
            let _ = page.update(cx, |page, cx| {
                match result {
                    Ok(value) if value.get("id").and_then(Value::as_str).is_some() => {
                        let id = value["id"].as_str().unwrap_or_default().to_owned();
                        page.manual = None;
                        page.filter = StatusFilter::All;
                        page.search.clear();
                        page.search_input
                            .update(cx, |input, cx| input.set_draft(Draft::new(""), cx));
                        page.open_task(id, cx);
                    }
                    other => {
                        let reason = match &other {
                            Ok(_) => "host.createError",
                            Err(error) => {
                                log::warn!("schedule/create: {error:?}");
                                failure_key(error, "host.createError")
                            }
                        };
                        if let Some((_, busy, failure)) = &mut page.manual {
                            *busy = false;
                            *failure = Some(reason);
                        }
                    }
                }
                page.refresh(cx);
            });
        })
        .detach();
    }

    fn load_history(&mut self, effects: Vec<DeliveryHistoryEffect>, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else { return };
        for effect in effects {
            let request = detail.history.request(&effect);
            let DeliveryHistoryEffect::Load { epoch, before } = effect;
            cx.spawn(async move |page, cx| {
                let result =
                    transport::unary::<Value>("schedule/history", json!({ "request": request }))
                        .await;
                let result = match result {
                    Ok(value) if refusal(&value).is_some() => {
                        match serde_json::from_value::<ScheduleDeliveryHistoryMiss>(value) {
                            Ok(miss) => RemoteResult::Ok(DeliveryHistoryResult::Miss(miss)),
                            Err(_) => RemoteResult::Err,
                        }
                    }
                    Ok(value) => match serde_json::from_value::<ScheduleDeliveryHistoryPage>(value)
                    {
                        Ok(page) => RemoteResult::Ok(DeliveryHistoryResult::Page(page)),
                        Err(error) => {
                            log::warn!("schedule/history: {error}");
                            RemoteResult::Err
                        }
                    },
                    Err(error) => {
                        log::warn!("schedule/history: {error}");
                        RemoteResult::Err
                    }
                };
                let _ = page.update(cx, |page, cx| {
                    if let Some(detail) = &mut page.detail {
                        detail.history.reduce(DeliveryHistoryEvent::Resolved {
                            epoch,
                            before,
                            result,
                        });
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn set_tab(&mut self, tab: DetailTab, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        detail.tab = tab;
        if tab == DetailTab::Records {
            let effects = detail.history.reduce(DeliveryHistoryEvent::Refresh);
            self.load_history(effects, cx);
        }
        cx.notify();
    }

    fn history_gesture(&mut self, gesture: DeliveryHistoryGesture, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        let effects = match gesture {
            DeliveryHistoryGesture::Retry { before } => {
                detail.history.reduce(DeliveryHistoryEvent::Load { before })
            }
            DeliveryHistoryGesture::LoadMore { before } => {
                detail.history.reduce(DeliveryHistoryEvent::Load {
                    before: Some(before),
                })
            }
            DeliveryHistoryGesture::OpenSession(id) => {
                cx.emit(AutomationEvent::OpenSession(id));
                Vec::new()
            }
            DeliveryHistoryGesture::TogglePrompt(id) => {
                if !detail.expanded.remove(&id) {
                    detail.expanded.insert(id);
                }
                Vec::new()
            }
            DeliveryHistoryGesture::ToggleRetention => {
                detail.retention_open = !detail.retention_open;
                Vec::new()
            }
        };
        self.load_history(effects, cx);
        cx.notify();
    }

    /// Apply one editor gesture to a draft.
    fn edited(
        draft: &TaskEditorDraft,
        gesture: TaskEditorGesture,
        original: Option<&ScheduleCatalogEntry>,
        projects: &ProjectChoices,
    ) -> TaskEditorDraft {
        let mut next = draft.clone();
        match gesture {
            TaskEditorGesture::Title(text) => next.title = text,
            TaskEditorGesture::Prompt(text) => next.prompt = text,
            TaskEditorGesture::Target(kind) => {
                let session = match original.map(|task| &task.target) {
                    Some(
                        dsh_client_ui_schedule::units::u148a::model::ScheduleTarget::Session {
                            session_id,
                        },
                    ) => session_id.as_str(),
                    _ => "",
                };
                next = change_target(draft, kind, session, &projects.default_workspace_id);
            }
            // Picking the Workspace an old task's folder is shown as changes nothing.
            TaskEditorGesture::Project(id) => {
                if id != projects.shown_id(&next.workspace_id, &next.cwd) {
                    next.workspace_id = id;
                }
            }
            TaskEditorGesture::Frequency(value) => {
                let original_is_new = original.is_none();
                next = change_frequency(draft, &value, original_is_new);
            }
            TaskEditorGesture::Interval(value) => next.timing.interval = value.to_string(),
            TaskEditorGesture::ToggleWeekday(day) => next = toggle_weekday(draft, day),
            TaskEditorGesture::MonthDay(day) => next.timing.month_day = day,
            TaskEditorGesture::PickDate(date) => next = apply_date_pick(draft, &date),
            TaskEditorGesture::PickClock(time) => next = apply_clock_pick(draft, &time),
            TaskEditorGesture::Zone(zone) => next.timing.time_zone = zone,
            TaskEditorGesture::CustomRule(rule) => next.timing.rrule = rule,
            TaskEditorGesture::OpenDate
            | TaskEditorGesture::OpenClock
            | TaskEditorGesture::ClosePickers => {}
        }
        next
    }

    fn detail_apply(&mut self, gesture: TaskEditorGesture, cx: &mut Context<Self>) {
        let projects = self.projects(cx);
        cx.notify();
        // An input that still takes keys is set back to the draft when drawn.
        if self.detail_state().is_none_or(|state| state.locked) {
            return;
        }
        let Some(task) = self.shown_task().cloned() else {
            return;
        };
        let id = task.id().to_owned();
        let known = self.unsaved.remove(&id);
        // Another edit does not settle a conflict.
        let failure = known.as_ref().and_then(|known| known.failure);
        let edit = known
            .map(|known| known.edit)
            .filter(|edit| edit.applies_to(Some(&task)))
            .unwrap_or_else(|| TaskEdit { draft: task_draft(&task), base: task });
        let draft = Self::edited(&edit.draft, gesture, Some(&edit.base), &projects);
        let unsaved = Unsaved {
            edit: TaskEdit { draft, ..edit },
            saving: false,
            failure: failure.filter(|failure| *failure == CONFLICT),
        };
        self.unsaved.insert(id, unsaved);
        if let Some(detail) = &mut self.detail {
            detail.failure = None;
        }
    }

    fn manual_apply(&mut self, gesture: TaskEditorGesture, cx: &mut Context<Self>) {
        let projects = self.projects(cx);
        if let Some((draft, _, failure)) = &mut self.manual {
            *draft = Self::edited(draft, gesture, None, &projects);
            *failure = None;
        }
        cx.notify();
    }
}

/// An action of a menu on this page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MenuAction {
    Run,
    Delete,
    ClearEnded,
}

impl AutomationPage {
    /// The open menu's actions, each with whether it is available.
    fn menu_actions(&self) -> Vec<(MenuAction, bool)> {
        if self.detail.as_ref().is_some_and(|detail| detail.menu) {
            let state = self.detail_state();
            let can = |of: fn(&DetailState) -> bool| state.as_ref().is_some_and(of);
            vec![
                (MenuAction::Run, can(|state| state.run)),
                (MenuAction::Delete, can(|state| state.delete)),
            ]
        } else if self.clear_menu {
            vec![(MenuAction::ClearEnded, !self.clearing)]
        } else {
            Vec::new()
        }
    }

    fn close_menus(&mut self) {
        self.clear_menu = false;
        self.menu_row = None;
        if let Some(detail) = &mut self.detail {
            detail.menu = false;
        }
    }

    fn pick(&mut self, action: MenuAction, cx: &mut Context<Self>) {
        if !self.menu_actions().contains(&(action, true)) {
            return;
        }
        self.close_menus();
        match action {
            MenuAction::Run => self.run_now(cx),
            MenuAction::Delete => {
                self.delete_confirm = self.detail.as_ref().map(|detail| detail.id.clone());
            }
            MenuAction::ClearEnded => self.clear_confirm = true,
        }
        cx.notify();
    }

    /// The open menu's row the keyboard is on.
    fn marked_action(&self) -> Option<MenuAction> {
        let mut available = self.menu_actions().into_iter().filter(|(_, available)| *available);
        Some(available.nth(self.menu_row?)?.0)
    }

    fn menu_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = match event.keystroke.key.as_str() {
            "down" => WalkKey::Down,
            "up" => WalkKey::Up,
            "home" => WalkKey::Home,
            "end" => WalkKey::End,
            "enter" | "space" => {
                if let Some(action) = self.marked_action() {
                    self.pick(action, cx);
                }
                return;
            }
            "escape" | "tab" => {
                self.close_menus();
                return cx.notify();
            }
            _ => return,
        };
        let available = self.menu_actions().iter().filter(|(_, available)| *available).count();
        self.menu_row = walk_step(available, key, self.menu_row, None);
        cx.notify();
    }

    /// Enter the open menu or dialog with the keyboard, and give the keyboard
    /// back once it is closed.
    fn place_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let confirming = self.delete_confirm.is_some() || self.clear_confirm;
        let menu = self.clear_menu || self.detail.as_ref().is_some_and(|detail| detail.menu);
        let in_dialog = self.dialog_focus.iter().any(|focus| focus.is_focused(window));
        let inside = in_dialog || self.menu_focus.is_focused(window);
        if confirming && !in_dialog || menu && !inside {
            if !inside {
                self.focus_before = window.focused(cx);
            }
            let target = if confirming { &self.dialog_focus[0] } else { &self.menu_focus };
            target.focus(window);
        } else if inside && !confirming && !menu {
            match self.focus_before.take() {
                Some(before) => before.focus(window),
                None => window.blur(),
            }
        }
    }

    /// One of the page's menus, which the keyboard walks too.
    fn menu_card(&self, id: &'static str, cx: &Context<Self>) -> gpui::Stateful<gpui::Div> {
        menu_surface(cx)
            .id(id)
            .track_focus(&self.menu_focus)
            .on_mouse_down_out(cx.listener(move |page, event: &gpui::MouseDownEvent, _, cx| {
                super::press::dismissed(id, event.position);
                page.close_menus();
                cx.notify();
            }))
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                cx.stop_propagation();
                page.menu_key(event, cx);
            }))
    }

    fn action_row(
        &self,
        id: &'static str,
        glyph: &'static str,
        label: String,
        action: MenuAction,
        tone: super::menu::Tone,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let available = self.menu_actions().contains(&(action, true));
        let hovered = cx.theme().palette.alias_interactive_bg_hover;
        super::menu::row(id, glyph, label.into(), Vec::new(), available.then_some(tone), cx)
            .relative()
            .when(self.marked_action() == Some(action), |row| row.bg(hovered))
            .on_click(cx.listener(move |page, _, _, cx| page.pick(action, cx)))
    }
}

/// A plain or primary footer button as the oracle `Button`.
fn button(
    id: &'static str,
    label: SharedString,
    primary: bool,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(32.0))
        .px(px(14.0))
        .rounded(px(radius::MD))
        .text_size(px(13.0))
        .line_height(px(22.0))
        .when(primary, |b| {
            b.bg(p.alias_button_primary_fill)
                .text_color(p.alias_label_primary_foreground)
        })
        .when(!primary, |b| b.text_color(p.alias_label_primary))
        .when(enabled, |b| {
            b.cursor_pointer().hover(move |s| {
                if primary {
                    s.bg(p.alias_button_primary_hover)
                } else {
                    s.bg(p.alias_interactive_bg_hover)
                }
            })
        })
        .when(!enabled && primary, |b| {
            b.bg(gpui::Hsla::from(p.alias_button_primary_fill).opacity(0.4))
        })
        .when(!enabled && !primary, |b| b.opacity(0.4))
        .child(label)
}

fn icon_button(
    id: &'static str,
    glyph: &'static str,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(radius::MD))
        .text_color(p.alias_label_tertiary)
        .when(enabled, |b| {
            b.cursor_pointer()
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        })
        .when(!enabled, |b| b.opacity(0.4))
        .child(icon(glyph).size(16.0))
}

/// A bordered button, in the danger colour when it deletes.
fn outline_button(
    id: &'static str,
    label: SharedString,
    danger: bool,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let ink = if danger {
        p.alias_state_error_primary
    } else {
        p.alias_label_primary
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .px(px(14.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(if danger { ink } else { p.alias_border_l3 })
        .text_size(px(14.0))
        .text_color(ink)
        .when(enabled, |b| {
            b.cursor_pointer()
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        })
        .when(!enabled, |b| b.opacity(0.3))
        .child(label)
}

impl AutomationPage {
    fn render_detail(&mut self, narrow: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = copy(cx);
        let p = cx.theme().palette;
        let projects = self.projects(cx);
        let task = self.shown_task()?.clone();
        let draft = self.detail_draft()?;
        let state = self.detail_state()?;
        let tab = self.detail.as_ref()?.tab;
        let limit = (tab == DetailTab::Rule && draft.target == DraftTargetKind::New)
            .then(|| self.new_session_limit(cx));
        let now = self.now();
        if let Some(at) = state.run_at {
            self.wake_for_run(at, now, cx);
        }
        let detail = self.detail.as_ref()?;
        let entity = cx.entity();
        let dirty = state.dirty;
        let saving = self.unsaved.get(task.id()).is_some_and(|unsaved| unsaved.saving);
        let locale = t.t_key("time.locale", None);

        let tab_button = |id: &'static str, value: DetailTab, key: &str| {
            let selected = tab == value;
            div()
                .id(id)
                .relative()
                .flex_none()
                .pb(px(13.0))
                .text_size(px(13.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if selected {
                    p.alias_state_business_primary
                } else {
                    p.alias_label_tertiary
                })
                .cursor_pointer()
                .on_click(cx.listener(move |page, _, _, cx| page.set_tab(value, cx)))
                .child(t.t_key(key, None))
                .when(selected, |tab| {
                    tab.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(px(-1.0))
                            .h(px(2.0))
                            .rounded(px(1.0))
                            .bg(p.alias_state_business_primary),
                    )
                })
        };
        let (pause_icon, pause_key) = if task.status == CatalogStatus::Active {
            ("pause-outline", "host.pause")
        } else {
            ("play-outline", "host.resume")
        };
        let header =
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .gap(px(20.0))
                .h(px(44.0))
                .px(px(24.0))
                .border_b(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l3)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .map(|mut tabs| {
                            tabs.style().align_self = Some(gpui::AlignItems::FlexEnd);
                            tabs
                        })
                        .gap(px(36.0))
                        .child(tab_button(
                            "detail-tab-rule",
                            DetailTab::Rule,
                            "detail.rule",
                        ))
                        .child(tab_button(
                            "detail-tab-records",
                            DetailTab::Records,
                            "detail.records",
                        )),
                )
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(8.0))
                        .mr(px(-8.0))
                        .child(
                            icon_button("detail-toggle", pause_icon, state.toggle, cx)
                                .child(
                                    hint("detail-toggle-tip", t.t_key(pause_key, None), Side::Bottom)
                                        .delay(500),
                                )
                                .on_click(cx.listener(|page, _, _, cx| page.toggle_active(cx))),
                        )
                        .child(icon_button("detail-more", "ellipsis-outline", true, cx).on_click(
                            cx.listener(|page, event, _, cx| {
                                if super::press::closed_by(DETAIL_MENU, event) {
                                    return;
                                }
                                let open = page.detail.as_ref().is_some_and(|detail| detail.menu);
                                page.close_menus();
                                if let Some(detail) = &mut page.detail {
                                    detail.menu = !open;
                                }
                                cx.notify();
                            }),
                        ))
                        .child(icon_button("detail-close", "close-outline", !state.busy, cx).on_click(
                            cx.listener(|page, _, _, cx| {
                                let state = page.detail_state();
                                if state.is_none_or(|state| !state.busy && !state.held) {
                                    page.detail = None;
                                    cx.notify();
                                }
                            }),
                        ))
                        .when(detail.menu, |actions| {
                            let held_until = state.run_at.map(|at| {
                                let time = format_available_at(at, &locale, now);
                                t.t_key("host.runAfterInterval", Some(&[("time", &time)]))
                            });
                            let run = self
                                .action_row(
                                    "detail-run",
                                    "play-outline",
                                    t.t_key("host.run", None),
                                    MenuAction::Run,
                                    super::menu::Tone::Normal,
                                    cx,
                                )
                                .children(held_until.map(|reason| {
                                    hint("detail-run-reason", reason, Side::Bottom)
                                        .delay(500)
                                        .max_width(300.0)
                                }));
                            let delete = self.action_row(
                                "detail-delete",
                                "trash-outline",
                                t.t_key("delete.action", None),
                                MenuAction::Delete,
                                super::menu::Tone::Danger,
                                cx,
                            );
                            let menu = self.menu_card(DETAIL_MENU, cx).child(run).child(delete);
                            actions.child(
                                div().absolute().top(px(32.0)).right(px(36.0)).child(
                                    gpui::deferred(
                                        gpui::anchored()
                                            .anchor(gpui::Corner::TopRight)
                                            .snap_to_window_with_margin(px(8.0))
                                            .child(super::motion::menu("task-detail-menu", menu)),
                                    )
                                    .with_priority(3),
                                ),
                            )
                        }),
                );

        let body: AnyElement = match tab {
            DetailTab::Rule => {
                let (absolute, relative_text) =
                    next_run_parts(&TaskView { entry: &task }.next_run_at(), &locale, now, &t);
                let editor_entity = entity.clone();
                let dispatch: dsh_client_ui_schedule::units::u149a::task_editor::TaskEditorDispatch =
                    Rc::new(move |gesture, window, cx| {
                        let at = window.mouse_position();
                        let _ = editor_entity.update(cx, |page, cx| {
                            page.editor_gesture(editor::Scope::Detail, gesture, at, window, cx)
                        });
                    });
                div()
                    .id("detail-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pt(px(24.0))
                    .px(px(24.0))
                    .pb(px(28.0))
                    .child(
                        div()
                            .mb(px(4.0))
                            .py(px(2.0))
                            .text_size(px(20.0))
                            .line_height(px(28.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(task_name(&task)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_h(px(20.0))
                            .mb(px(20.0))
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_tertiary)
                            .child(if task.status == CatalogStatus::Active {
                                format!(
                                    "{} {absolute} {relative_text}",
                                    t.t_key("detail.nextRun", None)
                                )
                            } else {
                                t.t_key(
                                    match task.status {
                                        CatalogStatus::Paused => "status.paused",
                                        _ => "status.ended",
                                    },
                                    None,
                                )
                            }),
                    )
                    // A refused run names the same cause.
                    .when(state.executing && state.failure != Some(EXECUTION_PENDING), |body| {
                        body.child(notice(t.t_key("host.executionActive", None), false, cx))
                    })
                    .when(state.missing && state.failure != Some(MISSING), |body| {
                        body.child(notice(t.t_key(MISSING, None), false, cx))
                    })
                    .when_some(state.failure, |body, key| {
                        // A refused run is an expected wait, not a failure.
                        let line = notice(t.t_key(key, None), key != EXECUTION_PENDING, cx);
                        body.child(line.when(state.reapply, |line| {
                            line.child(
                                outline_button(
                                    "detail-reapply",
                                    t.t_key("host.reapply", None).into(),
                                    false,
                                    true,
                                    cx,
                                )
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(radius::MD))
                                .text_size(px(12.0))
                                .ml_auto()
                                .on_click(cx.listener(|page, _, _, cx| page.reapply_detail(cx))),
                            )
                        }))
                    })
                    .child(render_task_editor_fields_with(
                        "detail",
                        &draft,
                        &projects,
                        state.locked,
                        state.held,
                        Some(&task),
                        &dispatch,
                        self.editor_inputs(cx),
                        &t,
                        cx,
                    ))
                    .children(limit)
                    .when_some(state.issue, |body, key| {
                        body.child(notice(t.t_key(key, None), true, cx).mt(px(12.0)).mb_0())
                    })
                    .into_any_element()
            }
            DetailTab::Records => {
                let history_entity = entity.clone();
                let dispatch: dsh_client_ui_schedule::units::u149a::delivery_history::DeliveryHistoryDispatch =
                    Rc::new(move |gesture, _, cx| {
                        let _ = history_entity.update(cx, |page, cx| page.history_gesture(gesture, cx));
                    });
                let available = self.sessions.keys().cloned().collect();
                let clamped = BTreeSet::new();
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(render_delivery_history(
                        DeliveryHistoryViewInput {
                            snapshot: detail.history.snapshot(),
                            session_titles: &self.sessions,
                            available_session_ids: &available,
                            expanded_prompts: &detail.expanded,
                            clamped_prompts: &clamped,
                            retention_open: detail.retention_open,
                            locale: &locale,
                            time_zone: None,
                        },
                        &dispatch,
                        &t,
                        cx,
                    ))
                    .into_any_element()
            }
        };

        let linked = task_session_id(&task.target, task.last_delivery.as_ref());
        let title = linked.and_then(|id| self.sessions.get(id)).cloned();
        // A session made by the first run does not exist before it.
        let linked = linked.filter(|_| {
            title.is_some()
                || !matches!(
                    task.target,
                    dsh_client_ui_schedule::units::u148a::model::ScheduleTarget::NewOnce { .. }
                )
        });
        let fresh = matches!(
            task.target,
            dsh_client_ui_schedule::units::u148a::model::ScheduleTarget::New { .. }
        );
        let session_footer = (!fresh || linked.is_some()).then(|| {
            div()
                .flex()
                .flex_none()
                .justify_between()
                .items_center()
                .gap(px(16.0))
                .py(px(16.0))
                .px(px(24.0))
                .text_size(px(13.0))
                .child(t.t_key(
                    if fresh {
                        "host.latestConversation"
                    } else {
                        "detail.session"
                    },
                    None,
                ))
                .child(match linked {
                    None => div()
                        .relative()
                        .text_color(p.alias_label_tertiary)
                        .child(t.t_key("host.sessionAfterFirstRun", None))
                        .child(
                            hint(
                                "detail-session-tip",
                                t.t_key("host.targetNewOnceHelp", None),
                                Side::Top,
                            )
                            .align_end()
                            .delay(500),
                        )
                        .into_any_element(),
                    Some(id) => {
                        let open = id.to_owned();
                        div()
                            .id("detail-open-session")
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .h(px(36.0))
                            .px(px(14.0))
                            .border(dsh_ui_prelude::components::hairline())
                            .border_color(p.alias_border_l3)
                            .text_size(px(14.0))
                            .min_w_0()
                            .max_w(gpui::relative(0.75))
                            .rounded(px(radius::MD))
                            .when(title.is_none(), |row| row.opacity(0.4))
                            .when(title.is_some(), |row| {
                                row.cursor_pointer()
                                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(AutomationEvent::OpenSession(open.clone()));
                                    }))
                            })
                            .child(dsh_ui_prelude::components::truncated(
                                title.clone().unwrap_or_else(|| id.to_owned()),
                            ))
                            .child(icon("chevron-right-outline").size(14.0))
                            .into_any_element()
                    }
                })
        });
        let save_footer = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(px(8.0))
            .py(px(20.0))
            .px(px(24.0))
            .border_t(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l4)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .when(dirty, |n| n.child(t.t_key("rule.unsaved", None))),
            )
            .child(
                button(
                    "detail-cancel",
                    t.t_key("rule.cancel", None).into(),
                    false,
                    state.discard,
                    cx,
                )
                .when(state.discard, |button| {
                    button.on_click(cx.listener(|page, _, _, cx| page.discard_detail(cx)))
                }),
            )
            .child(
                button(
                    "detail-save",
                    t.t_key(if saving { "rule.saving" } else { "rule.save" }, None)
                        .into(),
                    true,
                    state.save,
                    cx,
                )
                .on_click(cx.listener(|page, _, _, cx| page.save_detail(cx))),
            );

        Some(
            div()
                .id("task-detail")
                .flex()
                .flex_col()
                .flex_none()
                .w(relative(if narrow { 1.0 } else { 0.47 }))
                .min_w_0()
                .h_full()
                .border_l(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l4)
                .bg(p.alias_bg_base)
                .child(header)
                .child(body)
                .children(session_footer)
                .when(tab == DetailTab::Rule || dirty, |panel| {
                    panel.child(save_footer)
                })
                .into_any_element(),
        )
    }

    /// Draw the detail again when Run now becomes available.
    fn wake_for_run(&mut self, at: i64, now: i64, cx: &mut Context<Self>) {
        if self.run_wake == Some(at) {
            return;
        }
        self.run_wake = Some(at);
        let left = std::time::Duration::from_millis(u64::try_from(at - now).unwrap_or(0));
        cx.spawn(async move |page, cx| {
            cx.background_executor().timer(left).await;
            let _ = page.update(cx, |page, cx| {
                page.run_wake = None;
                cx.notify();
            });
        })
        .detach();
    }

    fn render_manual(&mut self, narrow: bool, top: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (draft, busy, failure) = self.manual.clone()?;
        let t = copy(cx);
        let projects = self.projects(cx);
        let entity = cx.entity();
        let editor_entity = entity.clone();
        let editor: dsh_client_ui_schedule::units::u149a::task_editor::TaskEditorDispatch =
            Rc::new(move |gesture, window, cx| {
                let at = window.mouse_position();
                let _ = editor_entity.update(cx, |page, cx| {
                    page.editor_gesture(editor::Scope::Manual, gesture, at, window, cx)
                });
            });
        let dirty = manual_create_dirty(&draft, &new_task_draft(), &projects);
        let ready = create_submission_ready(&draft, busy, dirty);
        let panel_dispatch: dsh_client_ui_schedule::units::u149a::ManualCreatePanelDispatch =
            Rc::new(move |gesture, _, cx| {
                let _ = entity.update(cx, |page, cx| {
                    match gesture {
                        ManualCreatePanelGesture::Close | ManualCreatePanelGesture::Discard => {
                            page.manual = None;
                        }
                        ManualCreatePanelGesture::Create => {
                            if ready {
                                page.create_manual(cx);
                            }
                        }
                    }
                    cx.notify();
                });
            });
        Some(
            render_manual_create_panel(
                "manual",
                &draft,
                &projects,
                busy,
                dirty,
                failure,
                &editor,
                self.editor_inputs(cx),
                &panel_dispatch,
                &t,
                cx,
            )
            .when(narrow, |panel| panel.flex_basis(relative(1.0)))
            .pt(px(top))
            .into_any_element(),
        )
    }

    fn render_confirm(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = copy(cx);
        let p = cx.theme().palette;
        let (title, description, body, confirm, on_confirm): (
            String,
            String,
            Option<String>,
            String,
            Rc<dyn Fn(&mut Self, &mut Context<Self>)>,
        ) = if let Some(id) = self.delete_confirm.clone() {
            let prompt = self.task(&id).map(|task| task_draft(task).prompt);
            (
                t.t_key("delete.title", None),
                t.t_key("delete.description", None),
                prompt,
                t.t_key("delete.confirm", None),
                Rc::new(move |page, cx| page.delete_task(id.clone(), cx)),
            )
        } else if self.clear_confirm {
            let count = ended_count(&self.records).to_string();
            (
                t.t_key("clear.title", Some(&[("count", &count)])),
                t.t_key("clear.description", None),
                None,
                t.t_key(
                    if self.clearing {
                        "clear.pending"
                    } else {
                        "clear.confirm"
                    },
                    None,
                ),
                Rc::new(|page, cx| page.clear_ended(cx)),
            )
        } else {
            return None;
        };
        // The buttons take Enter when it goes down. When it comes up it may be
        // the press that opened the dialog, which is a click to a focused button.
        let close = cx.listener(|page, event: &ClickEvent, _, cx| {
            if matches!(event, ClickEvent::Mouse(_)) {
                page.close_confirm(cx);
            }
        });
        let cancel = cx.listener(|page, event: &ClickEvent, _, cx| {
            if matches!(event, ClickEvent::Mouse(_)) {
                page.close_confirm(cx);
            }
        });
        let accept = on_confirm.clone();
        let card = div()
            .flex()
            .flex_col()
            .w(px(380.0))
            .max_w_full()
            .pb(px(24.0))
            .rounded(px(28.0))
            .bg(p.alias_bg_layer_2)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(move |page, event: &KeyDownEvent, window, cx| {
                cx.stop_propagation();
                let confirming = page.dialog_focus[1].is_focused(window);
                match event.keystroke.key.as_str() {
                    "escape" => page.close_confirm(cx),
                    "tab" | "left" | "right" => {
                        page.dialog_focus[usize::from(!confirming)].focus(window);
                        cx.notify();
                    }
                    "enter" | "space" if event.is_held || page.clearing => {}
                    "enter" | "space" if confirming => {
                        accept(page, cx);
                        cx.notify();
                    }
                    "enter" | "space" => page.close_confirm(cx),
                    _ => {}
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .pt(px(22.0))
                            .px(px(24.0))
                            .pb(px(12.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .line_height(px(24.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(title),
                            )
                            .child(
                                icon_button("confirm-close", "close-outline", !self.clearing, cx)
                                    .text_color(p.alias_label_primary)
                                    .on_click(close),
                            ),
                    )
                    .child(
                        div()
                            .px(px(24.0))
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .child(description),
                    ),
            )
            .when_some(body, |card, body| {
                card.child(
                    div().px(px(24.0)).mt(px(12.0)).child(
                        div()
                            .w_full()
                            .text_size(px(13.0))
                            .line_height(px(22.0))
                            .text_color(p.alias_label_secondary)
                            .line_clamp(3)
                            .text_ellipsis()
                            .child(body),
                    ),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .px(px(24.0))
                    .mt(px(32.0))
                    .child(
                        outline_button(
                            "confirm-cancel",
                            t.t_key("delete.cancel", None).into(),
                            false,
                            !self.clearing,
                            cx,
                        )
                        .track_focus(&self.dialog_focus[0])
                        .focus_ring(cx)
                        .on_click(cancel),
                    )
                    .child(
                        outline_button("confirm-accept", confirm.into(), true, !self.clearing, cx)
                            .track_focus(&self.dialog_focus[1])
                            .focus_ring(cx)
                            .on_click(cx.listener(move |page, event, _, cx| {
                                if matches!(event, ClickEvent::Mouse(_)) {
                                    on_confirm(page, cx);
                                    cx.notify();
                                }
                            })),
                    ),
            );
        let viewport = window.viewport_size();
        Some(
            gpui::deferred(
                gpui::anchored().position(gpui::Point::default()).child(
                    super::motion::mask("automation-confirm-mask", div()
                        .id("automation-confirm")
                        .w(viewport.width)
                        .h(viewport.height)
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(p.alias_bg_mask_1)
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|page, _, _, cx| page.close_confirm(cx)),
                        )
                        .child(super::motion::dialog(
                            "automation-confirm",
                            card,
                        ))),
                ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn close_confirm(&mut self, cx: &mut Context<Self>) {
        self.delete_confirm = None;
        if !self.clearing {
            self.clear_confirm = false;
        }
        cx.notify();
    }
}

/// A line about the task above its fields, in the error colour for a failure.
fn notice(text: String, failed: bool, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .mb(px(12.0))
        .text_size(px(12.0))
        .line_height(px(19.2))
        .text_color(if failed {
            p.alias_state_error_primary
        } else {
            p.alias_label_secondary
        })
        .child(div().min_w_0().child(text))
}

fn menu_surface(cx: &App) -> gpui::Div {
    super::menu::surface(cx).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

impl Render for AutomationPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.place_focus(window, cx);
        let t = copy(cx);
        let p = cx.theme().palette;
        let entity = cx.entity();
        let dispatch: dsh_client_ui_schedule::units::u149a::TaskManagerDispatch =
            Rc::new(move |gesture, window, cx| {
                let popover = match gesture {
                    TaskManagerGesture::CreateMenu => Some(CREATE_MENU),
                    TaskManagerGesture::ClearMenu => Some(CLEAR_MENU),
                    _ => None,
                };
                if popover.is_some_and(|id| super::press::closed_at(id, window.mouse_position())) {
                    return;
                }
                let _ = entity.update(cx, |page, cx| page.gesture(gesture, cx));
            });
        let selected = self.detail.as_ref().map(|detail| detail.id.clone());
        let locale = t.t_key("time.locale", None);
        let zone = self.list_zone();
        let inset = page_inline_inset(f32::from(window.viewport_size().width));
        let top = heading_clearance(window);
        let now = self.now();
        let zone_label = |name: &str| editor::list_zone_label(name, &t, now);
        let list = render_task_manager_list_with_search(
            &self.records,
            self.filter,
            &self.search,
            self.state == CatalogState::Ready,
            selected.as_deref(),
            self.clearing,
            now,
            &locale,
            &zone,
            &zone_label,
            Some((
                self.search_input.clone().into_any_element(),
                self.search_input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window),
            )),
            inset,
            &dispatch,
            &t,
            cx,
        );
        let failed = self.state == CatalogState::Failed;
        let list_pane = div()
            .id("task-list-scroll")
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll)
            .pr(px(LIST_GUTTER))
            .child(div().flex_none().h(px(top)))
            .child(list)
            .when(failed, |pane| {
                pane.child(
                    div()
                        .flex()
                        .justify_center()
                        .gap(px(8.0))
                        .text_color(p.alias_label_tertiary)
                        .child(t.t_key("list.error", None))
                        .child(
                            div()
                                .id("task-catalog-retry")
                                .cursor_pointer()
                                .text_color(p.alias_label_primary)
                                .on_click(cx.listener(|page, _, _, cx| page.refresh(cx)))
                                .child(t.t_key("list.retry", None)),
                        ),
                )
            });
        let theme = cx.theme();
        let list_scrollbar = self
            .list_scrollbar
            .always(
                &self.list_scroll,
                theme.scrollbar_thumb(Elevation::L1, false),
                theme.scrollbar_thumb(Elevation::L1, true),
            )
            .right(px(2.0));
        let list_pane = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .child(list_pane)
            .child(list_scrollbar);
        // As the last frame laid the pane out; a menu opens over a drawn page.
        let pane = self.list_scroll.bounds().size.width;
        let beside = ((f32::from(pane) - LIST_GUTTER - 960.0 - 2.0 * inset) / 2.0).max(0.0);
        let menu_right = LIST_GUTTER + beside + inset;
        let scrolled = self.list_scroll.offset().y;
        let create_menu = self.create_menu.then(|| {
            let entity = cx.entity();
            let menu_dispatch: dsh_client_ui_schedule::units::u149a::CreateMethodDispatch =
                Rc::new(move |gesture, _, cx| {
                    let _ = entity.update(cx, |page, cx| match gesture {
                        CreateFlowGesture::CreateInSession => {
                            page.gesture(TaskManagerGesture::ChatCreate, cx)
                        }
                        CreateFlowGesture::CreateManually => {
                            page.gesture(TaskManagerGesture::ManualCreate, cx)
                        }
                        _ => {
                            page.create_menu = false;
                            cx.notify();
                        }
                    });
                });
            div()
                .absolute()
                .top(px(64.0 + top) + scrolled)
                .right(px(menu_right))
                .child(
                    gpui::deferred(
                        gpui::anchored()
                            .anchor(gpui::Corner::TopRight)
                            .snap_to_window_with_margin(px(8.0))
                            .child(
                                super::motion::menu("task-create-menu", render_create_method_menu(&menu_dispatch, &t, cx)
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_mouse_down_out(cx.listener(
                                        |page, event: &gpui::MouseDownEvent, _, cx| {
                                            super::press::dismissed(CREATE_MENU, event.position);
                                            page.create_menu = false;
                                            cx.notify();
                                        },
                                    ))),
                            ),
                    )
                    .with_priority(3),
                )
        });
        let clear_menu = (self.clear_menu && self.filter != StatusFilter::Active).then(|| {
            let label = if self.clearing { "clear.pending" } else { "clear.action" };
            let row = self.action_row(
                "clear-inactive",
                "trash-outline",
                t.t_key(label, None),
                MenuAction::ClearEnded,
                super::menu::Tone::Danger,
                cx,
            );
            let menu = self.menu_card(CLEAR_MENU, cx).child(row);
            div().absolute().top(px(170.0 + top) + scrolled).right(px(menu_right)).child(
                gpui::deferred(
                    gpui::anchored()
                        .anchor(gpui::Corner::TopRight)
                        .snap_to_window_with_margin(px(8.0))
                        .child(super::motion::menu("task-clear-menu", menu)),
                )
                .with_priority(3),
            )
        });
        self.sync_fields(cx);
        let popover = self.render_popover(window, cx);
        // Where two columns do not fit, as on a phone, the task takes the page.
        let narrow = window.viewport_size().width < px(600.0);
        let detail = if self.manual.is_some() {
            self.render_manual(narrow, top, cx)
        } else {
            self.render_detail(narrow, cx)
        };
        let confirm = self.render_confirm(window, cx);
        let _ = DraftTargetKind::New;
        div()
            .relative()
            .flex()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .bg(p.alias_bg_base)
            .text_color(p.alias_label_primary)
            .text_size(px(14.0))
            .children((!narrow || detail.is_none()).then(|| {
                list_pane.children(create_menu).children(clear_menu)
            }))
            .children(detail)
            .children(confirm)
            .children(popover)
    }
}
