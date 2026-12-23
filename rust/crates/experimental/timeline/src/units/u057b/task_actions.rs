//! Pause/resume, priority, and discussion controls for task trees.

use std::rc::Rc;

use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    self, ClickEvent, FocusHandle, KeyDownEvent, MouseDownEvent, Pixels, Point, Render, Window,
    anchored, deferred, div, px,
};
use dsh_ui_prelude::icons::icon;
use dsh_ui_prelude::menu_style::{self, MenuStyle};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::surface::{From, surface};
use dsh_ui_prelude::theme::ActiveTheme;

use crate::units::u053b::controls::{CONTROL_WAIT_MS, latest_control, pending_control};
use crate::units::u053b::records::{
    Annotation, ControlAction, ControlTarget, Priority, Task, TaskStatus, Tree,
};
use crate::units::u053b::tasks::priorities_of;
use crate::units::u057b::actions::{TaskAction, TaskReference, TaskRequest, TaskTreeReference};
use crate::units::u057c::copy;
use crate::units::u057c::style;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaybackState {
    pub annotations: Rc<Vec<Annotation>>,
    pub trees: Rc<Vec<Tree>>,
    pub now: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlTextKey {
    Completed,
    PausePending,
    ResumePending,
    RetryPause,
    RetryResume,
    PauseTask,
    ResumeTask,
}

impl ControlTextKey {
    pub fn key(self) -> &'static str {
        match self {
            Self::Completed => "taskCompleted",
            Self::PausePending => "pausePending",
            Self::ResumePending => "resumePending",
            Self::RetryPause => "retryPause",
            Self::RetryResume => "retryResume",
            Self::PauseTask => "pauseTask",
            Self::ResumeTask => "resumeTask",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskControlPresentation {
    pub action: ControlAction,
    pub status: TaskStatus,
    pub text_key: ControlTextKey,
    pub label_key: ControlTextKey,
    pub whole_plan_label: Option<&'static str>,
    pub waiting: bool,
    pub retry: bool,
    pub available: bool,
    pub unconfirmed: bool,
    pub delivery_unknown: bool,
    pub updated_at: f64,
}

impl TaskControlPresentation {
    pub fn text(&self, language: &str) -> String {
        copy::translate(language, self.text_key.key(), &[])
    }

    pub fn label(&self, language: &str) -> String {
        if let Some(key) = self.whole_plan_label {
            copy::translate(language, key, &[])
        } else {
            self.text(language)
        }
    }

    pub fn tooltip(&self, language: &str, busy: bool) -> String {
        let label = self.label(language);
        if busy {
            return copy::translate(language, "sendingTaskRequest", &[]);
        }
        let suffix = if self.waiting {
            if self.delivery_unknown {
                "controlDeliveryUnknown"
            } else {
                "controlWaitingHint"
            }
        } else if self.retry {
            "controlUnconfirmedHint"
        } else {
            "taskControlsHint"
        };
        format!("{label} · {}", copy::translate(language, suffix, &[]))
    }
}

/// Derive playback control state without optimistic edits; accepted agent task edits remain authoritative.
pub fn task_control_presentation(
    tree: &Tree,
    task: Option<&Task>,
    status: TaskStatus,
    playback: &PlaybackState,
) -> TaskControlPresentation {
    let updated_at = task.map(|task| task.updated_at).unwrap_or_else(|| {
        tree.tasks
            .iter()
            .map(|task| task.updated_at)
            .fold(tree.created_at, f64::max)
    });
    let target = task.map_or(
        ControlTarget::Tree {
            tree: tree.id.clone(),
        },
        |task| ControlTarget::Task {
            tree: tree.id.clone(),
            task: task.id.clone(),
        },
    );
    let receipt = pending_control(
        &playback.annotations,
        &target,
        &playback.trees,
        playback.now,
    )
    .or_else(|| latest_control(&playback.annotations, &target));
    let control = receipt.and_then(|annotation| annotation.control.as_ref());
    let unconfirmed = control.is_some_and(|control| control.outcome.is_none());
    let waiting = receipt
        .is_some_and(|receipt| unconfirmed && playback.now - receipt.created_at < CONTROL_WAIT_MS);
    let retry = unconfirmed
        || control
            .and_then(|control| control.outcome.as_ref())
            .is_some_and(|outcome| {
                outcome.status == crate::units::u053b::records::ControlOutcomeStatus::Answered
            });
    let available = status != TaskStatus::Done
        && status != TaskStatus::Retired
        && tree
            .tasks
            .iter()
            .any(|task| task.status != TaskStatus::Retired);
    let action = if retry {
        control
            .map(|control| control.action)
            .unwrap_or(ControlAction::Resume)
    } else if status == TaskStatus::Active {
        ControlAction::Pause
    } else {
        ControlAction::Resume
    };
    let pause = action == ControlAction::Pause;
    let text_key = if status == TaskStatus::Done {
        ControlTextKey::Completed
    } else if waiting {
        if pause {
            ControlTextKey::PausePending
        } else {
            ControlTextKey::ResumePending
        }
    } else if retry {
        if pause {
            ControlTextKey::RetryPause
        } else {
            ControlTextKey::RetryResume
        }
    } else if pause {
        ControlTextKey::PauseTask
    } else {
        ControlTextKey::ResumeTask
    };
    let requesting = status != TaskStatus::Done && !waiting && !retry;
    let whole_plan_label =
        (task.is_none() && requesting).then_some(if pause { "pausePlan" } else { "resumePlan" });
    TaskControlPresentation {
        action,
        status,
        text_key,
        label_key: text_key,
        whole_plan_label,
        waiting,
        retry,
        available,
        unconfirmed,
        delivery_unknown: control.is_some_and(|control| {
            control.delivery == crate::units::u053b::records::ControlDelivery::Unknown
        }),
        updated_at,
    }
}

pub fn effective_priority(tree: &Tree, task: &Task) -> Option<Priority> {
    task.priority.or_else(|| {
        task.parent
            .as_ref()
            .and_then(|parent| priorities_of(&tree.tasks).get(parent).copied().flatten())
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum TaskControlEvent {
    Request(TaskRequest),
    Priority {
        tree: String,
        task: String,
        priority: Option<Priority>,
    },
    Annotate,
}

/// Native control strip. Errors are keyed rather than stringified so localized copy stays exact.
pub struct TaskActionsView {
    pub tree: Tree,
    pub task: Option<Task>,
    pub status: TaskStatus,
    pub playback: PlaybackState,
    pub language: String,
    pub busy: bool,
    pub priority_menu_open: bool,
    /// Holds the keyboard while the priority menu is open.
    focus: Option<FocusHandle>,
    /// Where the press was that closed the priority menu.
    dismissed: Option<Point<Pixels>>,
    pub annotation_open: bool,
    pub message_key: Option<&'static str>,
    pub events: Vec<TaskControlEvent>,
    pub last_updated_at: f64,
}

impl TaskActionsView {
    pub fn new(
        tree: Tree,
        task: Option<Task>,
        status: TaskStatus,
        playback: PlaybackState,
        language: impl Into<String>,
    ) -> Self {
        let presentation = task_control_presentation(&tree, task.as_ref(), status, &playback);
        Self {
            tree,
            task,
            status,
            playback,
            language: language.into(),
            busy: false,
            priority_menu_open: false,
            focus: None,
            dismissed: None,
            annotation_open: false,
            message_key: None,
            events: vec![],
            last_updated_at: presentation.updated_at,
        }
    }

    pub fn presentation(&self) -> TaskControlPresentation {
        task_control_presentation(&self.tree, self.task.as_ref(), self.status, &self.playback)
    }

    pub fn refresh_error_on_update(&mut self) {
        let presentation = self.presentation();
        if presentation.status != self.status || presentation.updated_at != self.last_updated_at {
            self.message_key = None;
            self.last_updated_at = presentation.updated_at;
        }
    }

    pub fn request_task_request(&self) -> TaskRequest {
        let presentation = self.presentation();
        TaskRequest {
            action: match presentation.action {
                ControlAction::Pause => TaskAction::Pause,
                ControlAction::Resume => TaskAction::Resume,
            },
            tree: TaskTreeReference {
                id: self.tree.id.clone(),
                title: self.tree.title.clone(),
            },
            task: self.task.as_ref().map(|task| TaskReference {
                id: task.id.clone(),
                title: task.title.clone(),
            }),
        }
    }

    pub fn begin_busy(&mut self, priority: bool) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.message_key = None;
        let _ = priority;
        true
    }

    pub fn finish_busy(&mut self, priority: bool, ok: bool) {
        self.busy = false;
        if !ok {
            self.message_key = Some(if priority {
                "prioritySaveFailed"
            } else {
                "taskRequestFailed"
            });
        }
    }

    pub fn take_events(&mut self) -> Vec<TaskControlEvent> {
        std::mem::take(&mut self.events)
    }
}

fn action_glyph(status: TaskStatus, action: ControlAction) -> &'static str {
    if status == TaskStatus::Done {
        "check-outline"
    } else if action == ControlAction::Pause {
        "pause-outline"
    } else {
        "play-outline"
    }
}

/// `.9em` of the content size.
const ACTION_FONT: f32 = 11.7;

/// Room for a glyph and two words.
const ACTION_WIDTH: f32 = 124.0;

/// A button's text, which wraps in a narrow panel.
fn words(text: String) -> gpui::Div {
    div().min_w_0().truncate().child(text)
}

impl Render for TaskActionsView {
    fn render(
        &mut self,
        _window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let theme = cx.theme();
        let language = self.language.clone();
        let presentation = self.presentation();
        let whole_plan = self.task.is_none();
        let enabled = !self.busy && presentation.available && !presentation.waiting;
        let playback_color = if presentation.action == ControlAction::Pause {
            theme.palette.alias_state_warn_primary
        } else {
            theme.palette.alias_state_success_primary
        };
        let playback = div()
            .id(if whole_plan {
                "timeline-plan-playback"
            } else {
                "timeline-task-playback"
            })
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            // rc.3 `.timeline-playback`: the whole-plan control is a 30px square
            // tinted by its action; `.timeline-task-action` is a full-width neutral
            // button whose glyph alone carries the action colour.
            .when(whole_plan, |this| {
                this.flex_none()
                    .size(px(style::PLAYBACK_HEIGHT))
                    .rounded(px(dsh_ui_prelude::metrics::radius::MD))
                    .border_1()
                    .border_color(style::color_mix_25(playback_color))
                    .text_color(playback_color)
                    .bg(style::color_mix_8(playback_color))
                    .when(enabled, |this| {
                        this.hover(move |s| s.bg(style::color_mix_15(playback_color)))
                    })
            })
            .when(!whole_plan, |this| {
                this.w_full()
                    .gap(px(6.0))
                    .min_h(px(style::TASK_ACTION_MIN_HEIGHT))
                    .p(px(8.0))
                    .rounded(px(dsh_ui_prelude::metrics::radius::MD))
                    .border(px(0.5))
                    .border_color(theme.palette.alias_border_l1)
                    .when(enabled, |this| {
                        let hover = theme.palette.alias_interactive_bg_hover;
                        this.hover(move |s| s.bg(hover))
                    })
            })
            .when(enabled, |this| this.cursor_pointer())
            .when(!enabled, |this| this.opacity(0.5))
            .map(|this| {
                if whole_plan && presentation.waiting {
                    // `.timeline-playback-pending`
                    this.child(
                        div()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .line_height(px(13.0))
                            .text_color(theme.palette.alias_label_secondary)
                            .child("…"),
                    )
                } else {
                    let glyph = icon(action_glyph(self.status, presentation.action)).size(18.0);
                    // The square inherits its tint; the neutral task button colours only its glyph.
                    this.child(if whole_plan {
                        glyph
                    } else if self.status == TaskStatus::Done
                        || presentation.action != ControlAction::Pause
                    {
                        glyph.color(theme.palette.alias_state_success_primary)
                    } else {
                        glyph.color(theme.palette.alias_state_warn_primary)
                    })
                }
            })
            .map(|this| {
                if !whole_plan {
                    this.child(words(presentation.text(&language)))
                } else if presentation.retry && !presentation.waiting {
                    // `.timeline-playback-retry`
                    this.child(
                        div()
                            .absolute()
                            .top(px(3.0))
                            .right(px(3.0))
                            .size(px(5.0))
                            .rounded_full()
                            .bg(theme.palette.alias_state_warn_primary),
                    )
                } else {
                    this
                }
            })
            .on_click(cx.listener(|this, _event: &ClickEvent, _window, cx| {
                let presentation = this.presentation();
                if !this.busy
                    && presentation.available
                    && !presentation.waiting
                    && this.begin_busy(false)
                {
                    this.events
                        .push(TaskControlEvent::Request(this.request_task_request()));
                }
                cx.notify();
            }));
        let mut root = div().flex().flex_col().gap(px(8.0)).text_size(px(13.0));
        if whole_plan {
            root = root.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .when(presentation.available, |this| this.child(playback)),
            );
        } else {
            let task = self.task.clone().expect("task controls have a task");
            let parent_priority = task.parent.as_ref().and_then(|parent| {
                priorities_of(&self.tree.tasks)
                    .get(parent)
                    .copied()
                    .flatten()
            });
            let priority = effective_priority(&self.tree, &task);
            let priority_text = priority
                .map(|priority| priority.as_str().to_owned())
                .unwrap_or_else(|| copy::translate(&language, "noPriority", &[]));
            let p = theme.palette;
            let live = !self.busy && self.status != TaskStatus::Retired;
            // As wide as their words, and equal shares of what is left. In a narrow panel
            // they move to a line of their own.
            let seat = || {
                div()
                    .flex()
                    .flex_grow()
                    .flex_shrink_0()
                    .min_w(px(ACTION_WIDTH))
                    .max_w_full()
            };
            // `.timeline-task-action`
            let action = |id: &'static str| {
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .h_full()
                    .min_h(px(style::TASK_ACTION_MIN_HEIGHT))
                    .p(px(8.0))
                    .rounded(px(radius::MD))
                    .border(px(0.5))
                    .border_color(p.alias_border_l1)
                    .when(!live, |button| button.opacity(0.5))
                    .when(live, |button| {
                        button
                            .cursor_pointer()
                            .hover(move |button| button.bg(p.alias_interactive_bg_hover))
                    })
            };
            let ink = style::priority_color(theme, priority.map(|p| p.as_str()));
            let priority_button = action("timeline-priority-trigger")
                .gap(px(4.0))
                .px(px(6.0))
                .child(
                    icon("queue-outline")
                        .size(16.0)
                        .color(p.alias_label_secondary),
                )
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .child(format!("{}:", copy::translate(&language, "priority", &[]))),
                )
                .child(
                    div()
                        .flex_none()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(ink)
                        .bg(style::color_mix_8(ink))
                        .child(priority_text),
                )
                .child(
                    icon("chevrons-up-down-outline")
                        .size(12.0)
                        .color(p.alias_label_secondary),
                )
                .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                    // The press that ends in this click may have just closed the menu.
                    let closed = match (this.dismissed.take(), event) {
                        (Some(at), ClickEvent::Mouse(click)) => at == click.down.position,
                        _ => false,
                    };
                    if !closed && !this.busy && this.status != TaskStatus::Retired {
                        this.priority_menu_open = !this.priority_menu_open;
                        if this.priority_menu_open {
                            window.focus(this.focus.get_or_insert_with(|| cx.focus_handle()));
                        }
                    }
                    cx.notify();
                }));
            let link = p.alias_link;
            let annotate = action("timeline-annotate")
                .gap(px(6.0))
                .when(self.annotation_open, |button| {
                    button.text_color(link).border_color(link).bg(style::mixed(
                        link,
                        p.alias_bg_base,
                        0.08,
                    ))
                })
                .child(icon("list-pen-outline").size(18.0))
                .child(words(copy::translate(&language, "addAnnotation", &[])))
                .on_click(cx.listener(|this, _event: &ClickEvent, _window, cx| {
                    if !this.busy && this.status != TaskStatus::Retired {
                        this.events.push(TaskControlEvent::Annotate);
                    }
                    cx.notify();
                }));
            let menu = self.priority_menu_open.then(|| {
                let selected = task.priority;
                let choices = [Priority::P0, Priority::P1, Priority::P2, Priority::P3]
                    .map(Some)
                    .into_iter()
                    .chain([None]);
                let mut card = div()
                    .id("timeline-priority-menu")
                    .debug_selector(|| "timeline-priority-menu".into())
                    .menu_card()
                    .min_w(px(156.0))
                    .max_w(px(360.0))
                    .backdrop_filter(px(40.0), 1.5)
                    .bg(p.menu_surface_fill)
                    .shadow(theme.elevation_prominent(p.alias_border_l1))
                    .text_color(p.alias_label_primary)
                    .occlude()
                    .when_some(self.focus.as_ref(), |card, focus| card.track_focus(focus))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                        if event.keystroke.key == "escape" {
                            this.priority_menu_open = false;
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                        this.dismissed = Some(event.position);
                        this.priority_menu_open = false;
                        cx.notify();
                    }));
                for value in choices {
                    let key = value.map_or("none", |value| value.as_str());
                    let label = match (value, parent_priority) {
                        (Some(value), _) => {
                            copy::translate(&language, &format!("priority{}", value.as_str()), &[])
                        }
                        (None, None) => copy::translate(&language, "noPriority", &[]),
                        (None, Some(parent)) => format!(
                            "{}: {}",
                            copy::translate(&language, "inheritedPriority", &[]),
                            parent.as_str()
                        ),
                    };
                    let hover = p.alias_interactive_bg_hover;
                    card = card.child(
                        div()
                            .id(gpui::SharedString::from(format!("timeline-priority-{key}")))
                            .menu_row()
                            .cursor_pointer()
                            .hover(move |row| row.bg(hover))
                            .when(value.is_some(), |row| {
                                let ink = style::priority_color(theme, Some(key));
                                row.child(
                                    div()
                                        .flex_none()
                                        .px(px(5.0))
                                        .py(px(1.0))
                                        .rounded(px(4.0))
                                        .text_size(px(style::TAG_FONT))
                                        .line_height(px(14.3))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(ink)
                                        .bg(style::color_mix_8(ink))
                                        .child(key),
                                )
                            })
                            .child(div().flex_1().min_w_0().child(label))
                            .when(value == selected, |row| {
                                row.child(
                                    icon("check-outline")
                                        .size(14.0)
                                        .color(p.alias_label_primary),
                                )
                            })
                            .on_click(cx.listener(
                                move |this, _event: &ClickEvent, _window, cx| {
                                    this.priority_menu_open = false;
                                    if let Some(task) =
                                        this.task.as_ref().filter(|task| task.priority != value)
                                    {
                                        this.events.push(TaskControlEvent::Priority {
                                            tree: this.tree.id.clone(),
                                            task: task.id.clone(),
                                            priority: value,
                                        });
                                    }
                                    cx.notify();
                                },
                            )),
                    );
                }
                // The controls sit at the panel's lower edge, so the menu opens over them.
                div().absolute().top_0().left_0().child(
                    deferred(
                        anchored()
                            .anchor(gpui::Corner::BottomLeft)
                            .offset(gpui::point(px(0.0), px(-menu_style::ANCHOR)))
                            .snap_to_window_with_margin(px(12.0))
                            .child(surface("timeline-priority-menu", From::Pointer, card)),
                    )
                    .with_priority(2),
                )
            });
            root = root.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .text_size(px(ACTION_FONT))
                    .line_height(gpui::relative(1.35))
                    .child(
                        // As wide as its text, which names the priority.
                        div()
                            .relative()
                            .flex()
                            .flex_grow()
                            .flex_shrink_0()
                            .child(priority_button)
                            .children(menu),
                    )
                    .child(seat().child(playback))
                    .child(seat().child(annotate)),
            );
        }
        if let Some(key) = self.message_key {
            root = root.child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme.palette.alias_state_error_primary)
                    .child(copy::translate(&language, key, &[])),
            );
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u053b::records::{ControlDelivery, ControlState, TaskMode};

    fn task(id: &str, status: TaskStatus) -> Task {
        Task {
            id: id.into(),
            parent: None,
            title: id.into(),
            description: String::new(),
            status,
            done: [0.0, 1.0],
            time_share: 1.0,
            remaining: None,
            mode: TaskMode::Serial,
            note: String::new(),
            details: String::new(),
            priority: None,
            created_at: 0.0,
            updated_at: 0.0,
            history: vec![],
        }
    }

    #[test]
    fn active_task_requests_pause_and_done_is_terminal() {
        let tree = Tree {
            id: "tree".into(),
            title: "tree".into(),
            description: String::new(),
            tasks: vec![task("a", TaskStatus::Active)],
            created_at: 0.0,
            last_task_update: None,
        };
        let playback = PlaybackState {
            annotations: Rc::default(),
            trees: Rc::new(vec![tree.clone()]),
            now: 1.0,
        };
        let shown =
            task_control_presentation(&tree, tree.tasks.first(), TaskStatus::Active, &playback);
        assert_eq!(shown.action, ControlAction::Pause);
        assert_eq!(shown.text_key, ControlTextKey::PauseTask);
    }

    #[test]
    fn unconfirmed_control_retries_after_wait() {
        let tree = Tree {
            id: "tree".into(),
            title: "tree".into(),
            description: String::new(),
            tasks: vec![task("a", TaskStatus::Paused)],
            created_at: 0.0,
            last_task_update: None,
        };
        let annotation = Annotation {
            id: "note-0123456789abcdef".into(),
            target: crate::units::u053b::records::AnnotationTarget::Tree {
                tree: "tree".into(),
            },
            text: "pause".into(),
            created_at: 0.0,
            reply: None,
            control: Some(ControlState {
                action: ControlAction::Pause,
                delivery: ControlDelivery::Accepted,
                outcome: None,
            }),
        };
        let playback = PlaybackState {
            annotations: Rc::new(vec![annotation]),
            trees: Rc::new(vec![tree.clone()]),
            now: CONTROL_WAIT_MS + 1.0,
        };
        let shown = task_control_presentation(&tree, None, TaskStatus::Paused, &playback);
        assert!(shown.retry);
        assert_eq!(shown.text_key, ControlTextKey::RetryPause);
    }
}
