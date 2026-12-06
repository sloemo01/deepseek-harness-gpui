//! The Automation tasks page (oracle `ui-schedule` `TaskManagerPage` with its
//! `TaskDetail`): the Host task catalog with status filters and search, the
//! create menu, manual creation, and the selected task's detail with pause,
//! resume, run now, delete, rule editing and delivery records.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use dsh_client_ui_schedule::units::u148a::model::{
    CatalogStatus, ScheduleCatalogEntry, ScheduleDeliveryHistoryPage,
};
use dsh_client_ui_schedule::units::u148a::schedule_format::next_run_parts;
use dsh_client_ui_schedule::units::u148a::task_record::{TaskView, task_session_id};
use dsh_client_ui_schedule::units::u148d::TaskManagerCopy;
use dsh_client_ui_schedule::units::u149a::delivery_history::DeliveryHistoryViewInput;
use dsh_client_ui_schedule::units::u149a::{
    CreateFlowGesture, DeliveryHistoryEffect, DeliveryHistoryEvent, DeliveryHistoryGesture,
    DeliveryHistoryReducer, DeliveryHistoryResult, DraftTargetKind, ManualCreatePanelGesture,
    ProjectChoices, RemoteResult, ScheduleDeliveryHistoryMiss, StatusFilter, TaskEditorDraft,
    TaskEditorGesture, TaskManagerGesture, WorkspaceChoiceInput, apply_clock_pick, apply_date_pick,
    change_frequency, change_target, create_request_from_draft, create_submission_ready,
    ended_count, manual_create_dirty, new_task_draft, page_inline_inset, project_choices,
    render_create_method_menu, render_delivery_history, render_manual_create_panel,
    render_task_editor_fields_with, render_task_manager_list_with_search, task_draft,
    task_draft_issue, task_draft_patch, task_name, toggle_weekday,
};
use dsh_ui_prelude::{
    ActiveTheme, Elevation,
    composer::{ComposerInput, ComposerInputEvent, Draft},
    icons::icon,
    locale::Catalog,
    metrics::radius,
    scrollbar::Scrollbar,
};
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, Focusable as _, FontWeight, IntoElement,
    MouseButton, ParentElement, Render, ScrollHandle, SharedString, Styled, Subscription, Window, div,
    prelude::*, px, relative,
};
use serde_json::{Value, json};

use crate::transport;

mod editor;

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

/// The selected task's local editing and action state.
struct Detail {
    id: String,
    tab: DetailTab,
    /// Edited draft; `None` until the first edit.
    draft: Option<TaskEditorDraft>,
    menu: bool,
    pending: bool,
    failure: Option<&'static str>,
    history: DeliveryHistoryReducer,
    expanded: BTreeSet<String>,
    retention_open: bool,
}

