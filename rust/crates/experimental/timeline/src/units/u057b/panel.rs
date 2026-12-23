//! Timeline right-sidebar panel composition, tab state, details navigation, and native chrome.

use std::rc::Rc;

use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    self, ClickEvent, Entity, FocusHandle, KeyDownEvent, Render, Window, div, px,
};
use dsh_ui_prelude::scrollbar::Scrollbar;
use dsh_ui_prelude::theme::{ActiveTheme, Elevation};

use crate::units::u053b::records::{AnnotationTarget, ReportSource, TimelineView};
use crate::units::u053b::tasks::measure_all;
use crate::units::u057b::actions::{AnnotationRequest, PriorityRequest};
use crate::units::u057b::annotations::{
    AnnotationEditorEvent, AnnotationEditorView, AnnotationsView,
};
use crate::units::u057b::annotations::{discussion_target_title, newest_first};
use crate::units::u057b::store::{AnnotationDraftPatch, AnnotationMessageKey};
use crate::units::u057b::store::{DetailPage, DetailTarget, TimelineTab, ViewState};
use crate::units::u057b::task_actions::{PlaybackState, TaskActionsView, TaskControlEvent};
use crate::units::u057b::task_tree::{TaskTreeEvent, TaskTreeView};
use crate::units::u057c::copy;
use crate::units::u057c::style;
use crate::units::u074b::{
    DetailsSlots, MarkdownControls, MarkdownLabels, ReportDetailSlots, TimelineCopy, render_details,
};

#[path = "schedule.rs"]
mod schedule;

