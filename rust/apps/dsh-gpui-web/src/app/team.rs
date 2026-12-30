//! Agent teamwork: the Lead Session's shared task board.

use std::collections::HashSet;

use dsh_client_ui_primitives::units::u131b::{StateDotAppearance, StateDotState, state_dot};
use dsh_client_ui_session_panel::units::u126b::{
    PanelDetailsStatus, PanelDetailsStatusState, panel_details,
};
use dsh_ui_prelude::hint::{Side, hint, hover_card};
use dsh_ui_prelude::locale::Localize;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::ActiveTheme;
use gpui::prelude::*;
use gpui::{AnyElement, App, Context, SharedString, Window, div, px};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

/// Copy namespace, and the settings namespace of the default for new chats.
const NS: &str = "agent-team";
/// Tasks the list shows before its fold control holds the rest back.
const FOLD_LIMIT: usize = 5;

/// The `agentTeam` projection of a root Session.
#[derive(Clone, Default, Deserialize)]
pub(super) struct TeamProjection {
    pub(super) enabled: bool,
    #[serde(default)]
    tasks: Vec<Task>,
    /// Why the board's stored records could not all be read.
    #[serde(default)]
    failure: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Pending,
    InProgress,
    Completed,
    Deleted,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Task {
    id: String,
    subject: String,
    #[serde(default)]
    description: String,
    status: Status,
    /// No unfinished task blocks this one.
    #[serde(default)]
    ready: bool,
    #[serde(default)]
    owner_id: Option<String>,
    #[serde(default)]
    owner_name: Option<String>,
}

/// What the reader opened on the board.
#[derive(Default)]
pub(super) struct TeamBoard {
    /// The one task whose details are open.
    expanded: Option<(String, String)>,
    /// Sessions whose list shows every task.
    unfolded: HashSet<String>,
    defaults: DefaultSaves,
}

/// Successful per-chat choices may reply out of order, but settings writes are serial.
#[derive(Default)]
struct DefaultSaves {
    newest: u64,
    pending: Option<(u64, bool)>,
    writing: bool,
}

impl DefaultSaves {
    fn record(&mut self, version: u64, enabled: bool) {
        if version > self.newest {
            self.newest = version;
            self.pending = Some((version, enabled));
        }
    }

    fn start(&mut self) -> Option<(u64, bool)> {
        if self.writing {
            return None;
        }
        let pending = self.pending.take()?;
        self.writing = true;
        Some(pending)
    }

    fn settled(&mut self, version: u64) -> bool {
        self.writing = false;
        self.newest == version
    }
}

impl Task {
    fn state(&self) -> (StateDotState, PanelDetailsStatusState, &'static str) {
        match self.status {
            Status::Pending if !self.ready => (
                StateDotState::Warning,
                PanelDetailsStatusState::Warning,
                "blocked",
            ),
            Status::Pending | Status::Deleted => (
                StateDotState::Idle,
                PanelDetailsStatusState::Idle,
                "status.pending",
            ),
            Status::InProgress => (
                StateDotState::Ongoing,
                PanelDetailsStatusState::Ongoing,
                "status.in_progress",
            ),
            Status::Completed => (
                StateDotState::Done,
                PanelDetailsStatusState::Done,
                "status.completed",
            ),
        }
    }
}

/// The tasks in progress, then the pending ones, each in source order, then
/// the completed ones with the latest first.
fn list_order(tasks: &[Task]) -> Vec<Task> {
    let with = |status| {
        tasks
            .iter()
            .filter(move |task| task.status == status)
            .cloned()
    };
    with(Status::InProgress)
        .chain(with(Status::Pending))
        .chain(with(Status::Completed).rev())
        .collect()
}

fn progress(tasks: &[Task], cx: &App) -> String {
    [
        (Status::Completed, "progress.completed"),
        (Status::InProgress, "progress.active"),
        (Status::Pending, "progress.pending"),
    ]
    .into_iter()
    .filter_map(|(status, key)| {
        let count = tasks.iter().filter(|task| task.status == status).count();
        (count > 0).then(|| {
            cx.t_with(NS, key, &[("count", &count.to_string())])
                .to_string()
        })
    })
    .collect::<Vec<_>>()
    .join("\u{2002}·\u{2002}")
}

/// Whether the served settings start new chats with Agent teamwork on.
fn saved_default(namespaces: &[Value]) -> bool {
    let row = namespaces.iter().find(|row| row["ns"] == NS);
    row.is_some_and(|row| row["value"]["defaultEnabled"] == true)
}

impl Hero {
    /// Whether a new chat starts with Agent teamwork on.
    pub(super) fn team_default(&self) -> bool {
        saved_default(&self.settings.namespaces)
    }

