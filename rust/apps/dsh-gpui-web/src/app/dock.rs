//! The composer context stack above the input card — the oracle `TodoPanel`
//! (order 0), `GoalBar` (order 10) and the queue strip of `queue.rs` (order
//! 20) — and the `PlanChip` in the composer plan seat. All but the queue read `session/projections` values.

use dsh_client_ui_primitives::units::u131b::controls::{
    StateDotAppearance, StateDotState, state_dot,
};
use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::metrics::{composer as cm, radius};
use dsh_ui_prelude::{ActiveTheme, Localize, components::truncated, icon, locale::ns};
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled,
    Subscription, WeakEntity, Window, div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::live_mark::live_mark;
use super::Hero;
use super::chat::ProjectionValues;
use crate::transport;

/// Oracle `--dsh-composer-stack-gap`.
const STACK_GAP: f32 = 6.0;
/// Oracle `--dsh-composer-dock-inset`.
const DOCK_INSET: f32 = 8.0;

/// One `todos` projection row.
#[derive(Clone, Deserialize, PartialEq)]
pub(super) struct TodoItem {
    content: String,
    status: TodoStatus,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum TodoStatus {
    Completed,
    InProgress,
    Pending,
}

/// The `plan` projection: `pending` flips the effective target.
#[derive(Clone, Copy, Default, Deserialize)]
pub(super) struct PlanProjection {
    #[serde(default)]
    active: bool,
    #[serde(default)]
    pending: bool,
}

impl PlanProjection {
    pub(super) fn target(self) -> bool {
        if self.pending {
            !self.active
        } else {
            self.active
        }
    }
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct GoalSnapshot {
    id: String,
    revision: u64,
    objective: String,
    phase: String,
    #[serde(default)]
    blocked_reason: Option<Value>,
}

/// The `goal` projection value: the current goal, or `null`.
#[derive(Clone, Deserialize)]
pub(super) struct GoalProjection {
    goal: Option<GoalSnapshot>,
}

/// Local dock state: todo disclosure and goal actions.
#[derive(Default)]
pub(super) struct Dock {
    todos_open: bool,
    /// Process-local activation for `(goal id, revision)`.
    activation: Option<(String, u64, String)>,
    activation_pending: bool,
    goal_busy: bool,
    goal_error: Option<SharedString>,
    goal_edit: Option<(Entity<ComposerInput>, Subscription)>,
    plan_leaving: bool,
    plan_error: bool,
    pub(super) queue: super::queue::QueueDock,
}

/// The visible goal: present and not complete.
fn visible_goal(values: &ProjectionValues) -> Option<&GoalSnapshot> {
    values
        .goal
        .as_ref()
        .and_then(|projection| projection.goal.as_ref())
        .filter(|goal| goal.phase != "complete")
}

impl Hero {
    /// Composer context stack entries above the input card.
    /// The width of the cards stacked over the composer: the todo list, the
    /// goal, queued messages and Live View.
    pub(super) fn dock_column(&self, window: &Window) -> f32 {
        let width = self.column_width(window);
        let max = cm::card_max_width(width) - 4.0 * DOCK_INSET;
        (width - 2.0 * super::composer::seat_side() - 4.0 * DOCK_INSET).min(max)
    }

