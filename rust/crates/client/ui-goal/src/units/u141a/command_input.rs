//! `/goal` command-input projection and native user-bubble presentation.

use dsh_ui_prelude::{
    ActiveTheme, Locale,
    gpui::{AnyElement, App, Div, div, prelude::*, px},
};

use super::{copy::message, reference::CommandRange};

/// Width inputs needed to evaluate the command row's `min()` exactly. The
/// caller supplies the live chat axis (or `None` when the variable is absent)
/// and the measured width of the row's containing block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoalCommandInputGeometry {
    pub chat_content_width: Option<f32>,
    pub parent_width: f32,
}

impl GoalCommandInputGeometry {
    /// Geometry of the standard chat row: its containing block is exactly the
    /// live `--dsh-chat-content-width` axis. Mounts outside that row still pass
    /// their measured parent width explicitly.
    pub fn chat_row(chat_content_width: f32) -> Self {
        Self {
            chat_content_width: Some(chat_content_width),
            parent_width: chat_content_width,
        }
    }

    /// `min(chat-axis * 0.702, parent-width * 0.82)` with the oracle's 748px
    /// fallback axis.
    pub fn stack_max_width(self) -> f32 {
        (self.chat_content_width.unwrap_or(748.0) * 0.702).min(self.parent_width * 0.82)
    }
}

/// Facts compartment of the native `conversation.user.text` factory input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalUserTextFacts {
    pub commands: [CommandRange<'static>; 1],
}

/// Owner value passed to the native `conversation.user.text` factory. This is
/// the exact props object of the oracle's `renderFactorySlot` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalUserTextInput {
    pub text: String,
    pub facts: GoalUserTextFacts,
    pub interactive: bool,
}

pub fn goal_user_text_input(text: &str) -> GoalUserTextInput {
    GoalUserTextInput {
        text: text.to_owned(),
        facts: GoalUserTextFacts {
            commands: [CommandRange {
                start: 0,
                end: GOAL_COMMAND.len() + 1,
                name: GOAL_COMMAND,
            }],
        },
        interactive: false,
    }
}

pub const GOAL_COMMAND: &str = "goal";
pub const DEFINITION_KIND: &str = "goal-command-input";
pub const VIEW_KIND: &str = "command-input";
pub const TARGET: &str = "chat";

/// Goal-owned human command input projected independently of model messages.
#[derive(Clone, Debug, PartialEq)]
pub struct GoalCommandInputData {
    pub command_id: String,
    pub text: String,
    pub time: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GoalCommandInputState {
    pub command_id: String,
    pub text: String,
    pub time: i64,
    pub seq: u64,
}

/// The typed portion of one durable `command/run` event used by this projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandRun {
    pub command_id: String,
    pub name: String,
    pub args: Option<String>,
    pub seq: u64,
    pub time: i64,
}

/// Derive the visible command line from its structured durable run, removing
/// only trailing parser whitespace.
pub fn goal_command_text(run: &CommandRun) -> String {
    format!(
        "/{}{}",
        run.name,
        run.args.as_deref().unwrap_or_default().trim_end()
    )
}

/// Role emitted by this definition for a matched durable run. `/goal` never
/// updates an existing node; every run starts an independent echo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalCommandMatchRole {
    Start,
}

impl GoalCommandMatchRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
        }
    }
}

/// Conversation-engine match object for one `/goal` run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalCommandMatch {
    pub id: String,
    pub role: GoalCommandMatchRole,
}