    /// Start new chats with what the person chose in this one, which keeps the
    /// choice if that cannot be saved.
    pub(super) fn save_team_default(&mut self, version: u64, enabled: bool, window: &Window, cx: &mut Context<Self>) {
        self.team_board.defaults.record(version, enabled);
        self.write_team_default(window, cx);
    }

    fn write_team_default(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some((version, enabled)) = self.team_board.defaults.start() else { return };
        cx.spawn_in(window, async move |this, cx| {
            let ops = json!([{ "op": "set", "path": ["defaultEnabled"], "value": enabled }]);
            let result =
                transport::unary::<Value>("settings/mutate", json!({ "ns": NS, "ops": ops })).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                let still_latest = hero.team_board.defaults.settled(version);
                match result {
                    Ok(view) => hero.adopt_settings_view(&view, window, cx),
                    Err(error) => {
                        log::warn!("{NS}: {error}");
                        if still_latest {
                            hero.show_composer_toast(cx.t(NS, "mode.defaultFailed"), window, cx);
                        }
                    }
                }
                hero.write_team_default(window, cx);
            });
        })
        .detach();
    }

    /// The Session panel's shared tasks, shown while Agent teamwork is on and
    /// the board has something to show, and what the title row says of them.
    pub(super) fn team_section(&self, cx: &mut Context<Self>) -> Option<(String, AnyElement)> {
        let session = self.turn.session.clone()?;
        let team = self.turn.projections.borrow().agent_team.clone()?;
        let tasks = list_order(&team.tasks);
        if !team.enabled || (tasks.is_empty() && team.failure.is_none()) {
            return None;
        }
        let p = cx.theme().palette;
        let foldable = tasks.len() > FOLD_LIMIT + 1;
        let unfolded = self.team_board.unfolded.contains(&session);
        let shown = if foldable && !unfolded {
            FOLD_LIMIT
        } else {
            tasks.len()
        };
        let rows: Vec<_> = tasks[..shown]
            .iter()
            .map(|task| self.team_task(&session, task, cx))
            .collect();
        let fold = foldable.then(|| team_fold(session, unfolded, tasks.len() - FOLD_LIMIT, cx));
        let board = div()
            .flex()
            .flex_col()
            // The original's rows start one pixel below the title row.
            .pt(px(1.0))
            .children(team.failure.map(|message| {
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .px(px(6.0))
                    .py(px(5.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_state_error_primary)
                    .child(state_dot(
                        StateDotState::Error,
                        None,
                        StateDotAppearance::Dot,
                        false,
                        "team-failure",
                        cx,
                    ))
                    .child(div().flex_1().min_w_0().child(cx.t_with(
                        NS,
                        "failure",
                        &[("message", &message)],
                    )))
            }))
            .children(rows)
            .children(fold);
        Some((progress(&tasks, cx), board.into_any_element()))
    }

    fn team_task(&self, session: &str, task: &Task, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let key = (session.to_owned(), task.id.clone());
        let open = self.team_board.expanded.as_ref() == Some(&key);
        let (dot, status, label) = task.state();
        let label = cx.t(NS, label).to_string();
        let owner = task
            .owner_name
            .clone()
            .or_else(|| task.owner_id.clone())
            .unwrap_or_else(|| cx.t(NS, "unowned").to_string());
        let id = format!("team-task-{session}-{}", task.id);
        let card = (!open).then(|| {
            let mut lines = vec![
                cx.t_with(NS, "hover.owner", &[("name", &owner)])
                    .to_string(),
            ];
            if !task.description.is_empty() {
                lines.push(task.description.clone());
            }
            let subject = task.subject.clone();
            hover_card(format!("{id}-card"), move |cx| {
                panel_details(
                    "team-card-dot",
                    Some(subject.clone()),
                    lines.clone(),
                    Some(PanelDetailsStatus {
                        state: status,
                        label: label.clone(),
                    }),
                    Vec::new(),
                    cx,
                )
            })
        });
        let row = div()
            .id(SharedString::from(id.clone()))
            .relative()
            .flex()
            .gap(px(8.0))
            .w_full()
            .min_h(px(28.0))
            .px(px(6.0))
            .py(px(4.0))
            .rounded(px(radius::SM))
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            .cursor_pointer()
            .hover(move |row| row.bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(move |hero, _, _, cx| {
                let expanded = &mut hero.team_board.expanded;
                *expanded = (expanded.as_ref() != Some(&key)).then(|| key.clone());
                cx.notify();
            }))
            .child(glyph().child(state_dot(
                dot,
                None,
                StateDotAppearance::Dot,
                super::motion::reduced(),
                SharedString::from(format!("{id}-dot")),
                cx,
            )))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(!open, |subject| subject.truncate())
                    .child(task.subject.clone()),
            )
            .child(
                glyph().child(
                    dsh_ui_prelude::icons::disclosure("team-task-chevron", open, 14.0)
                    .color(p.alias_label_tertiary),
                ),
            )
            .children(card);
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(row)
            .when(open, |item| {
                item.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .pl(px(30.0))
                        .pr(px(6.0))
                        .pb(px(8.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_secondary)
                        .when(!task.description.is_empty(), |details| {
                            details.child(task.description.clone())
                        })
                        .child(
                            div()
                                .flex()
                                .gap(px(4.0))
                                .min_w_0()
                                .whitespace_nowrap()
                                .child(div().flex_none().child(format!("{}:", cx.t(NS, "owner"))))
                                .child(
                                    div()
                                        .relative()
                                        .min_w_0()
                                        .child(div().truncate().child(owner.clone()))
                                        .child(
                                            hint(format!("{id}-owner"), owner, Side::Top)
                                                .delay(500),
                                        ),
                                ),
                        ),
                )
            })
            .into_any_element()
    }
}