    pub(super) fn composer_dock(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let values = self.turn.projections.borrow().clone();
        let todos = values.todos.clone().unwrap_or_default();
        let goal = visible_goal(&values).cloned();
        crate::diagnostics::set_card_count("todoRows", todos.len());
        crate::diagnostics::set_card_count("goalBar", usize::from(goal.is_some()));
        crate::diagnostics::set_goal_toggle(None);
        let mut queued = self.queued_rows();
        queued.extend(self.sending_rows(&queued));
        crate::diagnostics::set_card_count("queueRows", queued.len());
        let plugin = super::plugin_bridge::has_slot("conversation.input.dock");
        let column = self.dock_column(window);
        // Oracle `TaskDock` (order 20), drawn before the queue strip that tucks under the input.
        let timeline = self.timeline_dock(column, window, cx);
        let worktree = self.worktree_card(column, cx);
        if todos.is_empty() && goal.is_none() && queued.is_empty() && !plugin && timeline.is_none() && worktree.is_none() {
            return None;
        }
        // The page measures a dock entry on an unconstrained copy, so the seat
        // need not reserve room first. Until it measures something, the seat
        // floats outside the stack: a plugin that registers here but draws
        // nothing (GenUI) must not move the composer when its page loads.
        let plugin_height = plugin
            .then(|| super::plugin_bridge::measure(super::composer::COMPOSER_DOCK))
            .flatten()
            .map_or(0.0, |(_, height)| height);
        let plugin_drawn = plugin_height >= 1.0;
        // Third-party entries follow the order-0 todo panel; their owner is the
        // original's `InputZone` facts the native composer holds.
        let plugin = plugin.then(|| {
            let id = super::composer::COMPOSER_DOCK;
            let owner = json!({
                "session": { "sessionId": self.turn.session },
                "input": {
                    "draft": self.turn.draft,
                    "draftRev": self.turn.draft_revision,
                    "attachmentIds": [],
                    "phase": "plain",
                    "occurrences": [],
                    "queue": [],
                },
            });
            let seat = div().w(px(column)).child(super::plugin_bridge::surface(
                id.to_owned(),
                json!({ "kind": "slot", "slot": "conversation.input.dock", "owner": owner }).to_string(),
            ));
            if plugin_drawn {
                seat.h(px(plugin_height))
            } else {
                // Out of flow, centred like the stack's other entries.
                seat.absolute().top_0().left_1_2().ml(px(-column / 2.0)).h(px(1.0))
            }
        });
        if todos.is_empty() && goal.is_none() && queued.is_empty() && !plugin_drawn && timeline.is_none() && worktree.is_none() {
            return plugin.map(|seat| div().relative().w_full().child(seat).into_any_element());
        }
        let (drawn, floating) = if plugin_drawn { (plugin, None) } else { (None, plugin) };
        Some(
            div()
                .relative()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(STACK_GAP))
                // The queue strip tucks under the input card.
                .mb(px(if queued.is_empty() { STACK_GAP } else { -3.0 }))
                .children(floating)
                .when(!todos.is_empty(), |stack| {
                    stack.child(self.todo_panel(&todos, column, cx))
                })
                .children(drawn)
                .children(worktree)
                .when_some(goal, |stack, goal| {
                    stack.child(self.goal_bar(&goal, column, cx))
                })
                .children(timeline)
                .when(!queued.is_empty(), |stack| {
                    stack.child(self.queue_dock(queued, column, window, cx))
                })
                .into_any_element(),
        )
    }