/// Oracle tab keyboard behavior. Home/End jump; both arrow keys cycle forward modulo two.
pub fn tab_after_key(current: TimelineTab, key: &str) -> Option<TimelineTab> {
    match key {
        "Home" => Some(TimelineTab::Tasks),
        "End" => Some(TimelineTab::Timeline),
        "ArrowRight" | "ArrowLeft" => Some(match current {
            TimelineTab::Tasks => TimelineTab::Timeline,
            TimelineTab::Timeline => TimelineTab::Tasks,
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PanelEvent {
    ConsumeSelection,
    TaskTree(TaskTreeEvent),
    OpenTask {
        tree: String,
        task: Option<String>,
    },
    OpenReport(String),
    Back,
    /// The detail control strip changed a task's priority.
    Priority(PriorityRequest),
    /// The detail editor saved a discussion note; answer with `annotation_settled`.
    Annotate(AnnotationRequest),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PanelSettings {
    pub progress_decimals: u32,
    pub segmented_progress: bool,
    pub reports_enabled: bool,
    /// Report cadence that sets the schedule's configured columns.
    pub cadence: crate::units::u053b::policy::ReportCadence,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            progress_decimals: 2,
            segmented_progress: true,
            reports_enabled: true,
            cadence: crate::units::u053b::policy::DEFAULT_REPORT_CADENCE,
        }
    }
}

/// Native Timeline sidebar panel. Projection/session/store ownership remains outside; this
/// view applies the same deterministic navigation and visibility state before delegating edits.
pub struct TimelinePanelView {
    pub focus: FocusHandle,
    pub session_id: String,
    pub view: Option<Rc<TimelineView>>,
    /// What the panel lies on: the labels of the schedule cover its lines with it.
    pub surface: Option<gpui::Rgba>,
    pub state: ViewState,
    pub playback: PlaybackState,
    pub running: bool,
    pub settings: PanelSettings,
    pub language: String,
    pub sidebar_expanded_visible: bool,
    pub selection_pending: bool,
    pub events: Vec<PanelEvent>,
    task_tree: Entity<TaskTreeView>,
    /// The open task detail's control strip, keyed by its target.
    detail_actions: Option<(DetailTarget, Entity<TaskActionsView>)>,
    /// The open detail's discussion editor, keyed by its target.
    detail_editor: Option<(DetailTarget, Entity<AnnotationEditorView>)>,
    report_children_open: bool,
    task_history_open: bool,
    markdown_controls: MarkdownControls,
    schedule: schedule::ScheduleUi,
    /// Place in the lists; a detail page scrolls on its own.
    scroll: gpui::ScrollHandle,
    bar: Scrollbar,
}

impl TimelinePanelView {
    pub fn new(
        session_id: impl Into<String>,
        playback: PlaybackState,
        language: impl Into<String>,
        cx: &mut gpui::Context<Self>,
    ) -> Self {
        let session_id = session_id.into();
        let language = language.into();
        let tree_view =
            Self::new_task_tree(session_id.clone(), playback.clone(), language.clone(), cx);
        Self {
            focus: cx.focus_handle(),
            session_id,
            view: None,
            surface: None,
            state: ViewState::default(),
            playback,
            running: false,
            settings: PanelSettings::default(),
            language,
            sidebar_expanded_visible: false,
            selection_pending: false,
            events: vec![],
            task_tree: tree_view,
            detail_actions: None,
            detail_editor: None,
            report_children_open: false,
            task_history_open: false,
            markdown_controls: MarkdownControls::default(),
            schedule: schedule::ScheduleUi::default(),
            scroll: gpui::ScrollHandle::new(),
            bar: Scrollbar::default(),
        }
    }

    fn new_task_tree(
        session_id: String,
        playback: PlaybackState,
        language: String,
        cx: &mut gpui::Context<Self>,
    ) -> Entity<TaskTreeView> {
        let tree_view = cx.new(|cx| {
            TaskTreeView::new(
                session_id,
                TimelineView::default(),
                playback,
                language,
                cx.focus_handle(),
            )
        });
        // Child views queue their events and notify only themselves; draining here
        // lets the panel's own observers see the resulting panel events.
        cx.observe(&tree_view, |this, child, cx| {
            if child != this.task_tree {
                return;
            }
            this.drain_task_tree(cx);
            cx.notify();
        })
        .detach();
        tree_view
    }

    /// Replacing the child also retires click listeners from the previous frame.
    /// Reusing it could target a different session with the same imported tree id.
    pub fn switch_session(&mut self, session: String, cx: &mut gpui::Context<Self>) {
        self.session_id = session;
        self.events.clear();
        self.selection_pending = false;
        self.state = ViewState::default();
        self.view = None;
        self.detail_actions = None;
        self.detail_editor = None;
        self.playback = PlaybackState::default();
        self.task_tree = Self::new_task_tree(
            self.session_id.clone(),
            self.playback.clone(),
            self.language.clone(),
            cx,
        );
        cx.notify();
    }

    /// The host has already selected or forgotten the affected tree. Publish
    /// that state to the nested page without sending another task event.
    pub fn transfer_message(&mut self, message: Option<String>, cx: &mut gpui::Context<Self>) {
        self.task_tree.update(cx, |tree, _| {
            tree.state = self.state.clone();
            tree.message = message;
            tree.popup = None;
        });
        cx.notify();
    }

    /// Selecting Timeline externally resets viewing choices and consumes the selection once.
    pub fn apply_external_selection(&mut self) {
        if !self.selection_pending {
            return;
        }
        self.state.tree = None;
        self.state.tab = TimelineTab::Tasks;
        self.state.details.tasks.clear();
        self.state.details.timeline.clear();
        self.events.push(PanelEvent::ConsumeSelection);
        self.selection_pending = false;
    }

    pub fn open_detail(&mut self, target: DetailTarget, scroll_top: f64) {
        let tab = self.state.tab;
        self.state
            .pages_mut(tab)
            .push(DetailTargetPage::new(target, scroll_top).0);
    }

    pub fn back_detail(&mut self) -> Option<DetailPage> {
        let tab = self.state.tab;
        self.state.pages_mut(tab).pop()
    }

    pub fn take_events(&mut self) -> Vec<PanelEvent> {
        std::mem::take(&mut self.events)
    }

    /// Oracle `Details`: the task or report page with its annotations, editor and controls.
    fn detail_page(
        &mut self,
        target: &DetailTarget,
        view: &TimelineView,
        language: &str,
        cx: &mut gpui::Context<Self>,
    ) -> gpui::AnyElement {
        use crate::units::u074b::DetailBackAction;
        use crate::units::u074b::report_details::{OpenReportAction, ToggleDetailsAction};
        use crate::units::u074b::task_history::ToggleAction;
        use std::rc::Rc;
        let weak = cx.entity().downgrade();
        let back: DetailBackAction = {
            let weak = weak.clone();
            Rc::new(move |_window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.back_detail();
                    this.events.push(PanelEvent::Back);
                    cx.notify();
                });
            })
        };
        let open_report: OpenReportAction = {
            let weak = weak.clone();
            Rc::new(move |id, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.open_detail(DetailTarget::Report { report: id.clone() }, 0.0);
                    this.events.push(PanelEvent::OpenReport(id));
                    cx.notify();
                });
            })
        };
        let toggle_children: ToggleDetailsAction = {
            let weak = weak.clone();
            Rc::new(move |open, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.report_children_open = open;
                    cx.notify();
                });
            })
        };
        let toggle_history: ToggleAction = {
            let weak = weak.clone();
            Rc::new(move |open, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.task_history_open = open;
                    cx.notify();
                });
            })
        };
        let annotations: Vec<_> = view
            .annotations
            .iter()
            .filter(|annotation| match (&annotation.target, target) {
                (
                    AnnotationTarget::Task { tree, task },
                    DetailTarget::Task { tree: t, task: k },
                ) => tree == t && task == k,
                (AnnotationTarget::Report { report }, DetailTarget::Report { report: r }) => {
                    report == r
                }
                _ => false,
            })
            .cloned()
            .collect();
        let count = annotations.len();
        let language_owned = language.to_owned();
        let list = cx
            .new(|_| AnnotationsView {
                annotations,
                targets: vec![None; count],
                language: language_owned,
            })
            .into_any_element();
        let editor = self
            .detail_editor
            .as_ref()
            .filter(|(current, editor)| current == target && editor.read(cx).draft.open)
            .map(|(_, editor)| editor.clone().into_any_element());
        let copy = TimelineCopy::new(language);
        let labels = MarkdownLabels::new(copy);
        let slots = match target {
            DetailTarget::Task { .. } => DetailsSlots {
                report: ReportDetailSlots::default(),
                task_annotations: Some(list),
                task_annotation_editor: editor,
                task_actions: self
                    .detail_actions
                    .as_ref()
                    .map(|(_, actions)| actions.clone().into_any_element()),
            },
            DetailTarget::Report { .. } => {
                let note_open = editor.is_some();
                let target = target.clone();
                let theme = cx.theme();
                let p = theme.palette;
                // Oracle `.timeline-task-action.timeline-report-note`.
                let note = div()
                    .id("timeline-report-note")
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .w_full()
                    .min_h(px(style::TASK_ACTION_MIN_HEIGHT))
                    .p(px(8.0))
                    .rounded(px(dsh_ui_prelude::metrics::radius::MD))
                    .border(px(0.5))
                    .cursor_pointer()
                    .map(|this| {
                        if note_open {
                            this.text_color(p.alias_link)
                                .border_color(p.alias_link)
                                .bg(style::color_mix_8(p.alias_link))
                        } else {
                            this.border_color(p.alias_border_l1)
                                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                        }
                    })
                    .child(dsh_ui_prelude::icon("list-pen-outline").size(18.0))
                    .child(copy.t("addAnnotation"))
                    .on_click(cx.listener(move |this, _event: &ClickEvent, _window, cx| {
                        this.toggle_editor(target.clone(), cx);
                        cx.notify();
                    }))
                    .into_any_element();
                DetailsSlots {
                    report: ReportDetailSlots {
                        annotations: Some(list),
                        annotation_editor: editor,
                        add_annotation_action: Some(note),
                    },
                    ..Default::default()
                }
            }
        };
        let target = match target {
            DetailTarget::Task { tree, task } => {
                crate::units::u074b::DetailTarget::task(tree.clone(), task.clone())
            }
            DetailTarget::Report { report } => {
                crate::units::u074b::DetailTarget::report(report.clone())
            }
        };
        let decimals = self.settings.progress_decimals.min(u8::MAX as u32) as u8;
        render_details(
            view,
            language,
            &target,
            decimals,
            back,
            open_report,
            self.report_children_open,
            toggle_children,
            self.task_history_open,
            toggle_history,
            copy,
            &labels,
            &self.markdown_controls,
            slots,
            cx,
        )
    }

    fn surface(&self, cx: &gpui::App) -> gpui::Hsla {
        self.surface
            .unwrap_or(cx.theme().palette.alias_bg_base)
            .into()
    }

    fn drain_task_tree(&mut self, cx: &mut gpui::Context<Self>) {
        let child_events = self.task_tree.update(cx, |tree, _| {
            current_tree_events(tree, &self.session_id, self.view.as_deref(), &self.state)
        });
        if child_events.is_empty() {
            return;
        }
        self.state = self.task_tree.read(cx).state.clone();
        for event in child_events {
            if let TaskTreeEvent::OpenTask { tree, task } = &event {
                self.state.tree = Some(tree.clone());
                self.state.tab = TimelineTab::Tasks;
                self.open_detail(
                    DetailTarget::Task {
                        tree: tree.clone(),
                        task: task.clone(),
                    },
                    0.0,
                );
                self.events.push(PanelEvent::OpenTask {
                    tree: tree.clone(),
                    task: Some(task.clone()),
                });
            }
            self.events.push(PanelEvent::TaskTree(event));
        }
        let state = self.state.clone();
        self.task_tree.update(cx, |tree, _cx| tree.state = state);
    }

    fn drain_detail_actions(&mut self, cx: &mut gpui::Context<Self>) {
        let Some((target, actions)) = self.detail_actions.clone() else {
            return;
        };
        for event in actions.update(cx, |view, _| view.take_events()) {
            match event {
                TaskControlEvent::Request(request) => self
                    .events
                    .push(PanelEvent::TaskTree(TaskTreeEvent::Request(request))),
                TaskControlEvent::Priority {
                    tree,
                    task,
                    priority,
                } => self.events.push(PanelEvent::Priority(PriorityRequest {
                    tree,
                    task,
                    priority,
                })),
                TaskControlEvent::Annotate => self.toggle_editor(target.clone(), cx),
            }
        }
    }

    fn drain_editor(&mut self, cx: &mut gpui::Context<Self>) {
        let Some((target, editor)) = self.detail_editor.clone() else {
            return;
        };
        let events = editor.update(cx, |view, _| view.take_events());
        for event in events {
            match event {
                AnnotationEditorEvent::Save => {
                    let request = editor.update(cx, |view, cx| {
                        let text = view.draft.text.trim().to_owned();
                        if view.draft.busy || text.is_empty() {
                            return None;
                        }
                        // Oracle `newId('note')`: the identity survives a retry of the same text.
                        let id = view.draft.id.clone().unwrap_or_else(|| {
                            crate::units::u053b::records::new_id(
                                "note",
                                &uuid::Uuid::new_v4().simple().to_string(),
                            )
                        });
                        AnnotationDraftPatch {
                            id: Some(Some(id.clone())),
                            busy: Some(true),
                            message_key: Some(None),
                            ..Default::default()
                        }
                        .apply(&mut view.draft);
                        cx.notify();
                        Some(AnnotationRequest {
                            target: view.target.clone(),
                            id,
                            text,
                        })
                    });
                    if let Some(request) = request {
                        self.events.push(PanelEvent::Annotate(request));
                    }
                }
                AnnotationEditorEvent::Cancel => {
                    editor.update(cx, |view, cx| {
                        view.draft = Default::default();
                        cx.notify();
                    });
                    let _ = &target;
                }
            }
        }
    }

    /// Open or close the discussion editor of `target`, creating it on first use.
    fn toggle_editor(&mut self, target: DetailTarget, cx: &mut gpui::Context<Self>) {
        if let Some((current, editor)) = &self.detail_editor
            && *current == target
        {
            editor.update(cx, |view, cx| {
                let open = !view.draft.open;
                AnnotationDraftPatch {
                    open: Some(open),
                    ..Default::default()
                }
                .apply(&mut view.draft);
                cx.notify();
            });
            return;
        }
        let annotation_target = match &target {
            DetailTarget::Task { tree, task } => AnnotationTarget::Task {
                tree: tree.clone(),
                task: task.clone(),
            },
            DetailTarget::Report { report } => AnnotationTarget::Report {
                report: report.clone(),
            },
        };
        let language = self.language.clone();
        let editor = cx.new(|cx| {
            let mut view = AnnotationEditorView::new(annotation_target, language, cx);
            view.open();
            view
        });
        cx.observe(&editor, |this, _, cx| {
            this.drain_editor(cx);
            cx.notify();
        })
        .detach();
        self.detail_editor = Some((target, editor));
    }

    /// Settle a saved note: oracle `AnnotationEditor.submit` clears the draft on success.
    pub fn annotation_settled(
        &mut self,
        id: &str,
        outcome: Result<bool, ()>,
        cx: &mut gpui::Context<Self>,
    ) {
        let Some((_, editor)) = &self.detail_editor else {
            return;
        };
        editor.update(cx, |view, cx| {
            if view.draft.id.as_deref() != Some(id) {
                return;
            }
            match outcome {
                Ok(notified) => {
                    view.draft = Default::default();
                    view.draft.message_key = Some(if notified {
                        AnnotationMessageKey::Saved
                    } else {
                        AnnotationMessageKey::NotifyFailed
                    });
                }
                Err(()) => {
                    AnnotationDraftPatch {
                        busy: Some(false),
                        message_key: Some(Some(AnnotationMessageKey::SaveFailed)),
                        ..Default::default()
                    }
                    .apply(&mut view.draft);
                }
            }
            cx.notify();
        });
    }

    /// Settle the open detail's control request or priority change.
    pub fn control_settled(&mut self, priority: bool, ok: bool, cx: &mut gpui::Context<Self>) {
        if let Some((_, actions)) = &self.detail_actions {
            actions.update(cx, |view, cx| {
                view.finish_busy(priority, ok);
                cx.notify();
            });
        }
        if !priority {
            self.task_tree.update(cx, |tree, cx| {
                tree.request_settled(ok);
                cx.notify();
            });
        }
    }

    /// Whether a menu of the plan is open.
    pub fn menu_open(&self, cx: &gpui::App) -> bool {
        self.task_tree.read(cx).popup.is_some()
    }

    /// Close the open menu. Returns whether there was one.
    pub fn close_menu(&mut self, cx: &mut gpui::Context<Self>) -> bool {
        let plan = self.task_tree.update(cx, |tree, cx| {
            cx.notify();
            tree.popup.take().is_some()
        });
        let priority = self.detail_actions.as_ref().is_some_and(|(_, actions)| {
            actions.update(cx, |actions, cx| {
                cx.notify();
                std::mem::take(&mut actions.priority_menu_open)
            })
        });
        plan || priority
    }

    /// Keep the open task detail's control strip bound to the current record.
    fn sync_detail_actions(
        &mut self,
        target: Option<&DetailTarget>,
        view: &TimelineView,
        cx: &mut gpui::Context<Self>,
    ) {
        let Some(DetailTarget::Task {
            tree: tree_id,
            task: task_id,
        }) = target
        else {
            self.detail_actions = None;
            return;
        };
        let Some(tree) = view.trees.iter().find(|tree| tree.id == *tree_id) else {
            self.detail_actions = None;
            return;
        };
        let Some(task) = tree.tasks.iter().find(|task| task.id == *task_id) else {
            self.detail_actions = None;
            return;
        };
        let status = measure_all(&tree.tasks, false)
            .get(&Some(task.id.clone()))
            .map_or(task.status, |m| m.status);
        let annotation_open = self
            .detail_editor
            .as_ref()
            .filter(|(current, _)| current == target.unwrap())
            .is_some_and(|(_, editor)| editor.read(cx).draft.open);
        let key = target.unwrap().clone();
        match &self.detail_actions {
            Some((current, actions)) if *current == key => {
                let (tree, task, playback, language) = (
                    tree.clone(),
                    task.clone(),
                    self.playback.clone(),
                    self.language.clone(),
                );
                actions.update(cx, |view, _| {
                    view.tree = tree;
                    view.task = Some(task);
                    view.status = status;
                    view.playback = playback;
                    view.language = language;
                    view.annotation_open = annotation_open;
                    view.refresh_error_on_update();
                });
            }
            _ => {
                let mut actions = TaskActionsView::new(
                    tree.clone(),
                    Some(task.clone()),
                    status,
                    self.playback.clone(),
                    self.language.clone(),
                );
                actions.annotation_open = annotation_open;
                let actions = cx.new(|_| actions);
                cx.observe(&actions, |this, _, cx| {
                    this.drain_detail_actions(cx);
                    cx.notify();
                })
                .detach();
                self.detail_actions = Some((key, actions));
            }
        }
    }

    fn sync_task_tree(&mut self, cx: &mut gpui::Context<Self>) {
        let view = self.view.clone().unwrap_or_default();
        let state = self.state.clone();
        let playback = self.playback.clone();
        let running = self.running;
        let decimals = self.settings.progress_decimals;
        let segmented = self.settings.segmented_progress;
        let language = self.language.clone();
        self.task_tree.update(cx, |tree, _cx| {
            tree.view = view;
            tree.now = playback.now;
            tree.state = state;
            tree.playback = playback;
            tree.running = running;
            tree.decimals = decimals;
            tree.segmented = segmented;
            tree.language = language;
        });
    }
}