fn glyph() -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(16.0))
        .h(px(20.0))
}

/// The list's last row, which shows the tasks held back or folds them again.
fn team_fold(session: String, unfolded: bool, hidden: usize, cx: &mut Context<Hero>) -> AnyElement {
    let p = cx.theme().palette;
    let label = if unfolded {
        cx.t(NS, "list.less")
    } else {
        cx.t_with(NS, "list.more", &[("count", &hidden.to_string())])
    };
    div()
        .id("team-fold")
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(28.0))
        .px(px(6.0))
        .rounded(px(radius::SM))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_tertiary)
        .cursor_pointer()
        .hover(move |row| {
            row.bg(p.alias_interactive_bg_hover)
                .text_color(p.alias_label_secondary)
        })
        .on_click(cx.listener(move |hero, _, _, cx| {
            let unfolded = &mut hero.team_board.unfolded;
            if !unfolded.remove(&session) {
                unfolded.insert(session.clone());
            }
            cx.notify();
        }))
        .child(
            glyph().child(
                dsh_ui_prelude::icons::disclosure("team-fold-chevron", unfolded, 14.0),
            ),
        )
        .child(div().flex_1().min_w_0().truncate().child(label))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_starts_with_the_saved_default() {
        let row = |value: Value| json!({ "ns": NS, "value": value });
        assert!(!saved_default(&[]));
        assert!(!saved_default(&[row(json!({}))]));
        assert!(!saved_default(&[row(json!({ "defaultEnabled": false }))]));
        assert!(saved_default(&[json!({ "ns": "web" }), row(json!({ "defaultEnabled": true }))]));
        assert!(!saved_default(&[json!({ "ns": "web", "value": { "defaultEnabled": true } })]));
    }

    #[test]
    fn older_chat_replies_cannot_overwrite_the_newer_teamwork_default() {
        let mut saves = DefaultSaves::default();
        saves.record(2, true);
        saves.record(1, false);
        assert_eq!(saves.start(), Some((2, true)));

        saves.record(3, true);
        saves.record(4, false);
        assert_eq!(saves.start(), None, "the previous write is still in flight");
        assert!(!saves.settled(2));
        assert_eq!(saves.start(), Some((4, false)));
        assert!(saves.settled(4));
        saves.record(3, true);
        assert_eq!(saves.start(), None);
    }
}