/// Oracle `.pageScroll` keeps its 9px scrollbar rail whether or not it scrolls.
const SCROLL_GUTTER: f32 = 9.0;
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
    create_menu: bool,
    manual: Option<(TaskEditorDraft, bool, Option<&'static str>)>,
    clear_menu: bool,
    clear_confirm: bool,
    clearing: bool,
    delete_confirm: Option<String>,
    workspaces: Vec<(String, String, String)>,
    /// Titles of the sessions that can be opened.
    sessions: BTreeMap<String, String>,
    new_session_limit: Limit,
    read: u64,
    fields: Option<editor::Fields>,
    popover: Option<editor::Open>,
    _search: Subscription,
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

impl AutomationPage {
    pub(super) fn new(
        workspaces: Vec<(String, String, String)>,
        window: &mut Window,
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
        let _ = window;
        let mut page = Self {
            records: Vec::new(),
            state: CatalogState::Loading,
            filter: StatusFilter::Active,
            search: String::new(),
            search_input,
            list_scroll: ScrollHandle::new(),
            list_scrollbar: Scrollbar::default(),
            detail: None,
            create_menu: false,
            manual: None,
            clear_menu: false,
            clear_confirm: false,
            clearing: false,
            delete_confirm: None,
            workspaces,
            sessions: BTreeMap::new(),
            new_session_limit: Limit::Unread,
            read: 0,
            fields: None,
            popover: None,
            _search: subscription,
        };
        page.refresh(cx);
        page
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

    /// Close the topmost menu or dialog. Returns whether one was open.
    pub(super) fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.popover.take().is_some() {
        } else if self.delete_confirm.is_some() || self.clear_confirm {
            self.close_confirm(cx);
        } else if self.create_menu || self.clear_menu {
            self.create_menu = false;
            self.clear_menu = false;
        } else if let Some(detail) = self.detail.as_mut().filter(|detail| detail.menu) {
            detail.menu = false;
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
                        if let Some(detail) = &page.detail
                            && !page.records.iter().any(|row| row.id() == detail.id)
                        {
                            page.detail = None;
                        }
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
            .map(|(_, path, title)| WorkspaceChoiceInput {
                title: title.clone(),
                path: path.clone(),
            })
            .collect();
        project_choices(&inputs, &copy(cx).t_key("host.defaultProject", None))
    }

    fn task(&self, id: &str) -> Option<&ScheduleCatalogEntry> {
        self.records.iter().find(|row| row.id() == id)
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
            TaskManagerGesture::Status(filter) => self.filter = filter,
            TaskManagerGesture::Search(text) => self.search = text,
            TaskManagerGesture::ClearSearch => {
                self.search.clear();
                self.search_input
                    .update(cx, |input, cx| input.set_draft(Draft::new(""), cx));
            }
            TaskManagerGesture::ClearMenu => self.clear_menu = !self.clear_menu,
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
            draft: None,
            menu: false,
            pending: false,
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
        let Some(detail) = &self.detail else { return };
        let Some(task) = self.task(&detail.id) else {
            return;
        };
        let request = json!({
            "action": "update",
            "id": task.id(),
            "patch": { "active": task.status != CatalogStatus::Active },
            "expectedUpdatedAt": task.updated_at,
        });
        self.edit(request, cx);
    }

    fn edit(&mut self, request: Value, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        if detail.pending {
            return;
        }
        detail.pending = true;
        detail.failure = None;
        let deleting = request["action"] == "delete";
        cx.spawn(async move |page, cx| {
            let result =
                transport::unary::<Value>("schedule/edit", json!({ "request": request })).await;
            let _ = page.update(cx, |page, cx| {
                let deleted = result
                    .as_ref()
                    .ok()
                    .and_then(|value| value.get("deleted"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if let Some(detail) = &mut page.detail {
                    detail.pending = false;
                    detail.failure = match &result {
                        Ok(value) => match refusal(value) {
                            Some("schedule_conflict") => Some("host.conflict"),
                            Some(_) => Some("detail.missing"),
                            None => {
                                detail.draft = None;
                                None
                            }
                        },
                        Err(error) => {
                            log::warn!("schedule/edit: {error}");
                            Some("host.saveFailed")
                        }
                    };
                }
                if deleting {
                    let (tone, key) = if deleted {
                        (Tone::Success, "toast.deleted")
                    } else {
                        (Tone::Warning, "toast.deleteFailed")
                    };
                    let text = copy(cx).t_key(key, None);
                    cx.emit(AutomationEvent::Notice(tone, text));
                    if let Some(detail) = &mut page.detail {
                        detail.failure = None;
                    }
                }
                if deleted {
                    page.detail = None;
                }
                page.refresh(cx);
            });
        })
        .detach();
    }

    fn run_now(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        detail.menu = false;
        detail.pending = true;
        let id = detail.id.clone();
        cx.spawn(async move |page, cx| {
            let result =
                transport::unary::<Value>("schedule/run", json!({ "request": { "id": id } })).await;
            let _ = page.update(cx, |page, cx| {
                if let Some(detail) = &mut page.detail {
                    detail.pending = false;
                    detail.failure = match &result {
                        Ok(value) => match refusal(value) {
                            Some("schedule_execution_pending") => Some("host.executionPending"),
                            Some(_) => Some("detail.missing"),
                            None => None,
                        },
                        Err(error) => {
                            log::warn!("schedule/run: {error}");
                            Some("host.runFailed")
                        }
                    };
                }
                page.refresh(cx);
            });
        })
        .detach();
    }

    fn delete_task(&mut self, id: String, cx: &mut Context<Self>) {
        self.delete_confirm = None;
        let expected = self.task(&id).and_then(|task| task.updated_at.clone());
        self.edit(
            json!({ "action": "delete", "id": id, "expectedUpdatedAt": expected }),
            cx,
        );
    }

    fn save_detail(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else { return };
        let Some(draft) = detail.draft.clone() else {
            return;
        };
        let Some(task) = self.task(&detail.id).cloned() else {
            return;
        };
        let patch = task_draft_patch(&draft, &task, true);
        let request = json!({
            "action": "update",
            "id": task.id(),
            "patch": patch,
            "expectedUpdatedAt": task.updated_at,
        });
        self.edit(request, cx);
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
        let request = create_request_from_draft(draft, &projects);
        cx.spawn(async move |page, cx| {
            let result =
                transport::unary::<Value>("schedule/create", json!({ "request": request })).await;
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
                        if let Err(error) = &other {
                            log::warn!("schedule/create: {error}");
                        }
                        if let Some((_, busy, failure)) = &mut page.manual {
                            *busy = false;
                            *failure = Some("host.createFailed");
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
        default_cwd: &str,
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
                next = change_target(draft, kind, session, default_cwd);
            }
            TaskEditorGesture::Project(cwd) => next.cwd = cwd,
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
        let default_cwd = self.projects(cx).default_cwd;
        let Some(detail) = &self.detail else { return };
        let Some(task) = self.task(&detail.id).cloned() else {
            return;
        };
        let base = detail.draft.clone().unwrap_or_else(|| task_draft(&task));
        let next = Self::edited(&base, gesture, Some(&task), &default_cwd);
        if let Some(detail) = &mut self.detail {
            detail.draft = (next != task_draft(&task)).then_some(next);
            detail.failure = None;
        }
        cx.notify();
    }

    fn manual_apply(&mut self, gesture: TaskEditorGesture, cx: &mut Context<Self>) {
        let default_cwd = self.projects(cx).default_cwd;
        if let Some((draft, _, failure)) = &mut self.manual {
            *draft = Self::edited(draft, gesture, None, &default_cwd);
            *failure = None;
        }
        cx.notify();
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

fn icon_button(id: &'static str, glyph: &'static str, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(radius::MD))
        .cursor_pointer()
        .text_color(p.alias_label_tertiary)
        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        .child(icon(glyph).size(16.0))
}

impl AutomationPage {
    fn render_detail(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = copy(cx);
        let p = cx.theme().palette;
        let projects = self.projects(cx);
        let shown = self.detail.as_ref()?;
        let task = self.task(&shown.id)?.clone();
        let starts_sessions = shown
            .draft
            .as_ref()
            .map_or_else(|| task_draft(&task).target, |draft| draft.target)
            == DraftTargetKind::New;
        let limit =
            (shown.tab == DetailTab::Rule && starts_sessions).then(|| self.new_session_limit(cx));
        let detail = self.detail.as_ref()?;
        let entity = cx.entity();
        let draft = detail.draft.clone().unwrap_or_else(|| task_draft(&task));
        let dirty = detail.draft.is_some();
        let pending = detail.pending;
        let executing = task.execution_active == Some(true);
        let tab = detail.tab;
        let now = crate::platform::date_now() as i64;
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
        let pause_key = if task.status == CatalogStatus::Active {
            "pause-outline"
        } else {
            "play-outline"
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
                            icon_button("detail-toggle", pause_key, cx)
                                .when(
                                    dirty || executing || task.status == CatalogStatus::Ended,
                                    |b| b.opacity(0.4),
                                )
                                .on_click(cx.listener(move |page, _, _, cx| {
                                    if !dirty && !executing {
                                        page.toggle_active(cx);
                                    }
                                })),
                        )
                        .child(icon_button("detail-more", "ellipsis-outline", cx).on_click(
                            cx.listener(|page, event, _, cx| {
                                if super::press::closed_by(DETAIL_MENU, event) {
                                    return;
                                }
                                if let Some(detail) = &mut page.detail {
                                    detail.menu = !detail.menu;
                                }
                                cx.notify();
                            }),
                        ))
                        .child(icon_button("detail-close", "close-outline", cx).on_click(
                            cx.listener(|page, _, _, cx| {
                                page.detail = None;
                                cx.notify();
                            }),
                        ))
                        .when(detail.menu, |actions| {
                            let run_held = pending || dirty || executing;
                            let id = task.id().to_owned();
                            actions.child(
                            div().absolute().top(px(32.0)).right(px(36.0)).child(
                                gpui::deferred(
                                    gpui::anchored()
                                        .anchor(gpui::Corner::TopRight)
                                        .snap_to_window_with_margin(px(8.0))
                                        .child(
                                            menu_surface(cx)
                                                .on_mouse_down_out(cx.listener(
                                                    |page, event: &gpui::MouseDownEvent, _, cx| {
                                                        super::press::dismissed(
                                                            DETAIL_MENU,
                                                            event.position,
                                                        );
                                                        if let Some(detail) = &mut page.detail {
                                                            detail.menu = false;
                                                        }
                                                        cx.notify();
                                                    },
                                                ))
                                                .child(
                                                    menu_item(
                                                        "detail-run",
                                                        t.t_key("host.run", None),
                                                        !run_held,
                                                        cx,
                                                    )
                                                    .on_click(cx.listener(move |page, _, _, cx| {
                                                        if !run_held {
                                                            page.run_now(cx);
                                                        }
                                                    })),
                                                )
                                                .child(
                                                    menu_item(
                                                        "detail-delete",
                                                        t.t_key("delete.action", None),
                                                        !(pending || dirty || executing),
                                                        cx,
                                                    )
                                                    .on_click(cx.listener(move |page, _, _, cx| {
                                                        if let Some(detail) = &mut page.detail {
                                                            detail.menu = false;
                                                        }
                                                        page.delete_confirm = Some(id.clone());
                                                        cx.notify();
                                                    })),
                                                ),
                                        ),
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
                let issue = dirty
                    .then(|| task_draft_issue(&draft, None))
                    .flatten()
                    .and_then(|issue| issue.key());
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
                    .when(executing, |body| {
                        body.child(notice(t.t_key("host.executionActive", None), cx))
                    })
                    .when_some(detail.failure, |body, key| {
                        body.child(notice(t.t_key(key, None), cx))
                    })
                    .child(render_task_editor_fields_with(
                        "detail",
                        &draft,
                        &projects,
                        pending || executing,
                        false,
                        Some(&task),
                        &dispatch,
                        self.editor_inputs(cx),
                        &t,
                        cx,
                    ))
                    .children(limit)
                    .when_some(issue, |body, key| {
                        body.child(notice(t.t_key(key, None), cx))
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
                        .text_color(p.alias_label_tertiary)
                        .child(t.t_key("host.sessionAfterFirstRun", None))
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
        let valid = task_draft_issue(&draft, None).is_none();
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
                    dirty,
                    cx,
                )
                .on_click(cx.listener(|page, _, _, cx| {
                    if let Some(detail) = &mut page.detail {
                        detail.draft = None;
                        detail.failure = None;
                    }
                    cx.notify();
                })),
            )
            .child(
                button(
                    "detail-save",
                    t.t_key(if pending { "rule.saving" } else { "rule.save" }, None)
                        .into(),
                    true,
                    dirty && valid && !pending && !executing,
                    cx,
                )
                .on_click(cx.listener(move |page, _, _, cx| {
                    if dirty && valid && !pending && !executing {
                        page.save_detail(cx);
                    }
                })),
            );

        Some(
            div()
                .id("task-detail")
                .flex()
                .flex_col()
                .flex_none()
                .w(relative(0.47))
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

    fn render_manual(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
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
        let close = cx.listener(|page, _: &gpui::ClickEvent, _, cx| {
            page.close_confirm(cx);
        });
        let card = div()
            .flex()
            .flex_col()
            .w(px(380.0))
            .max_w_full()
            .pb(px(24.0))
            .gap(px(20.0))
            .rounded(px(28.0))
            .bg(p.alias_bg_layer_2)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                                icon_button("confirm-close", "close-outline", cx)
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
                    div()
                        .px(px(24.0))
                        .text_size(px(13.0))
                        .line_height(px(22.0))
                        .text_color(p.alias_label_secondary)
                        .line_clamp(3)
                        .child(body),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .px(px(24.0))
                    .child(
                        button(
                            "confirm-cancel",
                            t.t_key("delete.cancel", None).into(),
                            false,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(|page, _, _, cx| page.close_confirm(cx))),
                    )
                    .child(
                        button("confirm-accept", confirm.into(), false, !self.clearing, cx)
                            .on_click(cx.listener(move |page, _, _, cx| {
                                on_confirm(page, cx);
                                cx.notify();
                            })),
                    ),
            );
        let viewport = window.viewport_size();
        Some(
            gpui::deferred(
                gpui::anchored().position(gpui::Point::default()).child(
                    div()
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
                        .child(super::motion::modal_enter(
                            "automation-confirm-motion",
                            card,
                        )),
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

fn notice(text: String, cx: &App) -> impl IntoElement {
    div()
        .mb(px(12.0))
        .text_size(px(12.0))
        .line_height(px(19.2))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(text)
}

fn menu_surface(cx: &App) -> gpui::Div {
    super::menu::surface(cx).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

fn menu_item(
    id: &'static str,
    label: String,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .flex()
        .items_center()
        .h(px(34.0))
        .px(px(8.0))
        .rounded(px(radius::MD))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(p.alias_label_primary)
        .when(enabled, |row| {
            row.cursor_pointer()
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        })
        .when(!enabled, |row| row.opacity(0.45))
        .child(label)
}

impl Render for AutomationPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        let zone = system_zone();
        let inset = page_inline_inset(f32::from(window.viewport_size().width));
        let list = render_task_manager_list_with_search(
            &self.records,
            self.filter,
            &self.search,
            self.state == CatalogState::Ready,
            selected.as_deref(),
            self.clearing,
            crate::platform::date_now() as i64,
            &locale,
            &zone,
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
            .pr(px(SCROLL_GUTTER))
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll)
            .child(list)
            .when(failed, |pane| {
                pane.child(
                    div()
                        .flex()
                        .justify_center()
                        .gap(px(8.0))
                        .text_color(p.alias_label_tertiary)
                        .child(t.t_key("catalog.error", None))
                        .child(
                            div()
                                .id("task-catalog-retry")
                                .cursor_pointer()
                                .text_color(p.alias_label_primary)
                                .on_click(cx.listener(|page, _, _, cx| page.refresh(cx)))
                                .child(t.t_key("catalog.retry", None)),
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
                .top(px(64.0))
                .right(px(inset + SCROLL_GUTTER))
                .child(
                    gpui::deferred(
                        gpui::anchored()
                            .anchor(gpui::Corner::TopRight)
                            .snap_to_window_with_margin(px(8.0))
                            .child(
                                render_create_method_menu(&menu_dispatch, &t, cx)
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_mouse_down_out(cx.listener(
                                        |page, event: &gpui::MouseDownEvent, _, cx| {
                                            super::press::dismissed(CREATE_MENU, event.position);
                                            page.create_menu = false;
                                            cx.notify();
                                        },
                                    )),
                            ),
                    )
                    .with_priority(3),
                )
        });
        let clear_menu = (self.clear_menu && self.filter != StatusFilter::Active).then(|| {
            div()
                .absolute()
                .top(px(170.0))
                .right(px(inset + SCROLL_GUTTER))
                .child(
                    gpui::deferred(
                        gpui::anchored()
                            .anchor(gpui::Corner::TopRight)
                            .snap_to_window_with_margin(px(8.0))
                            .child(
                                menu_surface(cx)
                                    .on_mouse_down_out(cx.listener(
                                        |page, event: &gpui::MouseDownEvent, _, cx| {
                                            super::press::dismissed(CLEAR_MENU, event.position);
                                            page.clear_menu = false;
                                            cx.notify();
                                        },
                                    ))
                                    .child(
                                        menu_item(
                                            "clear-inactive",
                                            t.t_key(
                                                if self.clearing {
                                                    "clear.pending"
                                                } else {
                                                    "clear.action"
                                                },
                                                None,
                                            ),
                                            !self.clearing,
                                            cx,
                                        )
                                        .text_color(p.alias_state_error_primary)
                                        .on_click(
                                            cx.listener(|page, _, _, cx| {
                                                page.clear_menu = false;
                                                page.clear_confirm = true;
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .with_priority(3),
                )
        });
        self.sync_fields(cx);
        let popover = self.render_popover(window, cx);
        let detail = if self.manual.is_some() {
            self.render_manual(cx)
        } else {
            self.render_detail(cx)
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
            .child(list_pane)
            .children(detail)
            .children(create_menu)
            .children(clear_menu)
            .children(confirm)
            .children(popover)
    }
}