    fn todo_panel(&self, todos: &[TodoItem], width: f32, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_panel(p.alias_border_l1);
        let open = self.dock.todos_open;
        let working = self.turn.running()
            && todos.iter().any(|item| item.status == TodoStatus::InProgress);
        let count = |status| todos.iter().filter(|item| item.status == status).count();
        let progress = [
            (count(TodoStatus::Completed), "todo.progress.done", "done"),
            (
                count(TodoStatus::InProgress),
                "todo.progress.active",
                "active",
            ),
            (
                count(TodoStatus::Pending),
                "todo.progress.pending",
                "pending",
            ),
        ]
        .into_iter()
        .filter(|(count, _, _)| *count > 0)
        .map(|(count, key, arg)| {
            cx.t_with(ns::CONVERSATION, key, &[(arg, &count.to_string())])
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\u{2002}·\u{2002}");
        div()
            .id("todo-panel")
            .flex_none()
            .w(px(width))
            .overflow_hidden()
            .rounded(px(radius::LG))
            .backdrop_filter(px(40.0), 1.5)
            .bg(p.specific_menu)
            .shadow(shadow)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .child(
                        div()
                            .id("todo-header")
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .w_full()
                            .cursor_pointer()
                            .on_click(cx.listener(|hero, _, _, cx| {
                                hero.dock.todos_open = !hero.dock.todos_open;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .size(px(16.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(live_mark(
                                        "todo-header",
                                        "checklist-outline",
                                        working,
                                        16.0,
                                        p.alias_label_tertiary.into(),
                                    )),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(13.0))
                                    .line_height(px(24.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.alias_label_primary)
                                    .child(cx.t(ns::CONVERSATION, "todo.title")),
                            )
                            .child(
                                truncated(progress)
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.0))
                                    .line_height(px(20.0))
                                    .text_color(p.alias_label_tertiary),
                            )
                            .child(
                                div().flex_none().text_color(p.alias_label_tertiary).child(
                                    super::motion::turning_chevron("dock-progress", !open, 180, 16.0, p.alias_label_tertiary),
                                ),
                            ),
                    )
                    .when(open, |body| {
                        body.child(
                            div()
                                .id("todo-list")
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .max_h(px(180.0))
                                .overflow_y_scroll()
                                .children(todos.iter().enumerate().map(|(ix, item)| {
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .min_w_0()
                                        .text_size(px(13.0))
                                        .line_height(px(20.0))
                                        .text_color(p.alias_label_secondary)
                                        .child(
                                            div()
                                                .flex()
                                                .flex_none()
                                                .items_center()
                                                .justify_center()
                                                .size(px(16.0))
                                                .child(state_dot(
                                                    match item.status {
                                                        TodoStatus::Completed => {
                                                            StateDotState::Done
                                                        }
                                                        TodoStatus::InProgress => {
                                                            StateDotState::Ongoing
                                                        }
                                                        TodoStatus::Pending => StateDotState::Idle,
                                                    },
                                                    None,
                                                    StateDotAppearance::Dot,
                                                    super::motion::reduced(),
                                                    ("todo-dot", ix),
                                                    cx,
                                                )),
                                        )
                                        .child(truncated(item.content.clone()).min_w_0())
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn goal_bar(&self, goal: &GoalSnapshot, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let revision = goal.revision;
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_panel(p.alias_border_l1);
        let pending = self.dock.goal_busy;
        let activation = self
            .dock
            .activation
            .as_ref()
            .filter(|(id, revision, _)| *id == goal.id && *revision == goal.revision)
            .map(|(_, _, activation)| activation.as_str());
        let bar = div()
            .id("goal-bar")
            .relative()
            .flex()
            .items_center()
            .gap(px(10.0))
            .flex_none()
            .w(px(width))
            .rounded(px(radius::MD))
            .backdrop_filter(px(40.0), 1.5)
            .bg(p.specific_menu)
            .shadow(shadow);
        if let Some((input, _)) = &self.dock.goal_edit {
            let empty = input.read(cx).draft().text().trim().is_empty();
            return bar
                .items_end()
                .min_h(px(36.0))
                .pt(px(4.0))
                .pb(px(4.0))
                .pl(px(12.0))
                .pr(px(5.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .py(px(4.0))
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .text_color(p.alias_label_primary)
                        .child(input.clone()),
                )
                .children(
                    self.dock
                        .goal_error
                        .clone()
                        .map(|error| goal_error(error, cx)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_none()
                        .child(
                            goal_button("goal-save", "check-outline", pending || empty, cx).when(
                                !pending && !empty,
                                |button| {
                                    button.on_click(
                                        cx.listener(|hero, _, window, cx| {
                                            hero.save_goal(window, cx)
                                        }),
                                    )
                                },
                            ),
                        )
                        .child(
                            goal_button("goal-cancel", "close-outline", pending, cx).when(
                                !pending,
                                |button| {
                                    button.on_click(cx.listener(|hero, _, _, cx| {
                                        hero.dock.goal_edit = None;
                                        cx.notify();
                                    }))
                                },
                            ),
                        ),
                )
                .into_any_element();
        }
        let label = match goal.phase.as_str() {
            "active" if activation == Some("disarmed") => "phase.active.disarmed",
            "active" => "phase.active",
            "paused" => "phase.paused",
            _ => "phase.blocked",
        };
        let resume = goal.phase != "active" || activation == Some("disarmed");
        let toggle_disabled = pending || (!resume && activation.is_none());
        let phase_label = cx.t("goal", label);
        let objective = goal.objective.clone();
        bar.h(px(36.0))
            .pt(px(4.0))
            .pb(px(4.0))
            .pl(px(12.0))
            .pr(px(5.0))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .text_color(p.alias_label_tertiary)
                    .child(live_mark(
                        "goal-bar",
                        "goal-outline",
                        !resume && self.turn.running(),
                        14.0,
                        p.alias_label_tertiary.into(),
                    )),
            )
            // The moving mark says "active" where the words would leave the goal no room.
            .when(resume || !(dsh_ui_prelude::touch::is() && width < 360.0), |bar| bar.child(
                div()
                    .flex_none()
                    .text_size(px(13.0))
                    .line_height(px(24.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.alias_label_primary)
                    .child(phase_label.clone()),
            ))
            .child(
                truncated(goal.objective.clone())
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(p.alias_label_primary_dimmed),
            )
            .children(
                self.dock
                    .goal_error
                    .clone()
                    .map(|error| goal_error(error, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(dsh_ui_prelude::touch::gap(8.0)))
                    .flex_none()
                    .child(goal_button("goal-edit", "edit-outline", pending, cx).when(
                        !pending,
                        |button| {
                            button.on_click(cx.listener(move |hero, _, window, cx| {
                                hero.edit_goal(objective.clone(), window, cx)
                            }))
                        },
                    ))
                    .child(
                        goal_button("goal-clear", "trash-outline", pending, cx).when(
                            !pending,
                            |button| {
                                button.on_click(cx.listener(|hero, _, window, cx| {
                                    hero.goal_action("clear", None, window, cx)
                                }))
                            },
                        ),
                    )
                    .child(
                        goal_button(
                            "goal-toggle",
                            if resume {
                                "play-outline"
                            } else {
                                "pause-outline"
                            },
                            toggle_disabled,
                            cx,
                        )
                        .relative()
                        .when(!toggle_disabled, |button| {
                            button.child(
                                gpui::canvas(
                                    |_, _, _| (),
                                    move |bounds, (), _, _| {
                                        crate::diagnostics::set_goal_toggle(Some((
                                            phase_label.to_string(),
                                            resume,
                                            bounds,
                                            revision,
                                        )));
                                    },
                                )
                                .absolute()
                                .inset_0(),
                            )
                        })
                        .when(!toggle_disabled, |button| {
                            button.on_click(cx.listener(move |hero, _, window, cx| {
                                hero.goal_action(
                                    if resume { "resume" } else { "pause" },
                                    None,
                                    window,
                                    cx,
                                )
                            }))
                        }),
                    ),
            )
            .into_any_element()
    }

    fn edit_goal(&mut self, objective: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            let mut input =
                ComposerInput::new(Draft::new(&objective), cx.t("goal", "objective.aria"), cx);
            input.set_can_submit(|draft| !draft.text().trim().is_empty());
            input
        });
        let events = cx.subscribe_in(&input, window, |hero, _, event, window, cx| match event {
            ComposerInputEvent::Submit { .. } => hero.save_goal(window, cx),
            ComposerInputEvent::DraftChanged => cx.notify(),
        });
        window.focus(&gpui::Focusable::focus_handle(input.read(cx), cx));
        self.dock.goal_error = None;
        self.dock.goal_edit = Some((input, events));
        cx.notify();
    }

    fn save_goal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((input, _)) = &self.dock.goal_edit else {
            return;
        };
        let objective = input.read(cx).draft().text().trim().to_owned();
        if objective.is_empty() {
            return;
        }
        self.goal_action("edit", Some(objective), window, cx);
    }

    /// Run one `goals/<verb>` CAS against the projected goal revision.
    fn goal_action(
        &mut self,
        verb: &'static str,
        objective: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(session), Some(goal)) = (
            self.turn.session.clone(),
            visible_goal(&self.turn.projections.borrow()).cloned(),
        ) else {
            return;
        };
        if self.dock.goal_busy {
            return;
        }
        self.dock.goal_busy = true;
        self.dock.goal_error = None;
        let mut args = json!({
            "agentId": session,
            "ref": { "id": goal.id, "revision": goal.revision },
        });
        if let Some(objective) = objective {
            args["request"] = json!({ "objective": objective });
        }
        let method: &'static str = match verb {
            "edit" => "goals/edit",
            "pause" => "goals/pause",
            "resume" => "goals/resume",
            _ => "goals/clear",
        };
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>(method, args).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.dock.goal_busy = false;
                match result {
                    Ok(_) => {
                        if verb == "edit" {
                            hero.dock.goal_edit = None;
                        }
                        hero.dock.activation = None;
                        hero.refresh_projections(window, cx);
                    }
                    Err(error) => {
                        log::warn!("{method}: {error}");
                        hero.dock.goal_error = Some(error.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Read process-local activation (`goals/get`) for the projected goal
    /// after each projection refresh.
    pub(super) fn sync_goal_activation(&mut self, window: &Window, cx: &mut Context<Self>) {
        let values = self.turn.projections.borrow().clone();
        let (Some(session), Some(goal)) = (self.turn.session.clone(), visible_goal(&values)) else {
            return;
        };
        let known = self
            .dock
            .activation
            .as_ref()
            .is_some_and(|(id, revision, _)| *id == goal.id && *revision == goal.revision);
        if known || self.dock.activation_pending {
            return;
        }
        self.dock.activation_pending = true;
        cx.spawn_in(window, async move |owner, cx| {
            #[derive(Deserialize)]
            struct View {
                id: String,
                revision: u64,
                activation: String,
            }
            let result =
                transport::unary_optional::<View>("goals/get", json!({ "agentId": session })).await;
            let _ = owner.update(cx, |hero, cx| {
                hero.dock.activation_pending = false;
                match result {
                    Ok(Some(view)) => {
                        hero.dock.activation = Some((view.id, view.revision, view.activation));
                    }
                    Ok(None) => {}
                    Err(error) => log::warn!("goals/get: {error}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Leave plan mode through `/plan off`, as the oracle chip does.
    fn exit_plan_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        self.dock.plan_leaving = true;
        self.dock.plan_error = false;
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>(
                "commands/execute",
                json!({ "agentId": session, "line": "/plan off", "submittedAttachments": [] }),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.dock.plan_leaving = false;
                if let Err(error) = result {
                    log::warn!("/plan off: {error}");
                    hero.dock.plan_error = true;
                }
                hero.refresh_projections(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Reset dock state for another Session.
    pub(super) fn reset_dock(&mut self) {
        self.dock = Dock::default();
    }

    /// Dock state the plan seat reads when the composer re-renders.
    pub(super) fn plan_seat_state(&self) -> (bool, bool) {
        (self.dock.plan_leaving, self.dock.plan_error)
    }
}

/// Oracle `PlanChip` in the `conversation.input.plan` seat: shown while the
/// effective plan target is on; a click runs `/plan off`.
pub(super) fn plan_chip(
    values: &ProjectionValues,
    locked: bool,
    (leaving, error): (bool, bool),
    hero: WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let plan = values.plan?;
    crate::diagnostics::set_card_count("planChip", usize::from(plan.target()));
    if !plan.target() {
        return None;
    }
    let p = cx.theme().palette;
    let disabled = locked || leaving;
    let chip = div()
        .id("plan-chip")
        .group("plan-chip")
        .flex()
        .items_center()
        .gap(px(4.0))
        .h(px(28.0))
        .min_w(px(34.0))
        .px(px(8.0))
        .rounded(px(radius::SM))
        .bg(p.alias_state_business_tertiary)
        .text_color(p.alias_state_business_primary)
        .text_size(px(13.0))
        .line_height(px(20.0))
        .font_weight(FontWeight::MEDIUM)
        .when(disabled, |chip| chip.opacity(0.6))
        .when(!disabled, |chip| {
            let tint = mix(
                p.alias_state_business_tertiary,
                p.alias_state_business_primary,
                0.06,
            );
            chip.cursor_pointer()
                .hover(move |style| style.bg(tint))
                .on_click(move |_, window, cx| {
                    let _ = hero.update(cx, |hero, cx| hero.exit_plan_mode(window, cx));
                })
        })
        .child(
            div()
                .relative()
                .flex_none()
                .size(px(14.0))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        // A finger always sees the mark that ends the mode.
                        .when(!disabled, |glyph| {
                            if dsh_ui_prelude::touch::is() {
                                return glyph.invisible();
                            }
                            glyph.group_hover("plan-chip", |style| style.invisible())
                        })
                        .child(icon("plan-outline").size(14.0)),
                )
                .when(!disabled, |glyph| {
                    glyph.child(
                        div()
                            .absolute()
                            .inset_0()
                            .when(!dsh_ui_prelude::touch::is(), |mark| {
                                mark.invisible().group_hover("plan-chip", |style| style.visible())
                            })
                            .child(icon("close-circle-fill").size(14.0)),
                    )
                }),
        )
        .child(cx.t("plan", "chip.label"));
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(chip)
            .when(error, |wrap| {
                wrap.child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_state_error_primary)
                        .child(cx.t("plan", "chip.exitFailed")),
                )
            })
            .into_any_element(),
    )
}

/// `color-mix(in srgb, base, accent amount)`.
fn mix(base: gpui::Rgba, accent: gpui::Rgba, amount: f32) -> gpui::Rgba {
    let lerp = |a: f32, b: f32| a + (b - a) * amount;
    gpui::Rgba {
        r: lerp(base.r, accent.r),
        g: lerp(base.g, accent.g),
        b: lerp(base.b, accent.b),
        a: lerp(base.a, accent.a),
    }
}

/// Oracle GoalBar `.iconBtn`: a 28px round ghost button.
fn goal_button(
    id: &'static str,
    glyph: &'static str,
    disabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 6.0)), dsh_ui_prelude::touch::slop(28.0))
        .rounded_full()
        .text_color(p.alias_label_tertiary)
        .map(|button| {
            if disabled {
                button.opacity(0.4)
            } else {
                button.cursor_pointer().hover(move |style| {
                    style
                        .bg(p.alias_interactive_bg_hover)
                        .text_color(p.alias_label_secondary)
                })
            }
        })
        .child(icon(glyph).size(14.0))
}

fn goal_error(error: SharedString, cx: &App) -> AnyElement {
    truncated(error)
        .flex_1()
        .min_w_0()
        .text_size(px(12.0))
        .line_height(px(20.0))
        .text_color(cx.theme().palette.alias_state_error_primary)
        .into_any_element()
}