/// Do not reinterpret a queued menu action after the projection or the
/// externally selected tree has changed. Import is independent of selection.
fn current_tree_events(
    child: &mut TaskTreeView,
    session: &str,
    view: Option<&TimelineView>,
    state: &ViewState,
) -> Vec<TaskTreeEvent> {
    let mut events = child.take_events();
    if child.session_id != session {
        return vec![];
    }
    events.retain(|event| match event {
        TaskTreeEvent::Remove(id) | TaskTreeEvent::Export(id) => {
            let selected = view.and_then(|view| super::task_tree::selected_tree(view, state));
            selected.is_some_and(|tree| tree.id == *id && child.tree() == Some(tree))
        }
        _ => true,
    });
    events
}

struct DetailTargetPage(DetailPage);
impl DetailTargetPage {
    fn new(target: DetailTarget, scroll_top: f64) -> Self {
        Self(DetailPage { target, scroll_top })
    }
}

impl Render for TimelinePanelView {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        self.drain_task_tree(cx);
        self.apply_external_selection();
        self.sync_task_tree(cx);
        let theme = cx.theme().clone();
        let language = self.language.clone();
        let detail = self.state.current_page().is_some();
        let mut root = div()
            .id("timeline-panel")
            .flex()
            .flex_col()
            .size_full()
            .p(px(style::PANEL_PADDING))
            // A detail page scrolls its own middle between a fixed header and footer.
            .map(|root| {
                if detail {
                    root.overflow_hidden()
                } else {
                    root.overflow_y_scroll().track_scroll(&self.scroll)
                }
            })
            .text_size(px(style::CONTENT_FONT_SIZE))
            .line_height(gpui::relative(style::CONTENT_LINE_HEIGHT))
            .text_color(theme.palette.alias_label_primary)
            .track_focus(&self.focus)
            .tab_index(0)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let oracle_key = match event.keystroke.key.as_str() {
                    "home" => "Home",
                    "end" => "End",
                    "arrowright" => "ArrowRight",
                    "arrowleft" => "ArrowLeft",
                    _ => "",
                };
                if this.state.tab == TimelineTab::Timeline
                    && this.state.current_page().is_none()
                    && this.schedule_key_zoom(event.keystroke.key.as_str(), window)
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                let next = tab_after_key(this.state.tab, oracle_key);
                if let Some(tab) = next {
                    this.state.tab = tab;
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .pb(px(style::PANEL_HEADER_BOTTOM))
                    .child(
                        div()
                            .child(
                                div()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child(copy::translate(&language, "title", &[])),
                            )
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .text_size(px(11.0))
                                    .text_color(theme.palette.alias_label_secondary)
                                    .child(copy::translate(&language, "guide", &[])),
                            ),
                    ),
            );
        let report_count = self.view.as_ref().map_or(0, |view| {
            view.reports
                .iter()
                .filter(|report| report.source != ReportSource::NoActivity)
                .count()
        });
        let mut tabs = div()
            .flex()
            .flex_none()
            .gap(px(style::TAB_GAP))
            .mb(px(style::TAB_BOTTOM_MARGIN))
            .border_b(px(0.5))
            .border_color(theme.palette.alias_border_l1);
        for tab in [TimelineTab::Tasks, TimelineTab::Timeline] {
            let selected = self.state.tab == tab;
            let mut button = div()
                .id(gpui::SharedString::from(format!(
                    "timeline-tab-{}",
                    match tab {
                        TimelineTab::Tasks => "tasks",
                        TimelineTab::Timeline => "timeline",
                    }
                )))
                .debug_selector(move || format!("timeline-tab-{}", tab.key()))
                .relative()
                .flex()
                .items_center()
                .gap(px(6.0))
                .pt(px(style::TAB_VERTICAL_PADDING_TOP))
                .pb(px(style::TAB_VERTICAL_PADDING_BOTTOM))
                .cursor_pointer()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(if selected {
                    theme.palette.alias_link
                } else {
                    theme.palette.alias_label_secondary
                })
                .child(copy::translate(&language, tab.key(), &[]))
                .when(selected, |button| {
                    button.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(px(-1.0))
                            .h(px(style::TAB_UNDERLINE_HEIGHT))
                            .rounded(px(2.0))
                            .bg(theme.palette.alias_link),
                    )
                })
                .on_click(cx.listener(move |this, _event: &ClickEvent, _window, cx| {
                    this.state.tab = tab;
                    cx.notify();
                }));
            if tab == TimelineTab::Timeline && self.view.is_some() {
                button = button.child(
                    div()
                        .px(px(5.0))
                        .py(px(3.0))
                        .rounded(px(style::COUNT_RADIUS))
                        .text_size(px(style::COUNTER_FONT))
                        .line_height(gpui::relative(1.0))
                        .text_color(theme.palette.alias_label_secondary)
                        .bg(theme.palette.alias_bg_layer_1)
                        .child(style::tabular(div()).child(report_count.to_string())),
                );
            }
            tabs = tabs.child(button);
        }
        root = root.child(tabs);
        let Some(view) = self.view.clone() else {
            return div()
                .size_full()
                .min_h_0()
                .child(root.child(div().child(copy::translate(&language, "loading", &[]))));
        };
        let mut page = div().flex().flex_col().map(|page| {
            if detail {
                page.flex_1().min_h_0()
            } else {
                page.flex_none()
            }
        });
        let current = self.state.current_page().cloned();
        self.sync_detail_actions(current.as_ref().map(|page| &page.target), &view, cx);
        if let Some(detail) = current {
            page = page.child(self.detail_page(&detail.target, &view, &language, cx));
        } else if self.state.tab == TimelineTab::Tasks {
            page = page.child(self.task_tree.clone());
        } else {
            if !self.settings.reports_enabled {
                page = page.child(
                    div()
                        .p(px(10.0))
                        .mb(px(8.0))
                        .rounded(px(8.0))
                        .text_color(theme.palette.alias_label_secondary)
                        .child(copy::translate(&language, "reportsDisabled", &[])),
                );
            }
            if let Some(error) = &view.error {
                page = page.child(
                    div()
                        .p(px(10.0))
                        .mb(px(8.0))
                        .rounded(px(8.0))
                        .text_color(theme.palette.alias_state_error_primary)
                        .child(format!(
                            "{} {error}",
                            copy::translate(&language, "failed", &[])
                        )),
                );
            }
            page = page.child(self.render_schedule(&view, &language, window, cx));
        }
        if self.state.current_page().is_none() && !view.annotations.is_empty() {
            let count = view.annotations.len();
            let mut history = div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .mt(px(28.0))
                .pt(px(10.0))
                .border_t_2()
                .border_color(theme.palette.alias_border_l1)
                .child(
                    div()
                        .id("timeline-discussion-history")
                        .cursor_pointer()
                        .text_color(theme.palette.alias_label_secondary)
                        .child(format!(
                            "{}  {}",
                            copy::translate(&language, "discussionHistory", &[]),
                            count
                        ))
                        .on_click(cx.listener(|this, _event: &ClickEvent, _window, cx| {
                            this.state.history_open = !this.state.history_open;
                            cx.notify();
                        })),
                );
            if self.state.history_open {
                for annotation in newest_first(&view.annotations).into_iter().take(20) {
                    history = history.child(
                        div()
                            .p(px(style::ANNOTATION_PADDING))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(theme.palette.alias_border_l1)
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child(discussion_target_title(
                                        &view,
                                        &annotation.target,
                                        &language,
                                    )),
                            )
                            .child(div().mt(px(4.0)).child(annotation.text)),
                    );
                }
            }
            page = page.child(history);
        }
        let bar = (!detail).then(|| {
            self.bar
                .always(
                    &self.scroll,
                    theme.scrollbar_thumb(Elevation::L1, false),
                    theme.scrollbar_thumb(Elevation::L1, true),
                )
                .right(px(2.0))
        });
        div()
            .relative()
            .size_full()
            // The tab strip above takes its share of the height.
            .min_h_0()
            .child(root.child(page))
            .children(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[dsh_ui_prelude::gpui::test]
    fn queued_transfer_does_not_follow_a_replaced_session_or_tree(
        cx: &mut dsh_ui_prelude::gpui::TestAppContext,
    ) {
        let mut view = TimelineView::default();
        view.active_tree_id = Some("same-id".into());
        view.trees.push(crate::units::u053b::records::Tree {
            id: "same-id".into(),
            title: "Original".into(),
            description: String::new(),
            tasks: vec![],
            created_at: 1.0,
            last_task_update: None,
        });
        let playback = PlaybackState::default();
        let mut child = TaskTreeView::new(
            "first",
            view.clone(),
            playback,
            "en",
            cx.update(|cx| cx.focus_handle()),
        );
        let state = ViewState::default();
        let event = TaskTreeEvent::Remove("same-id".into());
        child.events.push(event.clone());
        assert!(current_tree_events(&mut child, "second", Some(&view), &state).is_empty());
        assert!(child.events.is_empty());
        child.events.push(event.clone());
        assert_eq!(
            current_tree_events(&mut child, "first", Some(&view), &state),
            vec![event.clone()]
        );
        view.trees[0].created_at = 2.0;
        child.events.push(event);
        child.events.push(TaskTreeEvent::Export("same-id".into()));
        assert!(current_tree_events(&mut child, "first", Some(&view), &state).is_empty());
    }

    #[test]
    fn oracle_arrows_both_cycle_forward() {
        assert_eq!(
            tab_after_key(TimelineTab::Tasks, "ArrowLeft"),
            Some(TimelineTab::Timeline)
        );
        assert_eq!(
            tab_after_key(TimelineTab::Timeline, "ArrowRight"),
            Some(TimelineTab::Tasks)
        );
        assert_eq!(
            tab_after_key(TimelineTab::Timeline, "Home"),
            Some(TimelineTab::Tasks)
        );
    }
}