/// The goal definition matches only a `/goal` run and starts one independent node.
pub fn match_goal_command(event_type: &str, run: &CommandRun) -> Option<GoalCommandMatch> {
    (event_type == "command/run" && run.name == GOAL_COMMAND).then(|| GoalCommandMatch {
        id: run.command_id.clone(),
        role: GoalCommandMatchRole::Start,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartError;

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("goal-command-input start requires command/run")
    }
}

impl std::error::Error for StartError {}

pub fn start_command_input(
    event_type: &str,
    run: &CommandRun,
) -> Result<GoalCommandInputState, StartError> {
    if event_type != "command/run" {
        return Err(StartError);
    }
    Ok(GoalCommandInputState {
        command_id: run.command_id.clone(),
        seq: run.seq,
        time: run.time,
        text: goal_command_text(run),
    })
}

pub fn update_command_input(state: &GoalCommandInputState) -> GoalCommandInputState {
    state.clone()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeLocation {
    Unresolved,
    Session,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GoalCommandViewNode<L = NodeLocation> {
    pub key: String,
    pub kind: &'static str,
    pub id: String,
    pub target: &'static str,
    pub anchor_seq: f64,
    pub location: L,
    pub visibility: &'static str,
    pub data: GoalCommandInputData,
}

/// Build the chat view node at seq − 0.1 so the human input precedes the
/// generic command result row derived from the same run. The location type is
/// the conversation engine's own value: turn and step payloads pass through
/// opaquely, while the engine supplies its unresolved fallback exactly as the
/// oracle's `context.start?.location ?? { kind: 'unresolved' }` expression.
pub fn build_view_node<L>(
    key: &str,
    id: &str,
    state: Option<&GoalCommandInputState>,
    start_location: Option<L>,
    unresolved_location: impl FnOnce() -> L,
) -> Option<GoalCommandViewNode<L>> {
    let state = state?;
    Some(GoalCommandViewNode {
        key: key.to_owned(),
        kind: VIEW_KIND,
        id: id.to_owned(),
        target: TARGET,
        anchor_seq: state.seq as f64 - 0.1,
        location: start_location.unwrap_or_else(unresolved_location),
        visibility: "visible",
        data: GoalCommandInputData {
            command_id: state.command_id.clone(),
            text: state.text.clone(),
            time: state.time,
        },
    })
}

/// Localized group name of the command echo. GPUI accessibility attachment is
/// owned by the host adapter, but the copy remains this feature's oracle key.
pub fn goal_command_input_accessible_label(locale: Locale) -> &'static str {
    message(locale, "commandInput.aria")
}

/// Right-aligned `/goal` input bubble without ordinary message actions. The
/// renderer callback is the native `conversation.user.text` factory seat; the
/// group label remains locale-owned even though GPUI accessibility metadata is
/// supplied by the host adapter outside this unit.
pub fn goal_command_input_view(
    text: &str,
    locale: Locale,
    geometry: GoalCommandInputGeometry,
    render_user_text: impl Fn(GoalUserTextInput, &App) -> AnyElement,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let palette = &theme.palette;
    let font_size = theme.typography.content_font_size;
    let line_height = 22.0 + theme.typography.delta();
    let _group_label = goal_command_input_accessible_label(locale);
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_end()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .min_w_0()
                .max_w(px(geometry.stack_max_width()))
                .child(
                    div()
                        .max_w_full()
                        .px(px(16.))
                        .py(px(10.))
                        .rounded(px(20.))
                        .bg(palette.specific_bubble)
                        .text_color(palette.alias_label_primary)
                        .text_size(px(font_size))
                        .line_height(px(line_height))
                        .whitespace_normal()
                        .child(render_user_text(goal_user_text_input(text), cx)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(seq: u64, args: Option<&str>) -> CommandRun {
        CommandRun {
            command_id: "command-goal".into(),
            name: "goal".into(),
            args: args.map(str::to_owned),
            seq,
            time: 1_700_000_000_000 + seq as i64,
        }
    }

    #[test]
    fn projection_matches_goal_and_preserves_internal_multiline_arguments() {
        let goal = run(2, Some("\nfirst line\nsecond line \n"));
        let matched = match_goal_command("command/run", &goal).expect("goal run matches");
        assert_eq!(matched.id, "command-goal");
        assert_eq!(matched.role.as_str(), "start");
        assert_eq!(goal_command_text(&goal), "/goal\nfirst line\nsecond line");
        let plan = CommandRun {
            name: "plan".into(),
            args: Some(String::new()),
            ..run(1, None)
        };
        assert_eq!(match_goal_command("command/run", &plan), None);
    }

    #[test]
    fn command_echo_factory_input_and_width_follow_the_oracle() {
        let input = goal_user_text_input("/goal ship it");
        assert_eq!(input.text, "/goal ship it");
        assert!(!input.interactive);
        assert_eq!(
            input.facts.commands,
            [CommandRange {
                start: 0,
                end: 5,
                name: "goal"
            }]
        );
        let fallback = GoalCommandInputGeometry {
            chat_content_width: None,
            parent_width: 1_000.0,
        };
        assert!((fallback.stack_max_width() - 748.0 * 0.702).abs() < 0.001);
        let narrow = GoalCommandInputGeometry {
            chat_content_width: Some(880.0),
            parent_width: 600.0,
        };
        assert!((narrow.stack_max_width() - 492.0).abs() < 0.001);
        let standard = GoalCommandInputGeometry::chat_row(680.0);
        assert_eq!(standard.parent_width, 680.0);
        assert!((standard.stack_max_width() - 477.36).abs() < 0.001);
    }

    #[test]
    fn start_and_build_follow_the_view_node_contract() {
        let goal = run(3, None);
        let state = start_command_input("command/run", &goal).unwrap();
        assert_eq!(state.text, "/goal");
        assert_eq!(update_command_input(&state), state);
        assert_eq!(
            build_view_node::<NodeLocation>("key", "id", None, None, || {
                NodeLocation::Unresolved
            }),
            None
        );
        assert_eq!(
            build_view_node("key", "id", Some(&state), None, || {
                NodeLocation::Unresolved
            })
            .unwrap(),
            GoalCommandViewNode {
                key: "key".into(),
                kind: "command-input",
                id: "id".into(),
                target: "chat",
                anchor_seq: 2.9,
                location: NodeLocation::Unresolved,
                visibility: "visible",
                data: GoalCommandInputData {
                    command_id: "command-goal".into(),
                    text: "/goal".into(),
                    time: state.time,
                },
            }
        );
        assert!(start_command_input("command/done", &goal).is_err());
    }

    #[test]
    fn build_preserves_an_opaque_engine_location_payload() {
        #[derive(Clone, Debug, PartialEq)]
        struct TurnPayload {
            turn: u64,
            step: Option<u64>,
        }

        let goal = run(8, None);
        let state = start_command_input("command/run", &goal).unwrap();
        let location = TurnPayload {
            turn: 2,
            step: Some(3),
        };
        let node = build_view_node("key", "id", Some(&state), Some(location.clone()), || {
            TurnPayload {
                turn: 0,
                step: None,
            }
        })
        .unwrap();
        assert_eq!(node.location, location);
    }
}
